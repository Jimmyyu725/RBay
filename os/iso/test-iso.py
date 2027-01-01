#!/usr/bin/env python3
"""No root, mounting, network, credentials or disk changes required."""
import importlib.util
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT/(name+'.py'))
    obj = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(obj)
    return obj


build = load('build-iso')
verify = load('verify-iso')


class Installer(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(dir=ROOT, prefix='.iso-test-')
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name)
        self.seed = (ROOT/'preseed.cfg').read_text()

    def test_interactive_only(self):
        verify.preseed_check(self.seed)
        for line in ('d-i partman/confirm boolean true', 'd-i passwd/username string forced',
                     'd-i preseed/include string extra.cfg', 'd-i pkgsel/include string sudo',
                     'd-i preseed/early_command string other', 'd-i netcfg/enable boolean false'):
            with self.assertRaises(ValueError):
                verify.preseed_check(self.seed+'\n'+line)
        with self.assertRaises(ValueError):
            verify.preseed_check(self.seed.replace('install.sh','install.sh; unexpected'))

    def test_reject_incomplete_packages(self):
        with self.assertRaises(ValueError):
            verify.preseed_check(self.seed.replace('python3 ',''))

    def test_manifest_and_architecture(self):
        for arch, machine in [('amd64',62),('arm64',183)]:
            exe = self.temp/'sample'
            exe.write_bytes(b'\x7fELF\x02\x01\x01'+bytes(11)+machine.to_bytes(2,'little')+bytes(44))
            dest = self.temp/arch
            build.payload(dest, exe, arch)
            verify.payload_check(dest,arch)
            with self.assertRaises(ValueError):
                verify.payload_check(dest, 'amd64' if arch=='arm64' else 'arm64')
            file = dest/'rbayctl'
            file.write_bytes(file.read_bytes()+b'\n')
            with self.assertRaises(ValueError):
                verify.payload_check(dest,arch)

    def test_grub_and_bios_preserve_rescue(self):
        for arch in ['amd64', 'arm64']:
            root = self.temp/arch
            grub = root/'boot/grub/grub.cfg'
            grub.parent.mkdir(parents=True)
            grub.write_text("insmod gzio\nmenuentry 'Install' {\n}\nmenuentry 'Rescue' {\n}\n")
            bios = root/'isolinux'
            bios.mkdir()
            (bios/'menu.cfg').write_text("include gtk.cfg\ninclude txt.cfg\n")
            (bios/'gtk.cfg').write_text("default installgui\nlabel installgui\n\tmenu default\n")
            (bios/'txt.cfg').write_text("label install\n")
            (bios/'spkgtk.cfg').write_text("label speech\n# timeout to speech-enabled install\ntimeout 300\n")
            build.menus(root,arch)
            verify.menu_check(grub.read_text(), arch, True)
            self.assertIn("menuentry 'Rescue'",grub.read_text())
            self.assertIn('set default=0',grub.read_text())
            if arch=='amd64':
                verify.menu_check((bios/'txt.cfg').read_text(),arch,False)
                self.assertNotIn('timeout 300',(bios/'spkgtk.cfg').read_text())
                self.assertEqual((bios/'txt.cfg').read_text().count('menu default'),1)

    def test_missing_or_injected_boot_entry_is_rejected(self):
        for flag in ['', 'auto=true '+verify.LOAD, verify.LOAD+' partman-auto/disk=/dev/example']:
            text = "menuentry 'RBay' {\n linux /install.amd/vmlinuz "+flag+" ---\n initrd /install.amd/initrd.gz\n}"
            with self.assertRaises(ValueError):
                verify.menu_check(text,'amd64',True)

    def test_non_installer_rejected(self):
        install = ROOT/'install.sh'
        result = subprocess.run(['/bin/sh',install,'not-a-stage'],cwd=self.temp)
        self.assertEqual(result.returncode,2)
        self.assertEqual(list(self.temp.iterdir()),[])

    def test_not_an_iso(self):
        broken = self.temp/'bad.iso'
        broken.write_bytes(bytes(32*2048))
        with self.assertRaises(ValueError):
            verify.boot_check(broken,'amd64')


if __name__ == '__main__':
    unittest.main(verbosity=2)
