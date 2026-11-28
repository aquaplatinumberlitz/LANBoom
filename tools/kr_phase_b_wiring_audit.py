"""Read-only Phase B1--B4 evidence to Rust wiring audit.

The audit deliberately reports static RE provenance separately from live
capture.  A number found in an evidence document is therefore never treated
as proof that the original server accepts that packet.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any


ROOT = Path(__file__).resolve().parents[1]
BUILD_NAMES = {"KR00967", "KR 00967"}
PILLAR_GLOBS = {
    "B1": ("f4-*.json",),
    "B2": ("f2-*.json",),
    "B3": ("f3-*.json",),
    "B4": ("f5-*.json", "f6-*.json", "f7-*.json"),
}
WIRE = {
    "B1": ("rust/crates/kr-wire/src/kr00967/cosmetics.rs", "rust/crates/kr-wire/src/kr00967/inventory.rs", "rust/crates/kr-wire/src/kr00967/account.rs", "rust/crates/kr-wire/src/kr00967/battle.rs"),
    "B2": ("rust/crates/kr-wire/src/kr00967/f2_modes.rs", "rust/crates/kr-wire/src/kr00967/battle.rs", "rust/crates/kr-wire/src/kr00967/room.rs"),
    "B3": ("rust/crates/kr-wire/src/kr00967/f3_pve.rs", "rust/crates/kr-wire/src/kr00967/room.rs"),
    "B4": ("rust/crates/kr-wire/src/kr00967/f5_social.rs", "rust/crates/kr-wire/src/kr00967/f6_events.rs", "rust/crates/kr-wire/src/kr00967/custom_map.rs"),
}
SERVICE = {
    "B1": ("rust/crates/kr-service/src/web_shop.rs", "rust/crates/kr-service/src/ingame_tls.rs", "rust/crates/kr-service/src/lib.rs"),
    "B2": ("rust/crates/kr-service/src/room_io.rs", "rust/crates/kr-service/src/room_modes/adapter.rs", "rust/crates/kr-service/src/room_modes/rules.rs", "rust/crates/kr-service/src/room_modes/runtime.rs"),
    "B3": ("rust/crates/kr-service/src/f3_pve_runtime.rs", "rust/crates/kr-service/src/f3_pve_policy.rs", "rust/crates/kr-service/src/room_io.rs"),
    "B4": ("rust/crates/kr-service/src/choco_chat.rs", "rust/crates/kr-service/src/f6_policy.rs", "rust/crates/kr-service/src/f6_runtime.rs", "rust/crates/kr-service/src/custom_map_store.rs", "rust/crates/kr-service/src/web_shop.rs"),
}


class AuditError(ValueError):
    """Malformed evidence, missing source, or a policy invariant failure."""


def _objects(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise AuditError("duplicate JSON key")
        result[key] = value
    return result


def _read_json(path: Path) -> dict[str, Any]:
    try:
        value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=_objects)
    except (OSError, UnicodeDecodeError, json.JSONDecodeError, AuditError) as exc:
        raise AuditError(f"invalid evidence JSON: {path.as_posix()}") from exc
    if not isinstance(value, dict) or not isinstance(value.get("schema"), str) or not value["schema"]:
        raise AuditError(f"evidence schema missing: {path.as_posix()}")
    build = value.get("build")
    if build is not None and build not in BUILD_NAMES and "KR00967" not in str(build):
        raise AuditError(f"evidence build is not KR 00967: {path.as_posix()}")
    return value


def _walk(node: Any, keys: tuple[str, ...] = ()):
    if isinstance(node, dict):
        for key, value in node.items():
            # Dispatch tables in the RE records use opcode numbers as JSON
            # object keys (for example ``dispatch.{"553": ...}``).  Keep
            # those keys in the same measurement stream as ``opcode`` fields.
            if str(key).isdigit():
                yield keys + (str(key),), int(key)
            yield from _walk(value, keys + (str(key),))
            if isinstance(value, int) and not isinstance(value, bool):
                yield keys + (str(key),), value
    elif isinstance(node, list):
        for value in node:
            yield from _walk(value, keys + ("[]",))


def _opcodes(doc: dict[str, Any]) -> list[int]:
    found: set[int] = set()
    for keys, value in _walk(doc):
        text = ".".join(keys).lower()
        leaf = keys[-1].lower()
        # Numeric dict keys under handlers/cases are also useful RE anchors,
        # but exclude ordinary counts, array indexes, and byte widths.
        if re.search(r"(?:opcode|packet|wire|handler|case|dispatch|s2c|c2s|send|receive|source_opcode|type)", text) or leaf.isdigit():
            if 0 <= value <= 4095 and value not in {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 16, 19, 20, 24, 32, 36, 37, 40, 64, 66, 68, 76, 96, 100, 128, 256, 512, 1024}:
                found.add(value)
    return sorted(found)


def _vas(doc: dict[str, Any]) -> list[str]:
    found: set[str] = set()
    for keys, value in _walk(doc):
        if isinstance(value, str) and re.fullmatch(r"0x[0-9A-Fa-f]{4,}", value) and re.search(r"(?:va|rva|address|dispatcher|handler|reader|writer|case|call|jump|site|callee|caller)", ".".join(keys), re.I):
            found.add(value.upper())
    return sorted(found, key=lambda x: (int(x, 16), x))


def _text(root: Path, relative: str) -> str:
    path = root / relative
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        raise AuditError(f"missing Rust source: {relative}") from exc


def _profile_leaks(root: Path) -> list[str]:
    leaks: list[str] = []
    profile_dir = root / "server" / "profiles"
    for path in sorted(profile_dir.glob("f6-*.json")):
        try:
            value = json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=_objects)
        except (OSError, UnicodeDecodeError, json.JSONDecodeError, AuditError) as exc:
            raise AuditError(f"invalid F6 profile: {path.relative_to(root).as_posix()}") from exc
        encoded = json.dumps(value, ensure_ascii=False).casefold()
        # The Rust deserializer rejects even a disabled key: presence means
        # the configuration admitted a system outside the allowlist.
        if "pcroombenefit" in encoded:
            leaks.append(path.relative_to(root).as_posix())
    return leaks


def _check_exclusion(root: Path) -> dict[str, Any]:
    leaks = _profile_leaks(root)
    policy = _text(root, "rust/crates/kr-service/src/f6_policy.rs")
    runtime = _text(root, "rust/crates/kr-service/src/f6_runtime.rs")
    folded = policy.casefold()
    required = ("excluded_system", "pcroombenefit", "excluded by policy")
    missing = [item for item in required if item not in folded]
    if missing or "pcroombenefit" not in runtime.casefold():
        raise AuditError("PCRoomBenefit exclusion guard missing from F6 service")
    return {"profiles": sorted(leaks), "service_modules": ["f6_policy.rs", "f6_runtime.rs"], "enabled": False, "ok": not leaks}


def audit_repo(root: Path = ROOT) -> dict[str, Any]:
    root = Path(root)
    pillars: dict[str, Any] = {}
    for pillar, globs in PILLAR_GLOBS.items():
        paths: list[Path] = []
        for pattern in globs:
            paths.extend((root / "docs/evidence/content").glob(pattern))
        paths = sorted({path for path in paths if path.is_file()}, key=lambda p: p.name)
        if not paths:
            raise AuditError(f"no evidence for {pillar}")
        docs = [(path, _read_json(path)) for path in paths]
        opcodes = sorted({opcode for _, doc in docs for opcode in _opcodes(doc)})
        vas = sorted({va for _, doc in docs for va in _vas(doc)}, key=lambda x: (int(x, 16), x))
        source_text = "\n".join(_text(root, relative) for relative in (*WIRE[pillar], *SERVICE[pillar]))
        wired = [opcode for opcode in opcodes if re.search(rf"(?<![0-9]){opcode}(?![0-9])", source_text)]
        pending = [opcode for opcode in opcodes if opcode not in wired]
        capabilities = [Path(relative).stem for relative in (*WIRE[pillar], *SERVICE[pillar])]
        pending_capabilities = []
        for path, doc in docs:
            encoded = json.dumps(doc, ensure_ascii=False).casefold()
            if any(word in encoded for word in ("next_measurement", "live_capture", "wine_capture", "runtime_pending", "pending_capture")):
                pending_capabilities.append(path.stem)
        pillars[pillar] = {
            "files": [path.relative_to(root).as_posix() for path, _ in docs],
            "evidence_opcodes": opcodes,
            "va_anchors": vas,
            "wired_opcodes": wired,
            "pending_opcodes": pending,
            "wired_capabilities": capabilities,
            "pending_capabilities": sorted(set(pending_capabilities)),
            "live_capture_gap": bool(pending),
        }
    exclusion = _check_exclusion(root)
    return {"schema": "kre.phase-b-wiring-audit.v1", "status": "pass" if exclusion["ok"] else "fail", "build": "KR00967", "ok": exclusion["ok"], "pillars": pillars, "pcr_benefit_exclusion": exclusion}


def main(argv: list[str] | None = None, *, root: Path = ROOT) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="run the read-only audit (default)")
    parser.add_argument("--json", action="store_true", help="emit deterministic JSON")
    args = parser.parse_args(argv)
    try:
        result = audit_repo(root)
        if not result["ok"]:
            raise AuditError("PCRoomBenefit is enabled or admitted by a profile")
    except AuditError as exc:
        payload = {"schema": "kre.phase-b-wiring-audit.v1", "status": "fail", "ok": False, "error": str(exc)}
        if args.json:
            print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    else:
        print("PASS: Phase B1-B4 RE evidence and Rust wiring audit")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
