#!/bin/bash
# Debian 13 maintenance for an installed RBay image; never installs RBay itself.
set -euo pipefail
umask 022
export PATH=/usr/sbin:/usr/bin:/sbin:/bin LC_ALL=C
die() { echo "RBay: $*" >&2; exit 1; }
usage() {
    echo 'Usage: debian-update.sh [--dry-run] | {--refresh|--apply} --confirm-offline-backup SHA256' >&2
    exit 2
}
mode=--dry-run
if (( $# )); then
    mode=$1
    case "$mode" in
        --dry-run) (( $# == 1 )) || usage ;;
        --refresh|--apply)
            (( $# == 3 )) && [[ $2 == --confirm-offline-backup && $3 =~ ^[0-9a-fA-F]{64}$ ]] || usage
            # The digest is the operator's acknowledgement, not a guest-side disk check.
            shift 3
            ;;
        *) usage ;;
    esac
fi
[[ $(uname -s) == Linux && $EUID == 0 ]] || die 'Run as root on the installed RBay OS guest.'
[[ $mode != --apply || -t 0 ]] || die 'Interactive terminal required for --apply.'
ctl=/usr/local/sbin/rbayctl
marker=/etc/rbay-image
release=/etc/os-release
keyring=/usr/share/keyrings/debian-archive-keyring.gpg
# Trixie ships a .gpg compatibility link to the package-owned .pgp file.
# Only allow this exact alias, and verify the final file rather than the link.
archive=$keyring
if [[ -L "$keyring" ]]; then
    [[ $(readlink -- "$keyring") == debian-archive-keyring.pgp ]] || die 'Unexpected Debian keyring link.'
    archive=/usr/share/keyrings/debian-archive-keyring.pgp
fi
for f in "$ctl" "$marker" "$archive"; do
    [[ -f $f && ! -L $f && $(stat -c %u "$f") == 0 ]] || die "Missing or untrusted file: $f"
    permissions=$(stat -c %a "$f")
    (( (8#$permissions & 0022) == 0 )) || die "Writable by non-administrators: $f"
done
[[ -x $ctl ]] || die 'rbayctl not installed.'
grep -Fxq 'NAME="RBay OS"' "$marker" && grep -Fxq 'BASE=debian-13' "$marker" || die 'Not an RBay OS 13 image.'
grep -Eq '^ID=(debian|"debian")$' "$release" &&
    grep -Eq '^VERSION_ID=(13|"13")$' "$release" &&
    grep -Eq '^VERSION_CODENAME=(trixie|"trixie")$' "$release" || die 'Requires Debian 13 (trixie).'
clean() {
    env -i PATH="$PATH" HOME=/root LC_ALL=C TERM=dumb NEEDRESTART_MODE=l "$@"
}
health() {
    local report
    report=$(clean "$ctl" status) || return 1
    grep -Fxq 'state=healthy' <<<"$report" || return 1
    sed -nE 's/^current=([a-f0-9]{64})$/\1/p' <<<"$report"
}
current=$(health) || die 'RBay health check failed before maintenance.'
[[ $current =~ ^[a-f0-9]{64}$ ]] || die 'Missing RBay release identity.'
echo "mode=$mode"
echo 'initial_health=healthy'
work=$(mktemp -d /run/rbay-apt.XXXXXXXX)
finish() {
    local rc=$? after
    trap - EXIT
    rm -f -- "$work/debian.list" "$work/plan"
    rmdir -- "$work" || rc=1
    if after=$(health) && [[ $after == "$current" ]]; then
        echo 'final_health=healthy'
    else
        echo 'RBay: service health or release identity changed; inspect the guest before continuing.' >&2
        rc=1
    fi
    if [[ -f /run/reboot-required ]]; then
        echo 'reboot=required'
    else
        echo 'reboot=not-signaled'
    fi
    exit "$rc"
}
trap finish EXIT
trap 'exit 130' INT TERM HUP
# Ignore moving "stable", third-party, testing and backports sources. Do not
# edit the host's source files or purge indexes belonging to excluded sources.
cat >"$work/debian.list" <<EOF
deb [signed-by=$keyring] https://deb.debian.org/debian trixie main
deb [signed-by=$keyring] https://deb.debian.org/debian trixie-updates main
deb [signed-by=$keyring] https://deb.debian.org/debian-security trixie-security main
EOF
chmod 755 "$work"
opts=(
    -o "Dir::Etc::sourcelist=$work/debian.list" -o Dir::Etc::sourceparts=-
    -o Dir::Cache::pkgcache= -o Dir::Cache::srcpkgcache=
    -o APT::Get::List-Cleanup=false -o APT::Update::Error-Mode=any
    -o Acquire::AllowInsecureRepositories=false -o Acquire::AllowWeakRepositories=false
    -o Acquire::AllowDowngradeToInsecureRepositories=false
    -o Acquire::Check-Date=true -o Acquire::Check-Valid-Until=true
    -o Acquire::https::Verify-Peer=true -o Acquire::https::Verify-Host=true
    -o APT::Get::AllowUnauthenticated=false -o APT::Get::allow-downgrades=false
    -o APT::Get::allow-change-held-packages=false -o APT::Get::allow-remove-essential=false
    -o APT::Get::Assume-Yes=false -o APT::Get::AutomaticRemove=false
    -o APT::Get::Upgrade-Allow-New=false
)
apt_cmd() { clean /usr/bin/apt-get "${opts[@]}" "$@"; }
if [[ $mode != --dry-run ]]; then
    echo 'offline_backup=operator-attested-only'
    report=$(clean "$ctl" backup)
    [[ $report =~ ^backup=[0-9a-f]{64}$ ]] || die 'Could not confirm a site configuration backup.'
    echo "$report"
    apt_cmd update
else
    echo 'indexes=local-only; an empty or stale cache is not evidence of a fully patched guest.'
fi
apt_cmd --no-remove --simulate upgrade | tee "$work/plan"
if grep -Eq '^(Remv|Purg) ' "$work/plan"; then
    die 'Package removal refused.'
fi
if [[ $mode == --apply ]]; then
    apt_cmd --no-remove upgrade
fi
