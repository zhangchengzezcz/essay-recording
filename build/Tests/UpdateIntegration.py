#!/usr/bin/env python3
"""Exercise the shipping driver with temporary bundles and an isolated loopback feed."""
import functools
import http.server
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "build/Scripts"))
import Release as release

PRODUCT = ROOT / "build/.cache/Xcode/Build/Products/Release/essay recording.app"
EXPECT = {"offer": "offered", "current": "current", "offline": "rejected", "broken": "rejected",
          "identity": "rejected", "unsigned": "rejected", "damaged": "rejected", "cancel": "cancelled",
          "manual": "protected", "upgrade": "relaunch"}


class Feed(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.requests.append(self.path)
        super().do_GET()

    def copyfile(self, source, outputfile):
        if self.path.endswith("Update.dmg"):
            try:
                while True:
                    chunk = source.read(262144)
                    if not chunk:
                        return
                    outputfile.write(chunk)
                    time.sleep(0.02)
            except (ConnectionResetError, BrokenPipeError):
                return
        else:
            super().copyfile(source, outputfile)


def run(*args):
    subprocess.run(args, check=True, stdout=subprocess.DEVNULL)


def bundle(app, probe, bundle_id, feed, build, identity):
    contents = app / "Contents"
    (contents / "MacOS").mkdir(parents=True)
    shutil.copy2(probe, contents / "MacOS/Probe")
    run("ditto", PRODUCT / "Contents/Frameworks", contents / "Frameworks")
    run("ditto", PRODUCT / "Contents/Resources", contents / "Resources")
    info = dict(release.PLIST, CFBundleIdentifier=bundle_id, CFBundleExecutable="Probe",
                CFBundleDisplayName="Update Test", CFBundleName="Update Test", CFBundleVersion=str(build),
                CFBundleShortVersionString="1.3.2" if build == 7 else "1.3.3", SUFeedURL=feed,
                NSAppTransportSecurity={"NSAllowsLocalNetworking": True})
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    run("codesign", "--force", "--sign", identity, "--timestamp=none", app)
    run("codesign", "--verify", "--deep", "--strict", app)


def test(root, scenario, probe, identity):
    work = root / scenario
    server = work / "server"
    server.mkdir(parents=True)
    (work / "scenario").write_text(scenario)
    host = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Feed, directory=server))
    host.requests = []
    threading.Thread(target=host.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{host.server_port}/"
    bundle_id = f"com.zhangchengze.essayrecording.integration.{root.name.replace('_', 'x')}.{scenario}"
    app = work / "Update Test.app"
    feed = release.PLIST["SUFeedURL"] if scenario == "live" else base + "appcast.xml"
    bundle(app, probe, bundle_id, feed, 8 if scenario in ("current", "live") else 7, identity)
    if scenario == "live":
        # The fixture is never launched. Its defaults and those of the test
        # application have separate, unique domains.
        host_bundle = work / "Host.bundle"
        run("ditto", PRODUCT, host_bundle)
        plist = host_bundle / "Contents/Info.plist"
        info = plistlib.loads(plist.read_bytes())
        info["SUDefaultsDomain"] = bundle_id + ".host"
        plist.write_bytes(plistlib.dumps(info))
        run("codesign", "--force", "--sign", identity, "--timestamp=none", host_bundle)
    dmg = server / "Update.dmg"
    if scenario in ("manual", "upgrade", "damaged", "cancel"):
        next_app = work / "stage/Update Test.app"
        bundle(next_app, probe, bundle_id, feed, 8, identity)
        run("hdiutil", "create", "-quiet", "-fs", "HFS+", "-srcfolder", next_app.parent, "-format", "UDZO", dmg)
    else:
        dmg.write_bytes(b"Test only. No download expected.")
    xml = server / "appcast.xml"
    release.mac_feed(xml, dmg, base + dmg.name, "com.example.other" if scenario == "identity" else bundle_id,
                     "1.3.3", "8", "Review your selected material before sharing.", "分享前核对所选材料。")
    if scenario == "broken":
        xml.write_bytes(xml.read_bytes().replace(b"Review", b"Change"))
    elif scenario == "unsigned":
        xml.write_bytes(xml.read_bytes().split(b"<!-- sparkle-signatures:")[0])
    elif scenario == "offline":
        xml.unlink()
    elif scenario == "damaged":
        with dmg.open("r+b") as output:
            output.write(b"corrupt")
    outcome = work / "outcome"
    try:
        with (work / "stderr").open("wb") as stream:
            process = subprocess.Popen([app / "Contents/MacOS/Probe", "-AppleLanguages",
                                        "(zh-Hans)" if scenario in ("manual", "current", "live") else "(en)"],
                                       stdout=stream, stderr=stream)
            deadline = time.monotonic() + 62
            while time.monotonic() < deadline and not outcome.exists():
                if process.poll() is not None and scenario != "upgrade":
                    break
                time.sleep(0.2)
            if process.poll() is None:
                try:
                    process.wait(4)
                except subprocess.TimeoutExpired:
                    process.terminate()
                    process.wait(5)
        result = outcome.read_text() if outcome.exists() else "missing"
        print(scenario, result, host.requests, flush=True)
        if result != EXPECT.get(scenario, "current"):
            for filename in ("trace", "stderr"):
                if (work / filename).exists():
                    print((work / filename).read_text(errors="replace")[-1600:], flush=True)
            return False
        if scenario == "upgrade":
            run("codesign", "--verify", "--deep", "--strict", app)
            assert plistlib.loads((app / "Contents/Info.plist").read_bytes())["CFBundleVersion"] == "8"
        if scenario in ("offer", "current", "identity", "broken", "unsigned"):
            assert host.requests == ["/appcast.xml"]
        return True
    finally:
        host.shutdown()
        host.server_close()


if __name__ == "__main__":
    probe = Path(sys.argv[1]).resolve()
    root = Path(tempfile.mkdtemp(prefix="probe-", dir=probe.parent))
    print(root, flush=True)
    run("codesign", "-d", f"--extract-certificates={root}/certificate", PRODUCT)
    identity = subprocess.check_output(["shasum", "-a", "1", root / "certificate0"], text=True).split()[0]
    scenarios = sys.argv[2:] or list(EXPECT)
    assert all(name in {*EXPECT, "live"} for name in scenarios)
    results = [test(root, name, probe, identity) for name in scenarios]
    sys.exit(0 if all(results) else 1)
