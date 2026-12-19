#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h:h}"
if [[ -x "$PWD/build/.cache/rust/cargo/bin/cargo" ]]; then
  export RUSTUP_HOME="$PWD/build/.cache/rust/rustup" CARGO_HOME="$PWD/build/.cache/rust/cargo"
  export PATH="$CARGO_HOME/bin:$PATH"
else
  export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
fi
export CARGO_TARGET_DIR="$PWD/build/.cache/Shared"
export MACOSX_DEPLOYMENT_TARGET=14.0
# Encode each flag separately so a workspace or Cargo home can contain spaces.
if [[ -z "${RUSTFLAGS:-}" && -z "${CARGO_ENCODED_RUSTFLAGS:-}" ]]; then
  export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=/source"$'\x1f'"--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
fi
cargo build --manifest-path Shared/Cargo.toml --locked --release
