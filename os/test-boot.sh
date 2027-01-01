#!/bin/bash
# Boot only disposable overlays. Neither SSH nor the server is exposed to a LAN.
set -euo pipefail
umask 077
[[ $(uname -s) == Linux && $EUID != 0 && ( $# == 3 || $# == 5 ) ]] || {
  echo 'Usage (non-root Linux): test-boot.sh arm64|amd64 IMAGE.qcow2 VERSION [UPGRADE_BINARY UPGRADE_VERSION]' >&2
  exit 2
}
arch=$1; image=$(realpath "$2"); version=$3
[[ -f $image && $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
here=$(cd "$(dirname "$0")" && pwd -P)
work=$(mktemp -d "$PWD/boot-$arch.XXXXXXXX")
echo "Boot log: $work/serial"
case "$arch" in
  arm64) cmd=(qemu-system-aarch64 -smp 2 -accel tcg,thread=multi -M virt,gic-version=3 -cpu max -bios /usr/share/qemu-efi-aarch64/QEMU_EFI.fd) ;;
  # A single TCG CPU avoids a timer stall on nested x86-on-ARM runs.
  amd64) cmd=(qemu-system-x86_64 -smp 1 -accel tcg,thread=single -M pc -cpu qemu64 -rtc clock=vm) ;;
  *) exit 2 ;;
esac
pid=
stop(){
    if [[ -n "$pid" ]]; then
        kill "$pid" 2>/dev/null || :
        wait "$pid" || :
        pid=
    fi
}
cleanup(){
    stop
    rm -f -- "$work/id" "$work/id.pub" "$work/guest.qcow2" "$work/seed.iso"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
if [[ -n ${RBAY_TEST_SEED:-} ]]; then
    cp "$RBAY_TEST_SEED" "$work/seed.iso"
    install -m600 "$RBAY_TEST_ID" "$work/id"
else
    ssh-keygen -q -t ed25519 -N '' -C rbay-test -f "$work/id"
    "$here/make-seed.sh" rbadm "$work/id.pub" "$work/seed.iso"
fi
qemu-img create -q -F qcow2 -b "$image" -f qcow2 "$work/guest.qcow2" 8G
port=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
client() {
    ssh -T -o BatchMode=yes -o UserKnownHostsFile="$work/known_hosts" -o StrictHostKeyChecking=accept-new \
        -o GlobalKnownHostsFile=/dev/null -o IdentitiesOnly=yes -o LogLevel=ERROR -o ForwardAgent=no \
        -o ConnectTimeout=4 -o ServerAliveInterval=15 -i "$work/id" -p "$port" rbadm@127.0.0.1 "$@"
}
boot(){
    "${cmd[@]}" -m 1408 -display none -monitor none -no-reboot \
        -serial "file:$work/serial" -device virtio-rng-pci \
        -drive "if=none,id=os,file=$work/guest.qcow2,format=qcow2" -device virtio-blk-pci,drive=os,bootindex=0 \
        -drive "if=none,id=seed,file=$work/seed.iso,format=raw,readonly=on" -device virtio-blk-pci,drive=seed \
        -netdev "user,id=nic,restrict=on,hostfwd=tcp:127.0.0.1:$port-:22" -device virtio-net-pci,netdev=nic \
        >"$work/qemu.log" 2>&1 &
    pid=$!
    for ((i=0;i<160;i++)); do
        kill -0 "$pid" 2>/dev/null || { tail -10 "$work/qemu.log" >&2; exit 1; }
        if client 'true' </dev/null > /dev/null 2>"$work/login.log"; then
            echo "QEMU $arch: authenticated SSH with one-time NoCloud seed"
            client 'sudo -n cloud-init status --wait; uname -m; cat /etc/debian_version; sudo -n systemctl is-active rbay-agent'
            return
        fi
        sleep 2
    done
    echo "SSH timeout (see $work)" >&2; exit 1
}
boot
client 'sudo -n /usr/local/sbin/rbayctl status' || {
    client 'sudo -n journalctl -u rbay-agent -u rbay-init --no-pager -n 16' >&2; exit 1;
}
client 'if test -x /usr/local/sbin/rbay-debian-update; then sudo -n /usr/local/sbin/rbay-debian-update --dry-run; fi'
client 'cat > ./accept.py' <"$here/test-guest.py"
client "sudo -n python3 -I ./accept.py first $version"
if [[ $# == 5 ]]; then
    [[ $5 =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
    sum=$(sha256sum "$4" | cut -c1-64)
    client 'umask 077; cat > ./upgrade' <"$4"
    client "sudo -n python3 -I ./accept.py upgrade $version $5 $sum"
fi
client 'sudo -n systemctl poweroff --no-block' || :
for ((i=0;i<90;i++)); do if ! kill -0 "$pid" 2>/dev/null; then break; fi; sleep 1; done
if kill -0 "$pid" 2>/dev/null; then echo "Poweroff timed out" >&2; exit 1; fi
wait "$pid"
pid=
echo "QEMU $arch: clean shutdown, original disk unchanged"
