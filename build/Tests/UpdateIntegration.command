#!/bin/zsh
# Run after build/Build.command, on the Mac with the release signing key.
set -euo pipefail
cd "${0:A:h:h:h}"
cache="$PWD/build/.cache"
sparkle="$cache/Xcode/SourcePackages/artifacts/sparkle/Sparkle/Sparkle.xcframework/macos-arm64_x86_64"
work=$(mktemp -d "$cache/update-test.XXXXXXXX")
xcrun swiftc -warnings-as-errors -target "$(uname -m)-apple-macos14.0" \
  -F "$sparkle" -framework Sparkle -Xlinker -rpath -Xlinker @executable_path/../Frameworks \
  -import-objc-header Shared/History.h "$cache/Shared/release/libessay_history.a" -lc++ -liconv \
  Mac/*/**/*.swift build/Tests/UpdateIntegration.swift -o "$work/Probe"
python3 -B build/Tests/UpdateIntegration.py "$work/Probe" "$@"
