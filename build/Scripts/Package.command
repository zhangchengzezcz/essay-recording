#!/bin/zsh
set -euo pipefail
name="essay recording"
root="${0:A:h:h:h}"
output="${1:?Pass the build staging directory}"
app="$output/$name.app"
art="$root/build/Installer"
tools="$root/build/.cache/installer-tools"
codesign --verify --deep --strict "$app"
if [[ ! -x "$tools/bin/python" ]] || ! "$tools/bin/python" -c 'import ds_store,mac_alias' 2>/dev/null; then
    python3 -m venv "$tools"
    "$tools/bin/python" -m pip install -q --disable-pip-version-check 'ds-store==1.3.1' 'mac-alias==2.2.2'
fi
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
stage=$(mktemp -d /private/tmp/essay-recording.XXXXXXXX)
volume=""
use_diskutil=0
if diskutil image attach --help 2>&1 | grep -- '--nobrowse' >/dev/null; then
    use_diskutil=1
fi
detach() {
    if [[ -n "$volume" ]]; then
        if (( use_diskutil )); then
            diskutil eject "$volume" >/dev/null || return 1
        else
            hdiutil detach -quiet "$volume" || return 1
        fi
        volume=""
    fi
}
cleanup() {
    detach || return 1
    rm -r "$stage"
}
trap cleanup EXIT
mount_image() {
    if (( use_diskutil )); then
        local flags=(--nobrowse --plist)
        if [[ "$2" == "-readonly" ]]; then flags+=(--readOnly); fi
        diskutil image attach "${flags[@]}" "$1" >"$stage/mount.plist"
    else
        hdiutil attach -noautoopen -nobrowse -plist "$1" "$2" >"$stage/mount.plist"
    fi
    volume=$("$tools/bin/python" -c 'import sys,plistlib; print(next(e["mount-point"] for e in plistlib.load(open(sys.argv[1],"rb"))["system-entities"] if "mount-point" in e))' "$stage/mount.plist")
    [[ "$volume" == /Volumes/* ]] || exit 1
}
xcrun swift "$art/Background.swift" "$stage/installation.png"
hdiutil create -quiet -size 64m -volname "$name $version" -fs HFS+ "$stage/editable.dmg"
mount_image "$stage/editable.dmg" -readwrite
ditto "$app" "$volume/$name.app"
ln -s /Applications "$volume/Applications"
mkdir "$volume/.background"
cp "$stage/installation.png" "$volume/.background/installation.png"
cp "$art/Guide.txt" "$volume/安装说明.txt"
xcrun swift "$art/GuideIcon.swift" "$volume/安装说明.txt"
osascript "$art/Finder.applescript" "$volume"
for attempt in {1..30}; do
    [[ -s "$volume/.DS_Store" ]] && break
    sleep 0.2
done
[[ -s "$volume/.DS_Store" ]]

detach
hdiutil convert -quiet "$stage/editable.dmg" -format UDZO -imagekey zlib-level=9 -o "$stage/package.dmg"
hdiutil verify -quiet "$stage/package.dmg"
mount_image "$stage/package.dmg" -readonly
"$tools/bin/python" "$art/Layout.py" "$volume"
[[ "$(readlink "$volume/Applications")" == /Applications ]]
cmp "$art/Guide.txt" "$volume/安装说明.txt"
cmp "$stage/installation.png" "$volume/.background/installation.png"
codesign --verify --deep --strict "$volume/$name.app"
detach
mv "$stage/package.dmg" "$output/$name.dmg"
