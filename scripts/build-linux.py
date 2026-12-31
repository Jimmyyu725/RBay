#!/usr/bin/env python3
"""Cross-build the static Linux agent without installing global Rust targets."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
CACHE = ROOT / "target/cross"


def rustc(*args):
    return subprocess.check_output(["rustc", *args], text=True, cwd=ROOT).strip()


def std_archive(component):
    url, digest = component["xz_url"], component["xz_hash"]
    if not url.startswith("https://static.rust-lang.org/dist/"):
        raise ValueError("Unexpected Rust distribution URL")
    path = CACHE / url.rsplit("/", 1)[-1]
    if not path.exists():
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            download = Path(tmp) / "download"
            cached = Path.home() / ".rustup/downloads" / digest
            if cached.is_file():
                shutil.copyfile(cached, download)
            else:
                subprocess.run([
                    "curl", "-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
                    "--retry", "1", "--max-time", "180", url, "-o", download,
                ], check=True)
            verify(download, digest)
            download.replace(path)
    verify(path, digest)
    return path


def verify(path, digest):
    with path.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != digest:
            raise ValueError(f"SHA-256 mismatch: {path.name}")


def sysroot_for(triple, component):
    archive = std_archive(component)
    sysroot = CACHE / component["xz_hash"]
    lib = sysroot / "lib/rustlib" / triple / "lib"
    marker = f"/rust-std-{triple}/lib/rustlib/{triple}/lib/"
    with tarfile.open(archive) as tar:
        for member in tar:
            if not member.isfile() or marker not in member.name:
                continue
            path = lib / member.name.split(marker, 1)[1]
            if not path.resolve().is_relative_to(lib.resolve()):
                raise ValueError("Invalid rust-std path")
            path.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(member) as source, path.open("wb") as target:
                shutil.copyfileobj(source, target)
    if not any(lib.glob("libstd-*.rlib")):
        raise ValueError(f"Missing rust-std for {triple}")
    return sysroot


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "target/linux")
    out = parser.parse_args().output.resolve()
    out.mkdir(exist_ok=True, parents=True)
    CACHE.mkdir(exist_ok=True, parents=True)
    rustlib = Path(rustc("--print", "sysroot")) / "lib/rustlib"
    host = next(s.split()[1] for s in rustc("-vV").splitlines() if s.startswith("host:"))
    linker = rustlib / host / "bin/rust-lld"
    manifest = tomllib.loads((rustlib / "multirust-channel-manifest.toml").read_text())
    for arch in ("x86_64", "aarch64"):
        triple = arch + "-unknown-linux-musl"
        component = manifest["pkg"]["rust-std"]["target"][triple]
        flags = [
            f"--sysroot={sysroot_for(triple, component)}",
            f"--remap-path-prefix={Path.home()}=/builder",
            f"--remap-path-prefix={ROOT}=/src/rbay",
            "-C", f"linker={linker}", "-C", "linker-flavor=ld.lld", "-C", "target-feature=+crt-static",
        ]
        target_dir = ROOT / "agent/target"
        subprocess.run([
            "cargo", "build", "--locked", "--release", "--manifest-path", "agent/Cargo.toml",
            "--target-dir", target_dir, "--target", triple,
        ], env={**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}, cwd=ROOT, check=True)
        binary = out / f"rbay-agent-linux-{arch}"
        shutil.copy2(target_dir / triple / "release/rbay-agent", binary)
        subprocess.run(["file", binary], check=True)


if __name__ == "__main__":
    main()
