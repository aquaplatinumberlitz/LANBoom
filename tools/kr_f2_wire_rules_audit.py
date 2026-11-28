#!/usr/bin/env python3
"""Fail-closed audit for the pinned KR00967 F2 wire and result evidence.

The audit deliberately treats the B2 findings as static observations.  It
checks that measured codecs and service guardrails agree with those findings,
while rejecting accidental claims that an unmeasured mode wire contract is
implemented.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = {
    "core": Path("docs/evidence/content/f2-core-modes-win-rules-re.json"),
    "result": Path("docs/evidence/content/f2-result175-and-score-banner-re.json"),
    "inround": Path("docs/evidence/content/f2-special-mode-inround-wire-re.json"),
}
WIRE_FILES = (
    Path("rust/crates/kr-wire/src/kr00967/f2_modes.rs"),
    Path("rust/crates/kr-wire/src/kr00967/battle.rs"),
    Path("rust/crates/kr-wire/src/kr00967/room.rs"),
)
SERVICE_FILES = tuple(Path("rust/crates/kr-service/src/room_modes").glob("*.rs"))

FAMILIES = (
    "Zombie", "Coloring", "Hamster", "Rabbit", "Wriggle", "Popcade",
    "Gumiho", "SuperFighter",
)

# These are static observations, not an assertion that a codec exists.
EXPECTED_MODE_OPCODES = {
    "Zombie": {"receive": (212,), "send": (182,)},
    "Coloring": {"receive": (351,), "send": (229,), "shared": (186,)},
    "Hamster": {"receive": (182, 186), "send": (159,)},
    "Rabbit": {"receive": (182, 186), "send": (159,)},
    "Wriggle": {"receive": (93,), "send": (262,)},
    "Popcade": {"receive": (), "send": ()},
    "Gumiho": {"receive": (357,), "send": (236,)},
    "SuperFighter": {"receive": (659,), "send": (256,)},
}

# #884's in-round state synchronization set.  The values are intentionally
# kept separate from the concrete codecs below: static reader evidence is not
# server authority or a runtime capture.
INROUND_OPCODES = (110, 159, 175, 180, 182, 185, 186, 212, 229, 231, 236,
                   256, 262, 351, 353, 357, 659)
CONCRETE_WIRE_MARKERS = {
    175: (r"pub fn rank175_players", r"pub fn rank175_all_dead_players", r"packet\(175"),
    180: (r"pub fn return180", r"selector_reply\([^\n]*180", r"packet\(180"),
    185: (r"RebirthToGhost", r"OPCODE:\s*u32\s*=\s*185"),
}
PRIVATE = re.compile(
    r"(?:/home/|/Users/|[A-Za-z]:[\\/]Users[\\/]|BEGIN [A-Z0-9 ]*PRIVATE KEY|"
    r"\b(?:10\.(?:\d{1,3}\.){2}\d{1,3}|172\.(?:1[6-9]|2\d|3[01])(?:\.\d{1,3}){2}|"
    r"192\.168(?:\.\d{1,3}){2})\b)",
    re.IGNORECASE,
)


def _read_json(root: Path, path: Path) -> dict[str, Any]:
    try:
        value = json.loads((root / path).read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ValueError(f"cannot read {path.as_posix()}: {exc}") from exc
    if not isinstance(value, dict):
        raise ValueError(f"{path.as_posix()} must contain an object")
    return value


def _read_text(root: Path, path: Path) -> str:
    try:
        return (root / path).read_text(encoding="utf-8")
    except OSError as exc:
        raise ValueError(f"cannot read {path.as_posix()}: {exc}") from exc


def _require(condition: bool, message: str, errors: list[str]) -> None:
    if not condition:
        errors.append(message)


def _opcode_literals(text: str) -> set[int]:
    return {int(match) for match in re.findall(r"\b(?:opcode|OPCODE|packet|send|receive)?\s*[:(=]?\s*(\d{2,3})\b", text)}


def _value_at(value: Any, path: tuple[str, ...]) -> Any:
    for key in path:
        if not isinstance(value, dict):
            return None
        value = value.get(key)
    return value


def audit(root: Path = ROOT) -> dict[str, Any]:
    """Return a deterministic report.  No absolute paths are placed in it."""
    root = Path(root)
    errors: list[str] = []
    evidence = {name: _read_json(root, path) for name, path in EVIDENCE.items()}
    wire_text = "\n".join(_read_text(root, path) for path in WIRE_FILES)
    service_dir = root / "rust/crates/kr-service/src/room_modes"
    service_paths = sorted(path.relative_to(root) for path in service_dir.glob("*.rs"))
    service_paths.append(Path("rust/crates/kr-service/src/room_modes/rules.json"))
    service_text = "\n".join(_read_text(root, path) for path in service_paths)
    projection_text = service_text + "\n" + _read_text(root, Path("rust/crates/kr-service/src/room_io.rs"))
    core, result, inround = evidence["core"], evidence["result"], evidence["inround"]

    for name, doc in evidence.items():
        _require(not PRIVATE.search(json.dumps(doc, ensure_ascii=False)),
                 f"{name}: private path or address in evidence", errors)
    _require(not PRIVATE.search(wire_text + service_text + projection_text),
             "implementation sources contain a private path or address", errors)

    for name, doc in evidence.items():
        _require(doc.get("build") == "KR00967", f"{name}: build is not KR00967", errors)
        _require(doc.get("source") == "kr_static", f"{name}: source is not kr_static", errors)
        _require(doc.get("status") == "static_complete_runtime_pending",
                 f"{name}: static/runtime status changed", errors)
    status_by_family = core.get("status_by_family", {})
    _require(isinstance(status_by_family, dict), "core: malformed status_by_family", errors)
    _require(set(status_by_family) == set(FAMILIES),
             "core: family set does not match the pinned B2 scope", errors)
    result_claim_rows = result.get("claims", [])
    _require(isinstance(result_claim_rows, list), "result: malformed claims", errors)
    claims = {row.get("id"): row for row in result_claim_rows if isinstance(row, dict)}
    _require(all(isinstance(row, dict) for row in result_claim_rows),
             "result: malformed claim row", errors)
    for claim_id in ("P299-R1", "P299-R2", "P299-R3", "P299-R4"):
        _require(claim_id in claims, f"result: missing claim {claim_id}", errors)
    inround_claim_rows = inround.get("claims", [])
    _require(isinstance(inround_claim_rows, list), "inround: malformed claims", errors)
    inround_claims = {row.get("id"): row for row in inround_claim_rows if isinstance(row, dict)}
    _require(all(isinstance(row, dict) for row in inround_claim_rows),
             "inround: malformed claim row", errors)
    for claim_id in ("P308-R1", "P308-R2", "P308-R3", "P308-R4"):
        _require(claim_id in inround_claims, f"inround: missing claim {claim_id}", errors)
    for claim_id in ("P299-R1", "P299-R2", "P299-R3"):
        _require(claims.get(claim_id, {}).get("status") == "confirmed",
                 f"result: {claim_id} is no longer confirmed", errors)
    _require(claims.get("P299-R4", {}).get("status") == "unknown",
             "result: P299-R4 must remain unknown", errors)
    for claim_id, expected_status in (("P308-R1", "confirmed"), ("P308-R2", "confirmed"),
                                      ("P308-R3", "design"), ("P308-R4", "unknown")):
        _require(inround_claims.get(claim_id, {}).get("status") == expected_status,
                 f"inround: {claim_id} status drifted", errors)

    artifact_hashes = []
    for name, doc in evidence.items():
        artifacts = doc.get("source_artifacts", {})
        if isinstance(artifacts, dict) and artifacts.get("idb_sha256"):
            artifact_hashes.append(artifacts["idb_sha256"])
    _require(len(set(artifact_hashes)) == 1 and artifact_hashes,
             "evidence: pinned IDA database hashes disagree", errors)

    components = core.get("ida_static", {}).get("components", {})
    special = inround.get("ida_static", {})
    static_opcode_fields = {
        ("zombie", "receive", "opcode"): 212,
        ("zombie", "send", "opcode"): 182,
        ("coloring", "receive", "opcode"): 351,
        ("coloring", "send", "opcode"): 229,
        ("gumiho", "receive", "opcode"): 357,
        ("gumiho", "send", "opcode"): 236,
        ("superfighter", "receive", "opcode"): 659,
        ("superfighter", "send", "opcode"): 256,
    }
    for path, expected in static_opcode_fields.items():
        _require(_value_at(special, path) == expected,
                 f"inround: {'.'.join(path)} drifted from {expected}", errors)
    for family, field, expected in (
        ("Hamster", "receive_182", 182), ("Hamster", "receive_186", 186),
        ("Hamster", "send_159", 159), ("Rabbit", "receive_182", 182),
        ("Rabbit", "receive_186", 186), ("Rabbit", "send_159", 159),
    ):
        group = _value_at(special, ("hamster_rabbit", family.lower()))
        value = group.get(field) if isinstance(group, dict) else None
        _require(isinstance(value, str) and field.endswith(str(expected)),
                 f"inround: {family} {field} drifted from {expected}", errors)
    wriggle = components.get("Wriggle", {}) if isinstance(components, dict) else {}
    _require("S->C 93" in str(wriggle.get("reports", [])) and
             "C->S 262" in str(wriggle.get("reports", [])),
             "core: Wriggle report opcodes drifted", errors)
    for family in FAMILIES:
        _require(family in status_by_family, f"core: missing status for {family}", errors)
        if family == "Popcade":
            row = components.get(family, {})
            _require(row.get("ui_mode") == "19 at 0xC6C080",
                     "core: Popcade UI selector drifted", errors)
        else:
            _require(family in components, f"core: missing component for {family}", errors)

    # Confirm all #884 opcode observations are still present in the evidence,
    # then check that source has not grown a speculative mode codec.
    observed = set()
    for value in EXPECTED_MODE_OPCODES.values():
        for numbers in value.values():
            observed.update(numbers)
    observed.update(INROUND_OPCODES)
    inround_blob = json.dumps({"core": core, "inround": special}, ensure_ascii=False)
    for opcode in sorted(observed):
        _require(re.search(rf"(?<!\d){opcode}(?!\d)", inround_blob) is not None,
                 f"inround: opcode {opcode} disappeared from #884 evidence", errors)

    # 175/180/185 are the only F2-related concrete wire implementations.  The
    # remaining mode opcodes must stay pending until a runtime capture exists.
    concrete = {}
    for opcode, markers in CONCRETE_WIRE_MARKERS.items():
        concrete[str(opcode)] = all(re.search(marker, wire_text + "\n" + projection_text) for marker in markers)
        _require(concrete[str(opcode)], f"kr-wire: concrete opcode {opcode} codec drifted", errors)
    pending = sorted(observed - set(CONCRETE_WIRE_MARKERS))
    for opcode in pending:
        _require(not re.search(rf"(?:packet|OPCODE)\s*[^\n]*\b{opcode}\b", wire_text),
                 f"kr-wire: unmeasured mode opcode {opcode} appears implemented", errors)

    wire_family_presence = {}
    for family in FAMILIES:
        names = ("PopcadeA", "PopcadeB", "PopcadeC") if family == "Popcade" else (family,)
        present = all(re.search(rf'pending\(\s*"{re.escape(name)}"', wire_text) for name in names)
        wire_family_presence[family] = present
        _require(present, f"kr-wire: missing pending F2 family anchor for {family}", errors)
    _require("UnmeasuredPendingWineCapture" in wire_text,
             "kr-wire: F2 family anchors lost their pending status", errors)

    # Every named family must be represented in room_modes, and its rule must
    # remain unknown/unmeasured.  Popcade has A/B/C evaluation descriptors.
    service_presence = {}
    for family in FAMILIES:
        names = (("PopcadeA", "PopcadeB", "PopcadeC") if family == "Popcade"
                 else ("farm_mission",) if family == "Rabbit" else (family,))
        present = all(
            re.search(rf"\b{re.escape(name)}\b", service_text)
            or re.search(rf"\b{re.escape(name[:1].lower() + name[1:])}\b", service_text)
            for name in names
        )
        service_presence[family] = present
        _require(present, f"room_modes: missing fail-closed representation for {family}", errors)
    for marker in ("unknown", "UnsupportedMode", "f2_start_dispatch_unmeasured"):
        _require(marker in service_text, f"room_modes: missing fail-closed marker {marker}", errors)
    mode_wire_literals = sorted(set(INROUND_OPCODES) & _opcode_literals(service_text))
    _require(not mode_wire_literals,
             "room_modes: static mode opcode was promoted to a service wire path", errors)

    # #875 branch facts are checked against the Rust projection points.  The
    # branch/category details remain in evidence; Rust only serializes results.
    _require("E5F610" in json.dumps(result.get("ida_static", {})), "result: 175 handler locator drifted", errors)
    _require("E72490" in json.dumps(result.get("ida_static", {})) and
             "E64950" in json.dumps(result.get("ida_static", {})),
             "result: 180 return branches drifted", errors)
    _require("rank175" in wire_text and "return180" in wire_text,
             "kr-wire: 175/180 projection names are missing", errors)

    return {
        "schema": "kre.f2-wire-rules-audit.v1",
        "build": "KR00967",
        "status": "pass" if not errors else "fail",
        "errors": errors,
        "evidence": {name: path.as_posix() for name, path in EVIDENCE.items()},
        "families": list(FAMILIES),
        "mode_opcodes": EXPECTED_MODE_OPCODES,
        "inround_opcodes": list(INROUND_OPCODES),
        "concrete_wire": concrete,
        "pending_wire_opcodes": pending,
        "service_presence": service_presence,
        "wire_family_presence": wire_family_presence,
        "service_mode_wire_literals": mode_wire_literals,
    }


def run_check(root: Path = ROOT) -> dict[str, Any]:
    report = audit(root)
    if report["errors"]:
        raise ValueError("; ".join(report["errors"]))
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if evidence or implementation drifted")
    parser.add_argument("--json", action="store_true", help="print the report as JSON")
    args = parser.parse_args(argv)
    if not args.check and not args.json:
        parser.error("choose --check and/or --json")
    try:
        report = run_check() if args.check else audit()
    except (OSError, ValueError) as exc:
        if args.json:
            print(json.dumps({"schema": "kre.f2-wire-rules-audit.v1", "status": "fail", "errors": [str(exc)]},
                             ensure_ascii=False, sort_keys=True))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(report, ensure_ascii=False, sort_keys=True))
    else:
        print("PASS: F2 wire/rules audit")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
