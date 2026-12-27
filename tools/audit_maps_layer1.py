#!/usr/bin/env python3
"""Layer-1 Static Map & Tile Audit across all 373 full-game maps.

Checks:
  1. Every object sitting on a terrain.kinds == 0 (Empty) cell whose KR ObjectTable
     movement masks (d6/d7) block movement (e.g. Camp barbed-wire Line01..04,
     RetroCamp PoliceLine01..04, ArmyTent/Tent*, BombProof_*, Shower03, IceHouse,
     Building corners) — exact root cause of bots walking through fences!
  2. Hidden items placed on non-SoftBox cells, or out-of-bounds spawns/items.
  3. Emits a compact JSON report with exact (map -> blocked_cells) for verification.
"""
import argparse, json, sys
from collections import Counter, defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, '/home/admin/boom/repos/boom-re/tools')
sys.path.insert(0, str(REPO / 'tools'))
import export_map_profile as emp

KR_ROOT = Path('/home/admin/boom/clients/kr-00967')
PACK_DIR = REPO / 'server/pack-data/full-game'
PASS_ALL = 0x01010101


def audit(out_json: Path | None = None) -> dict:
    names, data = emp.load_tile_table(emp.Pack(KR_ROOT, 'fx'))
    blocked_maps: dict[str, dict] = {}
    issue_counts: Counter = Counter()
    obj_summary: dict[int, dict] = {}
    hidden_off_box: list[dict] = []
    oob_spawns: list[dict] = []
    total_maps = 0

    for rf in sorted(PACK_DIR.glob('*.rules.json')):
        total_maps += 1
        mname = rf.name.removesuffix('.rules.json')
        mf = PACK_DIR / f'{mname}.json'
        if not mf.is_file():
            issue_counts['missing_meta_json'] += 1
            continue
        r = json.loads(rf.read_text(encoding='utf-8'))
        m = json.loads(mf.read_text(encoding='utf-8'))
        t = r.get('terrain', {})
        w, h = t.get('width', 0), t.get('height', 0)
        kinds = t.get('kinds', [])
        cells = m.get('cells', [])
        if len(kinds) != w * h or len(cells) != w * h:
            issue_counts['grid_mismatch'] += 1
            continue

        # 1. Check spawns bounds
        for si, sp in enumerate(m.get('spawns', [])):
            if not (0 <= sp[0] < w and 0 <= sp[1] < h):
                oob_spawns.append({'map': mname, 'spawn_idx': si, 'pos': sp, 'grid': [w, h]})

        # 2. Check hidden items sit on SoftBox (2)
        for row, col, kind in r.get('floor', {}).get('hidden', []):
            if not (0 <= row < h and 0 <= col < w):
                issue_counts['hidden_oob'] += 1
            elif kinds[row * w + col] != 2:
                hidden_off_box.append({'map': mname, 'row': row, 'col': col, 'kind': kind, 'cell_kind': kinds[row * w + col]})

        # 3. Check Empty(0) cells whose object has d6 != PASS_ALL or d7 != PASS_ALL
        map_blocked = []
        for idx, (cell, k) in enumerate(zip(cells, kinds)):
            if k != 0 or len(cell) < 2 or cell[1] == -1:
                continue
            oid = cell[1]
            tname = names[oid] if oid < len(names) else f'oid:{oid}'
            td = data.get(tname)
            if not td or len(td) < 9:
                continue
            d6, d7, d8 = td[6], td[7], td[8]
            if d6 != PASS_ALL or d7 != PASS_ALL:
                row, col = divmod(idx, w)
                # d6 == 0 or d7 == 0 => full movement block (e.g. Camp Line01..04, IceHouse corners)
                # partial mask => directional movement block (e.g. Tent/ArmyTent, BombProof_*)
                kind_tag = 'full_block' if (d6 == 0 or d7 == 0) else 'directional_block'
                map_blocked.append({
                    'row': row, 'col': col, 'oid': oid, 'name': tname,
                    'd6': hex(d6), 'd7': hex(d7), 'd8': hex(d8), 'kind': kind_tag,
                })
                ent = obj_summary.setdefault(oid, {
                    'name': tname, 'd6': hex(d6), 'd7': hex(d7), 'd8': hex(d8),
                    'kind': kind_tag, 'maps': 0, 'cells': 0,
                })
                ent['cells'] += 1
        if map_blocked:
            seen_oids = {x['oid'] for x in map_blocked}
            for oid in seen_oids:
                obj_summary[oid]['maps'] += 1
            blocked_maps[mname] = {
                'grid': [w, h],
                'full_block_cells': sum(1 for x in map_blocked if x['kind'] == 'full_block'),
                'directional_block_cells': sum(1 for x in map_blocked if x['kind'] == 'directional_block'),
                'cells': map_blocked,
            }

    report = {
        'total_maps': total_maps,
        'maps_with_unmodeled_obstacles': len(blocked_maps),
        'maps_with_full_block_obstacles': sum(1 for v in blocked_maps.values() if v['full_block_cells'] > 0),
        'hidden_off_box_count': len(hidden_off_box),
        'oob_spawns_count': len(oob_spawns),
        'issue_counts': dict(issue_counts),
        'object_summary': dict(sorted(obj_summary.items(), key=lambda kv: -kv[1]['cells'])),
        'hidden_off_box_sample': hidden_off_box[:20],
        'oob_spawns': oob_spawns[:20],
        'blocked_maps': blocked_maps,
    }
    if out_json:
        out_json.parent.mkdir(parents=True, exist_ok=True)
        out_json.write_text(json.dumps(report, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    return report


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--out', type=Path, default=None)
    args = ap.parse_args()
    rep = audit(args.out)
    print(f"total_maps={rep['total_maps']} "
          f"unmodeled_obstacle_maps={rep['maps_with_unmodeled_obstacles']} "
          f"(full_block={rep['maps_with_full_block_obstacles']}) "
          f"hidden_off_box={rep['hidden_off_box_count']} oob_spawns={rep['oob_spawns_count']}")
    for oid, info in list(rep['object_summary'].items())[:25]:
        print(f"  oid={oid:5d} [{info['kind']:17s}] maps={info['maps']:2d} cells={info['cells']:3d} "
              f"d6={info['d6']:10s} d7={info['d7']:10s} d8={info['d8']:10s} {info['name']}")
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
