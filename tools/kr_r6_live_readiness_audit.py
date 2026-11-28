"""Audit live Wine readiness evidence and disabled kr-service opt-ins."""

from __future__ import annotations

import argparse
from itertools import takewhile
import json
import re
import sys
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
SCHEMA = "kre.kr-r6-live-readiness-audit.v1"
F2 = "docs/evidence/item-families/f2-wine-probe-r5.json"
F3 = "docs/evidence/item-families/f3-wine-probe-r5e.json"
SERVICE_FILES = (
    "rust/crates/kr-service/src/account_serving.rs",
    "rust/crates/kr-service/src/room.rs",
    "rust/crates/kr-service/src/room_io.rs",
)
HASH = re.compile(r"^[0-9a-f]{64}$")
BUILD = "KR 00967"

# These are configuration gates, rather than ordinary runtime state.  The
# serde defaults are part of the contract: an omitted deployment option must
# not silently turn on an unaccepted Phase-B or diagnostic path.
OPT_IN_FIELDS = (
    (SERVICE_FILES[0], "economy_profile_path", "Option", None),
    (SERVICE_FILES[0], "f6_events_policy", "Option", None),
    (SERVICE_FILES[0], "f4_extended_policy", "Option", None),
    (SERVICE_FILES[0], "f3_pve_policy", "Option", None),
    (SERVICE_FILES[0], "f7_custom_map_policy", "Option", None),
    (SERVICE_FILES[0], "f5_social_policy", "Option", None),
    (SERVICE_FILES[0], "emit_lucci_135", "bool", False),
    (SERVICE_FILES[0], "emit_f4_profile_23", "bool", False),
    (SERVICE_FILES[0], "project_own291_level", "bool", False),
    (SERVICE_FILES[0], "unlock_all_catalog", "bool", False),
    (SERVICE_FILES[0], "web_shop", "Option", None),
    (SERVICE_FILES[2], "allow_class_c_characters", "bool", False),
    (SERVICE_FILES[2], "allow_f1e_dynamic_scripts", "bool", False),
    (SERVICE_FILES[2], "f2_modes", "Option", None),
    (SERVICE_FILES[2], "four_owner_bombs", "bool", False),
    (SERVICE_FILES[2], "four_life_reports", "bool", False),
    (SERVICE_FILES[2], "four_results", "bool", False),
    (SERVICE_FILES[2], "four_abort_room", "bool", False),
    (SERVICE_FILES[2], "eight_battle", "bool", False),
    (SERVICE_FILES[2], "eight_team_layout", "Option", None),
    (SERVICE_FILES[2], "ninth_admission_probe", "bool", False),
    (SERVICE_FILES[2], "diagnostic_coop_room_mode", "Option", None),
    (SERVICE_FILES[2], "allow_coop_single_team_start", "bool", False),
)


class AuditError(ValueError):
    """Malformed evidence or an unsafe default."""


def _objects(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise AuditError("duplicate JSON key")
        result[key] = value
    return result


def _invalid_constant(_value: str) -> None:
    raise AuditError("non-JSON numeric constant")


def _read_json(root: Path, locator: str) -> dict[str, Any]:
    path = root / locator
    try:
        value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=_objects,
                           parse_constant=_invalid_constant)
    except (OSError, ValueError, RecursionError) as exc:
        raise AuditError(f"invalid evidence JSON: {locator}") from exc
    if not isinstance(value, dict):
        raise AuditError(f"evidence must be an object: {locator}")
    return value


def _text(root: Path, locator: str) -> str:
    try:
        return (root / locator).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise AuditError(f"missing Rust source: {locator}") from exc


def _require(condition: bool, message: str) -> None:
    if not condition:
        raise AuditError(message)


def _sha(value: Any, locator: str) -> None:
    _require(isinstance(value, str) and HASH.fullmatch(value) is not None,
             f"invalid SHA-256 at {locator}")


def _required(value: Any, keys: tuple[str, ...], locator: str) -> None:
    _require(isinstance(value, dict), f"{locator} must be an object")
    missing = [key for key in keys if key not in value]
    _require(not missing, f"{locator} missing keys: {', '.join(missing)}")


def _validate_header(doc: dict[str, Any], schema: str, locator: str) -> None:
    _require(doc.get("schema") == schema, f"{locator} schema mismatch")
    _require(doc.get("source") == "kr_runtime" and doc.get("status") == "confirmed",
             f"{locator} source/status mismatch")
    provenance = doc.get("provenance")
    _required(provenance, ("build", "wine", "binary_manifest"), f"{locator}.provenance")
    _require(provenance["build"] == BUILD, f"{locator} build is not {BUILD}")
    _require(isinstance(provenance["wine"], str) and bool(provenance["wine"]),
             f"{locator}.provenance.wine must be a nonempty string")
    manifest = provenance["binary_manifest"]
    _required(manifest, ("sha256",), f"{locator}.provenance.binary_manifest")
    _sha(manifest["sha256"], f"{locator}.provenance.binary_manifest.sha256")


def _is_int(value: Any, minimum: int = 0) -> bool:
    return type(value) is int and value >= minimum


def _map(run: dict[str, Any], locator: str) -> str:
    name = run.get("map")
    # Only map identifiers, never evidence paths or free-form errors, reach output.
    _require(isinstance(name, str) and re.fullmatch(r"[A-Za-z0-9_]+", name) is not None,
             f"{locator}.map must be a map identifier")
    return name


def _check_cleanup(cleanup: Any, locator: str) -> None:
    _required(cleanup, ("scratch_removed", "namespace_ended", "deleted_bytes"), locator)
    _require(cleanup["scratch_removed"] is True, f"{locator}.scratch_removed must be true")
    _require(cleanup["namespace_ended"] is True, f"{locator}.namespace_ended must be true")
    _require(_is_int(cleanup["deleted_bytes"]), f"{locator}.deleted_bytes must be a nonnegative integer")


def _validate_f2(doc: dict[str, Any]) -> dict[str, Any]:
    _validate_header(doc, "kre.f2-wine-probe-r5.v1", "f2")
    _required(doc, ("batches", "aggregate"), "f2")
    batches = doc["batches"]
    _require(isinstance(batches, dict), "f2.batches must be an object")
    expected = ("r5c-capong", "r5d-f2modes", "r5b-type107")
    _require(set(batches) == set(expected), "f2 batch set mismatch")
    verified: dict[str, list[str]] = {}
    gate_maps = []
    pre_start_maps = []
    frames = events = 0
    for batch_name in expected:
        batch = batches[batch_name]
        _required(batch, ("batch_summary_sha256", "runs"), f"f2.batches.{batch_name}")
        _sha(batch["batch_summary_sha256"], f"f2.batches.{batch_name}.batch_summary_sha256")
        _require(isinstance(batch["runs"], list) and batch["runs"], f"f2 {batch_name} has no runs")
        seen = set()
        started = []
        for index, run in enumerate(batch["runs"]):
            locator = f"f2.batches.{batch_name}.runs[{index}]"
            _required(run, ("run", "map", "status", "cleanup", "cleanup_sha256"), locator)
            name = _map(run, locator)
            _require(name not in seen and run["run"] == f"{batch_name}/{name}",
                     f"{locator} has a duplicate map or invalid run ID")
            seen.add(name)
            _require(run["status"] in ("ok", "failed"), f"{locator}.status is invalid")
            _check_cleanup(run["cleanup"], f"{locator}.cleanup")
            _sha(run["cleanup_sha256"], f"{locator}.cleanup_sha256")
            if batch_name == "r5b-type107":
                _require(run["status"] == "failed"
                         and run.get("client_start_button_observed") is True
                         and _is_int(run.get("c2s_104_emitted"), 1)
                         and run.get("server_gate") == "allow_coop_single_team_start pending",
                         f"{locator} lacks the recorded client Start and server gate stop")
                gate_maps.append(name)
            elif run["status"] == "ok":
                _sha(run.get("capture_analyzed_sha256"), f"{locator}.capture_analyzed_sha256")
                _required(run, ("tcp_frames", "normalized_events"), locator)
                _require(_is_int(run["tcp_frames"], 1) and _is_int(run["normalized_events"], 1),
                         f"{locator} lacks capture totals")
                frames += run["tcp_frames"]
                events += run["normalized_events"]
                counts = run.get("opcode_counts")
                start_load = ("C2S_104", "S2C_121", "C2S_99", "S2C_153")
                _required(counts, start_load, f"{locator}.opcode_counts")
                _require(all(_is_int(counts[op], 1) for op in start_load),
                         f"{locator} lacks start/load capture counts")
                started.append(name)
            else:
                pre_start_maps.append(name)
        if batch_name != "r5b-type107":
            verified[batch_name] = sorted(started)
    aggregate = doc["aggregate"]
    counts = {
        "started_ok": sum(map(len, verified.values())),
        "capture_runs": sum(map(len, verified.values())),
        "capture_tcp_frames": frames,
        "capture_normalized_events": events,
        "pre_start_or_gate_stop": len(pre_start_maps) + len(gate_maps),
    }
    _required(aggregate, (*counts, "cleanup_all_scratch_removed"), "f2.aggregate")
    _require(aggregate["cleanup_all_scratch_removed"] is True, "f2 aggregate cleanup is not complete")
    for key, count in counts.items():
        _require(_is_int(aggregate[key]) and aggregate[key] == count,
                 f"f2 aggregate {key} disagrees with runs")
    return {
        "verified_maps": verified,
        "r5b_gate_maps": sorted(gate_maps),
        "pre_start_maps": sorted(pre_start_maps),
        "run_count": counts["started_ok"] + counts["pre_start_or_gate_stop"],
        "started_ok": counts["started_ok"],
    }


def _validate_f3(doc: dict[str, Any]) -> dict[str, Any]:
    _validate_header(doc, "kre.f3-wine-probe-r5e.v1", "f3")
    _required(doc, ("r5e_coop_pve", "f4_b1_profile23_v1"), "f3")
    coop = doc["r5e_coop_pve"]
    _required(coop, ("config", "successful_maps", "pre_room_failures", "not_emitted",
                     "batch_summary_sha256", "arena_sequence"), "f3.r5e_coop_pve")
    _sha(coop["batch_summary_sha256"], "f3.r5e_coop_pve.batch_summary_sha256")
    config = coop["config"]
    _required(config, ("allow_coop_single_team_start", "sha256"), "f3.r5e_coop_pve.config")
    _sha(config["sha256"], "f3.r5e_coop_pve.config.sha256")
    _require(config["allow_coop_single_team_start"] is True,
             "f3 r5e config did not record the coop opt-in")
    _require(coop["arena_sequence"] == [104, 121, 99, 153], "f3 r5e arena sequence mismatch")
    absent = coop["not_emitted"]
    _require(isinstance(absent, list) and all(_is_int(op, 1) for op in absent)
             and set(absent) == {132, 180, 203, 204, 205, 306} and len(absent) == 6,
             "f3 r5e missing-opcode evidence mismatch")
    seen = set()
    maps = {}
    for key, capture_hash in (("successful_maps", "capture_analyzed_sha256"),
                              ("pre_room_failures", "namespace_sha256")):
        runs = coop[key]
        _require(isinstance(runs, list), f"f3.r5e.{key} must be an array")
        batch_maps = []
        for index, run in enumerate(runs):
            locator = f"f3.r5e.{key}[{index}]"
            _required(run, ("map", "cleanup", "cleanup_sha256", capture_hash), locator)
            _check_cleanup(run["cleanup"], f"{locator}.cleanup")
            for field in ("cleanup_sha256", capture_hash):
                _sha(run[field], f"{locator}.{field}")
            name = _map(run, locator)
            _require(name not in seen, f"{locator} has a duplicate map")
            seen.add(name)
            batch_maps.append(name)
        maps[key] = sorted(batch_maps)
    _require(bool(maps["successful_maps"]), "f3 has no successful coop maps")
    b1 = doc["f4_b1_profile23_v1"]
    _required(b1, ("emit_f4_profile_23", "cleanup", "wire_observation", "analyzer", "tcp_decoded_sha256"),
              "f3.f4_b1_profile23_v1")
    _sha(b1["tcp_decoded_sha256"], "f3.f4_b1_profile23_v1.tcp_decoded_sha256")
    _require(b1["emit_f4_profile_23"] is True, "f3 B1 evidence did not record emit_f4_profile_23")
    _check_cleanup(b1["cleanup"], "f3.f4_b1_profile23_v1.cleanup")
    wire = b1["wire_observation"]
    _required(wire, ("both_roles", "s2c_23", "s2c_135", "c2s_585", "termination"), "f3.b1.wire_observation")
    for key, fields in (
        ("s2c_23", ("profile23_empty",)), ("s2c_135", ("valid_frames",)),
        ("c2s_585", ("frames",)), ("termination", ("before_room_setup", "opcode")),
    ):
        _required(wire[key], fields, f"f3.b1.wire_observation.{key}")
    _require(wire["both_roles"] is True and wire["s2c_23"]["profile23_empty"] is True
             and _is_int(wire["s2c_135"]["valid_frames"], 2) and _is_int(wire["c2s_585"]["frames"], 2)
             and wire["termination"]["before_room_setup"] is True and wire["termination"]["opcode"] == 585,
             "f3 B1 S2C 23 observation is incomplete")
    analyzer = b1["analyzer"]
    _required(analyzer, ("capture_sha256", "packet23", "shop", "mypage"), "f3.b1.analyzer")
    _require(analyzer["capture_sha256"] == b1["tcp_decoded_sha256"], "f3 B1 capture hash mismatch")
    for key, field in (("packet23", "profile23_populated"), ("shop", "shop_opened"), ("mypage", "mypage_opened")):
        _required(analyzer[key], (field,), f"f3.b1.analyzer.{key}")
        _require(analyzer[key][field] is False, f"f3 B1 {field} evidence mismatch")
    return {
        "coop_pve_maps": maps["successful_maps"],
        "coop_pre_room_failures": maps["pre_room_failures"],
        "coop_arena_sequence": coop["arena_sequence"],
        "coop_opcodes_not_emitted": sorted(absent),
        "b1_profile23": {"s2c_23_empty": True, "s2c_135_valid": True, "c2s_585_observed": True,
                         "shop_opened": False, "mypage_opened": False, "room_setup_reached": False},
        "run_count": len(seen) + 1,
    }


def _check_opt_ins(root: Path) -> list[dict[str, Any]]:
    configs = {}
    for locator in (SERVICE_FILES[0], SERVICE_FILES[2]):
        text = _text(root, locator)
        config = re.search(r"(?ms)^pub struct Config\s*\{\n(.*?)^\}", text)
        _require(config is not None, f"missing Config declaration: {locator}")
        configs[locator] = config[1]
    rows: list[dict[str, Any]] = []
    for locator, field, kind, default in OPT_IN_FIELDS:
        config = configs[locator]
        declaration = re.search(
            rf"(?m)^[ \t]*pub(?:\([^)]*\))?[ \t]+{field}[ \t]*:[ \t]*([^\n]+),[ \t]*$", config
        )
        _require(declaration is not None, f"missing opt-in flag: {locator}:{field}")
        rust_type = declaration[1].strip()
        type_matches = rust_type == "bool" if kind == "bool" else re.fullmatch(r"Option<.+>", rust_type) is not None
        _require(type_matches, f"{locator}:{field} has an unexpected type")
        before = map(str.strip, reversed(config[:declaration.start()].splitlines()))
        attrs = [line for line in takewhile(lambda line: not line or line.startswith(("#[", "///")), before)
                 if line.startswith("#[serde")]
        _require(attrs == ["#[serde(default)]"], f"{locator}:{field} must use plain #[serde(default)]")
        rows.append({"file": locator, "field": field, "default": default, "status": "default-disabled"})
    # Room::default is a second, concrete fail-closed fence for the co-op gate.
    room = _text(root, SERVICE_FILES[1])
    default_impl = re.search(r"(?ms)^impl Default for Room\s*\{\n(.*?)^\}", room)
    _require(default_impl is not None and re.search(
        r"(?m)^\s*allow_coop_single_team_start\s*:\s*false\s*,", default_impl[1]) is not None,
             "room default for allow_coop_single_team_start is not false")
    return rows


def audit_repo(root: Path = ROOT) -> dict[str, Any]:
    root = Path(root)
    f2 = _read_json(root, F2)
    f3 = _read_json(root, F3)
    f2_summary = _validate_f2(f2)
    f3_summary = _validate_f3(f3)
    flags = _check_opt_ins(root)
    r5c = f2_summary["verified_maps"]["r5c-capong"]
    r5d = f2_summary["verified_maps"]["r5d-f2modes"]
    r5e = f3_summary["coop_pve_maps"]
    r5e_retry = f3_summary["coop_pre_room_failures"]
    _require(set(f2_summary["r5b_gate_maps"]) == set(r5e + r5e_retry),
             "r5b and r5e Co-op map sets disagree")
    return {
        "schema": SCHEMA,
        "status": "pass",
        "ok": True,
        "build": BUILD,
        "evidence": {
            "f2": {"file": F2, "schema_valid": True, "all_scratch_removed": True, **f2_summary},
            "f3": {"file": F3, "schema_valid": True, "all_scratch_removed": True, **f3_summary},
        },
        "opt_in_flags": flags,
        "unlocked_paths": [
            {"id": "r5c-capong", "maps": r5c, "map_count": len(r5c), "status": "start-load"},
            {"id": "r5d-f2modes", "maps": r5d, "map_count": len(r5d), "status": "start-load"},
            {"id": "r5b-type107", "maps": f2_summary["r5b_gate_maps"],
             "map_count": len(f2_summary["r5b_gate_maps"]), "status": "client-start-server-gate-stop"},
            {"id": "r5e-coop-pve", "maps": r5e, "map_count": len(r5e), "status": "start-load-with-opt-in"},
            {"id": "f4-b1-profile23-v1", "status": "empty-profile-wire-with-opt-in"},
        ],
        "next_live_wine_verification_targets": [
            {"id": "f2-start-load-retry", "maps": f2_summary["pre_start_maps"],
             "target": "Repeat runs that stopped before start."},
            {"id": "f2-full-round", "maps": sorted(r5c + r5d),
             "target": "Verify win rules, synchronization, results and return (175/180)."},
            {"id": "f3-coop-start-load-retry", "maps": r5e_retry,
             "target": "Retry the pre-room failures with single-team start enabled."},
            {"id": "f3-pve-gameplay", "maps": r5e, "opcodes_not_emitted": f3_summary["coop_opcodes_not_emitted"],
             "target": "Verify spawn, monster actions and update authority, clear, and rewards."},
            {"id": "b1-populated-profile",
             "target": "Verify a populated S2C 23, MyPage and Shop, and progression past the C2S 585 stage guard."},
        ],
        "scope": "Checks tracked local KR Wine observations and Rust source defaults. "
                 "It does not verify raw captures or establish original-server authority.",
    }


class _Parser(argparse.ArgumentParser):
    def error(self, message: str) -> None:
        # argparse's default error prints untrusted argument values.
        super().error("expected --check and/or --json")


def main(argv: list[str] | None = None, *, root: Path = ROOT) -> int:
    parser = _Parser(prog="kr_r6_live_readiness_audit.py", description=__doc__, allow_abbrev=False)
    parser.add_argument("--check", action="store_true", help="run the fail-closed audit")
    parser.add_argument("--json", action="store_true", help="emit deterministic JSON")
    args = parser.parse_args(argv)
    try:
        result = audit_repo(root)
    except AuditError as exc:
        result = {"schema": SCHEMA, "status": "fail", "ok": False, "error": str(exc)}
    if args.json:
        print(json.dumps(result, ensure_ascii=False, sort_keys=True, separators=(",", ":")))
    elif result["ok"]:
        print("PASS: R6 live Wine readiness and opt-in audit")
    else:
        print(f"FAIL: {result['error']}", file=sys.stderr)
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
