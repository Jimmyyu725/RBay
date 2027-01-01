#!/bin/bash
# NoCloud seed for one VM. Uses only macOS tools and never attaches an image.
set -euo pipefail
export LC_ALL=C PATH=/usr/bin:/bin:/usr/sbin:/sbin COPYFILE_DISABLE=1
unset CDPATH
umask 077

usage() {
    cat <<'HELP'
Usage: ./make-seed-mac.sh USER SSH_ED25519_PUBLIC_KEY NEW.iso
       ./make-seed-mac.sh --check USER SSH_ED25519_PUBLIC_KEY
Creates a separate NoCloud seed for a new VM. The named SSH user has sudo.
HELP
}
fail() { printf 'RBay seed: %s\n' "$1" >&2; exit 1; }
if [[ $# == 1 && $1 == --help ]]; then usage; exit 0; fi
if [[ $# != 3 ]]; then usage >&2; exit 2; fi
if [[ "$1" == --check ]]; then
    name=$2; source=$3
else
    name=$1; source=$2
    [[ $3 == *.iso && ! -e $3 && ! -L $3 ]] || fail 'choose a new .iso output'
fi
[[ "$name" =~ ^[a-z][a-z0-9_-]{0,30}$ ]] || fail 'select a new lowercase administrative user'
case "$name" in
    root|rbay|nobody|daemon|www-data|bin|sys|sshd|systemd-network|systemd-timesync|messagebus|sync|mail|operator|backup|proxy|games|man|lp|news|uucp|list|irc|uuidd)
        fail 'select a new lowercase administrative user' ;;
esac
[[ -f "$source" && ! -L "$source" ]] || fail 'expected a single regular public key file'
size=$(stat -f %z -- "$source")
(( size > 0 && size <= 8192 )) || fail 'expected a single regular public key file'
# On macOS awk may stop at NUL. Detect it explicitly before parsing the line.
count=$(tr -d '\000' <"$source" | wc -c)
(( count == size )) || fail 'invalid public key file'
# Only the type and Base64 field survive. Comments are not written to the ISO.
key=$(awk '
    NR > 1 { exit 1 }
    {
        sub(/\r$/, "")
        if ($0 !~ /^ssh-ed25519[ \t]+/ || $0 ~ /\r/ ||
            length($2) != 68 || $2 !~ /^[A-Za-z0-9+\/]+$/) exit 1
        print "ssh-ed25519 " $2
    }
    END { if (NR != 1) exit 1 }
' <"$source") || fail 'supply exactly one plain OpenSSH Ed25519 public key'
printf '%s\n' "$key" | ssh-keygen -l -f - 2>/dev/null | grep -q '(ED25519)' ||
    fail 'invalid Ed25519 public key'
if [[ "$1" == --check ]]; then echo 'Seed input OK'; exit 0; fi

outdir=$(cd -P -- "$(dirname -- "$3")" && pwd)
output="$outdir/$(basename -- "$3")"
work=$(mktemp -d "$outdir/.rbay-seed.XXXXXXXX")
cleanup() {
    rm -f -- "$work/seed.iso" "$work/data/user-data" "$work/data/meta-data"
    rmdir -- "$work/data" "$work"
}
trap cleanup EXIT
trap 'exit 130' INT HUP TERM
mkdir "$work/data"
instance=$(uuidgen | tr -d '-' | tr 'A-F' 'a-f')
cat >"$work/data/meta-data" <<EOF
instance-id: rbay-$instance
local-hostname: rbay-${instance:0:8}
EOF
cat >"$work/data/user-data" <<EOF
#cloud-config
disable_root: true
ssh_pwauth: false
ssh_deletekeys: true
ssh_quiet_keygen: true
users:
  - name: '$name'
    shell: /bin/bash
    lock_passwd: true
    sudo: 'ALL=(ALL) NOPASSWD:ALL'
    ssh_authorized_keys:
      - '$key'
EOF

# DiscRecording writes ISO9660 plus the Joliet tree used for lowercase filenames.
hdiutil makehybrid -quiet -iso -joliet -iso-volume-name CIDATA -joliet-volume-name CIDATA \
    -preparer RBay -publisher RBay -application RBay -system-id RBay \
    -o "$work/seed.iso" "$work/data"
# Inspect the ISO primary volume descriptor and both payloads without mounting.
label=$(dd if="$work/seed.iso" bs=1 skip=32808 count=32 2>/dev/null | tr -d '\000 ')
[[ $label == CIDATA ]] || fail 'wrong volume label'
entries=$(bsdtar -tf "$work/seed.iso" | sed -e 's|^\./||' -e '/^\.$/d' -e '/^$/d' | sort)
[[ "$entries" == $'meta-data\nuser-data' ]] || fail 'unexpected seed contents'
for item in user-data meta-data; do
    bsdtar -xOf "$work/seed.iso" "$item" | cmp - "$work/data/$item"
done
chmod 600 "$work/seed.iso"
# link(2) publishes a complete file and fails atomically if the destination exists.
/bin/link "$work/seed.iso" "$output"
echo 'NoCloud seed validated. Attach this ISO as a read-only disk at first boot.'
