"""Portable Roost distribution. With --linux, cross-build both static Linux targets."""
import argparse
import gzip
import hashlib
import io
import os
from pathlib import Path
import struct
import subprocess
import sys
import tarfile
import tempfile
import zipfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
OUT = HERE.parent / 'target' / 'portable'
MAC = 'aarch64-apple-darwin'
LINUX = {'x86_64': 62, 'aarch64': 183}  # ELF e_machine


def compile_pair(target):
    # Override qat's target-cpu=native, including for path dependencies.
    flags = ['-Ctarget-cpu=apple-m1'] if target == MAC else [
        '-Clinker=rust-lld', '-Clink-self-contained=yes']
    flags += [f'--remap-path-prefix={Path.home()}=home', f'--remap-path-prefix={ROOT}=qat']
    env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS='\x1f'.join(flags))
    if target == MAC:
        env['MACOSX_DEPLOYMENT_TARGET'] = '11.0'
    for project, package, binary in [('roost', 'roost', 'roost'),
                                     ('touchstone', 'touchstone-tools', 'longhand')]:
        subprocess.run(['cargo', 'build', '--locked', '--offline', '--release',
                        '--target', target, '--target-dir', OUT, '-p', package, '--bin', binary],
                       env=env, cwd=ROOT / project, check=True)
    return OUT / target / 'release'


def read(source):
    if source.is_symlink():
        raise SystemExit(f'Refusing symlink: {source}')
    data = source.read_bytes()
    if any(s in data for s in (b'/Users/', b'/home/', os.fsencode(ROOT), os.fsencode(Path.home()))):
        raise SystemExit(f'Local path in {source.name}')
    return data


def linux_binary(path, machine):
    # Check the bytes we ship without requiring host readelf or running foreign code.
    data = read(path)
    if data[:6] != b'\x7fELF\x02\x01' or struct.unpack_from('<H', data, 18)[0] != machine:
        raise SystemExit(f'Wrong ELF target: {path}')
    offset, = struct.unpack_from('<Q', data, 32)
    size, count = struct.unpack_from('<HH', data, 54)
    for index in range(count):
        kind, _, start, _, _, length = struct.unpack_from('<IIQQQQ', data, offset + size * index)
        if kind == 3:  # PT_INTERP
            raise SystemExit(f'Needs a dynamic loader: {path}')
        if kind == 2:  # PT_DYNAMIC: static PIE can have relocations, but not DT_NEEDED.
            for tag, _ in struct.iter_unpack('<QQ', data[start:start + length]):
                if tag == 1:
                    raise SystemExit(f'Needs a shared library: {path}')
    return data


def linux_files():
    yield 'try-roost', read(HERE / 'try-roost')
    yield 'bin/trial.sh', read(HERE / 'trial.sh')
    yield 'README.txt', read(HERE / 'Linux.txt')
    yield 'bin/offline', read(HERE / 'offline')
    yield 'bin/copy', read(HERE / 'copy')
    for arch, machine in LINUX.items():
        release = compile_pair(f'{arch}-unknown-linux-musl')
        yield f'bin/{arch}/roost', linux_binary(release / 'roost', machine)
        yield f'bin/{arch}/roost-longhand', linux_binary(release / 'longhand', machine)


def linux_archive(tmp):
    # Explicit members only. No build paths, owner names, xattrs or local timestamps.
    with tmp.open('wb') as out, gzip.GzipFile(filename='', mode='wb', fileobj=out, mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode='w') as archive:
            for name, data in linux_files():
                entry = tarfile.TarInfo('Roost-Linux/' + name)
                entry.mode = 0o644 if name.endswith(('.txt', '.sh')) else 0o755
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))


def mac_archive(tmp):
    release = compile_pair(MAC)
    for binary in [release / 'roost', release / 'longhand']:
        subprocess.run(['codesign', '--verify', str(binary)], check=True)
        libs = subprocess.check_output(['otool', '-L', str(binary)], text=True).splitlines()[1:]
        if not libs or any(not line.strip().startswith(('/usr/lib/', '/System/Library/')) for line in libs):
            raise SystemExit(f'Non-system dependency: {libs}')
    members = {'bin/roost': release / 'roost', 'bin/roost-longhand': release / 'longhand',
               'bin/trial.sh': HERE / 'trial.sh', 'bin/offline': HERE / 'offline',
               'Try Roost.command': HERE / 'Try Roost.command',
               'Read me.txt': HERE / 'Read me.txt'}
    with zipfile.ZipFile(tmp, 'w') as archive:
        for name, source in members.items():
            entry = zipfile.ZipInfo('Roost/' + name)
            entry.create_system = 3
            entry.external_attr = (0o100644 if name.endswith(('.txt', '.sh')) else 0o100755) << 16
            archive.writestr(entry, read(source), compress_type=zipfile.ZIP_DEFLATED)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--linux', action='store_true', help='package x86-64 and ARM64 Linux')
    linux = parser.parse_args().linux or sys.platform == 'linux'
    if not linux and sys.platform != 'darwin':
        parser.error('Build on macOS or use --linux.')
    OUT.mkdir(parents=True, exist_ok=True)
    output = OUT / ('Roost-Linux.tar.gz' if linux else 'Roost-Mac-arm64.zip')
    with tempfile.TemporaryDirectory(dir=OUT) as directory:
        tmp = Path(directory) / output.name
        (linux_archive if linux else mac_archive)(tmp)
        tmp.replace(output)
    print(hashlib.sha256(output.read_bytes()).hexdigest(), output)
