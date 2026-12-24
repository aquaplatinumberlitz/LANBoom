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
        blockers = []
        if plan_row.get("authority_status") != "confirmed":
            blockers.append("authority_status_not_confirmed")
        if plan_row.get("wire_status") != "captured":
            blockers.append("wire_status_not_captured")
        report["runtime_blockers"] = blockers
    else:
        report["runtime_blockers"] = ["probe_plan_not_supplied"]
    return report


def build_from_paths(census_path, catalog_path, matrix_path, probe_path, plan_path=None):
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
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--census", type=Path, required=True)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--matrix", type=Path, required=True)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--plan", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = build_from_paths(args.census, args.catalog, args.matrix, args.probe, args.plan)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
