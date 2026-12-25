#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked
cp "${CARGO_TARGET_DIR:-target}/release/nitropdf" .
