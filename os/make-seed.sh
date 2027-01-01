#!/bin/bash
# Generate a one-machine NoCloud seed. No secret is needed to run this tool.
set -euo pipefail
umask 077
unset CDPATH
usage() {
    cat <<'HELP'
Usage: ./make-seed.sh USER SSH_ED25519_PUBLIC_KEY NEW.iso
       ./make-seed.sh --check USER SSH_ED25519_PUBLIC_KEY
Creates a separate NoCloud seed for a new VM. The named SSH user has sudo.
HELP
}
if [[ $# == 1 && $1 == --help ]]; then usage; exit 0; fi
if [[ $# != 3 ]]; then usage >&2; exit 2; fi
check_seed() {
    python3 -I - "$@" <<'PY'
from pathlib import Path
import re
import subprocess
import sys
import uuid
name, source = sys.argv[1:3]
path = Path(source)
if not re.fullmatch('[a-z][a-z0-9_-]{0,30}', name) or name in {
        'root', 'rbay', 'nobody', 'daemon', 'www-data', 'bin', 'sys', 'sshd',
        'systemd-network', 'systemd-timesync', 'messagebus', 'sync', 'mail', 'operator',
        'backup', 'proxy', 'games', 'man', 'lp', 'news', 'uucp', 'list', 'irc', 'uuidd'}:
    sys.exit('RBay seed: select a new lowercase administrative user')
if not path.is_file() or path.is_symlink() or path.stat().st_size > 8192:
    sys.exit('RBay seed: expected a single regular public key file')
lines = path.read_bytes().splitlines()
match = re.fullmatch(rb'ssh-ed25519[ \t]+([A-Za-z0-9+/]{68})(?:[ \t]+[^\x00]*)?', lines[0]) if len(lines)==1 else None
if not match:
    sys.exit('RBay seed: supply exactly one plain OpenSSH Ed25519 public key')
# Ignore comments, which may contain personal information, quotes or YAML.
key = 'ssh-ed25519 ' + match.group(1).decode('ascii')
probe = subprocess.run(['ssh-keygen', '-l', '-f', '-'],input=(key+'\n').encode(),capture_output=True)
if probe.returncode or b'ED25519' not in probe.stdout:
    sys.exit('RBay seed: invalid Ed25519 public key')
if len(sys.argv) == 3:
    print('Seed input OK')
    sys.exit(0)
dest = Path(sys.argv[3])
instance = uuid.uuid4().hex
(dest/'meta-data').write_text(f'instance-id: rbay-{instance}\nlocal-hostname: rbay-{instance[:8]}\n')
(dest/'user-data').write_text(f"""#cloud-config
disable_root: true
ssh_pwauth: false
ssh_deletekeys: true
ssh_quiet_keygen: true
users:
  - name: '{name}'
    shell: /bin/bash
    lock_passwd: true
    sudo: 'ALL=(ALL) NOPASSWD:ALL'
    ssh_authorized_keys:
      - '{key}'
""")
PY
}
if [[ $1 == --check ]]; then check_seed "$2" "$3"; exit 0; fi
if [[ $3 != *.iso || -e $3 || -L $3 ]]; then
    echo 'RBay seed: choose a new .iso output' >&2; exit 1
fi
command -v xorriso >/dev/null || { echo 'RBay seed: install xorriso first' >&2; exit 1; }
outdir=$(cd -P -- "$(dirname -- "$3")" && pwd)
output="$outdir/$(basename -- "$3")"
work=$(mktemp -d "$outdir/.rbay-seed.XXXXXXXX")
cleanup() {
    rm -f -- "$work"/{seed.iso,user-data,meta-data,check-user-data,check-meta-data}
    rmdir -- "$work"
}
trap cleanup EXIT
trap 'exit 130' INT HUP TERM
check_seed "$1" "$2" "$work"
(
    cd "$work"
    xorriso -as mkisofs -quiet -V CIDATA -J -R -o seed.iso user-data meta-data
    for name in user-data meta-data; do
        xorriso -report_about SORRY -osirrox on -indev seed.iso -extract "/$name" "check-$name"
        cmp "$name" "check-$name"
    done
)
python3 -I - "$work/seed.iso" "$output" <<'PY'
import os, sys
os.chmod(sys.argv[1], 0o600)
os.link(sys.argv[1], sys.argv[2])
PY
echo 'NoCloud seed validated. Attach this ISO as a read-only disk at first boot.'
