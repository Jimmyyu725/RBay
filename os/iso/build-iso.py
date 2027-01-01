#!/usr/bin/env python3
"""Build an interactive RBay installer on Linux without root privileges or mounts."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
DEBIAN = '13.8.0'
SIGNER = 'DF9B9C49EAA9298432589D76DA87E80D6294BE9B'
KEYRING = '/usr/share/keyrings/debian-role-keys.pgp'
HASHES = {
    'amd64': '3770c7a54890f7574a68a8b402e553806a81d6bccfb379554caad3a9a857931e',
    'arm64': 'f4e05f67b5c74e3ff7b24c2a8f889960f9eb31fe0c1ac8513d27d5656958b6b3',
}
PRESEED = 'file=/cdrom/rbay/preseed.cfg'


def check(ok, message):
    if not ok:
        raise ValueError(message)


def checksum(path, algo='sha256'):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, algo).hexdigest()


def verify_input(base, arch, agent, expected):
    for f in (base, agent):
        check(f.is_file() and not f.is_symlink(), 'regular files only')
    check(base.name == f'debian-{DEBIAN}-{arch}-netinst.iso', 'wrong Debian image name')
    sums = base.with_name('SHA256SUMS')
    sig = subprocess.check_output(['gpgv', '--status-fd', '1', '--keyring', KEYRING,
                                   sums.with_suffix('.sign'), sums], text=True)
    check(f'[GNUPG:] VALIDSIG {SIGNER} ' in sig, 'unexpected CD signer')
    check(f'{HASHES[arch]}  {base.name}' in sums.read_text().splitlines()
          and checksum(base) == HASHES[arch], 'Debian ISO digest mismatch')
    check(checksum(agent) == expected, 'agent SHA-256 mismatch')
    with agent.open('rb') as stream:
        header = stream.read(64)
        machine = 183 if arch == 'arm64' else 62
        check(len(header) == 64 and header[:7] == b'\x7fELF\x02\x01\x01'
              and int.from_bytes(header[18:20], 'little') == machine, 'unexpected ELF architecture')
        offset = struct.unpack_from('<Q', header, 32)[0]
        stride, count = struct.unpack_from('<HH', header, 54)
        check(stride == 56 and 1 <= count <= 128 and offset + count * stride <= agent.stat().st_size,
              'unexpected program headers')
        stream.seek(offset)
        types = [struct.unpack_from('<I', stream.read(stride))[0] for _ in range(count)]
        check(1 in types and 3 not in types, 'expected a static agent')


def payload(dest, agent, arch):
    dest.mkdir(mode=0o755)
    for src in [HERE/'install.sh', HERE/'preseed.cfg', HERE/'rbay.issue', HERE.parent/'rbayctl',
                HERE.parent/'rbay-agent.service', HERE.parent/'rbay-init.service',
                HERE.parent/'debian-update.sh']:
        check(src.is_file() and not src.is_symlink(), 'unexpected payload entry')
        shutil.copyfile(src, dest/src.name)
    shutil.copyfile(agent, dest/'rbay-agent')
    (dest/'architecture').write_text(arch+'\n')
    lines = [f'{checksum(f)}  {f.name}\n' for f in sorted(dest.iterdir())]
    (dest/'SHA256SUMS').write_text(''.join(lines))
    for f in dest.iterdir():
        f.chmod(0o644)


def menus(root, arch):
    path = '/install.amd' if arch == 'amd64' else '/install.a64'
    grub = root/'boot/grub/grub.cfg'
    text = grub.read_text()
    # Use a new leading entry. Leave Debian rescue options and signed binaries intact.
    first = text.index('menuentry ')
    entries = ''
    for suffix, subdir in [('', ''), (' (graphical)', 'gtk/')]:
        entries += f"""menuentry 'RBay OS Install{suffix}' {{
    linux {path}/vmlinuz {PRESEED} --- quiet
    initrd {path}/{subdir}initrd.gz
}}
"""
    stock = text[first:].replace("'Graphical install'", "'Debian only (graphical)'",1)
    stock = stock.replace("'Install'", "'Debian only (text)'",1)
    grub.write_text(text[:first]+'set default=0\nset timeout=-1\n'+entries+stock)
    if arch != 'amd64':
        return
    iso = root/'isolinux'
    menu = (iso/'menu.cfg').read_text()
    old = 'include gtk.cfg\ninclude txt.cfg'
    check(menu.count(old) == 1, 'ISOLINUX menu layout changed')
    menu = menu.replace(old, 'include txt.cfg\ninclude gtk.cfg')
    (iso/'menu.cfg').write_text(re.sub(r'(?m)^menu title .*$', 'menu title RBay OS 1.0.0 | Debian 13', menu, count=1))
    # Preserve manual access to speech synthesis without the stock timeout
    # starting a plain Debian install if the user steps away.
    speech = iso/'spkgtk.cfg'
    speech.write_text(speech.read_text().split('# timeout to speech-enabled install')[0] + 'timeout 0\n')
    gtk = iso/'gtk.cfg'
    gtk.write_text(gtk.read_text().replace('^Graphical install','Debian only (^graphical)').replace('default installgui\n','').replace('\tmenu default\n',''))
    txt = iso/'txt.cfg'
    txt.write_text(f"""label rbay
    menu label ^RBay OS Install
    menu default
    kernel {path}/vmlinuz
    append vga=788 initrd={path}/initrd.gz {PRESEED} --- quiet
label rbaygui
    menu label RBay OS Install (graphical)
    kernel {path}/vmlinuz
    append vga=788 initrd={path}/gtk/initrd.gz {PRESEED} --- quiet
""" + txt.read_text().replace("^Install","Debian only (^install)"))


def remaster(root, base, arch, agent, output):
    edits = ['boot/grub/grub.cfg']
    if arch == 'amd64':
        edits += ['isolinux/menu.cfg', 'isolinux/gtk.cfg', 'isolinux/txt.cfg', 'isolinux/spkgtk.cfg']
    manifest = root/'md5sum.txt'
    extract = ['xorriso', '-no_rc', '-abort_on', 'FAILURE', '-osirrox','on','-indev',base]
    for entry in [*edits, manifest.name]:
        target = root/entry
        target.parent.mkdir(parents=True,exist_ok=True)
        extract += ['-extract','/'+entry,target]
    subprocess.run(extract,check=True)
    for entry in [*edits, manifest.name]:
        (root/entry).chmod(0o644)
    payload(root/'rbay',agent,arch)
    menus(root,arch)
    # Debian's built-in media checker consumes md5sum.txt. Authentication above
    # uses the Debian signature and SHA-256, not this compatibility index.
    changed = {f'./{name}' for name in edits}
    lines = [line for line in manifest.read_text().splitlines() if line[34:] not in changed]
    for f in [*(root/e for e in edits), *sorted((root/'rbay').iterdir())]:
        lines.append(f"{checksum(f,'md5')}  ./{f.relative_to(root)}")
    manifest.write_text('\n'.join(lines)+'\n')
    image = root/'installer.iso'
    cmd = ['xorriso','-no_rc','-abort_on','FAILURE','-indev',base,'-outdev',image]
    for entry in [*edits, manifest.name, 'rbay']:
        cmd += ['-map',root/entry,'/'+entry]
    cmd += ['-uid','0','-gid','0','-boot_image','any','replay','-commit','-end']
    subprocess.run(cmd,check=True)
    subprocess.run([sys.executable, HERE/'verify-iso.py', arch, image],check=True)
    image.chmod(0o644)
    os.link(image,output)
    print(f'{checksum(output)}  {output.name}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('arch',choices=HASHES)
    parser.add_argument('base',type=Path)
    parser.add_argument('agent',type=Path)
    parser.add_argument('agent_sha256')
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    check(sys.platform=='linux' and os.geteuid()!=0,'use a non-root Linux build environment')
    out=args.output.absolute()
    check(out.suffix=='.iso' and not os.path.lexists(out),'use a new .iso output')
    verify_input(args.base,args.arch,args.agent,args.agent_sha256)
    with tempfile.TemporaryDirectory(dir=out.parent,prefix='.rbay-iso-') as work:
        remaster(Path(work),args.base.absolute(),args.arch,args.agent,out)


if __name__=='__main__':
    try:
        main()
    except (OSError,ValueError,subprocess.SubprocessError) as exc:
        sys.exit(f'ISO build stopped: {exc}')
