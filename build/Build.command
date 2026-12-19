#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
output="$PWD/build/Output"
cache="$PWD/build/.cache"
name="essay recording"
mkdir -p "$output" "$cache"
echo "Building $name for Mac…"
xcodebuild -quiet -project EssayRecording.xcodeproj -scheme EssayRecording \
  -configuration Release -destination "platform=macOS,arch=$(uname -m)" \
  -derivedDataPath "$cache/Xcode" ONLY_ACTIVE_ARCH=YES build
stage=$(mktemp -d "$cache/release.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
app="$stage/$name.app"
ditto "$cache/Xcode/Build/Products/Release/$name.app" "$app"
install -m 644 LICENSE "$app/Contents/Resources/LICENSE"
# Keep debug symbols in DerivedData. Only strip the staging copy, then sign the final bundle.
xcrun strip -S -x "$app/Contents/MacOS/$name"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
./build/Scripts/Package.command "$stage"
if [[ -d "$output/$name.app" ]]; then
    previous=$(mktemp -d "$cache/previous.XXXXXXXX")
    mv "$output/$name.app" "$previous/$name.app"
fi
mv "$stage/$name.dmg" "$output/"
echo "Ready: $output"
