#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
output="$PWD/build/Output"
cache="$PWD/build/.cache"
name="essay recording"
mkdir -p "$output" "$cache"
echo "Building $name for Mac…"
signing=(DEVELOPMENT_TEAM="${DEVELOPMENT_TEAM:-T75ZC285FP}")
if [[ "${ESSAY_SIGN_IDENTITY:-}" == "-" ]]; then
    signing=(DEVELOPMENT_TEAM= CODE_SIGN_IDENTITY=-)
    echo "Explicit ad hoc build. macOS may prompt for recording access again after updates."
elif [[ -n "${ESSAY_SIGN_IDENTITY:-}" ]]; then
    signing+=(CODE_SIGN_IDENTITY="$ESSAY_SIGN_IDENTITY")
fi
xcodebuild -quiet -project EssayRecording.xcodeproj -scheme EssayRecording \
  -configuration Release -destination "platform=macOS,arch=$(uname -m)" \
  -derivedDataPath "$cache/Xcode" -onlyUsePackageVersionsFromResolvedFile ONLY_ACTIVE_ARCH=YES "${signing[@]}" build
stage=$(mktemp -d "$cache/release.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
app="$stage/$name.app"
sourceApp="$cache/Xcode/Build/Products/Release/$name.app"
./build/Scripts/VerifyApp.command "$sourceApp"
ditto "$sourceApp" "$app"
# Reuse exactly the certificate selected by Xcode after stripping. The SHA-1
# fingerprint is only a Keychain selector, never a code-signing requirement.
identity=-
if [[ "${ESSAY_SIGN_IDENTITY:-}" != "-" ]]; then
    codesign -d --extract-certificates="$stage/signer" "$sourceApp"
    identity=$(shasum -a 1 "$stage/signer0" | cut -d' ' -f1)
    requirement=$(codesign -d -r- "$sourceApp" 2>&1 | sed -n 's/^designated => //p')
fi
install -m 644 LICENSE "$app/Contents/Resources/LICENSE"
install -m 644 "$cache/Xcode/SourcePackages/artifacts/sparkle/Sparkle/LICENSE" "$app/Contents/Resources/Sparkle-LICENSE"
# Keep debug symbols in DerivedData. Only strip the staging copy, then sign the final bundle.
xcrun strip -S -x "$app/Contents/MacOS/$name"
./build/Scripts/Browser.command "$app" "$identity"
codesign --force --sign "$identity" --timestamp=none --entitlements Browser/Safari/App.entitlements "$app"
./build/Scripts/VerifyApp.command "$app"
if [[ "$identity" != "-" ]]; then
    codesign --verify -R="$requirement" "$app"
fi
./build/Scripts/Package.command "$stage"
if [[ -d "$output/$name.app" ]]; then
    previous=$(mktemp -d "$cache/previous.XXXXXXXX")
    mv "$output/$name.app" "$previous/$name.app"
fi
mv "$stage/$name.dmg" "$output/"
echo "Ready: $output"
