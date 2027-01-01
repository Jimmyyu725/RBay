#!/bin/bash
# Byte-exact recovery of an offline, standalone Linux QCOW2 disk.
set -euo pipefail
umask 077
usage() {
    cat <<'HELP'
Usage: vm-recovery.sh backup SOURCE.qcow2 NEW-BACKUP.qcow2
       vm-recovery.sh restore BACKUP.qcow2 NEW-RESTORED.qcow2 EXPECTED_SHA256
Power the VM off first. Use a local Linux filesystem. Existing targets are never replaced.
HELP
}
if [[ $# == 1 && $1 == --help ]]; then usage; exit 0; fi
if [[ ! ( $# == 3 && $1 == backup || $# == 4 && $1 == restore ) ]]; then usage >&2; exit 2; fi
exec python3 -IB - "$@" <<'PY'
import fcntl
import hashlib
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import stat
import struct
import subprocess
import sys

def require(ok, reason):
    if not ok:
        raise ValueError(reason)

def open_parent(path):
    # Reject symbolic links in every component, including the final file.
    require(path.name.endswith('.qcow2'), 'expected a .qcow2 file')
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    directory = os.open('/' if path.is_absolute() else '.', flags)
    for part in path.parent.parts:
        if part != '/':
            child = os.open(part, flags, dir_fd=directory)
            os.close(directory)
            directory = child
    return directory

def details(parent, name):
    try:
        return os.stat(name, dir_fd=parent, follow_symlinks=False)
    except FileNotFoundError:
        return None

def check_header(fd):
    header = os.pread(fd, 104, 0)
    require(len(header) == 104 and header[:4] == b'QFI\xfb', 'not a qcow2 disk')
    version, backing, length, bits, size, enc = struct.unpack_from('>IQIIQI', header, 4)
    require(version in (2,3) and 9 <= bits <= 21 and size, 'invalid qcow2 header')
    require(not (backing or length or enc or any(header[60:72])),
            'backing files, encryption and internal snapshots are unsupported')
    if version == 3:
        flags = struct.unpack_from('>Q', header, 72)[0]
        require(not flags & ~0x18, 'dirty, corrupt, external-data or unsupported disk')

def check_locks(fd):
    # Linux QEMU uses OFD/POSIX byte-range locks. An exclusive lock query
    # detects even shared readers; flock covers separate BSD-style lockers.
    probe = struct.pack('@hhqqi4x', fcntl.F_WRLCK, os.SEEK_SET, 0, 0, 0)
    result = fcntl.fcntl(fd, fcntl.F_GETLK, probe)
    require(struct.unpack_from('@h', result)[0] == fcntl.F_UNLCK, 'disk is in use')

def qemu(command, fds):
    # QEMU reopens exactly these pinned files. Do not use force-share or repair.
    names = [f'/proc/self/fd/{fd}' for fd in fds]
    args = ['qemu-img',command,'-q','-f','qcow2']
    if command == 'compare':
        args.extend(['-F','qcow2'])
    subprocess.run(args + names, check=True, pass_fds=fds, stdin=subprocess.DEVNULL)

def digest(fd):
    os.lseek(fd, 0, os.SEEK_SET)
    h = hashlib.sha256()
    while block := os.read(fd, 1024*1024):
        h.update(block)
    return h.hexdigest()

def fingerprint(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns

def copy_disk(fd, dest, size):
    os.lseek(fd, 0, os.SEEK_SET)
    left = size
    while left:
        data = os.read(fd, min(left, 1024*1024))
        require(data, 'source truncated')
        left -= len(data)
        if data.count(0) == len(data):
            os.lseek(dest, len(data), os.SEEK_CUR)
            continue
        view = memoryview(data)
        while view:
            n = os.write(dest, view)
            require(n > 0, 'short write')
            view = view[n:]
    os.ftruncate(dest, size)
    os.fsync(dest)

def run():
    action, source, target = sys.argv[1:4]
    source, target = Path(source), Path(target)
    if action == 'restore':
        require(re.fullmatch('[a-fA-F0-9]{64}', sys.argv[4]), 'invalid SHA-256')
    require(sys.platform == 'linux' and struct.calcsize('P') == 8, 'requires 64-bit Linux')
    require(os.geteuid() != 0, 'run as the non-root disk owner')
    require(shutil.which('qemu-img'), 'install qemu-utils')
    srcdir = open_parent(source)
    destdir = open_parent(target)
    require(details(destdir,target.name) is None, 'destination already exists')
    initial = details(srcdir,source.name)
    require(initial and stat.S_ISREG(initial.st_mode), 'expected a regular source file')
    fd = os.open(source.name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=srcdir)
    require(fingerprint(os.fstat(fd)) == fingerprint(initial), 'source changed')
    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    check_locks(fd)
    check_header(fd)
    expected = digest(fd)
    if action == 'restore':
        require(expected == sys.argv[4].lower(), 'backup SHA-256 mismatch')
    qemu('check', (fd,))
    tmp = '.rbay-copy-' + secrets.token_hex(16)
    flags = os.O_RDWR | os.O_NOFOLLOW | os.O_CREAT | os.O_EXCL
    new = os.open(tmp, flags, 0o600, dir_fd=destdir)
    try:
        os.fchmod(new, 0o600)
        copy_disk(fd, new, initial.st_size)
        require(digest(new) == expected, 'copy SHA-256 mismatch')
        qemu('check', (new,))
        qemu('compare', (fd,new))
        check_locks(fd)
        current = details(srcdir,source.name)
        require(current and fingerprint(current) == fingerprint(initial)
                and fingerprint(os.fstat(fd)) == fingerprint(initial), 'source changed')
        staged = details(destdir,tmp)
        require(staged and fingerprint(staged) == fingerprint(os.fstat(new))
                and stat.S_IMODE(staged.st_mode) == 0o600, 'staging file changed')
        # linkat is atomic and never clobbers an existing directory entry.
        os.link(tmp,target.name,src_dir_fd=destdir,dst_dir_fd=destdir,follow_symlinks=False)
    finally:
        os.close(new)
        os.unlink(tmp,dir_fd=destdir)
    os.fsync(destdir)
    print('SHA256='+expected)

def interrupted(signum, frame):
    raise InterruptedError('interrupted')

for sig in (signal.SIGHUP, signal.SIGTERM):
    signal.signal(sig,interrupted)
try:
    run()
except (OSError, ValueError, subprocess.CalledProcessError) as error:
    sys.exit('RBay recovery: '+str(error))
except KeyboardInterrupt:
    sys.exit(130)
PY
