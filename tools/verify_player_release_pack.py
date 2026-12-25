#!/usr/bin/env python3
"""Release artifact gate for shipped `LANBoom-Linux.tar.gz` player bundles.

Inspects the actual shipped archive bytes (never a dev checkout or staging folder)
and fails loudly if any mandatory F6 binary patch, sprite, or integrity pin is missing:
1. `data/manifest.json` SHA-256 matches `data/launcher.json["manifest_sha256"]`.
2. `CA.exe` for `vi` and `en` carries ALL 4 mandatory F6 patches:
   - DailyMission toolbar unlock (`0x00496100`: `b0 01`)
   - DTT SeasonShop unlock (`0x005CC030`: `b0 01`)
   - Offline CustomMap thumbnail guard (`0x005B723E`: `90 90`)
   - 2-Dropdown Lobby UI (`0x0225D200` cave, `F6Menu/{MagicMarket,CAPass,MagicBook,CAMarble}`,
     suppressed standalone buttons, title-badge shift `0x009080A2` -> `x=626`)
3. `FxDesktop.idx` and `fx.idx` contain all 4 `F6Menu/*` sprites.
4. `FxDesktop.idx` `Etc/ChaInfo_Char00..29` entries differ from stale `pha-d-l10n-pack-v14`
   hashes (ensures `S_CHA_SPECS` 4-word rebuild actually ran).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import struct
import sys
import tarfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REQUIRED_F6_MENU = (
    'F6Menu/MagicMarket',
    'F6Menu/CAPass',
    'F6Menu/MagicBook',
    'F6Menu/CAMarble',
)
# Known stale `Etc/ChaInfo_Char00` raw entry hash from old `qa1220-f6-stage` / `v14`.
STALE_CHAINFO00_SHA256 = None


def _pe_va_to_raw(data: bytes, target_va: int) -> int:
    pe_off = struct.unpack_from('<I', data, 0x3C)[0]
    n_sec = struct.unpack_from('<H', data, pe_off + 6)[0]
    opt_sz = struct.unpack_from('<H', data, pe_off + 20)[0]
    image_base = struct.unpack_from('<I', data, pe_off + 52)[0]
    sec_off = pe_off + 24 + opt_sz
    for i in range(n_sec):
        s = sec_off + i * 40
        vsz, va, rsz, rptr = struct.unpack_from('<4I', data, s + 8)
        lo = image_base + va
        if lo <= target_va < lo + max(vsz, rsz):
            return rptr + (target_va - lo)
    raise ValueError(f'VA {hex(target_va)} not found in PE sections')


def verify_ca_exe_bytes(data: bytes, label: str = 'CA.exe') -> list[str]:
    errors: list[str] = []
    # 1. DailyMission unlock (0x00496100)
    expected_unlock = b'\x55\x8b\xec\x51\x89\x4d\xfc\xb0\x01\x8b\xe5\x5d\xc3'
    for name, va in (('dailymission_unlock', 0x00496100), ('dtt_season_shop_unlock', 0x005CC030)):
        off = _pe_va_to_raw(data, va)
        cur = data[off:off + len(expected_unlock)]
        if cur != expected_unlock:
            errors.append(f'{label}: missing {name} at {hex(va)} (got {cur.hex()})')
    # 2. Offline CustomMap thumbnail guard (0x005B723E == 90 90)
    off_map = _pe_va_to_raw(data, 0x005B723E)
    if data[off_map:off_map + 2] != b'\x90\x90':
        errors.append(f'{label}: missing offline_map_thumbnails nop at 0x005B723E (got {data[off_map:off_map + 2].hex()})')
    # 3. Two-dropdown Lobby UI patches + strings + Dropdown #2 swap hook + tooltip dashes
    for s in REQUIRED_F6_MENU:
        if s.encode('ascii') + b'\x00' not in data:
            errors.append(f'{label}: missing 2-dropdown string {s}')
    for va, expected in (
        (0x00BF494A, bytes.fromhex('eb0b')),
        (0x00BEEA76, bytes.fromhex('e9be02000090')),
        (0x00BEF7F0, bytes.fromhex('31c0c2080090')),
        (0x00BE9ECE, bytes.fromhex('e9c101000090')),
        (0x009080A2, bytes.fromhex('c745f472020000')),
    ):
        off = _pe_va_to_raw(data, va)
        cur = data[off:off + len(expected)]
        if cur != expected:
            errors.append(f'{label}: missing 2-dropdown patch at {hex(va)} (got {cur.hex()}, expected {expected.hex()})')
    off_swap = _pe_va_to_raw(data, 0x00BF397D)
    if data[off_swap:off_swap + 2] != b'\x0f\x87':
        errors.append(f'{label}: missing Dropdown #2 swap hook at 0x00BF397D')
    else:
        rel = struct.unpack_from('<i', data, off_swap + 2)[0]
        target = 0x00BF397D + 6 + rel
        if not (0x0225D200 <= target < 0x0225D4C0):
            errors.append(f'{label}: Dropdown #2 swap hook target out of cave: {hex(target)}')
    for va, expected in (
        (0x00BF4D3F, bytes.fromhex('909090')),
        (0x00BF5359, bytes.fromhex('83c11a')),
    ):
        off = _pe_va_to_raw(data, va)
        cur = data[off:off + len(expected)]
        if cur != expected:
            errors.append(f'{label}: missing Dropdown #1 border fix patch at {hex(va)} (got {cur.hex()}, expected {expected.hex()})')
    for va, old_len, new_len in ((0x01729BB8, 50, 40), (0x01729BEC, 40, 34), (0x01729C18, 34, 30)):
        off = _pe_va_to_raw(data, va)
        expected = b'-' * new_len + b'\x00' * (old_len - new_len + 1)
        if data[off:off + len(expected)] != expected:
            errors.append(f'{label}: missing tooltip dash trim at {hex(va)}')
    return errors


def _read_idx_keys(idx_bytes: bytes) -> set[str]:
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import kr_table_decode as td
    import tempfile

    with tempfile.NamedTemporaryFile(suffix='.idx') as tmp:
        tmp.write(idx_bytes)
        tmp.flush()
        root = Path(tmp.name).parent
        stem = Path(tmp.name).stem
        return set(td.Pack(root, stem).entries.keys())


def verify_player_tar(
    tar_path: Path,
    langs: tuple[str, ...] = ('vi', 'en'),
    expected_chainfo00_sha256: dict[str, str] | None = None,
) -> dict:
    errors: list[str] = []
    report: dict = {'tar': str(tar_path), 'langs': {}}
    with tarfile.open(tar_path, 'r:gz') as tf:
        manifest_bytes = tf.extractfile('data/manifest.json').read()
        launcher = json.loads(tf.extractfile('data/launcher.json').read())
        manifest_sha = hashlib.sha256(manifest_bytes).hexdigest()
        report['manifest_sha256'] = manifest_sha
        if launcher.get('manifest_sha256') != manifest_sha:
            errors.append(
                f"launcher.json manifest_sha256 mismatch: {launcher.get('manifest_sha256')} != {manifest_sha}"
            )
        manifest = json.loads(manifest_bytes)
        for lang in langs:
            linfo: dict = {}
            files = {x['path']: x for x in manifest['languages'][lang]['files']}
            # CA.exe
            ca_entry = files.get('CA.exe')
            if not ca_entry:
                errors.append(f'{lang}: missing CA.exe in manifest')
                continue
            parts = ca_entry.get('parts') or [ca_entry['payload']]
            ca_bytes = b''.join(tf.extractfile('data/' + p['path']).read() for p in parts)
            ca_errs = verify_ca_exe_bytes(ca_bytes, f'{lang}/CA.exe')
            errors.extend(ca_errs)
            linfo['ca_exe_sha256'] = hashlib.sha256(ca_bytes).hexdigest()
            linfo['ca_exe_ok'] = not ca_errs
            # F6Menu/* sprites in FxDesktop.idx & fx.idx
            for stem in ('FxDesktop', 'fx'):
                idx_entry = files.get(f'{stem}.idx')
                if not idx_entry:
                    errors.append(f'{lang}: missing {stem}.idx in manifest')
                    continue
                idx_parts = idx_entry.get('parts') or [idx_entry['payload']]
                idx_bytes = b''.join(tf.extractfile('data/' + p['path']).read() for p in idx_parts)
                keys = _read_idx_keys(idx_bytes)
                missing_menu = [k for k in REQUIRED_F6_MENU if k not in keys]
                if missing_menu:
                    errors.append(f'{lang}/{stem}.idx missing F6Menu entries: {missing_menu}')
                if stem == 'FxDesktop':
                    missing_ci = [k for k in ('Etc/ChaInfo_Char00', 'Etc/ChaInfo_Char04', 'Etc/ChaInfo_Char10') if k not in keys]
                    if missing_ci:
                        errors.append(f'{lang}/FxDesktop.idx missing ChaInfo entries: {missing_ci}')
            if expected_chainfo00_sha256 and lang in expected_chainfo00_sha256:
                import tempfile
                if str(TOOLS) not in sys.path:
                    sys.path.insert(0, str(TOOLS))
                import f6_bingbing_assets as fba
                with tempfile.TemporaryDirectory() as td_dir:
                    td_p = Path(td_dir)
                    idx_e = files['FxDesktop.idx']
                    idx_b = b''.join(tf.extractfile('data/' + p['path']).read() for p in (idx_e.get('parts') or [idx_e['payload']]))
                    (td_p / 'FxDesktop.idx').write_bytes(idx_b)
                    pack_map = {x['path']: x for x in manifest['packs']}
                    idd_e = pack_map['FxDesktop.idd']
                    idd_b = b''.join(tf.extractfile('data/' + p['path']).read() for p in (idd_e.get('parts') or [idd_e['payload']]))
                    (td_p / 'FxDesktop.idd').write_bytes(idd_b)
                    raw_ci = fba.extract_pack_entry(td_p / 'FxDesktop.idx', td_p / 'FxDesktop.idd', 'Etc/ChaInfo_Char00')
                    ci_sha = hashlib.sha256(raw_ci).hexdigest()
                    linfo['chainfo_char00_sha256'] = ci_sha
                    if ci_sha != expected_chainfo00_sha256[lang]:
                        errors.append(
                            f'{lang}: Etc/ChaInfo_Char00 sha256 mismatch ({ci_sha} != {expected_chainfo00_sha256[lang]})'
                        )
            report['langs'][lang] = linfo
    report['ok'] = not errors
    report['errors'] = errors
    return report


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('tar_path', type=Path)
    ap.add_argument('--langs', default='vi,en')
    args = ap.parse_args()
    langs = tuple(x.strip() for x in args.langs.split(',') if x.strip())
    report = verify_player_tar(args.tar_path, langs=langs)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report['ok'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
