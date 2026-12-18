#!/bin/zsh
set -eu
cd "${0:A:h}"
app="dist/essay recording.app"
mkdir -p "$app/Contents/"{MacOS,Resources}
cp macos/Info.plist "$app/Contents/"
cp macos/Blank.icns LICENSE "$app/Contents/Resources/"
xcrun swiftc -O -target "$(uname -m)-apple-macos14.0" macos/*.swift -o "$app/Contents/MacOS/essay recording"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
