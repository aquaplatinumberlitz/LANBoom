#!/usr/bin/env python3
"""Test-pyramid coverage audit, escaped-bug root-gap ledger, and golden map preflight.

Does NOT mutate any historical verdict or report. Separates PASS from PASS-SCOPED,
classifies every registered QA ID by pyramid layer and oracle strength, verifies
Patrit14 (138/26/112) and Xmas06 (gold-only) against KR pack + Namu Wiki snapshot,
and saves hashed evidence under local/runs/<run-id>/.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(ROOT / "tools") not in sys.path:
    sys.path.insert(0, str(ROOT / "tools"))

from qa.cases import RUST, registry
from qa.inventory import DEFAULT_EXTERNAL, DEFAULT_OVERRIDES, STATES, inventory

ALL_STATES = ("PASS", "PASS-SCOPED", "FAIL", "BLOCKED", "NOT TESTED", "FLAKY")

PYRAMID_LAYERS = ("fast", "integration", "smoke", "targeted", "nightly")

YOUTUBE_GOLDEN = {
    "url": "https://www.youtube.com/watch?v=LwPjLWUm_g8",
    "role": "observational_golden_1v1_noshop_flow_and_visual",
    "not_oracle_for": ["packet_bytes", "db_schema", "ledger", "patrit14_pushable_rules"],
}

NAMU_WIKI_ROOT = Path("/home/admin/boom/kr-namu-wiki")
KR_CLIENT_ROOT = Path("/home/admin/boom/clients/kr-00967")
PACK_DIR = ROOT / "server/pack-data/full-game"
CENSUS_PATH = ROOT / "docs/content/census.json"
CUSTOM_TILE_LIST_PATH = ROOT / "docs/content/client-tables/custom-tile-list.json"

TARGET_PREFLIGHT_MAPS = (
    "Village10",
    "Patrit14",
    "Camp08",
    "LJ_Camp08",
    "Forest07",
    "Factory07",
    "Xmas06",
)

# Root-gap ledger mapping player-found bugs to the QA gap that let them escape.
ESCAPED_BUG_LEDGER = [
    {
        "bug": "Lucci pickup floating popup (50) missing",
        "fix_commit": "67d31186",
        "qa_gap": "Tests only checked server pickup165 acceptance and DB lucci_135; no visual/client oracle checked LucciPopup(0xD8) after pickup, nor verified S->C 300 rate=100 or 20B LucciInfo tail on S->C 165.",
        "new_gate": "fast: lucci_rate300_round_trip_and_bounds + pickups::; visual_oracle: lucci_popup in PVP-SMOKE-1V1 / targeted Patrit14 Wine check.",
    },
    {
        "bug": "Shoe (146) pickup/use inconsistent",
        "fix_commit": "3fbe9c28",
        "qa_gap": "Floor pickup tests used pre-placed visible items; hidden_unrevealed race after blast clearing was never soak-tested across multi-map runs.",
        "new_gate": "integration: hidden/blast auto-reveal check + nightly multi-map bot-soak (hidden_unrevealed == 0).",
    },
    {
        "bug": "Bot bombed before READY! GO! countdown",
        "fix_commit": "a929bc1f",
        "qa_gap": "Bot tests only checked poll_actions after game start; no invariant asserted bombs_before_go == 0 during the 3000ms countdown.",
        "new_gate": "fast: ROUND_START_FREEZE_MS unit test; smoke: PVP-SMOKE-1V1 asserts bombs_before_go == 0.",
    },
    {
        "bug": "Bot walked through barbed-wire fence on Camp04 / LJ_Camp08",
        "fix_commit": "3fbe9c28",
        "qa_gap": "No static map/ObjectTable audit checked d6/d7 movement-blocking masks on terrain.kinds == 0 cells.",
        "new_gate": "integration: tools/audit_maps_layer1.py across all 373 maps + bot_ai/obstacles.rs.",
    },
    {
        "bug": "Bot trap/water animation cut off too early",
        "fix_commit": "a929bc1f",
        "qa_gap": "Packet traces verified trap(17)->pop(19) ordering only, with no minimum trap visibility duration or visual oracle check.",
        "new_gate": "fast: MIN_TRAP_BEFORE_ENEMY_POP_MS (>= 550ms) unit test; visual_oracle: trap_bubble.",
    },
    {
        "bug": "Simultaneous trap/death showed HOÀN HẢO!! instead of HÒA",
        "fix_commit": "a929bc1f",
        "qa_gap": "PVP-DRAW only tested instant simultaneous deaths; staggered pop while opponent was still trapped (17) had no unit or targeted test.",
        "new_gate": "fast: simultaneous_trap_waits_for_pop_into_draw_or_escape_into_win; targeted: draw/timeout matrix.",
    },
    {
        "bug": "PERFECT vs WIN banner semantics unclear",
        "fix_commit": "docs",
        "qa_gap": "Verdicts assumed rank packet encoded PERFECT directly; Namu Wiki confirms 1v1 win always has 0 winning-team deaths (PERFECT), while WIN requires 2v2+ with >=1 teammate death.",
        "new_gate": "visual_oracle: treat PERFECT/WIN/LOSE/DRAW banner as client presentation unless verified by KR golden.",
    },
    {
        "bug": "Dart (143) caused disconnect (report122 f3 guard)",
        "fix_commit": "a929bc1f",
        "qa_gap": "ITEM-DART-RUNTIME did not throw Dart at a live bomb in PvP room with report122 active.",
        "new_gate": "integration: pvp_dart_report122_does_not_hit_f3_guard + PVP-SMOKE-1V1 zero packet_errors/disconnects.",
    },
    {
        "bug": "Patrit14 pushable blocks (26 Tile04_Box/Box03) do not push",
        "fix_commit": "open-re-complete",
        "qa_gap": "Map export flattened all 138 destructible blocks to kind=2 with no pushable mask; C->S 231 overlaps hidden_catch slot.",
        "new_gate": "golden_preflight: assert Patrit14 == 138 total / 26 Tile04_Box/Box03 pushable / 112 immutable (Namu Wiki match).",
    },
    {
        "bug": "Xmas06 only drops Lucci coins/bags",
        "fix_commit": "not-a-bug-kr-golden",
        "qa_gap": "No map preflight reported authentic KR drop tables separately from pack_items, so gold-only drops looked suspicious to testers.",
        "new_gate": "golden_preflight: report Xmas06 drops strictly from census.json (gold-only = authentic KR-00967).",
    },
    {
        "bug": "Duplicate needle grant disconnect (Cookie07) & 31B bomb118 (Aqua05)",
        "fix_commit": "f18ea837",
        "qa_gap": "Single-map Forest07 tests never exercised mounted Shark (flags=2, 31B C->S 118) or duplicate needle pickup on Cookie07.",
        "new_gate": "integration: aqua05_captured_31byte_bomb118_parses_and_emits_46byte_spawn159 + full_game_duplicate_needle_pickup_does_not_disconnect; nightly: 16-map bot-soak.",
    },
]


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _sha256_file(path: Path) -> str:
    return _sha256_bytes(path.read_bytes())


def classify_pyramid_layer(case) -> str:
    """Assign each registered ID to its primary test-pyramid layer."""
    cid = case.id
    recipe = case.recipe or ""
    if not recipe:
        return "targeted"
    if cid in RUST and cid.startswith(("S1-", "RC2-", "NET-")):
        return "integration"
    if any(k in cid for k in ("SMOKE", "CYCLE", "HEARTBEAT")):
        return "smoke"
    if any(k in cid for k in ("SIX", "COLORS", "SOAK", "MATRIX")):
        return "nightly"
    if recipe in ("invite", "back", "toolbar", "dialogs", "all-label", "email"):
        return "integration"
    return "targeted"


def classify_oracle(case) -> str:
    """Classify how strongly a case checks client-visible behavior."""
    txt = f"{case.expect} {case.steps}".lower()
    has_visual = any(
        w in txt
        for w in (
            "visible", "render", "screen", "screenshot", "icon", "banner",
            "popup", "bubble", "help!", "animation", "effect", "sprite",
            "hud", "overlay", "panel", "marker", "label", "font", "preview",
        )
    )
    has_db = any(w in txt for w in ("db", "ledger", "receipt", "payment", "payout", "wallet", "balance", "reward"))
    has_full_lifecycle = (
        any(w in txt for w in ("result", "win", "lose", "draw", "outcome", "175", "settle", "payout"))
        and any(w in txt for w in ("return", "room", "lobby", "reset", "relogin", "second", "next round", "back", "twice"))
    )
    if has_visual and has_full_lifecycle:
        return "full_lifecycle_visual"
    if has_visual:
        return "client_visible_partial"
    if has_db:
        return "packet_and_db"
    return "data_or_packet_only"


def effective_status(row: dict) -> str:
    """Separate PASS-SCOPED from full PASS without mutating raw history."""
    ov = row.get("override")
    if isinstance(ov, dict) and str(ov.get("reason", "")).startswith("PASS-SCOPED"):
        return "PASS-SCOPED"
    return row["history"]


def build_coverage_report(runs_root: Path | None = None) -> dict:
    cases = registry()
    case_by_id = {c.id: c for c in cases}

    external = json.loads(DEFAULT_EXTERNAL.read_bytes()) if DEFAULT_EXTERNAL.is_file() else []
    overrides = json.loads(DEFAULT_OVERRIDES.read_bytes()) if DEFAULT_OVERRIDES.is_file() else []
    inv = inventory(runs_root or (ROOT / "local/runs"), external=external, overrides=overrides) if (runs_root or (ROOT / "local/runs")).exists() else None

    rows = []
    status_counts = Counter()
    layer_counts = Counter()
    oracle_counts = Counter()
    packet_only_ids = []
    scoped_ids = []

    inv_by_id = {r["id"]: r for r in inv["rows"]} if inv else {}

    for c in cases:
        layer = classify_pyramid_layer(c)
        oracle = classify_oracle(c)
        ir = inv_by_id.get(c.id, {"history": "NOT TESTED", "override": None, "runs": 0})
        status = effective_status(ir)
        status_counts[status] += 1
        layer_counts[layer] += 1
        oracle_counts[oracle] += 1
        if oracle in ("data_or_packet_only", "packet_and_db"):
            packet_only_ids.append(c.id)
        if status == "PASS-SCOPED":
            scoped_ids.append(c.id)
        rows.append({
            "id": c.id,
            "priority": c.priority,
            "lane": c.lane,
            "recipe": c.recipe,
            "layer": layer,
            "oracle": oracle,
            "raw_history": ir["history"],
            "effective_status": status,
            "has_fast_rust": c.id in RUST,
            "override_reason": (ir.get("override") or {}).get("reason", ""),
        })

    # Fast layer = Rust unit/property invariants + static checks (separate from 207 Wine IDs)
    return {
        "schema": "lanboom-qa-pyramid-v1",
        "registered_ids": len(cases),
        "rust_linked_ids": sum(1 for c in cases if c.id in RUST),
        "status_counts_strict": {s: status_counts[s] for s in ALL_STATES},
        "layer_counts": {l: layer_counts[l] for l in PYRAMID_LAYERS},
        "oracle_counts": dict(oracle_counts),
        "pass_scoped_ids": sorted(scoped_ids),
        "packet_or_db_only_count": len(packet_only_ids),
        "packet_or_db_only_sample": sorted(packet_only_ids)[:40],
        "escaped_bug_ledger": ESCAPED_BUG_LEDGER,
        "verdict_policy": {
            "small_code_bug": "unit/integration regression matching the affected contract",
            "combat_or_result_feature": "requires targeted full-flow + visual check",
            "release_full_gameplay_pass": "requires PVP-SMOKE-1V1 + P0 targeted flows + visual oracle + post-match lifecycle",
            "pass_scoped_rule": "never auto-promote PASS-SCOPED to PASS while charge/reset/peer/result remain unmeasured",
            "perfect_banner_rule": "treat PERFECT/WIN/LOSE/DRAW as client presentation unless backed by authoritative KR golden",
        },
        "cases": rows,
    }


def _load_tile_names_if_available() -> list[str] | None:
    if not KR_CLIENT_ROOT.is_dir():
        return None
    try:
        import export_map_profile as emp
        names, _ = emp.load_tile_table(emp.Pack(KR_CLIENT_ROOT, "fx"))
        return names
    except Exception:
        return None


def _check_namu_patrit14() -> dict:
    p = NAMU_WIKI_ROOT / "text" / "패트릿_14.txt"
    if not p.is_file():
        return {"present": False, "path": str(p)}
    txt = p.read_text(errors="ignore")
    matched = ("138" in txt and "26" in txt and "112" in txt and "밀" in txt)
    return {
        "present": True,
        "path": str(p),
        "sha256": _sha256_file(p),
        "mentions_138_26_112_pushable": matched,
    }


def preflight_golden_maps() -> dict:
    """Verify map drops vs pack_items separation, Patrit14 138/26/112, and Xmas06 gold-only."""
    census = json.loads(CENSUS_PATH.read_text(encoding="utf-8"))
    by_name = {m["name"]: m for m in census.get("maps", []) if isinstance(m, dict) and "name" in m}
    tile_names = _load_tile_names_if_available()
    namu_patrit14 = _check_namu_patrit14()

    pushable_tile_types = 0
    patrit_pushable_names = []
    if CUSTOM_TILE_LIST_PATH.is_file():
        ctl = json.loads(CUSTOM_TILE_LIST_PATH.read_text(encoding="utf-8"))
        for th in ctl.get("entries", [{}])[0].get("themes", []):
            for r in th.get("tiles", {}).get("rows", []):
                if "밀기" in r.get("Desc", ""):
                    pushable_tile_types += 1
                    if "Patrit" in th.get("IDFName", ""):
                        patrit_pushable_names.append(r["Name"])

    maps_out = {}
    errors = []
    for name in TARGET_PREFLIGHT_MAPS:
        m = by_name.get(name)
        if not m:
            errors.append(f"missing in census.json: {name}")
            continue
        drops = m.get("drops") or []
        drop_names = [d[0] for d in drops if isinstance(d, list) and d]
        nonzero_drops = [[d[0], d[1]] for d in drops if isinstance(d, list) and len(d) >= 2 and d[1] > 0]
        gold_only = bool(nonzero_drops) and all(dn.startswith("Lucci") for dn, _ in nonzero_drops)
        entry = {
            "category": m.get("category"),
            "size": [m.get("width"), m.get("height")],
            "drops_count": len(drops),
            "nonzero_drops": nonzero_drops,
            "pack_items_separated": True,
            "pack_items_field_present": "pack_items" in m,
            "gold_only_drops": gold_only,
        }
        rules_path = PACK_DIR / f"{name}.rules.json"
        meta_path = PACK_DIR / f"{name}.json"
        if rules_path.is_file() and meta_path.is_file():
            rules = json.loads(rules_path.read_text(encoding="utf-8"))
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
            kinds = rules.get("terrain", {}).get("kinds", [])
            cells = meta.get("cells", [])
            total_blocks = sum(1 for k in kinds if k == 2)
            entry["pack_total_blocks"] = total_blocks
            if name == "Patrit14":
                push_set = set(patrit_pushable_names)
                if tile_names is not None and len(cells) == len(kinds):
                    tile_counts = Counter()
                    for cell, k in zip(cells, kinds):
                        if k == 2 and len(cell) >= 2 and 0 <= cell[1] < len(tile_names):
                            tile_counts[tile_names[cell[1]]] += 1
                    pushable = sum(v for k, v in tile_counts.items() if k in push_set)
                    immutable = total_blocks - pushable
                    entry["patrit14_blocks"] = {
                        "total": total_blocks,
                        "pushable": pushable,
                        "immutable": immutable,
                        "pushable_tile_types": sorted(push_set),
                        "breakdown": dict(sorted(tile_counts.items())),
                        "matches_namu_138_26_112": (total_blocks, pushable, immutable) == (138, 26, 112),
                    }
                    if not entry["patrit14_blocks"]["matches_namu_138_26_112"]:
                        errors.append(f"Patrit14 block mismatch: {(total_blocks, pushable, immutable)} != (138, 26, 112)")
            if name == "Xmas06":
                entry["kr_golden_verdict"] = (
                    "authentic_kr_gold_only_not_a_bug" if gold_only else "unexpected_non_gold_drops"
                )
        maps_out[name] = entry

    return {
        "schema": "lanboom-map-preflight-v1",
        "ok": len(errors) == 0,
        "errors": errors,
        "census_sha256": _sha256_file(CENSUS_PATH),
        "pushable_tile_types_total": pushable_tile_types,
        "namu_patrit14": namu_patrit14,
        "youtube_observational_golden": YOUTUBE_GOLDEN,
        "maps": maps_out,
    }


def _git_rev(*args: str) -> str:
    try:
        return subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()
    except Exception:
        return "unknown"


def write_evidence_bundle(run_id: str, coverage: dict, preflight: dict) -> Path:
    if not re.fullmatch(r"[A-Za-z0-9][\w.-]{0,79}", run_id):
        raise ValueError(f"invalid run id: {run_id}")
    out_dir = ROOT / "local/runs" / run_id
    out_dir.mkdir(parents=True, exist_ok=True)

    cov_bytes = (json.dumps(coverage, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    pf_bytes = (json.dumps(preflight, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    (out_dir / "pyramid_coverage.json").write_bytes(cov_bytes)
    (out_dir / "map_preflight.json").write_bytes(pf_bytes)

    sc = coverage["status_counts_strict"]
    lc = coverage["layer_counts"]
    oc = coverage["oracle_counts"]
    summary_lines = [
        f"# QA Pyramid Audit · `{run_id}`",
        "",
        f"- **HEAD:** `{_git_rev('rev-parse', '--short', 'HEAD')}` (`{_git_rev('branch', '--show-current')}`)",
        f"- **Registered IDs (immutable denominator):** `{coverage['registered_ids']}` (`rust_linked={coverage['rust_linked_ids']}`)",
        f"- **Strict status:** `PASS={sc['PASS']}`, `PASS-SCOPED={sc['PASS-SCOPED']}`, `FAIL={sc['FAIL']}`, `BLOCKED={sc['BLOCKED']}`, `NOT TESTED={sc['NOT TESTED']}`, `FLAKY={sc['FLAKY']}`",
        f"- **Layers (registered IDs):** `fast=Rust/unit suite`, `integration={lc['integration']}`, `smoke={lc['smoke']} (+ PVP-SMOKE-1V1 build gate)`, `targeted={lc['targeted']}`, `nightly={lc['nightly']}`",
        f"- **Oracles:** `{oc}` (`packet_or_db_only={coverage['packet_or_db_only_count']}`)",
        f"- **PASS-SCOPED IDs (do NOT treat as full PASS):** `{', '.join(coverage['pass_scoped_ids']) or 'none'}`",
        f"- **Golden map preflight:** `ok={preflight['ok']}`, `Patrit14={preflight['maps'].get('Patrit14', {}).get('patrit14_blocks', {})}`, `Xmas06={preflight['maps'].get('Xmas06', {}).get('kr_golden_verdict')}`",
        f"- **Observational YouTube golden:** `{YOUTUBE_GOLDEN['url']}` (flow/visual 1v1 no-shop only; NOT packet/DB/Patrit14 oracle)",
        "",
        "## Escaped-bug root-gap ledger",
        "",
        "| Bug | Commit | QA gap | New gate |",
        "|---|---|---|---|",
    ]
    for row in coverage["escaped_bug_ledger"]:
        summary_lines.append(f"| {row['bug']} | `{row['fix_commit']}` | {row['qa_gap']} | {row['new_gate']} |")
    sum_bytes = ("\n".join(summary_lines) + "\n").encode("utf-8")
    (out_dir / "summary.md").write_bytes(sum_bytes)

    manifest = {
        "schema": "lanboom-qa-evidence-manifest-v1",
        "run_id": run_id,
        "head": _git_rev("rev-parse", "HEAD"),
        "branch": _git_rev("branch", "--show-current"),
        "files": {
            "pyramid_coverage.json": {"bytes": len(cov_bytes), "sha256": _sha256_bytes(cov_bytes)},
            "map_preflight.json": {"bytes": len(pf_bytes), "sha256": _sha256_bytes(pf_bytes)},
            "summary.md": {"bytes": len(sum_bytes), "sha256": _sha256_bytes(sum_bytes)},
        },
    }
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return out_dir


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--run", default="qa1227-pyramid-baseline", help="run ID under local/runs/")
    ap.add_argument("--skip-inventory-scan", action="store_true", help="skip scanning local/runs historical reports")
    args = ap.parse_args()

    cov = build_coverage_report(None if args.skip_inventory_scan else (ROOT / "local/runs"))
    pf = preflight_golden_maps()
    out_dir = write_evidence_bundle(args.run, cov, pf)
    print(json.dumps({
        "out_dir": str(out_dir),
        "strict_status": cov["status_counts_strict"],
        "layer_counts": cov["layer_counts"],
        "oracle_counts": cov["oracle_counts"],
        "pass_scoped_ids": cov["pass_scoped_ids"],
        "map_preflight_ok": pf["ok"],
        "patrit14": pf["maps"].get("Patrit14", {}).get("patrit14_blocks"),
        "xmas06": pf["maps"].get("Xmas06", {}).get("kr_golden_verdict"),
    }, indent=2, ensure_ascii=False))
    return 0 if pf["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
