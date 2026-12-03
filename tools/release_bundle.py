"""Kiểm và gom ba archive phát hành cuối LANBoom/BoomServer vào một thư mục phát hành."""
import argparse
import gzip
import json
import ntpath
from pathlib import Path, PureWindowsPath
import re
import shutil
import stat
import tarfile
import tempfile
import zipfile
import zlib

from player_package import ROOT, digest, preflight, relative, windows_gui_exe
from rust_package_runtime import verify as verify_service

SCHEMA = 'kre-release-bundle-v2'
MANIFEST = 'release-manifest.json'
SUMS = 'SHA256SUMS.txt'
ARTIFACTS = {
    'win_setup': ('LANBoom-Windows-Setup.zip', 'windows', 'player-server-setup'),
    'linux_player': ('LANBoom-Linux.tar.gz', 'linux', 'player'),
    'server_linux': ('BoomServer-Linux.tar.gz', 'linux', 'server'),
}
WINDOWS_TARGET = 'x86_64-pc-windows-gnu'
LINUX_TARGETS = {'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'}
is_windows_reserved = getattr(ntpath, 'isreserved', lambda name: PureWindowsPath(name).is_reserved())


def extract_archive(archive, target, *, windows):
    """Extract regular files and directories, rejecting aliases, links and escapes."""
    target.mkdir()
    members, spelling = set(), {}

    def destination(name):
        path = relative(name)
        if path in members:
            raise ValueError('Archive lặp đường dẫn')
        members.add(path)
        if windows:
            for item in (path, *path.parents):
                key = item.as_posix().casefold()
                if spelling.setdefault(key, item) != item:
                    raise ValueError('Archive có tên trùng trên Windows')
            if any(part.endswith((' ', '.')) or any(c in part for c in '<>"|?*')
                   or any(ord(c) < 32 for c in part) or is_windows_reserved(part) for part in path.parts):
                raise ValueError('Archive có tên file không hợp lệ trên Windows')
        return target / path

    if windows:
        with zipfile.ZipFile(archive) as zipped:
            for member in zipped.infolist():
                is_dir = member.is_dir()
                mode = stat.S_IFMT(member.external_attr >> 16)
                if mode not in (0, stat.S_IFDIR if is_dir else stat.S_IFREG):
                    raise ValueError('ZIP chỉ cho phép file thường và thư mục')
                if member.orig_filename != member.filename:
                    raise ValueError('Tên file ZIP không hợp lệ')
                path = destination(member.filename.removesuffix('/') if is_dir else member.filename)
                if is_dir:
                    if member.file_size != 0:
                        raise ValueError('Thư mục ZIP không được chứa dữ liệu')
                    path.mkdir(parents=True, exist_ok=True)
                else:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with zipped.open(member) as source, path.open('xb') as output:
                        shutil.copyfileobj(source, output)
    else:
        with gzip.open(archive) as compressed, tarfile.open(fileobj=compressed, mode='r|') as tar:
            for member in tar:
                path = destination(member.name)
                if member.isdir():
                    path.mkdir(parents=True, exist_ok=True)
                elif member.isfile() and not member.issparse() and not member.mode & ~0o777:
                    path.parent.mkdir(parents=True, exist_ok=True)
                    with tar.extractfile(member) as source, path.open('xb') as output:
                        shutil.copyfileobj(source, output)
                    path.chmod(member.mode)
                else:
                    raise ValueError('Tar chỉ cho phép file thường và thư mục')
            # Tar stops at its end marker; read through the gzip checksum too.
            while compressed.read(1024 * 1024):
                pass


def _verify_archive(archive, kind):
    _, platform, role = ARTIFACTS[kind]
    windows = platform == 'windows'
    with tempfile.TemporaryDirectory(prefix='kre-release-') as temp:
        root = Path(temp) / 'Thư mục LANBoom Tiếng Việt'
        extract_archive(archive, root, windows=windows)
        if role == 'server':
            # Both the old staging-name wrapper and the new BoomServer wrapper work.
            if not (root / 'manifest.json').is_file():
                children = list(root.iterdir())
                if len(children) != 1 or not children[0].is_dir():
                    raise ValueError('Archive BoomServer thiếu thư mục gói')
                root = children[0]
            expected = (root / 'manifest.sha256').read_text(encoding='ascii').strip()
            manifest = verify_service(root, expected, check_modes=not windows)
            targets = {WINDOWS_TARGET} if windows else LINUX_TARGETS
            entry = 'BoomServer.exe' if windows else 'bin/boom-server'
            if (manifest.get('target') not in targets or manifest.get('self_host') is not True
                    or not (root / entry).is_file()):
                raise ValueError('Archive BoomServer sai nền tảng hoặc thiếu chương trình S1')
        elif kind == 'win_setup':
            if {path.name for path in root.iterdir()} != {'LANBoom-Setup.exe', 'LANBoom', 'BoomServer'}:
                raise ValueError('Archive Setup có layout không hợp lệ')
            windows_gui_exe(root / 'LANBoom-Setup.exe')
            client_root = root / 'LANBoom'
            if not (client_root / 'LANBoom.exe').is_file():
                raise ValueError('Archive LANBoom sai nền tảng hoặc thiếu launcher')
            preflight(client_root)
            server_root = root / 'BoomServer'
            if not (server_root / 'manifest.sha256').is_file() or not (server_root / 'BoomServer.exe').is_file():
                raise ValueError('Archive BoomServer kèm Setup thiếu manifest hoặc BoomServer.exe')
            expected = (server_root / 'manifest.sha256').read_text(encoding='ascii').strip()
            manifest = verify_service(server_root, expected, check_modes=False)
            if manifest.get('target') != WINDOWS_TARGET or manifest.get('self_host') is not True:
                raise ValueError('Gói BoomServer kèm Setup sai target Windows hoặc thiếu self_host')
        else:
            if not (root / 'LANBoom').is_file():
                raise ValueError('Archive LANBoom sai nền tảng hoặc thiếu launcher')
            preflight(root)
            for asset in ('data/icon.svg', 'data/icon-256.png', 'data/LANBoom.desktop.template'):
                if not (root / asset).is_file():
                    raise ValueError(f'Archive Linux thiếu {asset}')
            desktop = (root / 'data/LANBoom.desktop.template').read_text(encoding='utf-8')
            if 'Icon=' not in desktop:
                raise ValueError('LANBoom.desktop.template thiếu trường Icon=')


def _version(value):
    if not isinstance(value, str) or not value or value.strip() != value or not value.isprintable():
        raise ValueError('Phiên bản release không hợp lệ')
    return value


def _sums(rows):
    return ''.join(f"{row['sha256']}  {row['filename']}\n" for row in rows).encode('ascii')


def build_bundle(inputs, out_dir, version):
    version = _version(version)
    if set(inputs) != set(ARTIFACTS):
        raise ValueError('Cần đủ 3 archive cho bản phát hành')
    out_dir = Path(out_dir)
    if out_dir.exists() or out_dir.is_symlink():
        raise FileExistsError('Thư mục release đã tồn tại')
    out_dir.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.kre-release-', dir=out_dir.parent) as temp:
        stage = Path(temp) / 'release'
        stage.mkdir()
        rows = []
        for kind, (name, platform, role) in ARTIFACTS.items():
            source = Path(inputs[kind])
            if not source.is_file():
                raise ValueError(f'Thiếu archive: {name}')
            path = stage / name
            shutil.copyfile(source, path)
            _verify_archive(path, kind)
            rows.append(dict(filename=name, platform=platform, role=role,
                             bytes=path.stat().st_size, sha256=digest(path)))
        manifest = dict(schema=SCHEMA, version=version, artifacts=rows)
        (stage / MANIFEST).write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        (stage / SUMS).write_bytes(_sums(rows))
        stage.rename(out_dir)
    return manifest


def verify_dir(directory):
    root = Path(directory)
    metadata = {name: (platform, role) for name, platform, role in ARTIFACTS.values()}
    paths = {path.name: path for path in root.iterdir()}
    if paths.keys() != {*metadata, MANIFEST, SUMS} or any(
            path.is_symlink() or not path.is_file() for path in paths.values()):
        raise ValueError('Thư mục release thiếu hoặc có file ngoài manifest')
    manifest = json.loads(paths[MANIFEST].read_text(encoding='utf-8'))
    if not isinstance(manifest, dict) or manifest.get('schema') != SCHEMA:
        raise ValueError('Schema release không hợp lệ')
    _version(manifest.get('version'))
    rows = manifest.get('artifacts')
    if not isinstance(rows, list) or len(rows) != len(metadata):
        raise ValueError('Manifest release thiếu artifact')
    for row in rows:
        if not isinstance(row, dict) or row.keys() != {'filename', 'platform', 'role', 'bytes', 'sha256'}:
            raise ValueError('Manifest release có artifact không hợp lệ')
        name = row['filename']
        if (not isinstance(name, str) or metadata.pop(name, None) != (row['platform'], row['role'])
                or type(row['bytes']) is not int or not isinstance(row['sha256'], str)
                or not re.fullmatch(r'[0-9a-f]{64}', row['sha256'])):
            raise ValueError('Manifest release có artifact không hợp lệ hoặc bị lặp')
        path = paths[name]
        if path.stat().st_size != row['bytes'] or digest(path) != row['sha256']:
            raise ValueError(f'Artifact không khớp manifest: {name}')
    if paths[SUMS].read_bytes() != _sums(rows):
        raise ValueError('SHA256SUMS.txt không khớp manifest release')
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for kind in ARTIFACTS:
        parser.add_argument('--' + kind.replace('_', '-'), type=Path)
    parser.add_argument('--out-dir', type=Path)
    parser.add_argument('--version')
    parser.add_argument('--verify-dir', type=Path)
    args = parser.parse_args()
    inputs = {kind: getattr(args, kind) for kind in ARTIFACTS}
    try:
        if args.verify_dir is not None:
            if any(p is not None for p in inputs.values()) or args.out_dir is not None or args.version is not None:
                parser.error('--verify-dir không dùng chung với tham số đóng gói')
            manifest = verify_dir(args.verify_dir)
        else:
            if args.out_dir is None or args.version is None or any(p is None for p in inputs.values()):
                parser.error('Cần đủ năm archive, --out-dir và --version')
            local = (ROOT / 'local').resolve()
            inputs = {kind: path.resolve() for kind, path in inputs.items()}
            out_dir = args.out_dir.resolve()
            if any(path == local or not path.is_relative_to(local) for path in (*inputs.values(), out_dir)):
                parser.error('Archive và thư mục release phải nằm trong local/')
            manifest = build_bundle(inputs, out_dir, args.version)
    except (OSError, ValueError, KeyError, TypeError, EOFError, RuntimeError,
            tarfile.TarError, zipfile.BadZipFile, zlib.error) as error:
        parser.exit(1, f'Không thể kiểm hoặc gom release: {error}\n')
    print(json.dumps(manifest, ensure_ascii=False))


if __name__ == '__main__':
    main()
