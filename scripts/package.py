"""Make local release archives from a clean checkout and prebuilt artifacts."""
from __future__ import annotations
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import tarfile
import zipfile
import io
import tomllib

os.chdir(Path(__file__).resolve().parent.parent)
VERSION = tomllib.loads(Path('Cargo.toml').read_text())['package']['version']
NAME = f'RBay-{VERSION}'
OUT = Path(os.environ.get('RBAY_DIST') or 'dist')
OS_FILES = [Path('os') / name for name in (
    'README.md', 'IMAGE.md', 'INSTALL.md', 'MAC-SEED.md', 'UPDATES.md', 'RECOVERY.md',
    'rbayctl', 'rbay-init.service', 'rbay-agent.service', 'build-image.sh', 'make-seed.sh',
    'make-seed-mac.sh', 'debian-update.sh', 'vm-recovery.sh', 'test-rbayctl.py',
    'iso/README.md', 'iso/build-iso.py', 'iso/verify-iso.py', 'iso/preseed.cfg',
    'iso/install.sh', 'iso/rbay.issue', 'iso/test-iso.py', 'iso/test-boot-menu.py',
    'iso/test-install.sh',
    'test-image.py', 'test-seed-mac.sh', 'test-recovery.py', 'test-boot.sh', 'test-guest.py',
)]


def run(*args: str) -> bytes:
    return subprocess.check_output(args)


def notices(target: str, manifests: list[str]) -> bytes:
    """Preserve upstream license and notice files without including local build paths."""
    packages = {}
    for manifest in manifests:
        result = run('cargo', 'metadata', '--manifest-path', manifest, '--offline',
                     '--locked', '--format-version', '1', '--filter-platform', target)
        for pkg in json.loads(result)['packages']:
            if pkg['source']:
                packages[pkg['name'],pkg['version']] = pkg
    texts: dict[str, int] = {}
    out = ['Third-party software notices', '', 'Includes dependencies used at build time.', '']
    for (name, ver), pkg in sorted(packages.items()):
        out.extend([f"{name} {ver} | {pkg['license'] or 'see upstream license'}",
                    f'https://crates.io/crates/{name}/{ver}', '; '.join(pkg['authors'])])
        root = Path(pkg['manifest_path']).parent
        files = [f for f in sorted(root.iterdir()) if f.is_file() and
                 f.name.lower().startswith(('license','licence','copyright','copying','notice'))]
        if not files and 'MIT' in (pkg['license'] or ''):
            # Some workspace-published crates omit the root license file.
            files = [Path('LICENSE')]
        for f in files:
            data = f.read_text(errors='replace').strip()
            if f == Path('LICENSE'):
                data = data.split('Permission is hereby granted',1)[1]
                data = 'MIT License\n\nPermission is hereby granted'+data
            identifier = texts.setdefault(data, len(texts)+1)
            out.append(f'{f.name} — [{identifier}]')
        out.append('')
    for data, index in texts.items():
        out += [f'[{index}]', data, '']
    return '\n'.join(out).encode()


def portable(data: bytes) -> bytes:
    home = os.fsencode(Path.home())
    if len(home)>1 and home in data:
        raise ValueError('Local home path embedded in artifact; rebuild with scripts/build*.sh')
    return data


def main() -> None:
    if run('git','status','--porcelain').strip():
        raise SystemExit('Commit or isolate outstanding changes before packaging.')
    OUT.mkdir(parents=True, exist_ok=True)
    files=[]
    src=OUT/f'{NAME}-source.zip'
    subprocess.run(['git','archive','--format=zip','--prefix',f'rbay-{VERSION}/',
                    '--output',str(src),'HEAD'],check=True)
    files.append(src)
    toolkit=OUT/f'RBay-OS-{VERSION}-tools.zip'
    with zipfile.ZipFile(toolkit,'w',zipfile.ZIP_DEFLATED) as z:
        for tool in [*OS_FILES, Path('LICENSE')]:
            if tool.is_symlink() or not tool.is_file():
                raise ValueError(f'Expected a regular file: {tool}')
            rel=tool.relative_to('os') if tool.parent!=Path('.') else tool
            data=portable(tool.read_bytes())
            if rel.as_posix()=='iso/README.md':
                # The standalone tools ZIP has a different document root.
                data=data.replace(b'../../agent/README.md',b'../AGENT.md')
                z.writestr(f'RBay-OS-{VERSION}-tools/AGENT.md',portable(Path('agent/README.md').read_bytes()))
                z.writestr(f'RBay-OS-{VERSION}-tools/{rel}',data)
            else:
                z.write(tool,f'RBay-OS-{VERSION}-tools/{rel}')
    files.append(toolkit)
    app=OUT/'RBay.app'
    agent=OUT/'rbay-agent'
    if app.exists() and agent.exists() and platform.system()=='Darwin':
        subprocess.run(['codesign','--verify','--strict',str(app)], check=True)
        triple=next(line[6:] for line in run('rustc','-vV').decode().splitlines() if line.startswith('host: '))
        dest=OUT/f'{NAME}-macos-{platform.machine()}.zip'
        root=NAME+'/'
        with zipfile.ZipFile(dest,'w',zipfile.ZIP_DEFLATED) as z:
            for path in [*sorted(app.rglob('*')),agent]:
                if path.is_symlink():
                    raise ValueError('Unexpected symlink in bundle')
                if path.is_file() and path.name!='.DS_Store':
                    portable(path.read_bytes())
                    z.write(path,root+str(path.relative_to(OUT)))
            z.write('LICENSE',root+'LICENSE')
            z.write('scripts/try-console.sh',root+'RBay Console.command')
            for tool in OS_FILES:
                z.write(tool,root+tool.as_posix())
            for guide in [Path('README.md'), *sorted(Path('docs').glob('README.*.md')),
                          Path('agent/README.md'), Path('assets/mark.svg')]:
                data=guide.read_bytes()
                if guide.suffix=='.md':
                    # The source model isn't in the binary archive. Keep a plain source reference.
                    data=re.sub(rb'\[([^\]]+)\]\((?:\.\./)?src/model\.rs\)', rb'\1 (`src/model.rs`)', data)
                z.writestr(root+guide.as_posix(),portable(data))
            z.writestr(root+'THIRD-PARTY.txt',portable(notices(triple,['Cargo.toml','agent/Cargo.toml'])))
        files.append(dest)
    for arch in ('x86_64','aarch64'):
        binary=OUT/f'rbay-agent-linux-{arch}'
        if not binary.exists():
            continue
        dest=OUT/f'rbay-agent-{VERSION}-linux-{arch}.tar.gz'
        docs=notices(f'{arch}-unknown-linux-musl',['agent/Cargo.toml'])
        with tarfile.open(dest,'w:gz') as tar:
            for name, data, mode in [('rbay-agent',binary.read_bytes(),0o755),
                                     ('rbay-agent.sha256',(hashlib.sha256(binary.read_bytes()).hexdigest()+'  rbay-agent\n').encode(),0o644),
                                     *((p.as_posix(),p.read_bytes().replace(b'../../agent/README.md',b'../../README.md')
                                        if p.as_posix()=='os/iso/README.md' else p.read_bytes(),
                                        0o755 if os.access(p,os.X_OK) else 0o644) for p in OS_FILES),
                                     ('LICENSE',Path('LICENSE').read_bytes(),0o644),
                                     ('README.md',Path('agent/README.md').read_bytes(),0o644),
                                     ('THIRD-PARTY.txt',docs,0o644)]:
                info=tarfile.TarInfo(f'rbay-agent-{VERSION}/'+name)
                info.size=len(data)
                info.mode=mode
                tar.addfile(info,io.BytesIO(portable(data)))
        files.append(dest)
    # Only include an explicit, externally verified pair of unbooted images,
    # never any instance, seed, snapshot, SSH key or other file in the output directory.
    if os.environ.get('RBAY_OS_IMAGES') == '1':
        for arch in ('arm64','amd64'):
            disk=OUT/f'RBay-OS-{VERSION}-{arch}.qcow2'
            if disk.is_symlink() or not disk.is_file():
                raise ValueError(f'Expected standalone disk: {disk.name}')
            with disk.open('rb') as stream:
                signature=hashlib.file_digest(stream,'sha256').hexdigest()
            if signature!=os.environ.get('RBAY_IMAGE_'+arch.upper()+'_SHA256'):
                raise ValueError(f'Unverified image: {disk.name}')
            files.append(disk)
    checksum=''
    for path in files:
        with path.open('rb') as f:
            checksum+=f"{hashlib.file_digest(f,'sha256').hexdigest()}  {path.name}\n"
    (OUT/'SHA256SUMS').write_text(checksum)
    print(checksum,end='')


if __name__=='__main__':
    main()
