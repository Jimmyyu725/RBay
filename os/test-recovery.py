#!/usr/bin/env python3
"""Unprivileged offline VM copy tests. Only self-generated files are used."""
from pathlib import Path
import fcntl
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / 'vm-recovery.sh'
IMAGE = shutil.which('qemu-img')


def check(*args):
    return subprocess.run(args, check=True, capture_output=True, timeout=30).stdout


class Portable(unittest.TestCase):
    def test_syntax(self):
        check('bash', '-n', SCRIPT)
        self.assertIn(b'Usage:', check(SCRIPT, '--help'))
        for args in ([], ['backup'], ['restore', 'a.qcow2', 'b.qcow2']):
            self.assertEqual(subprocess.run([SCRIPT, *args], capture_output=True).returncode, 2)
        src = SCRIPT.read_text().split("<<'PY'\n", 1)[1].rsplit('\nPY\n', 1)[0]
        compile(src, 'vm-recovery.sh', 'exec')


@unittest.skipUnless(sys.platform == 'linux' and IMAGE and os.geteuid() != 0,
                     'run as a non-root Linux user with qemu-utils')
class Recovery(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(dir=HERE, prefix='.recovery-test-')
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.source = self.root / 'A disk.qcow2'
        self.dest = self.root / 'new.qcow2'
        raw = self.root / 'source.raw'
        with raw.open('wb') as f:
            f.write(b'RBay recovery fixture\n')
            f.truncate(4 * 1024 * 1024)
        check(IMAGE, 'convert', '-f', 'raw', '-O', 'qcow2', raw, self.source)
        self.data = self.source.read_bytes()
        self.sha = hashlib.sha256(self.data).hexdigest()

    def reject(self, *args, env=None):
        response = subprocess.run([SCRIPT, *args], capture_output=True, timeout=30, env=env)
        self.assertNotEqual(response.returncode, 0)
        self.assertNotIn(b'SHA256=', response.stdout)
        self.assertEqual(list(self.root.glob('.rbay-copy-*')), [])

    def test_backup_restore_exact_bytes(self):
        message = check(SCRIPT, 'backup', self.source, self.dest)
        self.assertEqual(message.strip().decode(), 'SHA256=' + self.sha)
        self.assertNotEqual(self.dest.stat().st_ino, self.source.stat().st_ino)
        self.assertEqual(self.source.read_bytes(), self.data)
        self.source.rename(self.root / 'replaced.qcow2')
        restored = self.root / 'restored.qcow2'
        check(SCRIPT, 'restore', self.dest, restored, self.sha)
        for path in (self.dest, restored):
            self.assertEqual(path.read_bytes(), self.data)
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertNotEqual(self.dest.stat().st_ino, restored.stat().st_ino)

    def test_no_clobber_or_links(self):
        self.dest.write_text('keep')
        self.reject('backup', self.source, self.dest)
        self.assertEqual(self.dest.read_text(), 'keep')
        self.dest.unlink()
        self.dest.symlink_to(self.root / 'absent')
        self.reject('backup', self.source, self.dest)
        self.assertTrue(self.dest.is_symlink())
        self.dest.unlink()
        alias = self.root / 'alias.qcow2'
        alias.symlink_to(self.source)
        self.reject('backup', alias, self.dest)
        self.assertFalse(self.dest.exists())

    def test_busy_and_mismatch(self):
        for lock in (fcntl.flock, fcntl.lockf):
            with self.source.open('rb') as f:
                lock(f, fcntl.LOCK_SH)
                self.reject('backup', self.source, self.dest)
        self.reject('restore', self.source, self.dest, '0' * 64)
        self.assertFalse(self.dest.exists())
        self.assertEqual(self.source.read_bytes(), self.data)

    def test_dependencies_and_incomplete_images(self):
        overlay = self.root / 'overlay.qcow2'
        check(IMAGE, 'create', '-f', 'qcow2', '-F', 'qcow2', '-b', self.source, overlay)
        self.reject('backup', overlay, self.dest)
        for filename, content in [
            ('short.qcow2', self.data[:72]),
            ('external.qcow2', self.data[:72] + (4).to_bytes(8, 'big') + self.data[80:]),
        ]:
            p = self.root / filename
            p.write_bytes(content)
            self.reject('backup', p, self.dest)
        self.assertFalse(self.dest.exists())

    def test_failed_compare_cleans_staging_file(self):
        # Only break the final comparison; both earlier image checks are real.
        wrapper = self.root / 'qemu-img'
        wrapper.write_text('#!/bin/sh\n[ "$1" != compare ] || exit 1\nexec "$REAL_IMG" "$@"\n')
        wrapper.chmod(0o700)
        env = dict(os.environ, REAL_IMG=IMAGE, PATH=str(self.root) + ':' + os.environ['PATH'])
        self.reject('backup', self.source, self.dest, env=env)
        self.assertFalse(self.dest.exists())
        self.assertEqual(self.source.read_bytes(), self.data)


if __name__ == '__main__':
    unittest.main(verbosity=2)
