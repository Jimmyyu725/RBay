#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
out="${RBAY_DIST:-dist}"
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/src/rbay"
cargo build --manifest-path agent/Cargo.toml --release --locked -j "${CARGO_BUILD_JOBS:-6}"
mkdir -p "$out"
install -m 755 agent/target/release/rbay-agent "$out/rbay-agent"
