#!/bin/bash
# Build only a new file in a disposable Linux builder, never an installation disk.
set -euo pipefail
umask 077
unset CDPATH
export LC_ALL=C
usage() {
    cat <<'HELP'
Usage: sudo ./build-image.sh BASE AGENT NEW.qcow2 AGENT_SHA256 BASE_SHA512
       ./build-image.sh --check BASE AGENT AGENT_SHA256 BASE_SHA512
BASE must be a verified Debian 13 genericcloud qcow2 or uncompressed GPT raw file.
--check checks hashes and file headers only, without mounts or root privileges.
HELP
}
die() { echo "RBay image: $*" >&2; exit 1; }
if [[ $# == 1 && $1 == --help ]]; then usage; exit 0; fi
if [[ $# != 5 ]]; then usage >&2; exit 2; fi

# Inspect the container header before passing it to QEMU. Reject images which
# could refer to backing files, external data or snapshots.
check_inputs() {
    python3 -I - "$@" <<'PY'
from pathlib import Path
import hashlib
import os
import re
import struct
import sys

base, binary, expected_agent, expected_base = sys.argv[1:]

def require(ok, why):
    if not ok:
        sys.exit('RBay image: ' + why)

def checked(name, algorithm, expected):
    path = Path(name)
    require(path.is_file() and not path.is_symlink(), 'expected a regular file')
    h = hashlib.new(algorithm)
    require(re.fullmatch('[0-9a-fA-F]{%d}' % (h.digest_size * 2), expected),
            'malformed ' + algorithm)
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            h.update(block)
    require(h.hexdigest() == expected.lower(), algorithm + ' mismatch')

checked(binary, 'sha256', expected_agent)
checked(base, 'sha512', expected_base)
with open(base, 'rb') as f:
    header = f.read(1024)
require(len(header) == 1024, 'truncated base image')
if header[:4] == b'QFI\xfb':
    fmt = 'qcow2'
    version, backing, length, bits, size, encryption = struct.unpack_from('>IQIIQI', header, 4)
    require(version in (2, 3) and 9 <= bits <= 21, 'unknown qcow2 format')
    require(not (backing or length or encryption or any(header[60:72])),
            'expected a standalone, unencrypted image without snapshots')
    if version == 3:
        flags = struct.unpack_from('>Q', header, 72)[0]
        require(not flags & ~0x18, 'dirty, corrupt, external or unsupported qcow2 image')
else:
    fmt = 'raw'
    size = os.stat(base).st_size
    require(header[510:520] == b'\x55\xaaEFI PART', 'expected a qcow2 or GPT raw image')
require(1024**3 <= size <= 32 * 1024**3 and not size % 512, 'unexpected virtual size')
with open(binary, 'rb') as f:
    hdr = f.read(64)
    require(len(hdr) == 64 and hdr[:7] == b'\x7fELF\x02\x01\x01', 'expected a little-endian ELF64 agent')
    kind, machine = struct.unpack_from('<HH', hdr, 16)
    require(kind in (2, 3) and machine in (62, 183), 'agent must target Linux amd64 or arm64')
    offset = struct.unpack_from('<Q', hdr, 32)[0]
    width, count = struct.unpack_from('<HH', hdr, 54)
    require(width == 56 and 1 <= count <= 128 and offset + count * width <= os.stat(binary).st_size,
            'invalid ELF program headers')
    f.seek(offset)
    types = [struct.unpack_from('<I', f.read(width))[0] for _ in range(count)]
    require(1 in types and 3 not in types, 'agent must be statically linked')
print(fmt, 'amd64' if machine == 62 else 'arm64')
PY
}
if [[ $1 == --check ]]; then
    check_inputs "$2" "$3" "$4" "$5"
    exit 0
fi

[[ $(uname -s) == Linux && $EUID == 0 ]] || die 'run as root in a disposable Linux VM'
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
here=$(cd -P -- "$(dirname -- "$0")" && pwd)
for cmd in python3 qemu-img losetup blkid mount umount mountpoint; do
    command -v "$cmd" >/dev/null || die "missing $cmd"
done
for f in "$1" "$2" "$here/rbayctl" "$here/debian-update.sh" "$here"/rbay-{init,agent}.service; do
    [[ -f $f && ! -L $f ]] || die "missing, linked or non-regular input: $f"
done
[[ -x "$here/rbayctl" ]] || die 'rbayctl must be executable'
[[ $3 == *.qcow2 && ! -e $3 && ! -L $3 ]] || die 'select a new .qcow2 path'
outdir=$(cd -P -- "$(dirname -- "$3")" && pwd)
output="$outdir/$(basename -- "$3")"
work=$(mktemp -d "$outdir/.rbay-image.XXXXXXXX")
# ext4 records its last mount path in the superblock and journal. Use a
# neutral, private mount point, never a personal home or build directory.
root=$(mktemp -d /run/rbay-mount.XXXXXXXX)
raw="$work/disk.raw"
ready="$work/built.qcow2"
loop=
detach() {
    if [[ -d $root ]] && mountpoint -q -- "$root"; then
        umount -- "$root" || return 1
    fi
    if [[ -n $loop ]]; then
        [[ $loop =~ ^/dev/loop[0-9]+$ ]] || return 1
        [[ $(losetup -j "$raw") == "$loop:"* ]] || return 1
        losetup -d "$loop" || return 1
        loop=
    fi
}
cleanup() {
    local rc=$?
    trap - EXIT
    if ! detach; then
        echo "RBay image: detach failed, preserving $work" >&2
        exit 1
    fi
    # Never recurse into any mount or delete the supplied files.
    rm -f -- "$raw" "$ready" "$work/base" "$work/agent"
    [[ ! -d $root ]] || rmdir -- "$root"
    rmdir -- "$work"
    exit "$rc"
}
trap cleanup EXIT
trap 'exit 130' INT HUP TERM

cp --sparse=always --reflink=auto -- "$1" "$work/base"
install -m 0755 -- "$2" "$work/agent"
info=$(check_inputs "$work/base" "$work/agent" "$4" "$5")
read -r format arch <<<"$info"
agent_hash=$(printf %s "$4" | tr A-F a-f)
base_hash=$(printf %s "$5" | tr A-F a-f)
if [[ $format == qcow2 ]]; then qemu-img check -q -f qcow2 "$work/base"; fi
qemu-img convert -f "$format" -O raw "$work/base" "$raw"
[[ -f $raw && ! -L $raw ]] || die 'raw working copy missing'
loop=$(losetup --find --show --partscan "$raw")
[[ $loop =~ ^/dev/loop[0-9]+$ && $(losetup -j "$raw") == "$loop:"* ]] || die 'loop association mismatch'
if command -v udevadm >/dev/null; then udevadm settle --timeout=15; fi
roots=()
for part in "$loop"p[0-9]*; do
    [[ -b $part && ! -L $part ]] || continue
    [[ $(blkid -p -o value -s TYPE "$part" || :) == ext4 ]] && roots+=("$part")
done
[[ ${#roots[@]} == 1 ]] || die 'expected one ext4 root partition on the new loop image'
mount -t ext4 -o rw,nosuid,nodev,noexec "${roots[0]}" "$root"
mountpoint -q -- "$root" || die 'guest root was not mounted'
python3 -I - "$root" "$arch" <<'PY'
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
arch = sys.argv[2]
def validate(ok, why):
    if not ok:
        sys.exit('RBay image: ' + why)
for part in ['usr', 'usr/bin', 'usr/lib', 'usr/local', 'usr/local/sbin', 'opt',
             'etc', 'etc/systemd', 'etc/systemd/system', 'etc/systemd/system/multi-user.target.wants',
             'etc/ssh', 'etc/ssh/sshd_config.d', 'etc/issue.d', 'var', 'var/lib']:
    path = root / part
    validate(not path.is_symlink() and (not path.exists() or path.is_dir()), 'unsafe system directory')
osinfo = (root/'usr/lib/os-release').read_text().splitlines()
validate('ID=debian' in osinfo and any(v in osinfo for v in ['VERSION_ID="13"', 'VERSION_ID=13']),
         'a Debian 13 cloud base is required')
with (root/'usr/bin/dpkg').open('rb') as f:
    header = f.read(20)
validate(header[:4] == b'\x7fELF' and int.from_bytes(header[18:20], 'little') ==
         {'arm64': 183, 'amd64': 62}[arch], 'agent and guest architectures differ')
for name in ['usr/bin/cloud-init', 'usr/sbin/sshd', 'usr/bin/python3', 'usr/lib/systemd/systemd']:
    validate((root/name).is_file(), 'missing guest component: ' + name)
for name in ['usr/local/sbin/rbay-debian-update', 'etc/cloud/cloud-init.disabled', 'etc/rbay', 'opt/rbay', 'etc/rbay-image',
             'etc/issue.d/70-rbay.issue', 'etc/ssh/sshd_config.d/00-rbay.conf']:
    p = root/name
    validate(not p.exists() and not p.is_symlink(), 'expected a pristine cloud base')
validate(not any((root/'etc/ssh').glob('ssh_host_*_key')), 'unexpected SSH host key')
for p in [root/'root/.ssh/authorized_keys', *root.glob('home/*/.ssh/authorized_keys')]:
    validate(not p.is_symlink() and (not p.exists() or p.stat().st_size == 0), 'unexpected SSH identity')
PY

# No chroot: the base and guest agent need not target the builder's CPU.
env -i PATH="$PATH" HOME=/root LC_ALL=C RBAY_ROOT="$root" \
    "$here/rbayctl" install "$work/agent" "$agent_hash"
# The root is intentionally noexec; inspect permission bits, not access(X_OK).
ctl="$root/usr/local/sbin/rbayctl"
[[ -f $ctl && ! -L $ctl && -f $root/etc/systemd/system/rbay-agent.service &&
   -f $root/etc/systemd/system/rbay-init.service && ! -e $root/etc/rbay/agent.env &&
   ! -L $root/etc/rbay/agent.env ]] || die 'unexpected offline installation layout'
(( 8#$(stat -c '%a' "$ctl") & 0100 )) || die 'rbayctl missing owner execute permission'
install -m 0755 "$here/debian-update.sh" "$root/usr/local/sbin/rbay-debian-update"
mkdir -p "$root/etc/issue.d" "$root/etc/ssh/sshd_config.d"
chmod 0755 "$root/etc/issue.d" "$root/etc/ssh/sshd_config.d"
cat >"$root/etc/issue.d/70-rbay.issue" <<'EOF'
RBay OS | Debian 13
First boot needs a NoCloud seed with your SSH public key.
Forward 127.0.0.1:8791 over SSH to reach /console/.
EOF
cat >"$root/etc/ssh/sshd_config.d/00-rbay.conf" <<'EOF'
PermitRootLogin no
PasswordAuthentication no
KbdInteractiveAuthentication no
EOF
printf 'NAME="RBay OS"\nBASE=debian-13\nARCH=%s\nAGENT_SHA256=%s\nBASE_SHA512=%s\n' \
    "$arch" "$agent_hash" "$base_hash" >"$root/etc/rbay-image"
chmod 0644 "$root/etc/issue.d/70-rbay.issue" "$root/etc/ssh/sshd_config.d/00-rbay.conf" "$root/etc/rbay-image"
detach || die 'could not unmount the working copy'
qemu-img convert -f raw -O qcow2 -c "$raw" "$ready"
qemu-img check -q -f qcow2 "$ready"
qemu-img compare -q -f raw -F qcow2 "$raw" "$ready"
chmod 0600 "$ready"
if [[ ${SUDO_UID:-} =~ ^[0-9]+$ && ${SUDO_GID:-} =~ ^[0-9]+$ ]]; then
    chown "$SUDO_UID:$SUDO_GID" "$ready"
fi
ln -T -- "$ready" "$output"
echo "RBay OS: standalone $arch image validated"
sha256sum -- "$output"
