#!/bin/bash
# Real file sharing and Docker, exclusively in a disposable Debian 13 VM with no host mounts.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -sm) == "Darwin arm64" ]] || { echo "Requires macOS on Apple Silicon" >&2; exit 2; }
export PATH="$HOME/.cargo/bin:$PATH"
unset RBAY_SITE RBAY_WEB RBAY_FILES_ROOT RBAY_FILES_WRITE RBAY_TOKEN RBAY_DOCKER RBAY_MANAGE RBAY_SERVICES_FILE DOCKER_HOST DOCKER_CONTEXT
umask 077
cache="$PWD/target/vm"
mkdir -p "$cache/home"
archive="$cache/lima-2.3.2-Darwin-arm64.tar.gz"
digest=40fcf4757d218735382c25ac69b82eb6cff87e85f55eb476352372080d92cf51
if [[ ! -f "$archive" ]]; then
    curl -q --proto '=https' --proto-redir '=https' -fsSL --max-time 180 --retry 1 \
        "https://github.com/lima-vm/lima/releases/download/v2.3.2/${archive##*/}" -o "$archive.part"
    mv "$archive.part" "$archive"
fi
echo "$digest  $archive" | shasum -a 256 -c -
python3 scripts/build-linux.py target/linux
# Keep Unix socket paths short. Never use a pre-existing Lima home or guest.
home=$(mktemp -d /tmp/rbay-vm.XXXXXXXX)
instance=rbay
pid=
lima() {
    env -i HOME="$cache/home" USER="$USER" PATH="$home/bin:/usr/bin:/bin:/usr/sbin:/sbin" \
        LIMA_HOME="$home/lima" LIMA_CACHE_DIR="$cache/downloads" \
        "$home/bin/limactl" --tty=false "$@"
}
cleanup() {
    local rc=$?
    trap - EXIT
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || :
        wait "$pid" 2>/dev/null || :
    fi
    if [[ -d "$home/lima/$instance" ]]; then
        lima delete --force "$instance" || { echo "VM cleanup failed: $home" >&2; exit 1; }
    fi
    rm -rf -- "$home"
    echo 'Cleanup: disposable VM removed'
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
tar -xzf "$archive" -C "$home"
mkdir -p "$home/lima"
lima --version
lima start --name="$instance" --vm-type=vz --plain --mount-none --containerd=none \
    --cpus=2 --memory=3 --disk=12 --set '.ssh.overVsock = false' template:debian-13

# Use only Lima's generated SSH configuration. Force a fresh login after group changes.
ssh_args=(-F "$home/lima/$instance/ssh.config" -T -S none -o ControlMaster=no
    -o BatchMode=yes -o ForwardAgent=no -o ExitOnForwardFailure=yes)
guest() { ssh "${ssh_args[@]}" "lima-$instance" "$@"; }
guest 'bash -se' <<'GUEST'
. /etc/os-release
echo "$PRETTY_NAME"
test "$ID:$VERSION_ID" = debian:13
test "$(id -u)" != 0
unset DOCKER_HOST DOCKER_CONTEXT
sudo -n apt-get -qq update
sudo -n env DEBIAN_FRONTEND=noninteractive apt-get -y -qq install docker.io docker-cli busybox-static python3
# Keep network daemons off during package setup. Start only isolated test instances.
test ! -e /usr/sbin/policy-rc.d
printf '#!/bin/sh\nexit 101\n' | sudo -n tee /usr/sbin/policy-rc.d >/dev/null
sudo -n chmod 755 /usr/sbin/policy-rc.d
sudo -n env DEBIAN_FRONTEND=noninteractive apt-get -y -qq --no-install-recommends install \
    btrfs-progs samba smbclient nfs-kernel-server nfs-common cifs-utils
sudo -n rm /usr/sbin/policy-rc.d
sudo -n usermod -aG docker "$(id -un)"
GUEST

guest 'umask 077; cat > ./rbay-agent && chmod 700 ./rbay-agent' < target/linux/rbay-agent-linux-aarch64
guest 'mkdir -p scripts agent/target/debug && ln -s "$PWD/rbay-agent" agent/target/debug/rbay-agent &&
       cat >scripts/test-workspace.py && python3 scripts/test-workspace.py' < scripts/test-workspace.py
guest 'cat >scripts/test-site.py && python3 scripts/test-site.py' < scripts/test-site.py
guest 'sudo -n touch /run/rbay-disposable-guest && bash -se' < scripts/test-site-vm.sh
guest 'bash -se' <<'GUEST'
set -o pipefail
unset DOCKER_HOST DOCKER_CONTEXT
id -Gn | tr ' ' '\n' | grep -qx docker
docker version --format 'Docker {{.Server.Version}}'
mkdir -p rootfs/bin
cp "$(command -v busybox)" rootfs/bin/busybox
tar -C rootfs -cf - . | docker import - rbay:fixture
docker run --pull=never --network none -d --name rbay-test rbay:fixture /bin/busybox sleep 1200
docker run --pull=never --network none -d --rm --name rbay-ephemeral rbay:fixture /bin/busybox sleep 1200
cat > ./run-agent <<'EOF'
#!/bin/bash
set -eu
test "$(id -u)" != 0
id -Gn | tr ' ' '\n' | grep -qx docker
unset DOCKER_HOST DOCKER_CONTEXT
IFS= read -r RBAY_TOKEN
export RBAY_TOKEN RBAY_DOCKER=1 RBAY_MANAGE="$1"
echo "$$" > ./agent.pid
exec ./rbay-agent
EOF
chmod 700 ./run-agent
GUEST

token=$(openssl rand -hex 32)
start_agent() {
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    url="http://127.0.0.1:$port"
    printf '%s\n' "$token" | ssh "${ssh_args[@]}" -L "127.0.0.1:$port:127.0.0.1:8791" \
        "lima-$instance" "exec ./run-agent '$1'" 2>"$home/server.log" &
    pid=$!
    for ((i=0;i<250;i++)); do
        kill -0 "$pid" 2>/dev/null || break
        if grep -Fq 'listening on http://127.0.0.1:8791' "$home/server.log"; then return; fi
        sleep 0.1
    done
    cat "$home/server.log" >&2
    exit 1
}
stop_agent() {
    guest 'kill -TERM "$(cat ./agent.pid)"'
    wait "$pid"
    pid=
    cat "$home/server.log"
}

check_agent() {
    RBAY_TEST_TOKEN="$token" python3 - "$port" "$1" "$2" <<'PY'
from http.client import HTTPConnection
import json
import os
import sys
import time

port, phase, target = sys.argv[1:]


def request(method, path, status):
    conn = HTTPConnection('127.0.0.1', int(port), timeout=45)
    try:
        conn.request(method, path, headers={'Authorization': 'Bearer ' + os.environ['RBAY_TEST_TOKEN']})
        res = conn.getresponse()
        if res.status != status:
            raise RuntimeError(f'{path}: expected {status}, got {res.status}')
        return json.loads(res.read())
    finally:
        conn.close()


for _ in range(100):
    info = request('GET', '/metrics/live', 200)['info']
    rows = {row['name']: row for row in info['containers']}
    if 'rbay-test' in rows and 'rbay-ephemeral' in rows:
        break
    time.sleep(0.1)
else:
    raise RuntimeError('Docker rows unavailable')
if phase == 'readonly':
    assert 'manage' not in info and all('id' not in row for row in rows.values())
    request('POST', f'/api/containers/{target}/restart', 404)
else:
    assert info['manage'] == ['containers'] and rows['rbay-ephemeral']['id'] == target
    assert len(target)==64
    request('POST', f'/api/containers/{target}/stop', 422)
    request('POST', f'/api/containers/{target}/restart', 422)
PY
}

id=$(guest "docker inspect -f '{{.Id}}' rbay-test" )
# This second container shadows the first 12 characters of the real target's ID.
shadow_name=${id:0:12}
shadow=$(guest "docker run --pull=never --network none -d --name '$shadow_name' rbay:fixture /bin/busybox sleep 1200")
shadow_time=$(guest "docker inspect -f '{{.State.StartedAt}}' '$shadow'")
before=$(guest "docker inspect -f '{{.State.StartedAt}}' rbay-test")
start_agent ''
check_agent readonly "$id"
[[ "$before" == "$(guest "docker inspect -f '{{.State.StartedAt}}' rbay-test")" ]]
echo 'Read-only: POST 404, StartedAt unchanged'
stop_agent

start_agent containers
ephemeral=$(guest "docker inspect -f '{{.Id}}' rbay-ephemeral" )
check_agent manage "$ephemeral"
[[ $(guest "docker inspect -f '{{.State.Running}}' rbay-ephemeral") == true ]]
echo '--rm: stop and restart 422, container still running'
since=$(guest 'date +%s')
RBAY_TEST_URL="$url" RBAY_TEST_TOKEN="$token" cargo test --locked --bin rbay \
    feed::tests::manage_round_trip -- --exact --ignored --nocapture
stop_agent
guest "sleep 1; docker events --since '$since' --until \$(date +%s) --filter container=rbay-test --format '{{.Actor.Attributes.name}} {{.Action}}'" > "$home/events"
cat "$home/events"
for action in stop start restart; do grep -Fxq "rbay-test $action" "$home/events"; done

[[ "$shadow_time" == "$(guest "docker inspect -f '{{.State.StartedAt}}' '$shadow'")" ]]
[[ "$(guest "docker inspect -f '{{.State.Running}}' '$shadow'")" == true ]]
echo "Short-ID shadow untouched"
