#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
unset RBAY_SITE RBAY_WEB RBAY_FILES_ROOT RBAY_FILES_WRITE RBAY_MANAGE RBAY_DOCKER RBAY_TOKEN RBAY_SERVICES_FILE
check() (
    cd "$1"
    cargo fmt --all --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked
)
python3 scripts/check-languages.py
for script in scripts/*.sh os/*.sh os/iso/*.sh os/rbayctl; do bash -n "$script"; done
python3 os/test-rbayctl.py
python3 os/test-image.py
python3 os/iso/test-iso.py
if [[ $(uname -s) == Linux && $EUID != 0 ]] && command -v qemu-img >/dev/null; then
    python3 os/test-recovery.py
fi
check agent
cargo build --locked --manifest-path agent/Cargo.toml --bin rbay-agent
python3 scripts/test-workspace.py
python3 scripts/test-site.py
if [[ ${RBAY_TEST_BROWSER:-0} == 1 ]]; then
    node scripts/test-console.cjs
fi
if [[ $(uname -s) == Darwin ]]; then
    ./os/test-seed-mac.sh
    check .
    ./scripts/test-manage.sh
    cargo test --locked --features ui-tests --bin rbay ui::pages::container_tests:: -- --test-threads=1
fi
