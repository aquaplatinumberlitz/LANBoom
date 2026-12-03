#!/usr/bin/env python3
"""Chuẩn hóa Wine 10.20 WoW64 đã pin và in recipe cho --linux-runtime."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tarfile
import tempfile

from player_package import digest, linux_exe, relative, wine_file_mode

WINE_VERSION = 'wine-10.20-amd64-wow64'
WINE_SHA256 = 'a162e73b1dfc3f5ce4c97f99b72c0ec8e53b6d26d025d52e17cd1172b3bb9606'
LOADERS = {'bin/wine', 'bin/wineserver'}


def stage(archive, output):
    output = Path(output).absolute()
    if output.exists() or output.is_symlink():
        raise FileExistsError('Thư mục Wine đã tồn tại')
    # Read the same open file when verifying the pin and extracting it.
    with Path(archive).open('rb') as source:
        if hashlib.file_digest(source, 'sha256').hexdigest() != WINE_SHA256:
            raise ValueError('Tarball Wine không khớp SHA-256 đã pin')
        source.seek(0)
        with tempfile.TemporaryDirectory(prefix='.wine-', dir=output.parent) as folder:
            runtime = Path(folder) / 'runtime'
            runtime.mkdir()
            files = {}
            with tarfile.open(fileobj=source, mode='r|xz') as tar:
                for member in tar:
                    root, _, name = relative(member.name).as_posix().partition('/')
                    if root != WINE_VERSION:
                        raise ValueError('Tarball Wine sai thư mục gốc')
                    if name not in LOADERS and not name.startswith(('lib/', 'share/wine/')):
                        continue
                    if member.isdir() and name not in LOADERS:
                        continue
                    if name in files or not member.isfile() or member.issparse():
                        raise ValueError(f'Tarball Wine cần file thường, không lặp: {name}')
                    path = runtime / name
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with tar.extractfile(member) as stream, path.open('xb') as dest:
                        shutil.copyfileobj(stream, dest)
                    path.chmod(wine_file_mode(path.relative_to(runtime), path, entry='bin/wine'))
                    files[name] = dict(path=str(output / name), bytes=path.stat().st_size,
                                       sha256=digest(path))
            if not LOADERS <= files.keys() or not any(name.startswith('lib/') for name in files):
                raise ValueError('Tarball Wine thiếu loader hoặc thư viện')
            if 'share/wine/wine.inf' not in files:
                raise ValueError('Tarball Wine thiếu wine.inf')
            for name in LOADERS:
                linux_exe(runtime / name)
            runtime.rename(output)
    return dict(entry='bin/wine', files=files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    try:
        recipe = stage(args.archive, args.output)
    except (OSError, ValueError, EOFError, tarfile.TarError) as error:
        parser.exit(1, f'Không thể chuẩn hóa Wine: {error}\n')
    print(json.dumps(recipe, sort_keys=True))


if __name__ == '__main__':
    main()
