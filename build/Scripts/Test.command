#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h:h}"
cache="$PWD/build/.cache/Tests"
mkdir -p "$cache"
./build/Scripts/History.command
xcodebuild -quiet -resolvePackageDependencies -project EssayRecording.xcodeproj \
  -scheme EssayRecording -derivedDataPath "$PWD/build/.cache/Xcode" -onlyUsePackageVersionsFromResolvedFile
sparkle="$PWD/build/.cache/Xcode/SourcePackages/artifacts/sparkle/Sparkle/Sparkle.xcframework/macos-arm64_x86_64"
flags=(-F "$sparkle" -framework Sparkle -Xlinker -rpath -Xlinker "$sparkle" -import-objc-header Shared/History.h build/.cache/Shared/release/libessay_history.a -lc++ -liconv)
for version in 14 15 26 27; do
  echo "Building for macOS $version"
  xcrun swiftc "${flags[@]}" -warnings-as-errors -target "$(uname -m)-apple-macos$version.0" \
    Mac/**/*.swift -o "$cache/Compatibility-$version"
done
xcrun swiftc "${flags[@]}" -warnings-as-errors -target "$(uname -m)-apple-macos14.0" \
  Mac/*/**/*.swift build/Tests/RecordingExportTests.swift \
  -o "$cache/RecordingExportTests"
"$cache/RecordingExportTests"

xcrun swiftc "${flags[@]}" -warnings-as-errors -target "$(uname -m)-apple-macos14.0" \
  Mac/*/**/*.swift build/Tests/ProjectNavigationTests.swift -o "$cache/ProjectNavigationTests"
"$cache/ProjectNavigationTests"
