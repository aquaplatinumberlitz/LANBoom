"""Build the static readiness report for the CA Hero QA case.

The report is deliberately narrower than a runtime verdict.  It proves that
the selected KR map is present and package-matched, then names the semantic
fields that must be supplied before a Wine recipe may be admitted.
"""

import argparse
import hashlib
import json
from pathlib import Path


REQUIRED_ORACLE = (
    "objective",
    "target_set",
    "completion_trigger",
    "settlement_and_relogin",
)

ORACLE_SOURCES = frozenset({"kr_static", "kr_runtime"})


def runtime_oracle_blockers(plan_row):
    """Return semantic blockers before a PVE-HERO Wine recipe is admitted.

    Map identity and a room-start observation are not gameplay authority.  A
    future recipe must carry one explicit, evidence-backed row for each
    semantic field and capture the wire route before it can be considered
    runtime-ready.  The helper is intentionally pure so the admission rule is
    covered without opening Wine.
    """
    if not isinstance(plan_row, dict):
        return ["probe_plan_not_supplied"]
    blockers = []
    if plan_row.get("authority_status") != "confirmed":
        blockers.append("authority_status_not_confirmed")
    if plan_row.get("wire_status") != "captured":
        blockers.append("wire_status_not_captured")
    oracle = plan_row.get("oracle")
    if not isinstance(oracle, dict):
        return blockers + [f"oracle_{field}_not_confirmed" for field in REQUIRED_ORACLE]
    for field in REQUIRED_ORACLE:
        row = oracle.get(field)
        if not isinstance(row, dict) or row.get("status") != "confirmed":
            blockers.append(f"oracle_{field}_not_confirmed")
            continue
        if row.get("source") not in ORACLE_SOURCES:
            blockers.append(f"oracle_{field}_source_invalid")
        evidence = row.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            blockers.append(f"oracle_{field}_evidence_missing")
    return blockers


def validate_packaged_fixture(map_payload, rules_payload, *, map_name="CAhero01"):
    """Validate the exact map/rules pair used by the bounded PVE-HERO probe.

    The sidecar is a package identity check only.  It deliberately does not
    infer the RPG objective or result semantics from terrain or placements.
    """
    if map_payload.get("name") != map_name:
        raise ValueError(f"{map_name}: map payload name mismatch")
    expected = {
        "map_code": 94,
        "width": 15,
        "height": 13,
        "scripted": True,
        "spawns": [[0, 0], [14, 0], [1, 0], [13, 0],
                   [0, 12], [1, 12], [13, 12], [14, 12]],
    }
    for key, value in expected.items():
        if map_payload.get(key) != value:
            raise ValueError(f"{map_name}: packaged fixture mismatch: {key}")
    cells = map_payload.get("cells")
    terrain = rules_payload.get("terrain", {})
    if not isinstance(cells, list) or len(cells) != 15 * 13:
        raise ValueError(f"{map_name}: expected 195 map cells")
    if terrain.get("width") != 15 or terrain.get("height") != 13:
        raise ValueError(f"{map_name}: rules geometry mismatch")
    if len(terrain.get("kinds", [])) != len(cells):
        raise ValueError(f"{map_name}: rules terrain length mismatch")
    payload_hash = map_payload.get("payload_sha256")
    if not isinstance(payload_hash, str) or len(payload_hash) != 64:
        raise ValueError(f"{map_name}: missing payload hash")
    if terrain.get("map_sha256") != payload_hash:
        raise ValueError(f"{map_name}: rules map hash mismatch")
    return {
        "map": map_name,
        "map_code": map_payload["map_code"],
        "width": map_payload["width"],
        "height": map_payload["height"],
        "spawns": len(map_payload["spawns"]),
        "cells": len(cells),
        "placements": len(map_payload.get("placements", [])),
        "scripted": map_payload["scripted"],
        "payload_sha256": payload_hash,
        "rules_map_sha256": terrain["map_sha256"],
        "terrain_sha256": hashlib.sha256(
            json.dumps(terrain["kinds"], separators=(",", ":")).encode()
        ).hexdigest(),
        "status": "PASS",
    }


def _sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def build_readiness(census, catalog, matrix, probe, plan=None, *, map_name="CAhero01"):
    maps = {row["name"]: row for row in census.get("maps", [])}
    row = maps.get(map_name)
    if row is None:
        raise ValueError(f"missing census map: {map_name}")
    family = next((item for item in catalog.get("families", [])
                   if item.get("family") == "CAhero"), None)
    if family is None or map_name not in family.get("maps", {}).get("exact", []):
        raise ValueError(f"{map_name}: not an exact CAhero catalog map")
    matrix_row = next((item for item in matrix.get("maps", [])
                       if item.get("name") == map_name), None)
    if matrix_row is None:
        raise ValueError(f"missing script matrix map: {map_name}")
    if matrix_row.get("parse") != "exact" or matrix_row.get("has_script") != "yes":
        raise ValueError(f"{map_name}: expected exact scripted probe map")
    observed = next((item for item in probe.get("runs", [])
                     if item.get("map") == map_name), None)
    if observed is None:
        raise ValueError(f"missing runtime-start evidence: {map_name}")
    if observed.get("status") != "ok":
        raise ValueError(f"{map_name}: runtime-start evidence is not ok")

    plan_row = None
    if plan is not None:
        plan_rows = plan.get("probes", plan.get("experiments", []))
        plan_row = next((item for item in plan_rows
                         if item.get("map") == map_name), None)
        if plan_row is None:
            raise ValueError(f"missing probe-plan experiment: {map_name}")

    static = {
        "map": map_name,
        "family": row.get("family"),
        "category": row.get("category"),
        "parse": row.get("parse"),
        "scripted": row.get("scripted"),
        "script_tags": row.get("script_tags", []),
        "width": row.get("width"),
        "height": row.get("height"),
        "spawns": row.get("spawns"),
        "drop_rows": len(row.get("drops", [])),
        "map_code": observed.get("map_code"),
        "runtime_start": observed.get("run"),
    }
    report = {
        "schema": "qa.pve-hero-readiness.v1",
        "case": "PVE-HERO",
        "build": census.get("build"),
        "static_fixture_status": "PASS",
        "runtime_ready": False,
        "static_fixture": static,
        "missing_oracle": list(REQUIRED_ORACLE),
        "limitation": (
            "CAhero01 geometry, spawn count and room-start route are pinned, "
            "but current KR evidence does not identify the RPG objective, "
            "targets, completion trigger, or settlement/relogin result."
        ),
    }
    if plan_row is not None:
        acceptance = plan_row.get("acceptance", {})
        report["acceptance"] = {
            "authority_status": plan_row.get("authority_status"),
            "wire_status": plan_row.get("wire_status"),
            "question_refs": plan_row.get("question_refs", []),
            "blocked": acceptance.get("blocked"),
            "observable": acceptance.get("observable"),
            "pass": acceptance.get("pass"),
            "fail": acceptance.get("fail"),
        }
        blockers = runtime_oracle_blockers(plan_row)
        report["runtime_blockers"] = blockers
        report["runtime_ready"] = not blockers
    else:
        report["runtime_blockers"] = ["probe_plan_not_supplied"]
    return report


def build_from_paths(census_path, catalog_path, matrix_path, probe_path, plan_path=None,
                     map_path=None, rules_path=None):
    paths = (census_path, catalog_path, matrix_path, probe_path)
    data = [json.loads(Path(path).read_bytes()) for path in paths]
    # The committed F2 probe keeps runs grouped by batch; normalize that
    # shape here so the readiness report cannot accidentally consume a run
    # from another map family.
    if "runs" not in data[3]:
        data[3]["runs"] = [
            run
            for batch in data[3].get("batches", {}).values()
            for run in batch.get("runs", [])
        ]
    plan = json.loads(Path(plan_path).read_bytes()) if plan_path else None
    report = build_readiness(*data, plan)
    report["sources"] = {
        name: {"path": str(path), "sha256": _sha(path)}
        for name, path in zip(("census", "catalog", "matrix", "probe"), paths)
    }
    if plan_path:
        report["sources"]["probe_plan"] = {
            "path": str(plan_path),
            "sha256": _sha(plan_path),
        }
    if (map_path is None) != (rules_path is None):
        raise ValueError("map_path and rules_path must be supplied together")
    if map_path:
        map_payload = json.loads(Path(map_path).read_bytes())
        rules_payload = json.loads(Path(rules_path).read_bytes())
        report["packaged_fixture"] = validate_packaged_fixture(map_payload, rules_payload)
        report["sources"]["map_payload"] = {"path": str(map_path), "sha256": _sha(map_path)}
        report["sources"]["rules_payload"] = {"path": str(rules_path), "sha256": _sha(rules_path)}
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--census", type=Path, required=True)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--matrix", type=Path, required=True)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--plan", type=Path)
    parser.add_argument("--map", dest="map_path", type=Path)
    parser.add_argument("--rules", dest="rules_path", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = build_from_paths(args.census, args.catalog, args.matrix, args.probe, args.plan,
                              args.map_path, args.rules_path)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
