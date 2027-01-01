#!/bin/bash
# Integration test: the temporary answer file never enters the shipped ISO.
set -euo pipefail
umask 077
if [[ $# != 2 || $(uname -s) != Linux || $EUID == 0 ]]; then
    echo 'Usage: test-install.sh bios|x64|aa64 RBay.iso (non-root Linux)' >&2
    exit 2
fi
case "$1" in
    bios|x64) arch=amd64 ;;
    aa64) arch=arm64 ;;
    *) exit 2 ;;
esac
firmware="$1"
here=$(cd -P "$(dirname "$0")" && pwd)
[[ -f "$2" && ! -L "$2" ]] || exit 2
python3 "$here/verify-iso.py" "$arch" "$2"
iso=$(realpath "$2")
# No arbitrary QEMU switches, host block devices or preexisting targets.
[[ $iso != *,* ]] || exit 2
work=$(mktemp -d "$PWD/qa-$firmware.XXXXXXXX")
pid=
cleanup() {
    if [[ -n $pid ]]; then
        kill "$pid" 2>/dev/null || :
        wait "$pid" 2>/dev/null || :
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
cd "$work"
case "$arch" in
  amd64) tty=ttyS0; sub=install.amd; vm=(qemu-system-x86_64 -smp 1 -accel tcg,thread=single -M pc -cpu qemu64 -rtc clock=vm); optical=(-drive "file=$iso,media=cdrom,if=ide,index=2,format=raw,readonly=on") ;;
  arm64) tty=ttyAMA0; sub=install.a64; vm=(qemu-system-aarch64 -M virt,gic-version=3 -accel tcg,thread=multi -smp 2 -cpu max -bios /usr/share/qemu-efi-aarch64/QEMU_EFI.fd); optical=(-device virtio-scsi-pci,id=scsi -drive "if=none,id=disc,media=cdrom,file=$iso,format=raw,readonly=on" -device scsi-cd,bus=scsi.0,drive=disc) ;;
  *) exit 2 ;;
esac
if [[ $firmware == x64 ]]; then
    optical=(-device virtio-scsi-pci,id=scsi -drive "if=none,id=disc,media=cdrom,file=$iso,format=raw,readonly=on" -device scsi-cd,bus=scsi.0,drive=disc)
    cp /usr/share/OVMF/OVMF_VARS_4M.fd flash.fd
    vm+=(-drive if=pflash,format=raw,readonly=on,unit=0,file=/usr/share/OVMF/OVMF_CODE_4M.fd -drive if=pflash,format=raw,unit=1,file=flash.fd)
fi
xorriso -no_rc -osirrox on -indev "$iso" -extract /$sub/vmlinuz vmlinuz -extract /$sub/initrd.gz initrd.gz 2>extract.log
# Single new, initially empty 12GiB synthetic disk; no host or previous disk as input.
qemu-img create -q -f qcow2 test.qcow2 12G
mkdir -p extra/usr/lib/{finish-install.d,debian-installer-startup.d}
ssh-keygen -q -t ed25519 -N '' -C rbay-test -f id
openssl rand -hex 32 >pass
hash=$(openssl passwd -6 -stdin <pass)
cat >extra/preseed.cfg <<EOF
d-i debian-installer/locale string en_US.UTF-8
d-i keyboard-configuration/xkb-keymap select us
d-i console-setup/ask_detect boolean false
d-i netcfg/choose_interface select auto
d-i netcfg/get_nameservers string 10.0.2.3
d-i netcfg/get_hostname string rbay-test
d-i netcfg/get_domain string local
d-i clock-setup/utc boolean true
d-i clock-setup/ntp boolean false
d-i time/zone string UTC
d-i passwd/root-login boolean false
d-i passwd/user-fullname string QA
d-i passwd/username string rbadm
d-i passwd/user-password-crypted password $hash
d-i partman-auto/disk string /dev/vda
d-i partman-auto/method string regular
d-i partman-auto/choose_recipe select atomic
d-i partman-partitioning/confirm_write_new_label boolean true
d-i partman/choose_partition select finish
d-i partman/confirm boolean true
d-i partman/confirm_nooverwrite boolean true
d-i partman-efi/non_efi_system boolean true
d-i grub-installer/only_debian boolean true
d-i grub-installer/bootdev string /dev/vda
d-i grub-installer/force-efi-extra-removable boolean true
d-i grub-installer/update-nvram boolean false
d-i apt-setup/use_mirror boolean false
d-i apt-setup/services-select multiselect
d-i apt-setup/cdrom/set-first boolean false
d-i finish-install/reboot_in_progress note
d-i debian-installer/exit/poweroff boolean true
popularity-contest popularity-contest/participate boolean false
EOF
cat >extra/usr/lib/finish-install.d/08rbay-qa <<EOF
#!/bin/sh
set -e
test -x /target/usr/local/sbin/rbayctl
test ! -e /target/etc/rbay/agent.env
mkdir -p /target/home/rbadm/.ssh
echo '$(cat id.pub)' >/target/home/rbadm/.ssh/authorized_keys
chown -R 1000:1000 /target/home/rbadm/.ssh
echo RBAY_INSTALL_STAGED >/dev/$tty
EOF
cat >extra/usr/lib/debian-installer-startup.d/S31qa <<EOF
#!/bin/sh
tail -f /var/log/syslog >/dev/$tty 2>&1 &
EOF
chmod +x extra/usr/lib/*/*
( zcat initrd.gz; cd extra; find . -mindepth 1 -type f | cpio --quiet --owner=0:0 -o -H newc ) | gzip -1 >qa.gz
echo "Starting D-I: $arch"
date
timeout 3300 "${vm[@]}" -m 1300 -display none -monitor none -no-reboot -chardev socket,id=term,path=term.sock,server=on,wait=off,logfile=install.serial -serial chardev:term \
    -device virtio-rng-pci -netdev user,restrict=on,id=lan -device virtio-net-pci,netdev=lan \
    -drive file=test.qcow2,if=none,id=target,format=qcow2,cache=unsafe -device virtio-blk-pci,drive=target,serial=RBAYQA \
    "${optical[@]}" -kernel vmlinuz -initrd qa.gz \
    -append "auto=true priority=critical DEBIAN_FRONTEND=text file=/cdrom/rbay/preseed.cfg --- console=$tty,115200n8" >qemu.log 2>&1 &
pid=$!
wait "$pid" || { tail -5 qemu.log; exit 1; }

pid=
# Independently boot without the installer, kernel override or optical drive.
grep -aq 'RBAY_INSTALL_STAGED' install.serial
grep -aq 'successfully loaded preseed file from file:///cdrom/rbay/preseed.cfg' install.serial
echo 'D-I: target staged without preinstalled credential'
# A default emulated IDE CD-ROM can report a phantom size with no disc.
# Disable implicit devices on this independent x86 boot.
if [[ $arch == amd64 ]]; then vm+=(-nodefaults -vga std); fi
port=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
client(){
    ssh -T -o UserKnownHostsFile="$PWD/known_hosts" -o GlobalKnownHostsFile=/dev/null \
        -o StrictHostKeyChecking=accept-new -o IdentitiesOnly=yes -o ForwardAgent=no \
        -o LogLevel=ERROR -o BatchMode=yes -o ConnectTimeout=4 -o ServerAliveInterval=10 \
        -i "$PWD/id" -p "$port" rbadm@127.0.0.1 "$@"
}
qemu-img check -q -f qcow2 test.qcow2
"${vm[@]}" -m 1408 -display none -monitor none -no-reboot -serial file:installed.serial \
    -device virtio-rng-pci -netdev "user,restrict=on,id=lan,hostfwd=tcp:127.0.0.1:$port-:22" \
    -device virtio-net-pci,netdev=lan -drive file=test.qcow2,if=none,id=target,format=qcow2 \
    -device virtio-blk-pci,drive=target,serial=RBAYQA,bootindex=1 >boot.log 2>&1 &
pid=$!
for ((i=0;i<130;i++)); do
    kill -0 "$pid" || exit 1
    if client 'systemctl is-active --quiet rbay-agent' </dev/null > /dev/null 2>login.log; then break; fi
    sleep 2
done
client 'set -e
    uname -m
    cat /etc/debian_version
    findmnt -n -o SOURCE /
    if [ -d /sys/firmware/efi ]; then echo UEFI; else echo BIOS; fi
    lsblk -n -o NAME,TYPE,SIZE
    if lsblk -n -o TYPE | grep -qx rom; then exit 1; fi
    echo "No optical medium"
    systemctl is-active ssh
    systemctl is-enabled rbay-agent'
client 'umask 077; cat >validate.py' <<'PY'
import http.client
import json
import os
import pathlib
import re
import subprocess
import time

env=pathlib.Path('/etc/rbay/agent.env')
assert env.stat().st_uid==0 and env.stat().st_mode & 0o777==0o600
key=re.fullmatch(r'RBAY_TOKEN=([0-9a-f]{64})\n',env.read_text())[1]
assert 'MEDIA=netinst' in pathlib.Path('/etc/rbay-image').read_text()
assert subprocess.check_output(['systemctl','show','rbay-agent','-p','User','--value'], text=True).strip()=='rbay'
def check(method,path,status=200,data=None,authorized=True):
    c=http.client.HTTPConnection('127.0.0.1',8791,timeout=15)
    try:
        headers={'Authorization':'Bearer '+key} if authorized else {}
        if path.startswith('/api/files'): headers['X-RBay-Pool']='data'
        c.request(method,path,data,headers)
        r=c.getresponse()
        body=r.read()
        assert r.status==status,(path,status,r.status)
        assert key.encode() not in body
        return body
    finally:
        c.close()

assert b'ui.js' in check('GET','/console/',authorized=False)
check('GET','/api/session',401,authorized=False)
info=json.loads(check('GET','/api/session'))
assert info['version']=='1.0.0' and info['site'] and info['admin']
assert info['pools'][0]['id']=='data' and info['pools'][0]['workspace']['writable']
name='iso-test-'+os.urandom(8).hex()
sample=os.urandom(32768)
check('POST','/api/files/upload?path='+name,201,sample)
assert check('GET','/api/files/download?path='+name)==sample
subprocess.run(['systemctl','restart','rbay-agent'],check=True)
subprocess.run(['/usr/local/sbin/rbayctl','status'],check=True)
assert check('GET','/api/files/download?path='+name)==sample
assert env.read_text()=='RBAY_TOKEN='+key+'\n'
print('RBay 1.0.0: isolated service, console, 401, sign-in, 32 KiB round trip and restart persistence OK')
PY
client 'sudo -kS -p "" python3 -I ./validate.py' <pass
client 'sudo -kS -p "" systemctl poweroff --no-block' <pass || :
for ((i=0;i<90;i++)); do if ! kill -0 "$pid" 2>/dev/null; then break; fi; sleep 1; done
if kill -0 "$pid" 2>/dev/null; then echo 'Shutdown timeout' >&2; exit 1; fi
wait "$pid"
pid=
echo 'Clean shutdown'
