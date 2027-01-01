#!/bin/bash
# Launch a temporary read-only agent for a local test. Nothing is installed.
set -euo pipefail
cd "$(dirname "$0")/.."
out="${RBAY_DIST:-dist}"
export PATH="$HOME/.cargo/bin:$PATH"
app="$out/RBay.app/Contents/MacOS/RBay"
server="$out/rbay-agent"
[[ -x "$app" ]] || ./scripts/build.sh
[[ -x "$server" ]] || ./scripts/build-agent.sh
case "${1:-}" in
    ''|--probe) ;;
    *) echo '用法：./scripts/try-local.sh [--probe]' >&2; exit 2 ;;
esac
unset RBAY_SITE RBAY_WEB RBAY_FILES_ROOT RBAY_FILES_WRITE RBAY_SERVICES_FILE RBAY_DOCKER RBAY_MANAGE
port="${RBAY_PORT:-8791}"
[[ "$port" =~ ^[1-9][0-9]{0,4}$ ]] && (( port <= 65535 )) || { echo '端口无效' >&2; exit 2; }
umask 077
mkdir -p target
log=$(mktemp "$PWD/target/local.XXXXXXXX")
token=$(openssl rand -hex 32)
RBAY_TOKEN="$token" RBAY_PORT="$port" "$server" 2>"$log" &
pid=$!
finish() {
    kill "$pid" 2>/dev/null || :
    wait "$pid" 2>/dev/null || :
    rm -f "$log"
}
trap finish EXIT
trap 'exit 130' INT TERM
# Do not pass the credential to an existing process on an occupied port.
for ((i=0;i<150;i++)); do
    if ! kill -0 "$pid" 2>/dev/null; then cat "$log" >&2; exit 1; fi
    if grep -Fq "listening on http://127.0.0.1:$port" "$log"; then
        RBAY_TOKEN="$token" "$app" --url "http://127.0.0.1:$port" "$@"
        exit $?
    fi
    sleep 0.1
done
echo '等待本机采集端超时。' >&2
exit 1
