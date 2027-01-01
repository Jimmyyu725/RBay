#!/bin/bash
# Verify only with disposable test keys under this directory. No mounts.
set -euo pipefail
export LC_ALL=C PATH=/usr/bin:/bin:/usr/sbin:/sbin
unset CDPATH
umask 077
cd -P -- "$(dirname -- "$0")"
work=$(mktemp -d "$PWD/.seed-test.XXXXXXXX")
cleanup() { rm -rf -- "$work"; }
trap cleanup EXIT
trap 'exit 130' INT HUP TERM

ssh-keygen -q -t ed25519 -N '' -C 'comment-to-strip: tab # metadata' -f "$work/fixture"
pub="$work/fixture.pub"
iso="$work/first boot.iso"
./make-seed-mac.sh --check demo_1 "$pub"
./make-seed-mac.sh demo_1 "$pub" "$iso"
test "$(stat -f %Lp "$iso")" = 600
file "$iso" | grep -q "ISO 9660.*CIDATA"
bsdtar -xOf "$iso" user-data >"$work/user-data"
bsdtar -xOf "$iso" meta-data >"$work/meta-data"
grep -Fxq "  - name: 'demo_1'" "$work/user-data"
grep -Fxq 'disable_root: true' "$work/user-data"
grep -Fxq 'ssh_quiet_keygen: true' "$work/user-data"
grep -Fxq 'ssh_pwauth: false' "$work/user-data"
grep -Fxq '    lock_passwd: true' "$work/user-data"
grep -Fxq "    sudo: 'ALL=(ALL) NOPASSWD:ALL'" "$work/user-data"
grep -Fxq "      - '$(cut -d' ' -f1,2 "$pub")'" "$work/user-data"
grep -Eq '^instance-id: rbay-[0-9a-f]{32}$' "$work/meta-data"
grep -Eq '^local-hostname: rbay-[0-9a-f]{8}$' "$work/meta-data"
if grep -aEq 'comment-to-strip|PRIVATE KEY' "$iso"; then exit 1; fi
awk '{print $1 "\t" $2 "\r"}' "$pub" >"$work/windows.pub"
./make-seed-mac.sh demo_1 "$work/windows.pub" "$work/other.iso"
bsdtar -xOf "$work/other.iso" user-data | cmp - "$work/user-data"
bsdtar -xOf "$work/other.iso" meta-data >"$work/other-meta"
if cmp -s "$work/meta-data" "$work/other-meta"; then exit 1; fi
echo 'CIDATA, permissions, unique IDs, public key, comment removal, YAML and CRLF: OK'

reject() {
    if ./make-seed-mac.sh "$@" >"$work/log" 2>&1; then
        echo 'Malformed input unexpectedly accepted' >&2
        exit 1
    fi
}
hash=$(shasum -a 256 "$iso")
reject demo_1 "$pub" "$iso"
test "$(shasum -a 256 "$iso")" = "$hash"
ln -s absent "$work/dangling.iso"
reject demo_1 "$pub" "$work/dangling.iso"
reject demo_1 "$pub" "$work/invalid.raw"
for name in root nobody rbay daemon systemd-timesync games uuidd manager:bad 1demo user.with.dot admin$'\n' UPPERCASE; do
    reject --check "$name" "$pub"
done
cat "$pub" "$pub" >"$work/two.pub"
printf 'ssh-ed25519 %068d\n' 0 >"$work/broken.pub"
printf '\n' >"$work/empty.pub"
cat "$pub" >"$work/null.pub"
printf '\000' >>"$work/null.pub"
ln -s fixture.pub "$work/link.pub"
sed 's/^ssh-ed25519/ssh-rsa/' "$pub" >"$work/rsa.pub"
dd if=/dev/zero of="$work/big.pub" bs=8193 count=1 2>/dev/null
for kind in two broken empty null link rsa big; do
    reject --check demo_1 "$work/$kind.pub"
done
echo 'Reserved names, malformed keys, symlinks and no-overwrite: OK'
