#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
unset RBAY_MANAGE RBAY_DOCKER RBAY_TOKEN RBAY_SERVICES_FILE
check() (
    cd "$1"
    cargo fmt --all --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked
)
python3 scripts/check-languages.py
check agent
if [[ $(uname -s) == Darwin ]]; then
    check .
    ./scripts/test-manage.sh
    cargo test --locked --features ui-tests --bin rbay ui::pages::container_tests:: -- --test-threads=1
fi
