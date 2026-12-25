"""Fail-closed readiness checks for bounded item fixtures.

The Bond/Trap fixture proves placement and item-use wire, but it does not
prove what the original client/server does after a peer triggers the cell.
This report pins the fixture identity and keeps the missing semantic oracle
explicit so a future Wine recipe cannot accidentally promote packet evidence.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path


BOND_REQUIRED_ORACLE = (
    "trigger_and_capture",
    "effect_and_bomb_interaction",
    "expiry_and_charge_consumption",
    "peer_visible_effect",
    "round_reset_and_relogin",
)
SENSOR_REQUIRED_ORACLE = (
    "activation_effect",
    "duration_and_expiry",
    "charge_consumption",
    "peer_visible_effect",
    "round_reset_and_relogin",
)

ACTIVE_ITEM_KINDS = {
    "kart": 40,
    "nitro": 153,
    "fuel": 154,
}

# These two items are not ordinary floor pickups in the KR 00967 client.  The
# static consumer records the item slot, but it does not identify how a match
# grants the item or which physical input arms that slot.  Keep those facts in
# one fail-closed readiness check so a fixture cannot turn a mounted Kart and
# a Ctrl keypress into semantic evidence by itself.
ACTIVE_ITEM_STATIC = {
    "nitro": {"wire_kind": 153, "use_slot": "0x3C", "pickup_outcome": "reject"},
    "fuel": {"wire_kind": 154, "use_slot": "0x40", "pickup_outcome": "reject"},
}
ACTIVE_ITEM_ORACLE_FIELDS = (
    "acquisition",
    "activation_input",
    "effect",
    "charge_consumption",
    "peer_view",
    "round_reset",
)


def active_item_candidate_maps(census_path="docs/content/census.json"):
    """List KR map candidates that mention Nitro/Fuel in static census data.

    A map placement or weighted drop is only a fixture lead.  The census does
    not establish that the current package can grant a dedicated-arm item, nor
    does it identify the activation input or any gameplay oracle.  Keep those
    gaps explicit so this helper cannot turn static map metadata into runtime
    readiness.
    """
    path = Path(census_path)
    raw = path.read_bytes()
    document = json.loads(raw)
    maps = document.get("maps") if isinstance(document, dict) else None
    if not isinstance(maps, list):
        raise ValueError("KR census has no maps list")
    candidates = []
    for row in maps:
        if not isinstance(row, dict) or row.get("family") != "Kart":
            continue
        placements = [
            name for name in row.get("placements", [])
            if name in ("Item/Nitro", "Item/Fuel")
        ]
        drops = [
            {"name": name, "weight": weight}
            for name, weight in row.get("drops", [])
            if name in ("Item/Nitro", "Item/Fuel") and weight > 0
        ]
        if not placements and not drops:
            continue
        candidates.append({
            "map": row.get("name"),
            "family": row.get("family"),
            "category": row.get("category"),
            "placement_items": placements,
            "drop_items": drops,
            "fixture_lead": "floor_placement" if placements else "weighted_drop",
            "source": "kr_static",
            "status": "confirmed",
            "runtime_ready": False,
            "missing_oracle": list(ACTIVE_ITEM_ORACLE_FIELDS),
        })
    return {
        "schema": "qa.active-item-candidates.v1",
        "source": "kr_static",
        "source_path": str(path),
        "source_sha256": hashlib.sha256(raw).hexdigest(),
        "items": {name: dict(value) for name, value in ACTIVE_ITEM_STATIC.items()},
        "candidates": candidates,
        "limitation": (
            "Static placement/drop metadata identifies candidate maps only. "
            "It does not prove acquisition, activation input, effect, charge, "
            "peer view, or round reset/relogin semantics."
        ),
    }


def active_item_runtime_readiness(spec):
    """Return a fail-closed readiness report for Nitro/Fuel runtime fixtures.

    ``use_slot`` is a KR static locator, not a keyboard mapping.  A runtime
    fixture must therefore pin an authoritative acquisition route and each
    semantic oracle before Wine is allowed to enter the match.  Existing raw
    runs remain valid evidence; this helper only prevents another ambiguous
    run from being recorded as an item probe.
    """
    if not isinstance(spec, dict):
        raise ValueError("active_item fixture is missing")
    name = str(spec.get("name", "")).lower()
    kind = int(spec.get("wire_kind", -1))
    static = ACTIVE_ITEM_STATIC.get(name)
    if static is None or kind != static["wire_kind"]:
        raise ValueError(f"active item kind mismatch: {name}={kind}")
    missing = []
    if spec.get("setup_mode") != "vehicle_mount_use":
        missing.append("vehicle_mount_use_setup")
    oracle = spec.get("runtime_oracle")
    if not isinstance(oracle, dict):
        oracle = {}
    for field in ACTIVE_ITEM_ORACLE_FIELDS:
        value = oracle.get(field)
        if not isinstance(value, dict) or value.get("status") != "confirmed":
            missing.append(field)
    return {
        "schema": "qa.active-item-readiness.v1",
        "name": name,
        "wire_kind": kind,
        "use_slot": static["use_slot"],
        "pickup_outcome": static["pickup_outcome"],
        "runtime_ready": not missing,
        "missing_oracle": missing,
        "limitation": (
            "KR static identifies a dedicated use slot but does not establish "
            "the acquisition route or keyboard mapping; mounted lifecycle and "
            "a Ctrl press are insufficient without the listed confirmed oracles."
        ),
    }


def validate_active_item_fixture(fixture, map_payload, rules_payload):
    """Fail closed when an active-item recipe names a different floor item.

    Kart runs previously pinned ``wire_kind=153`` (Nitro) while the generated
    map still placed Fuel ``154``.  That mismatch can only produce a clean
    no-pickup BLOCKED run, so catch it before Wine and retain the exact map
    placement/rules identity in the preflight result.
    """
    spec = fixture.get("active_item")
    if not isinstance(spec, dict):
        raise ValueError("active_item fixture is missing")
    name = str(spec.get("name", "")).lower()
    kind = int(spec.get("wire_kind", -1))
    expected_kind = ACTIVE_ITEM_KINDS.get(name)
    if expected_kind is None or kind != expected_kind:
        raise ValueError(f"active item kind mismatch: {name}={kind}")
    placements = map_payload.get("placements", [])
    expected_name = f"Item/{name.title()}"
    matching = [row for row in placements if row.get("name") == expected_name]
    if not matching:
        raise ValueError(f"{map_payload.get('name')}: missing {expected_name} placement")
    fixed = rules_payload.get("floor", {}).get("fixed", [])
    placement = matching[0]
    expected_floor = [int(placement["y"]), int(placement["x"]), kind]
    if not any(len(row) == 3 and [int(v) for v in row] == expected_floor for row in fixed):
        if any(len(row) == 3 and int(row[2]) == kind for row in fixed):
            raise ValueError(
                f"{map_payload.get('name')}: floor coordinate order mismatch; "
                f"expected row,col,kind={expected_floor}"
            )
        raise ValueError(f"{map_payload.get('name')}: fixed floor has no {kind} ({name})")
    return {
        "status": "PASS",
        "name": name,
        "wire_kind": kind,
        "map": map_payload.get("name"),
        "placement": placement,
        "expected_floor": expected_floor,
        "fixed_floor": [row for row in fixed if len(row) == 3 and int(row[2]) == kind],
    }


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_bond_fixture(fixture, metadata, *, case="ITEM-BOND-TRAP-RUNTIME"):
    """Validate the current Bond/Trap fixture without claiming gameplay."""
    if metadata.get("schema") != "lanboom-qa-item-fixture-v3":
        raise ValueError("Bond fixture metadata schema mismatch")
    if metadata.get("case") != "bond" or not metadata.get("qa_only"):
        raise ValueError("Bond fixture must be marked QA-only")
    if metadata.get("source_server_or_client_modified") is not False:
        raise ValueError("Bond fixture source must remain unmodified")
    placement = metadata.get("placement", {})
    if placement != {"name": "Item/ItemBond", "probability": 100, "x": 1, "y": 11}:
        raise ValueError("Bond fixture placement mismatch")
    if metadata.get("fixed_floor") != [11, 1, 224]:
        raise ValueError("Bond fixture fixed floor mismatch")
    if metadata.get("hidden_floor") != [[11, 3, 69], [11, 4, 69]]:
        raise ValueError("Bond fixture hidden floor mismatch")
    for key in ("source_forest_sha256", "candidate_forest_sha256",
                "candidate_rules_sha256", "pack_manifest_sha256",
                "package_manifest_sha256", "archive_sha256"):
        value = metadata.get(key)
        if not isinstance(value, str) or len(value) != 64:
            raise ValueError(f"Bond fixture missing valid {key}")
    if fixture.get("server", "").endswith("-bond-qa-only-r6.tar.gz") is False:
        raise ValueError("Bond fixture must reference the QA-only r6 archive")
    if fixture.get("semantic_oracle", {}).get("map") != "Forest07":
        raise ValueError("Bond fixture semantic route must target Forest07")
    route = fixture.get("semantic_oracle", {}).get("bond_trap_host_route")
    if not isinstance(route, list) or not route:
        raise ValueError("Bond fixture is missing bounded host route")
    return {
        "schema": "qa.item-bond-trap-readiness.v1",
        "case": case,
        "fixture_status": "PASS",
        "runtime_ready": False,
        "map": "Forest07",
        "fixed_floor": metadata["fixed_floor"],
        "placement": placement,
        "confirmed_wire": [
            "pickup/placement packet 139",
            "item use packet 127/sub0 kind 224",
            "trigger packet 126 and response 168 observed in bounded evidence",
        ],
        "missing_oracle": list(BOND_REQUIRED_ORACLE),
        "limitation": (
            "Fixture identity and the Bond placement/use route are pinned, but "
            "KR evidence does not establish Trap capture, effect duration, "
            "charge rules, peer-visible effect, or reset/relogin behavior."
        ),
    }


def validate_sensor_fixture(fixture, metadata, *, case="ITEM-SENSOR-USE"):
    """Validate the current Sensor fixture without claiming reveal semantics."""
    if metadata.get("schema") != "lanboom-qa-item-fixture-v3":
        raise ValueError("Sensor fixture metadata schema mismatch")
    if metadata.get("case") != "sensor" or not metadata.get("qa_only"):
        raise ValueError("Sensor fixture must be marked QA-only")
    if metadata.get("source_server_or_client_modified") is not False:
        raise ValueError("Sensor fixture source must remain unmodified")
    placement = metadata.get("placement", {})
    if placement != {"name": "Item/ItemSensor", "probability": 100, "x": 1, "y": 11}:
        raise ValueError("Sensor fixture placement mismatch")
    if metadata.get("fixed_floor") != [11, 1, 152]:
        raise ValueError("Sensor fixture fixed floor mismatch")
    if metadata.get("hidden_floor") != [[11, 3, 69], [11, 4, 69]]:
        raise ValueError("Sensor fixture hidden floor mismatch")
    for key in ("source_forest_sha256", "candidate_forest_sha256",
                "candidate_rules_sha256", "pack_manifest_sha256",
                "package_manifest_sha256", "archive_sha256"):
        value = metadata.get(key)
        if not isinstance(value, str) or len(value) != 64:
            raise ValueError(f"Sensor fixture missing valid {key}")
    if not fixture.get("server", "").endswith("-sensor-qa-only-r5.tar.gz"):
        raise ValueError("Sensor fixture must reference the QA-only r5 archive")
    return {
        "schema": "qa.item-sensor-readiness.v1",
        "case": case,
        "fixture_status": "PASS",
        "runtime_ready": False,
        "map": "Forest07",
        "fixed_floor": metadata["fixed_floor"],
        "placement": placement,
        "confirmed_wire": ["pickup packet 124", "six activation packets 127/sub0 kind 152"],
        "missing_oracle": list(SENSOR_REQUIRED_ORACLE),
        "limitation": (
            "Fixture identity and six Sensor activations are pinned, but KR evidence "
            "does not establish the revealed effect duration, expiry, charge rules, "
            "peer-visible effect, or round reset/relogin behavior."
        ),
    }


def build_from_paths(fixture_path, metadata_path, evidence_path=None):
    fixture_path = Path(fixture_path)
    metadata_path = Path(metadata_path)
    fixture = json.loads(fixture_path.read_bytes())
    metadata = json.loads(metadata_path.read_bytes())
    report = validate_bond_fixture(fixture, metadata)
    report["sources"] = {
        "fixture": {"path": str(fixture_path), "sha256": _sha(fixture_path)},
        "metadata": {"path": str(metadata_path), "sha256": _sha(metadata_path)},
    }
    if evidence_path:
        evidence_path = Path(evidence_path)
        evidence = json.loads(evidence_path.read_bytes())
        group11 = evidence.get("control", {}).get("group11", {})
        if group11.get("run") != "run-full-groups":
            raise ValueError("Bond evidence does not identify the full group11 run")
        bond = group11.get("result", {}).get("Bond_224", {})
        if bond.get("status") != "confirmed":
            raise ValueError("Bond evidence is not confirmed")
        report["sources"]["kr_evidence"] = {
            "path": str(evidence_path), "sha256": _sha(evidence_path)
        }
        report["evidence_status"] = "PASS"
    else:
        report["evidence_status"] = "NOT PROVIDED"
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--metadata", type=Path, required=True)
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--case", choices=("bond", "sensor"), default="bond")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.case == "bond":
        report = build_from_paths(args.fixture, args.metadata, args.evidence)
    else:
        fixture = json.loads(args.fixture.read_bytes())
        metadata = json.loads(args.metadata.read_bytes())
        report = validate_sensor_fixture(fixture, metadata)
        report["sources"] = {
            "fixture": {"path": str(args.fixture), "sha256": _sha(args.fixture)},
            "metadata": {"path": str(args.metadata), "sha256": _sha(args.metadata)},
        }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n",
                        encoding="utf-8")
    print(args.out)


if __name__ == "__main__":
    main()
