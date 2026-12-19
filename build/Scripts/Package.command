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
icon_src="$root/build/IconTools/Previews/EssayRecording-1024.png"
iconset="$stage/VolumeIcon.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" "$icon_src" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" "$icon_src" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$stage/VolumeIcon.icns"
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
# Write .VolumeIcon.icns after Finder closes; Finder removes it during layout updates on macOS 27.
cp "$stage/VolumeIcon.icns" "$volume/.VolumeIcon.icns"
SetFile -c icnC "$volume/.VolumeIcon.icns"
SetFile -a V "$volume/.VolumeIcon.icns"
SetFile -a C "$volume"

detach
hdiutil convert -quiet "$stage/editable.dmg" -format UDZO -imagekey zlib-level=9 -o "$stage/package.dmg"
hdiutil verify -quiet "$stage/package.dmg"
xcrun swift "$art/DmgIcon.swift" "$stage/package.dmg" "$icon_src"
mount_image "$stage/package.dmg" -readonly
"$tools/bin/python" "$art/Layout.py" "$volume"
[[ -s "$volume/.VolumeIcon.icns" ]]
cmp "$stage/VolumeIcon.icns" "$volume/.VolumeIcon.icns"
[[ "$(readlink "$volume/Applications")" == /Applications ]]
cmp "$art/Guide.txt" "$volume/安装说明.txt"
cmp "$stage/installation.png" "$volume/.background/installation.png"
codesign --verify --deep --strict "$volume/$name.app"
detach
mv "$stage/package.dmg" "$output/$name.dmg"
