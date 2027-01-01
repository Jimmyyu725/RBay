#!/usr/bin/env python3
"""Unprivileged image CLI checks. Never attach, mount or boot a disk."""
from pathlib import Path
import hashlib
import shutil
import struct
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
BUILD = HERE / "build-image.sh"
SEED = HERE / "make-seed.sh"


def digest(path, kind):
    return hashlib.new(kind, path.read_bytes()).hexdigest()


def run(*args, ok=True):
    result = subprocess.run(args, capture_output=True, timeout=15)
    assert (result.returncode == 0) == ok, f"unexpected exit {result.returncode}: {result.stderr[:300]!r}"
    return result.stdout


class ImageCLI(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=HERE, prefix=".test-image-")
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name)
        self.base = self.work / "base.qcow2"
        self.agent = self.work / "agent"
        self.key = self.work / "temporary"
        self.public = self.work / "temporary.pub"
        self.iso = self.work / "seed.iso"
        self.header = bytearray(1024)
        struct.pack_into(">4sIQIIQI", self.header, 0, b"QFI\xfb", 3, 0, 0, 16, 3 << 30, 0)
        self.base.write_bytes(self.header)
        self.elf(183)

    def elf(self, machine, segment=1):
        data = bytearray(120)
        struct.pack_into("<7s", data, 0, b"\x7fELF\x02\x01\x01")
        struct.pack_into("<HH", data, 16, 3, machine)
        struct.pack_into("<Q", data, 32, 64)
        struct.pack_into("<HH", data, 54, 56, 1)
        struct.pack_into("<I", data, 64, segment)
        self.agent.write_bytes(data)

    def check(self, ok=True):
        return run(BUILD, "--check", self.base, self.agent, digest(self.agent, "sha256"),
                   digest(self.base, "sha512"), ok=ok)

    def make_key(self):
        run("ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", self.key,
            "-C", "private-comment: do-not-copy")

    def test_syntax_and_help(self):
        for script in (SEED, BUILD):
            run("bash", "-n", script)
            self.assertIn(b"Usage:", run(script, "--help"))
            run(script, ok=False)

    def test_headers_and_architectures(self):
        self.assertEqual(self.check(), b"qcow2 arm64\n")
        self.elf(62)
        self.assertEqual(self.check(), b"qcow2 amd64\n")
        self.elf(3)
        self.check(False)
        self.elf(183, 3)
        self.check(False)

    def test_hashes_and_indirection(self):
        for agent_hash, base_hash in [
            ("0" * 64, digest(self.base, "sha512")),
            (digest(self.agent, "sha256"), "0" * 128),
            ("bad", "bad"),
        ]:
            run(BUILD, "--check", self.base, self.agent, agent_hash, base_hash, ok=False)
        for offset in (15, 19, 35, 63, 79):
            header = self.header.copy()
            header[offset] = 4
            self.base.write_bytes(header)
            self.check(False)
        self.base.write_bytes(self.header)
        alias = self.work / "alias"
        alias.symlink_to(self.agent)
        self.agent = alias
        self.check(False)

    def test_seed_rejects_unsafe_inputs(self):
        self.make_key()
        self.assertEqual(run(SEED, "--check", "rbadmin", self.public), b"Seed input OK\n")
        for name in ("root", "rbay", "Admin", "-bad", "guest\npass", "a" * 33):
            run(SEED, "--check", name, self.public, ok=False)
        run(SEED, "--check", "rbadmin", self.key, ok=False)
        self.public.write_bytes(self.public.read_bytes() * 2)
        run(SEED, "--check", "rbadmin", self.public, ok=False)
        self.public.write_text("ssh-ed25519 " + "A" * 68 + "\n")
        run(SEED, "--check", "rbadmin", self.public, ok=False)
        self.iso.write_text("preserve")
        run(SEED, "rbadmin", self.public, self.iso, ok=False)
        self.assertEqual(self.iso.read_text(), "preserve")

    @unittest.skipUnless(shutil.which("xorriso"), "requires xorriso")
    def test_generated_seed_iso(self):
        self.make_key()
        run(SEED, "rbadmin", self.public, self.iso)
        self.assertEqual(self.iso.stat().st_mode & 0o777, 0o600)
        config = self.work / "config"
        run("xorriso", "-osirrox", "on", "-indev", self.iso, "-extract", "/user-data", config)
        text = config.read_text()
        self.assertIn("ssh_pwauth: false", text)
        self.assertIn(self.public.read_text().split()[1], text)
        self.assertNotIn("private-comment", text)
        self.assertNotIn("PRIVATE KEY", text)


if __name__ == "__main__":
    unittest.main(verbosity=2)
