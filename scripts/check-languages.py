"""Check translated guides, command examples, strings, and supported macOS locales."""
import json
from pathlib import Path
import plistlib
import re

ROOT = Path(__file__).resolve().parent.parent
LOCALES = ROOT / 'locales'


def unique(entries):
    table = dict(entries)
    assert len(table) == len(entries), 'Duplicate key in catalog'
    return table


def catalog(name):
    return json.loads((LOCALES / f'{name}.json').read_text(), object_pairs_hook=unique)


def main():
    tags = [code for code, _ in catalog('languages')]
    assert len(set(tags)) == len(tags)
    assert len({code.split('-')[0] for code in tags}) >= 12
    assert set(tags) == {p.stem for p in LOCALES.glob('*.json')} - {'languages'}
    metadata = plistlib.loads((ROOT/'assets/Info.plist').read_bytes())
    assert tags == metadata['CFBundleLocalizations']
    base = catalog('en')
    documents = [ROOT/'README.md' if tag == 'zh-Hans' else ROOT/f'docs/README.{tag}.md' for tag in tags]
    for tag, path in zip(tags, documents):
        text = path.read_text()
        links = re.findall(r'\]\(([^)]+)\)', text)
        resolved = {(path.parent / link).resolve() for link in links if '://' not in link}
        assert all(f.is_file() and f.is_relative_to(ROOT) for f in resolved), (tag, 'bad link')
        assert set(documents) - {path} <= resolved, (tag, 'missing README cross-link')
        for cmd in ['--lang','./scripts/build.sh','./scripts/try-local.sh','RBAY_TOKEN','RBAY_DOCKER','RBAY_MANAGE=containers','--rm','DOCKER_HOST','./scripts/check.sh','127.0.0.1:8791']:
            assert cmd in text, (tag, cmd)
        table = catalog(tag)
        assert table.keys() == base.keys(), tag
        for key, value in table.items():
            assert value.strip(), (tag, key)
            assert sorted(re.findall(r'\{\d+\}', value)) == sorted(re.findall(r'\{\d+\}', base[key])), (tag, key)
            if not tag.startswith('zh') and tag != 'ja':
                assert not re.search(r'[\u4e00-\u9fff]', value), (tag, key)
    print(f'{len(tags)} locales, {len(base)} keys per locale, {len(documents)} linked guides: OK')


if __name__ == '__main__':
    main()
