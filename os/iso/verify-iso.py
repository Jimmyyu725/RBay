#!/usr/bin/env python3
"""Read-only structural checks for RBay's Debian 13 netinst derivatives.

This is not signature verification or proof of successful installation.
Never mounts the ISO, starts services, or executes code from the image.
"""
import argparse
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

BLOCK = 2048
REQUIRED = {
    "rbayctl", "rbay-agent", "rbay-init.service", "rbay-agent.service",
    "install.sh", "preseed.cfg", "debian-update.sh", "architecture", "rbay.issue",
}
LOAD = "file=/cdrom/rbay/preseed.cfg"
UNSAFE = re.compile(
    r"(?:^|\s)(?:partman(?:-\S+)?/|mdcfg/|preseed/(?:url|include|run|early_command)"
    r"|passwd/|user-setup/|auto=true|priority=critical|automated-install/enable=true"
    r"|url=|password=|username=|netcfg/wireless_.*key)", re.I
)


def require(ok, why):
    if not ok:
        raise ValueError(why)


def boot_check(path, arch):
    """Check actual sector ranges, not just filenames or boot report strings."""
    size = path.stat().st_size
    require(size % 512 == 0 and size >= 32 * BLOCK, "invalid ISO size")
    with path.open('rb') as src:
        def read(pos, length):
            require(0 <= pos < pos + length <= size, "boot extent outside image")
            src.seek(pos)
            out = src.read(length)
            require(len(out) == length, "truncated boot extent")
            return out

        head = read(0, 32 * BLOCK)
        pvd = head[16 * BLOCK:17 * BLOCK]
        require(pvd[:7] == b'\x01CD001\x01', "missing ISO9660 primary descriptor")
        blocks = int.from_bytes(pvd[80:84], 'little')
        require(18 <= blocks <= size // BLOCK, "invalid declared ISO length")
        torito = head[17 * BLOCK:18 * BLOCK]
        require(torito.startswith(b'\0CD001\x01EL TORITO SPECIFICATION'), "missing El Torito")
        cat = read(int.from_bytes(torito[71:75], 'little') * BLOCK, BLOCK)
        require(cat[0] == 1 and cat[30:32] == b'\x55\xaa'
                and sum(struct.unpack_from('<16H', cat)) % 65536 == 0, "bad boot catalog")
        efi_name = b'BOOTAA64EFI' if arch == "arm64" else b'BOOTX64 EFI'

        def check_efi(pos, sectors):
            require(32 <= sectors <= 65536, "invalid EFI volume length")
            data = read(pos, sectors * 512)
            require(data[510:512] == b'\x55\xaa' and efi_name in data,
                    "missing architecture-specific EFI loader on boot partition")

        def check_entry(record, platform):
            require(record[:2] == b'\x88\x00', "expected bootable no-emulation entry")
            sectors, lba = struct.unpack_from('<HI', record, 6)
            if platform == 0xef:
                check_efi(lba * BLOCK, sectors)
            elif platform == 0:
                require(sectors >= 4 and b'ISOLINUX' in read(lba * BLOCK, BLOCK),
                        "missing isolinux BIOS bootstrap")
            else:
                raise ValueError("unexpected boot platform")

        check_entry(cat[32:64], cat[1])
        platforms = {cat[1]}
        i = 64
        while i < len(cat) and cat[i] in (0x90, 0x91):
            kind, platform, count = struct.unpack_from('<BBH', cat, i)
            i += 32
            require(count and i + 32 * count <= len(cat), "bad El Torito section length")
            for _ in range(count):
                check_entry(cat[i:i + 32], platform)
                platforms.add(platform)
                i += 32
            if kind == 0x91:
                break
        require(0xef in platforms, "missing optical UEFI boot")
        require(head[510:512] == b'\x55\xaa', "missing hybrid MBR signature")
        parts = [head[i:i + 16] for i in range(446, 510, 16)]
        if arch == "amd64":
            require(0 in platforms and any(p[0] == 0x80 for p in parts)
                    and any(head[:440]), "missing BIOS boot or hybrid MBR bootstrap")
        # arm64's appended EFI volume can differ from the optical boot volume.
        volumes = [struct.unpack_from('<II', p, 8) for p in parts if p[4] == 0xef]
        require(volumes, "missing USB EFI partition")
        for start, sectors in volumes:
            check_efi(start * 512, sectors)


def menu_check(contents, arch, grub):
    """Inspect only RBay entries, not Debian's own rescue or automated choices."""
    prefix = '/install.amd/' if arch == 'amd64' else '/install.a64/'
    entries = re.split(r'(?mi)^\s*(?:menuentry|label)\s+', contents)[1:]
    seen = False
    for entry in entries:
        lines = [line.strip() for line in entry.splitlines() if not line.lstrip().startswith('#')]
        selected = [s for s in lines if LOAD in s.split()]
        if not selected:
            continue
        args = '\n'.join(lines)
        require(not UNSAFE.search(args), "unexpected automation in RBay boot arguments")
        kernel = 'linux' if grub else 'kernel'
        require(re.search(rf'(?m)^{kernel}\s+{re.escape(prefix)}vmlinuz(?:\s|$)', args)
                and re.search(rf'(?m)\binitrd(?:\s+|=){re.escape(prefix)}(?:gtk/)?initrd\.gz(?:\s|$)', args),
                "wrong installer kernel or initrd")
        for line in selected:
            require(line.split()[0] == ('linux' if grub else 'append')
                    and LOAD in line.split('---')[0].split(), "misplaced preseed argument")
        seen = True
    require(seen, "missing RBay preseed boot entry")


def preseed_check(contents):
    commands = []
    seen = set()
    permitted = {
        "passwd/root-login": ["boolean", "false"],
        "passwd/make-user": ["boolean", "true"],
        "pkgsel/run_tasksel": ["boolean", "false"],
        "pkgsel/include": ["string", "python3 openssh-server sudo ca-certificates iproute2"],
        "pkgsel/upgrade": ["select", "none"],
    }
    for raw in re.sub(r'\\\r?\n[ \t]*', ' ', contents).splitlines():
        line = raw.strip()
        if not line or line.startswith('#'):
            continue
        fields = line.split(None, 3)
        require(len(fields) >= 3, "malformed preseed line")
        key = fields[1]
        require(fields[0] == "d-i" and key not in seen, "duplicate or foreign setting")
        seen.add(key)
        if key in permitted:
            require(fields[2:] == permitted[key], "unexpected installer value: " + key)
            continue
        require(key == "preseed/late_command", "unexpected preseed key: " + key)
        require(not UNSAFE.search(line) and fields[2].lower() != 'password',
                "unexpected partition, account or automation setting")
        if fields[1] == 'preseed/late_command':
            require(len(fields) == 4 and fields[:3] == ['d-i', 'preseed/late_command', 'string'],
                    "malformed late_command")
            commands.append(fields[3])
    require(permitted.keys() <= seen, "incomplete installer settings")
    require(len(commands) == 1 and re.fullmatch(
        r'(?:(?:/bin/)?sh(?:\s+-e)?\s+)?/cdrom/rbay/install\.sh', commands[0]),
        "expected one late_command invoking /cdrom/rbay/install.sh")


def payload_check(folder, arch):
    files = {}
    for path in folder.iterdir():
        require(path.is_file() and not path.is_symlink() and path.stat().st_size <= 64 << 20,
                "unexpected RBay payload type or size")
        require(re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.-]+', path.name)
                and not path.name.lower().endswith(('.key','.pem','.pub','.env','.token')),
                "unexpected RBay payload name")
        files[path.name] = path.read_bytes()
    require(REQUIRED | {'SHA256SUMS'} == files.keys(), "unexpected or missing RBay file")
    require(files['architecture'] == (arch+'\n').encode(), "unexpected architecture marker")
    covered = set()
    for line in files['SHA256SUMS'].decode('ascii').splitlines():
        match = re.fullmatch(r'([a-fA-F0-9]{64}) [ *](?:\./)?(?:rbay/)?([A-Za-z0-9_.-]+)', line)
        require(match is not None, "invalid payload manifest record")
        digest, name = match.groups()
        require(name in files and name not in covered, "missing or duplicate manifest entry")
        require(hashlib.sha256(files[name]).hexdigest() == digest.lower(), "digest mismatch: " + name)
        covered.add(name)
    require(covered == files.keys() - {'SHA256SUMS'}, "uncovered RBay payload")
    for data in files.values():
        require(not re.search(rb'-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----|RBAY_TOKEN=[^\s"$]{24,}', data),
                "private key or static administrator token marker")
    agent = files['rbay-agent']
    require(agent.startswith(b'\x7fELF\x02\x01\x01') and int.from_bytes(agent[18:20], 'little')
            == (183 if arch == 'arm64' else 62), "wrong agent architecture")
    preseed_check(files['preseed.cfg'].decode('utf-8'))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('architecture', choices=['amd64','arm64'])
    cli.add_argument('image', type=Path)
    args = cli.parse_args()
    source = args.image
    require(source.is_file() and not source.is_symlink(), "expected regular ISO file")
    boot_check(source, args.architecture)
    with tempfile.TemporaryDirectory(prefix="rbay-iso-verify-") as temp:
        root = Path(temp)
        items = [('rbay','rbay'),('boot/grub/grub.cfg','grub.cfg')]
        if args.architecture == 'amd64':
            items.append(('isolinux/txt.cfg', 'txt.cfg'))
        cmd = ['xorriso', '-no_rc', '-abort_on', 'FAILURE', '-osirrox', 'on',
               '-indev', str(source.resolve())]
        for item, dest in items:
            cmd += ['-extract', '/'+item, str(root/dest)]
        subprocess.run(cmd, check=True, timeout=120, stdout=subprocess.DEVNULL,
                       env={**os.environ, 'LC_ALL':'C'})
        payload_check(root/'rbay', args.architecture)
        for _, name in items[1:]:
            menu = root/name
            require(menu.is_file() and not menu.is_symlink(), "missing or linked menu")
            menu_check(menu.read_text(encoding='utf-8'), args.architecture, name == 'grub.cfg')
    print(f'{args.architecture}: El Torito, hybrid boot, menus, interactive preseed and payload OK')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as exc:
        sys.exit(f'RBay ISO verification failed: {exc}')
