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
                                     ('LICENSE',Path('LICENSE').read_bytes(),0o644),
                                     ('README.md',Path('agent/README.md').read_bytes(),0o644),
                                     ('THIRD-PARTY.txt',docs,0o644)]:
                info=tarfile.TarInfo(f'rbay-agent-{VERSION}/'+name)
                info.size=len(data)
                info.mode=mode
                tar.addfile(info,io.BytesIO(portable(data)))
        files.append(dest)
    checksum=''.join(f'{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n' for f in files)
    (OUT/'SHA256SUMS').write_text(checksum)
    print(checksum,end='')


if __name__=='__main__':
    main()
