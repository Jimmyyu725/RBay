#!/bin/bash
# Run the real client against a loopback agent with a strict Docker double.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
unset RBAY_SITE RBAY_WEB RBAY_FILES_ROOT RBAY_FILES_WRITE RBAY_TOKEN RBAY_DOCKER RBAY_MANAGE RBAY_SERVICES_FILE DOCKER_HOST DOCKER_CONTEXT
[[ $# == 0 || ( $# == 1 && $1 == --ui ) ]] || { echo 'Usage: test-manage.sh [--ui]' >&2; exit 2; }
ui=
if [[ ${1:-} == --ui ]]; then
    ui=${RBAY_TEST_UI:-manage}
    case "$ui" in manage|readonly|demo) ;; *) exit 2 ;; esac
    cargo build --locked --bin rbay
fi
cargo build --locked --manifest-path agent/Cargo.toml --bin rbay-agent
fixtures="$PWD/agent/tests/fixtures"
[[ -x "$fixtures/docker" ]]
umask 077
mkdir -p target
tmp=$(mktemp -d "$PWD/target/manage.XXXXXXXX")
pid=
stop_agent() {
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || :
        wait "$pid" 2>/dev/null || :
        pid=
    fi
}
cleanup() {
    stop_agent
    rm -rf -- "$tmp"
    [[ ! -e "$tmp" ]]
    echo "Cleanup: agent stopped, temporary directory removed"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
token=$(openssl rand -hex 32)
start_agent() {
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    url="http://127.0.0.1:$port"
    : > "$tmp/log"
    PATH="$fixtures:/usr/bin:/bin" RBAY_FIXTURE="$tmp" RBAY_PORT="$port" RBAY_TOKEN="$token" \
        RBAY_DOCKER=1 RBAY_MANAGE="$1" agent/target/debug/rbay-agent 2>"$tmp/log" &
    pid=$!
    for ((i=0;i<200;i++)); do
        kill -0 "$pid" 2>/dev/null || { echo 'Test agent exited' >&2; exit 1; }
        if grep -Fq "listening on $url" "$tmp/log"; then return; fi
        sleep 0.1
    done
    echo 'Timed out starting the test agent' >&2
    exit 1
}

check_agent() {
    RBAY_TEST_TOKEN="$token" python3 - "$url" "$tmp" "$1" <<'PY'
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import sys
import time
from urllib.parse import urlsplit

url, folder, mode = sys.argv[1:]
folder = Path(folder)
token = os.environ['RBAY_TEST_TOKEN']


def request(method, path, expected=200, key=token):
    conn = HTTPConnection('127.0.0.1', urlsplit(url).port, timeout=10)
    try:
        conn.request(method, path, headers={'Authorization': 'Bearer ' + key})
        response = conn.getresponse()
        if response.status != expected:
            raise RuntimeError(f'{path}: expected {expected}, got {response.status}')
        return json.loads(response.read())
    finally:
        conn.close()


def live():
    return request('GET', '/metrics/live')['info']


for _ in range(100):
    info = live()
    if info['containers']:
        break
    time.sleep(0.05)
else:
    raise RuntimeError('No fixture containers')
rows = {row['name']: row for row in info['containers']}
assert 'rbay-test' in rows
stop = '/api/containers/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/stop'
if mode == 'readonly':
    request('POST', stop, 404)
    calls = (folder / 'calls').read_text().splitlines()
    assert calls and all(c.startswith('ps --all --format ') and '.ID' not in c for c in calls)
    assert 'manage' not in info and all('id' not in c for c in rows.values())
    print('Read-only: POST 404, docker ps only, no manage or id')
else:
    assert info['manage'] == ['containers'] and rows['rbay-test']['id'] == '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef'
    request('POST', stop, 401, 'invalid')
    request('POST', '/api/containers/ffffffffffff/stop', 404)
    for action in ['stop','restart']:
        request('POST',f"/api/containers/{rows['rbay-ephemeral']['id']}/{action}",422)
    assert any(c['name'] == 'rbay-ephemeral' and c['state'] == 'running' for c in live()['containers'])
    assert not any(c.startswith('stop 1111111111111111111111111111111111111111111111111111111111111111') for c in (folder / 'calls').read_text().splitlines())
    print('Guards: wrong token 401, unknown ID 404, --rm 422 and still running')
assert not (folder / 'leaked').exists() and token not in (folder / 'log').read_text()
PY
}

start_agent ''
check_agent readonly
if [[ "$ui" == readonly ]]; then
    HOME="$tmp" RBAY_TOKEN="$token" target/debug/rbay --url "$url"
    exit
fi
stop_agent
if [[ "$ui" == demo ]]; then
    HOME="$tmp" target/debug/rbay
    exit
fi
start_agent containers
check_agent manage
RBAY_TEST_URL="$url" RBAY_TEST_TOKEN="$token" cargo test --locked --bin rbay \
    feed::tests::manage_round_trip -- --exact --ignored --nocapture
for verb in stop start restart; do grep -Fxq "$verb 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef" "$tmp/calls"; done
[[ ! -f "$tmp/leaked" ]]
if [[ "$ui" == manage ]]; then
    HOME="$tmp" RBAY_TOKEN="$token" target/debug/rbay --url "$url"
fi
