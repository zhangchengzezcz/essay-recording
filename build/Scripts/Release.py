#!/usr/bin/env python3
"""Stage both installers and signed feeds together. This never publishes them."""
import argparse
import base64
import hashlib
import json
import plistlib
import re
import shutil
import subprocess
import tempfile
from pathlib import Path
from xml.sax.saxutils import escape, quoteattr

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "build/.cache/Xcode/SourcePackages/artifacts/sparkle/Sparkle/bin"
ACCOUNT = "com.zhangchengze.essayrecording.updates"
RELEASES = "https://github.com/zhangchengzezcz/essay-recording/releases"
PLIST = plistlib.loads((ROOT / "Mac/Resources/Info.plist").read_bytes())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sign(path):
    command = [BIN / "sign_update", "--account", ACCOUNT]
    signature = subprocess.check_output([*command, "-p", path], text=True).strip()
    args = [] if path.suffix == ".xml" else [signature]
    subprocess.run([*command, "--verify", path, *args], check=True)
    return signature


def mac_feed(path, archive, url, bundle_id, version, build, en, zh):
    signature = sign(archive)
    path.write_text(f'''<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>essay recording</title>
    <sparkle:bundleIdentifier>{escape(bundle_id)}</sparkle:bundleIdentifier>
    <item>
      <title>essay recording {escape(version)}</title>
      <sparkle:version>{escape(build)}</sparkle:version>
      <sparkle:shortVersionString>{escape(version)}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
      <sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
      <description xml:lang="en" sparkle:format="plain-text">{escape(en)}</description>
      <description xml:lang="zh-Hans" sparkle:format="plain-text">{escape(zh)}</description>
      <enclosure url={quoteattr(url)} length="{archive.stat().st_size}" type="application/octet-stream" sparkle:edSignature="{signature}"/>
    </item>
  </channel>
</rss>
''', encoding="utf-8")
    sign(path)


def windows_feed(path, installer, version, zh):
    # Sign the actual payload bytes, avoiding cross-language JSON reserialization.
    payload = {
        "schema": 1,
        "product": PLIST["CFBundleIdentifier"],
        "platform": "windows-x64",
        "version": version,
        "size": installer.stat().st_size,
        "sha256": digest(installer),
        "installer_signature": sign(installer),
        "notes": zh,
    }
    content = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode()
    with tempfile.TemporaryDirectory() as directory:
        raw = Path(directory) / "manifest.bin"
        raw.write_bytes(content)
        envelope = {"payload": base64.b64encode(content).decode(), "signature": sign(raw)}
    path.write_text(json.dumps(envelope, indent=2) + "\n", encoding="utf-8")


def stage(en, zh):
    version = PLIST["CFBundleShortVersionString"]
    build = PLIST["CFBundleVersion"]
    public = subprocess.check_output([BIN / "generate_keys", "--account", ACCOUNT, "-p"], text=True).strip()
    if not public or public != PLIST["SUPublicEDKey"] or public not in (ROOT / "Windows/src/updates/manifest.rs").read_text():
        raise SystemExit("The signing account and both bundled public keys must match.")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or not build.isdigit():
        raise SystemExit("Invalid version or build.")
    if not (en.strip() and zh.strip()) or max(len(en), len(zh)) > 400:
        raise SystemExit("Supply short release notes in both languages.")
    if PLIST["SUFeedURL"] != f"{RELEASES}/latest/download/appcast.xml":
        raise SystemExit("Unexpected Sparkle feed URL.")
    manifest = (ROOT / "Windows/Cargo.toml").read_text()
    if not re.search(rf'^version\s*=\s*"{re.escape(version)}"$', manifest, re.M):
        raise SystemExit("Version mismatch.")
    folder = ROOT / "build/Archive" / version
    folder.parent.mkdir(exist_ok=True, parents=True)
    if folder.exists():
        raise SystemExit(f"Already staged. Preserve or move the previous folder first: {folder}")
    with tempfile.TemporaryDirectory(dir=folder.parent) as temp:
        stage = Path(temp) / version
        stage.mkdir()
        dmg = stage / f"essay-recording-{version}-macOS-arm64.dmg"
        setup = stage / f"essay-recording-{version}-Windows-x64-Setup.exe"
        shutil.copyfile(ROOT / "build/Output/essay recording.dmg", dmg)
        shutil.copyfile(ROOT / "Windows/dist" / setup.name, setup)
        subprocess.run(["hdiutil", "verify", "-quiet", dmg], check=True)
        modern = b"--nobrowse" in subprocess.run(
            ["diskutil", "image", "attach", "--help"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        ).stdout
        command = (["diskutil", "image", "attach", "--readOnly", "--nobrowse", "--plist", dmg] if modern
                   else ["hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen", "-plist", dmg])
        mounted = plistlib.loads(subprocess.check_output(command))
        volume = next(Path(item["mount-point"]) for item in mounted["system-entities"] if "mount-point" in item)
        try:
            app = volume / "essay recording.app"
            subprocess.run([ROOT / "build/Scripts/VerifyApp.command", app], check=True)
            actual = plistlib.loads((app / "Contents/Info.plist").read_bytes())
            for key in ("CFBundleShortVersionString", "CFBundleVersion", "SUPublicEDKey", "SUFeedURL"):
                if actual[key] != PLIST[key]:
                    raise SystemExit(f"DMG mismatch: {key}")
            if subprocess.check_output(["lipo", "-archs", app / "Contents/MacOS/essay recording"], text=True).strip() != "arm64":
                raise SystemExit("Expected the Apple silicon release.")
        finally:
            detach = ["diskutil", "eject", volume] if modern else ["hdiutil", "detach", "-quiet", volume]
            subprocess.run(detach, check=True)
        if setup.read_bytes()[:2] != b"MZ" or not (1024 < setup.stat().st_size <= 128 * 1024 * 1024):
            raise SystemExit("Invalid Windows installer.")
        mac_feed(stage / "appcast.xml", dmg, f"{RELEASES}/download/v{version}/{dmg.name}",
                 PLIST["CFBundleIdentifier"], version, build, en.strip(), zh.strip())
        windows_feed(stage / "windows-update.json", setup, version, zh.strip())
        checksums = "".join(f"{digest(item)}  {item.name}\n" for item in sorted(stage.iterdir()))
        (stage / "SHA256SUMS").write_text(checksums)
        stage.rename(folder)
        print(folder)
        print(checksums)


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--en", required=True)
    args.add_argument("--zh", required=True)
    options = args.parse_args()
    stage(options.en, options.zh)
