"""Pin the Coloring F2 acceptance contract and current map fixtures.

This is a static admission report.  The golden defines what a future bounded
Wine run must observe; package geometry and map codes do not prove those
behaviors are implemented or exercised.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path


MAPS = {
    "Coloring01": {"code": 213, "width": 15, "height": 13, "spawns": 4},
    "Fm_Coloring03": {"code": 301, "width": 15, "height": 13, "spawns": 4},
}

MISSING_RUNTIME_ORACLE = (
    "respawn_after_bomb",
    "paint_block_obstacle",
    "tile_score_and_timeout_tie",
    "result_reward_and_relogin",
)


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build_readiness(catalog, golden, *, catalog_path=None, golden_path=None):
    mode = next((row for row in golden.get("modes", [])
                 if row.get("id") == "GE-MODE-036"), None)
    if mode is None:
        raise ValueError("golden missing GE-MODE-036 Coloring contract")
    if (mode.get("room_mode_id"), mode.get("component"), mode.get("status")) != (
        36, "CColoringComponent (0x637910, game_type=149)", "CONFIRMED"
    ):
        raise ValueError("golden Coloring contract identity mismatch")
    if mode.get("respawn") is not True:
        raise ValueError("golden Coloring contract must require respawn")
    for phrase in ("nổ bóng", "hồi sinh", "Fm_Coloring03", "FAIL"):
        if phrase not in (mode.get("codex_test", "") + mode.get("pass_fail", "")
                          + mode.get("lanboom_divergence", "")):
            raise ValueError(f"golden Coloring contract missing {phrase}")

    rows = catalog.get("maps", {})
    pinned = {}
    for name, expected in MAPS.items():
        row = rows.get(name)
        if row is None:
            raise FileNotFoundError(f"current package missing {name}")
        mismatch = [key for key, value in expected.items() if row.get(key) != value]
        if row.get("geometry") != "PASS":
            mismatch.append("geometry")
        if mismatch:
            raise ValueError(f"{name} fixture mismatch: {', '.join(mismatch)}")
        pinned[name] = {key: row[key] for key in ("code", "geometry", "width", "height", "spawns")}

    report = {
        "schema": "qa.f2-coloring-readiness.v1",
        "cases": ["GE-BUG-001", "GE-BUG-002"],
        "static_fixture_status": "PASS",
        "runtime_ready": False,
        "golden_contract": {
            "id": mode["id"],
            "room_mode_id": mode["room_mode_id"],
            "component": mode["component"],
            "win_condition": mode["win_condition"],
            "respawn": mode["respawn"],
            "codex_test": mode["codex_test"],
            "pass_fail": mode["pass_fail"],
        },
        "maps": pinned,
        "missing_oracle": list(MISSING_RUNTIME_ORACLE),
        "limitation": (
            "Golden acceptance and current package map identities are pinned, "
            "but no current-package two-client run proves respawn, obstacle-aware "
            "painting, score/tie settlement, or relogin."
        ),
    }
    if catalog_path:
        report.setdefault("sources", {})["catalog"] = {
            "path": str(catalog_path), "sha256": _sha(Path(catalog_path))
        }
    if golden_path:
        report.setdefault("sources", {})["golden"] = {
            "path": str(golden_path), "sha256": _sha(Path(golden_path))
        }
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--golden", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    catalog = json.loads(args.catalog.read_bytes())
    golden = json.loads(args.golden.read_bytes())
    report = build_readiness(catalog, golden, catalog_path=args.catalog,
                             golden_path=args.golden)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
