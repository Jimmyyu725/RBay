#!/bin/bash
# Only stdin inside the throwaway Debian guest provisioned by test-vm.sh.
set -euo pipefail
[[ $(uname -s) == Linux && $(id -u) != 0 && -f /run/rbay-disposable-guest &&
   $(stat -c %u /run/rbay-disposable-guest) == 0 && -x ./rbay-agent ]] || exit 2
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
umask 077
# Format new regular files, never a device or an existing image.
work=$(mktemp -d "$HOME/fixture.XXXXXXXX")
pool=$(sudo -n mktemp -d /srv/rbay-test.XXXXXXXX)
mkdir "$work"/{site,archive,cifs,nfs}
for n in 1 2; do
    image="$work/new$n.img"
    [[ ! -e $image && ! -L $image ]]
    truncate -s 512M "$image"
    test -f "$image"
done
mkfs.btrfs -q -d raid1 -m raid1 "$work/new1.img" "$work/new2.img"
a=$(sudo -n losetup --find --show "$work/new1.img")
b=$(sudo -n losetup --find --show "$work/new2.img")
sudo -n btrfs device scan "$a" "$b"
sudo -n mount -t btrfs -o nosuid,nodev "$a" "$pool"
sudo -n btrfs filesystem df "$pool" | grep -i '^Data, RAID1'
sudo -n chown "$(id -u):$(id -g)" "$pool"
chmod 755 "$pool"
mkdir "$pool/Public"
sudo -n chown "65534:$(id -g)" "$pool/Public"
sudo -n chmod 2775 "$pool/Public"
echo 'sample' >"$pool/Public/readme.txt"
chmod 644 "$pool/Public/readme.txt"

python3 - "$pool" "$work" <<'PY'
import json
import os
import sys
from pathlib import Path
import runpy

root,work = map(Path,sys.argv[1:])
site=work/'site'
(site/'pools.json').write_text(json.dumps([
    {'id':'mirror','name':'RAID1','path':str(root),'shared':'Public','writable':True,'mount':True},
    {'id':'archive','name':'Archive','path':'archive'}
]))
with runpy.run_path('scripts/test-workspace.py')['server'](RBAY_SITE=str(site),RBAY_FILES_WRITE='1') as api:
    pools=api.request('GET','/api/session')['pools']
    pool=next(p for p in pools if p['id']=='mirror')
    stat = os.statvfs(root)
    assert pool['filesystem'].lower()=='btrfs'
    assert pool['mount'] and pool['workspace']['total'] == stat.f_blocks * stat.f_frsize
    print('Pool detected:', pool['filesystem'], pool['workspace']['total'], 'bytes')
    api.request('POST','/api/files/upload?path=Public/from-rbay',201,b'test',pool='mirror')
    assert (root/'Public/from-rbay').read_bytes()==b'test'
    revision=0
    def grant(protocol,subject,access):
        global revision
        edit=dict(action='share',pool='mirror',protocol=protocol,subject=subject,access=access)
        answer=api.request('POST','/api/admin/access',200,dict(revision=revision,edit=edit))
        revision=answer['revision']
        return api.request('GET','/api/admin/access')['preview']
    grant('smb','rbwriter','write')
    grant('smb','rbreader','read')
    config=grant('nfs','127.0.0.1','read')
    (work/'rbay.conf').write_text(config['smb'])
    (work/'read.exports').write_text(config['nfs'])
    (work/'write.exports').write_text(grant('nfs','127.0.0.1','write')['nfs'])
PY

cat >"$work/smb.conf" <<EOF
[global]
    workgroup = WORKGROUP
    security = user
    interfaces = 127.0.0.1
    bind interfaces only = yes
    disable netbios = yes
    smb ports = 445
    map to guest = Never
    server min protocol = SMB2
    load printers = no
    printing = bsd
    printcap name = /dev/null
    include = $work/rbay.conf
EOF
testparm -s "$work/smb.conf" >"$work/checked" 2>"$work/diagnostics"
grep -qF '[rbay-mirror]' "$work/checked"
for account in rbwriter rbreader; do
    sudo -n useradd -M -s /usr/sbin/nologin -g "$(id -gn)" "$account"
    pass=$(openssl rand -hex 24)
    printf '%s\n%s\n' "$pass" "$pass" | sudo -n smbpasswd -c "$work/smb.conf" -s -a "$account" >/dev/null
    printf 'username=%s\npassword=%s\n' "$account" "$pass" >"$work/$account"
    unset pass
done
sudo -n smbd --daemon --configfile="$work/smb.conf"
for i in {1..50}; do
    if ss -lnt | grep -q '127.0.0.1:445'; then break; fi
    sleep .1
done
if smbclient //127.0.0.1/rbay-mirror -N -c ls >/dev/null 2>&1; then exit 1; fi
for account in rbwriter rbreader; do
    sudo -n timeout 15 mount -t cifs //127.0.0.1/rbay-mirror "$work/cifs" \
        -o "credentials=$work/$account,vers=3.1.1,nosharesock,nosuid,nodev,noexec,cache=none"
    sudo -n cmp "$work/cifs/readme.txt" "$pool/Public/readme.txt"
    if [[ "$account" == rbwriter ]]; then
        echo 'SMB write' | sudo -n tee "$work/cifs/smb-check" >/dev/null
        grep -Fxq 'SMB write' "$pool/Public/smb-check"
    else
        if sudo -n touch "$work/cifs/must-fail" 2>/dev/null; then exit 1; fi
        test ! -e "$pool/Public/must-fail"
    fi
    sudo -n umount "$work/cifs"
done
echo 'SMB 3.1.1: guest refused, writer and reader mounted, write permissions verified'

sudo -n mkdir -p /etc/exports.d
sudo -n mountpoint -q /proc/fs/nfsd || sudo -n mount -t nfsd nfsd /proc/fs/nfsd
sudo -n rpc.mountd -N 3
sudo -n rpc.nfsd -N 3 -H 127.0.0.1 -G 10 -L 10 2
for mode in read write; do
    sudo -n install -m 644 "$work/$mode.exports" /etc/exports.d/rbay.exports
    sudo -n exportfs -ra
    sudo -n exportfs -v
    sudo -n timeout 40 mount -t nfs -o vers=4.2,proto=tcp,nosuid,nodev,noexec,retry=0 \
        "127.0.0.1:$pool/Public" "$work/nfs"
    sudo -n cmp "$work/nfs/readme.txt" "$pool/Public/readme.txt"
    if [[ $mode == read ]]; then
        if sudo -n touch "$work/nfs/no-write" 2>/dev/null; then exit 1; fi
        test ! -e "$pool/Public/no-write"
    else
        echo 'NFS write' | sudo -n tee "$work/nfs/nfs-check" >/dev/null
        # The deliberately squashed file is 0600 and belongs to the anonymous UID.
        sudo -n grep -Fxq 'NFS write' "$pool/Public/nfs-check"
        test "$(stat -c %u "$pool/Public/nfs-check")" == 65534
    fi
    sudo -n umount "$work/nfs"
done
echo 'NFS 4.2: read-only and writable mounts verified, anonymous UID 65534'
sudo -n exportfs -ua
sudo -n rpc.nfsd 0
sudo -n smbcontrol -s "$work/smb.conf" smbd shutdown
sudo -n umount "$pool"
sudo -n losetup -d "$a" "$b"
echo 'Btrfs RAID1: two temporary disk images unmounted'
