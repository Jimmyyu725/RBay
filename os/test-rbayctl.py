#!/usr/bin/env python3
"""Offline, unprivileged lifecycle tests. Never execute an agent or systemctl."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
MANAGER = HERE / 'rbayctl'
AGENT = 'rbay-agent.service'
INIT = 'rbay-init.service'


def sample(path, tag, machine=183):
    # Deliberately not runnable: only ELF class/machine bytes are used offline.
    content = b'\x7fELF\x02\x01' + bytes(12) + machine.to_bytes(2, 'little') + bytes(48) + tag
    path.write_bytes(content)
    return str(path), hashlib.sha256(content).hexdigest()


class Lifecycle(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=HERE, prefix='.rbay-test-')
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.root = self.work/'image root'
        self.root.mkdir()
        self.v1 = sample(self.work/'one', b'one')
        self.v2 = sample(self.work/'two', b'two')
        self.app = self.root/'opt/rbay'
        self.tool = self.root/'usr/local/sbin/rbayctl'
        self.env = self.root/'etc/rbay/agent.env'

    def ctl(self, *args, succeed=True, command=MANAGER):
        proc = subprocess.run([command, *args], text=True, capture_output=True,
                              env={'RBAY_ROOT':str(self.root)}, timeout=12)
        self.assertEqual(proc.returncode == 0, succeed, (args, proc.returncode, proc.stderr))
        self.assertNotIn('RBAY_TOKEN=', proc.stdout + proc.stderr)
        return proc.stdout

    def test_stage_without_credentials_or_booting(self):
        self.ctl('install', *self.v1)
        self.ctl('install', *self.v1)
        self.assertFalse(self.env.exists())
        self.assertFalse((self.root/'var/lib/rbay').exists())
        self.assertTrue(os.access(self.tool, os.X_OK))
        self.assertEqual(self.tool.read_bytes(), MANAGER.read_bytes())
        units = self.root/'etc/systemd/system'
        for name in (AGENT, INIT):
            self.assertEqual((units/name).read_bytes(), (HERE/name).read_bytes())
        self.assertTrue((units/'multi-user.target.wants'/AGENT).samefile(units/AGENT))
        self.assertIn('state=staged', self.ctl('status', command=self.tool))
        for command in ('prepare','backup','restore'):
            self.ctl(command, *(['a'*64] if command=='restore' else []), succeed=False)
        self.assertFalse(self.env.exists())

    def test_upgrade_rejects_bad_sha_and_switches_atomically(self):
        self.ctl('install', *self.v1)
        self.ctl('upgrade', self.v2[0], self.v1[1], succeed=False)
        self.assertFalse((self.app/'previous').exists())
        self.assertEqual(os.readlink(self.app/'current'), 'releases/' + self.v1[1])
        self.ctl('upgrade', *self.v2, command=self.tool)
        self.assertEqual(os.readlink(self.app/'current'), 'releases/' + self.v2[1])
        self.assertEqual(os.readlink(self.app/'previous'), 'releases/' + self.v1[1])
        self.ctl('rollback', command=self.tool)
        self.assertEqual((self.app/'current/rbay-agent').read_bytes(), Path(self.v1[0]).read_bytes())
        self.assertEqual(os.readlink(self.app/'previous'), 'releases/' + self.v2[1])
        self.assertFalse((self.app/'pending').exists())

    def test_faulty_release_cannot_replace_known_good_release(self):
        self.ctl('install', *self.v1)
        self.ctl('upgrade', *self.v2)
        (self.app/'previous/rbay-agent').write_bytes(b'damaged')
        self.ctl('rollback', succeed=False)
        self.assertIn('current=' + self.v2[1], self.ctl('status'))
        self.assertFalse((self.app/'pending').exists())

    def test_bad_input_and_wrong_target_architecture(self):
        self.ctl('install', self.v1[0], 'bad', succeed=False)
        self.ctl('install', self.v1[0], self.v2[1], succeed=False)
        self.assertFalse(self.app.exists())
        (self.root/'usr/bin').mkdir(parents=True)
        sample(self.root/'usr/bin/env', b'env', machine=62)
        self.ctl('install', *self.v1, succeed=False)
        self.assertFalse(self.app.exists())

    def test_symlink_escape_and_foreign_installation(self):
        outside = self.work/'untouched'
        outside.mkdir(mode=0o700)
        (self.root/'etc').symlink_to(outside)
        self.ctl('install', *self.v1, succeed=False)
        self.assertEqual(list(outside.iterdir()), [])
        (self.root/'etc').unlink()
        self.tool.parent.mkdir(parents=True)
        self.tool.write_bytes(b'unrelated')
        self.ctl('install', *self.v1, succeed=False)
        self.assertEqual(self.tool.read_bytes(), b'unrelated')

    def test_refuse_existing_credentials_in_distributable_image(self):
        self.env.parent.mkdir(parents=True, mode=0o700)
        self.env.write_bytes(b'already initialized')
        self.ctl('install', *self.v1, succeed=False)
        self.assertEqual(self.env.read_bytes(), b'already initialized')
        self.assertFalse((self.app/'current').exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
