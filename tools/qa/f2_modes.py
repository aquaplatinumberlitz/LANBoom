"""Build fail-closed readiness reports for the remaining F2 mode cases.

Static map presence and historical KR captures are useful recipe inputs, but
they do not establish a current-package objective or settlement oracle.  This
gate records the exact representatives that a future bounded Wine recipe must
use and refuses to call them runtime-ready until those inputs are supplied.
"""

import argparse
import hashlib
import json
from pathlib import Path


CASES = {
    "GE-BUG-004": {
        "maps": (
            ("Baseball03", "Baseball", 21, 8),
            ("Kart02", "Kart", 426, 4),
        ),
        "oracle": ("kart_lap_completion", "baseball_objective", "result_and_reset"),
        "historical": (
            "docs/protocol/r29-b2-baseball03-wine.md",
            "docs/protocol/r32-b2-kart02-and-b3-mongolem01-wine.md",
        ),
    },
    "GE-BUG-005": {
        "maps": (
            ("Rabbit01", "Rabbit", 920, 8),
            ("Hamster01", "Hamster", 355, 8),
            ("Wriggle01", "Wriggle", 1115, 4),
        ),
        "oracle": ("target_set", "objective_completion", "peer_and_reset"),
        "historical": (
            "docs/protocol/f2-wine-probe-r3-r4.md",
            "docs/protocol/f2-f3-coop-room-start-gate-re.md",
        ),
    },
    "GE-BUG-006": {
        "maps": (
            ("Rabbit01", "Rabbit", 920, 8),
            ("Hamster01", "Hamster", 355, 8),
            ("Wriggle01", "Wriggle", 1115, 4),
        ),
        "oracle": ("per_player_result", "exp_and_gold", "relogin_and_reset"),
        "historical": (
            "docs/evidence/content/f2-result175-and-score-banner-re.json",
            "docs/evidence/content/f2-special-mode-inround-wire-re.json",
        ),
    },
}


def _sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _family_maps(catalog):
    return {
        row.get("family"): {
            item.get("name") if isinstance(item, dict) else item
            for item in row.get("maps", [])
        }
        for row in catalog.get("families", [])
    }


def _package_maps(catalog):
    """Return map rows from the exact runner package catalog, if supplied."""
    if not isinstance(catalog, dict):
        return {}
    maps = catalog.get("maps", {})
    if isinstance(maps, dict):
        return maps
    if isinstance(maps, list):
        return {
            row.get("name"): row
            for row in maps
            if isinstance(row, dict) and row.get("name")
        }
    return {}


def build_readiness(census, catalog, core_rules, result_rules, *, repo_root=None,
                    package_catalog=None):
    census_maps = {row.get("name"): row for row in census.get("maps", [])}
    catalog_maps = _family_maps(catalog)
    package_maps = _package_maps(package_catalog)
    reports = {}
    for case_id, spec in CASES.items():
        representatives = []
        missing = []
        for name, family, code, spawn_count in spec["maps"]:
            row = census_maps.get(name)
            catalog_ok = name in catalog_maps.get(family, set())
            exact = bool(row and row.get("parse") == "exact")
            shape_ok = bool(row and row.get("width") == 15 and row.get("height") == 13
                            and row.get("spawns") == spawn_count)
            if not exact:
                missing.append(f"{name}:census_not_exact")
            if not catalog_ok:
                missing.append(f"{name}:family_not_in_catalog")
            if not shape_ok:
                missing.append(f"{name}:shape_or_spawn_mismatch")
            package_row = package_maps.get(name)
            if package_catalog is not None and package_row is None:
                missing.append(f"{name}:current_package_missing")
            elif package_catalog is not None:
                package_geometry = (
                    package_row.get("width"), package_row.get("height"),
                    package_row.get("spawns"),
                )
                if package_row.get("geometry") not in (None, "PASS"):
                    missing.append(f"{name}:current_package_geometry_not_pass")
                if package_geometry != (15, 13, spawn_count):
                    missing.append(f"{name}:current_package_shape_or_spawn_mismatch")
            representatives.append({
                "name": name,
                "family": family,
                "map_code": code,
                "spawns": spawn_count,
                "census_exact": exact,
                "catalog_member": catalog_ok,
                "geometry": [row.get("width"), row.get("height")] if row else None,
                "scripted": row.get("scripted") if row else None,
                "current_package_present": package_row is not None if package_catalog is not None else None,
                "current_package_geometry": (
                    [package_row.get("width"), package_row.get("height"), package_row.get("spawns")]
                    if package_row is not None else None
                ),
            })

        static_ok = not missing
        runtime_blockers = [
            "current_qa_fixture_not_pinned",
            "authoritative_objective_or_settlement_oracle_missing",
        ]
        if package_catalog is not None and static_ok:
            # A package catalog proves the map bytes are present, but it does
            # not provide the bounded interaction route or semantic oracle.
            # Keep that distinction explicit so a missing map is not reported
            # after the package gate has already passed.
            runtime_blockers[0] = "bounded_interaction_fixture_not_pinned"
        reports[case_id] = {
            "static_catalog_status": "PASS" if static_ok else "BLOCKED",
            "runtime_ready": False,
            "representatives": representatives,
            "required_oracle": list(spec["oracle"]),
            "historical_runtime_sources": list(spec["historical"]),
            "runtime_blockers": runtime_blockers,
            "static_errors": missing,
        }

    return {
        "schema": "qa.f2-mode-readiness.v1",
        "case_group": "GE-BUG-004/005/006",
        "build": census.get("build"),
        "source_status": {
            "core_mode_rules": core_rules.get("status"),
            "result_rules": result_rules.get("status"),
        },
        "cases": reports,
        "limitation": (
            "Exact map profiles and historical KR captures identify recipe inputs, "
            "but they do not prove current-package objective completion, score, "
            "per-player settlement, or relogin/reset behavior."
        ),
    }


def build_from_paths(census_path, catalog_path, core_path, result_path, *,
                     package_catalog_path=None):
    paths = (census_path, catalog_path, core_path, result_path)
    census, catalog, core, result = [json.loads(Path(path).read_bytes()) for path in paths]
    package_catalog = (
        json.loads(Path(package_catalog_path).read_bytes())
        if package_catalog_path is not None else None
    )
    report = build_readiness(census, catalog, core, result,
                             package_catalog=package_catalog)
    report["sources"] = {
        name: {"path": str(path), "sha256": _sha(path)}
        for name, path in zip(("census", "catalog", "core_rules", "result_rules"), paths)
    }
    if package_catalog_path is not None:
        report["sources"]["package_catalog"] = {
            "path": str(package_catalog_path),
            "sha256": _sha(package_catalog_path),
        }
    for case_id, spec in CASES.items():
        report["cases"][case_id]["historical_runtime_sources"] = [
            {"path": source, "sha256": _sha(source)} for source in spec["historical"]
        ]
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--census", type=Path, required=True)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--core-rules", type=Path, required=True)
    parser.add_argument("--result-rules", type=Path, required=True)
    parser.add_argument("--package-catalog", type=Path,
                        help="runner catalog for the exact QA package under review")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = build_from_paths(
        args.census, args.catalog, args.core_rules, args.result_rules,
        package_catalog_path=args.package_catalog,
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
