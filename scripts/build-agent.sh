#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/src/rbay"
cargo build --manifest-path agent/Cargo.toml --release --locked -j "${CARGO_BUILD_JOBS:-6}"
mkdir -p dist
install -m 755 agent/target/release/rbay-agent dist/rbay-agent
