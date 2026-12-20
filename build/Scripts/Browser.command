#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h:h}"
app="${1:?Pass a staging application}"
identity="${2:?Pass a signing identity}"
cache="$PWD/build/.cache"
export CARGO_TARGET_DIR="$cache/Shared" MACOSX_DEPLOYMENT_TARGET=14.0
if [[ -x "$cache/rust/cargo/bin/cargo" ]]; then
    export RUSTUP_HOME="$cache/rust/rustup" CARGO_HOME="$cache/rust/cargo"
    export PATH="$CARGO_HOME/bin:$PATH"
else
    export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
fi
if [[ -z "${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=/source"$'\x1f'"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
fi
if [[ ! -x "$CARGO_TARGET_DIR/release/essay-web-host" ]]; then ./build/Scripts/History.command; fi
out="$app/Contents/Resources/Browser"
host="$app/Contents/Helpers/essay-web-host"
mkdir -p "$out" "${host:h}"
cargo run --manifest-path Shared/Cargo.toml --locked --release --example browser_package -- "$out"
install -m 755 Browser/Connect.command "$out/Connect.command"
install -m 755 "$CARGO_TARGET_DIR/release/essay-web-host" "$host"
codesign --force --sign "$identity" --timestamp=none -i com.zhangchengze.essayrecording.host "$host"
plugin="$app/Contents/PlugIns/EssayWeb.appex"
mkdir -p "$plugin/Contents/MacOS"
mv "$out/safari" "$plugin/Contents/Resources"
install -m 644 Browser/Safari/Info.plist "$plugin/Contents/Info.plist"
xcrun swiftc -parse-as-library -application-extension -module-name EssayWeb -Osize -target "$(uname -m)-apple-macos14.0" \
    -Xlinker -e -Xlinker _NSExtensionMain -Xlinker -dead_strip \
    -import-objc-header Shared/History.h "$CARGO_TARGET_DIR/release/libessay_history.a" -lc++ -liconv \
    Browser/Safari/Handler.swift -o "$plugin/Contents/MacOS/EssayWeb"
xcrun strip -S -x "$plugin/Contents/MacOS/EssayWeb"
codesign --force --sign "$identity" --timestamp=none --entitlements Browser/Safari/Extension.entitlements "$plugin"
codesign --verify --strict "$plugin"
