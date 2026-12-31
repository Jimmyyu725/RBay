#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
check() (
    cd "$1"
    cargo fmt --all --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked
)
python3 scripts/check-languages.py
check agent
if [[ $(uname -s) == Darwin ]]; then check .; fi
