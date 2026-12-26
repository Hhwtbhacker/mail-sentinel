#!/bin/sh
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked --manifest-path frontend/Cargo.toml --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir web --out-name ui "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/mail_ui.wasm"
