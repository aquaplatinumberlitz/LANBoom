"""Fast path analyzer for KR 00967 F4 B1 Wine TCP captures.

The input is one JSON object per line.  Both the raw Wine decoder spelling
(``dir``/``body_hex`` and ``S->C``) and the normalized capture spelling
(``direction``/``payload_hex`` and ``S2C``) are accepted.  This tool reports
observations only; static RE clauses are attached as provenance and are not
treated as proof of server acceptance.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any, Iterable, Mapping


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE_FILES = {
    "#857": "docs/evidence/content/f4-shop-mypage-entry-gates-re.json",
    "#867": "docs/evidence/content/f4-packet23-and-shop-handshake-re.json",
    "#876": "docs/evidence/content/f4-shop-catalog-and-lucci-check-re.json",
    "#880": "docs/evidence/content/f4-mypage-equip-519-and-pet-428-re.json",
    "#885": "docs/evidence/content/f4-shop-buy-535-and-gift-wire-re.json",
}
EXPECTED_SCHEMAS = {
    "#857": "kre.f4_shop_mypage_entry_gates_re.v1",
    "#867": "kre.f4_packet23_and_shop_handshake_re.v1",
    "#876": "kre.f4_shop_catalog_and_lucci_check_re.v1",
    "#880": "kre.f4_mypage_equip_519_pet_428_re.v1",
    "#885": "kre-f4-shop-buy-535-gift-229-lucci135-v1",
}
IDB_SHA256 = "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"
HEX = re.compile(r"^[0-9a-fA-F]*$")

SHOP_FLOW = {
    "C2S": (573, 38, 109, 535, 524),
    "S2C": (297, 20, 229),
}
MYPAGE_FLOW = {
    "C2S": (201, 702, 548, 69, 519, 566),
    "S2C": (235, 106, 291, 428),
}
SHOP_ORDER = (573, 297, 38, 109, 20, 535, 524, 229)
MYPAGE_ORDER = (201, 702, 548, 69, 519, 235, 106, 291, 428, 566)
KEEPALIVE = (528, 715, 15)


@dataclass(frozen=True)
class Event:
    direction: str
    opcode: int
    payload: bytes
    line: int


def _direction(value: Any, label: str) -> str:
    if not isinstance(value, str):
        raise ValueError(f"{label}: direction must be C2S or S2C")
    key = value.strip().upper().replace(" ", "")
    aliases = {
        "C2S": "C2S", "C->S": "C2S", "C→S": "C2S", "CLIENT->SERVER": "C2S",
        "CLIENT_TO_SERVER": "C2S", "S2C": "S2C", "S->C": "S2C", "S→C": "S2C",
        "SERVER->CLIENT": "S2C", "SERVER_TO_CLIENT": "S2C",
    }
    try:
        return aliases[key]
    except KeyError:
        raise ValueError(f"{label}: direction must be C2S or S2C") from None


def _payload(value: Any, label: str) -> bytes:
    if not isinstance(value, str):
        raise ValueError(f"{label}: payload_hex must contain complete hex byte pairs")
    compact = re.sub(r"[\s:_-]", "", value)
    if len(compact) % 2 or not HEX.fullmatch(compact):
        raise ValueError(f"{label}: payload_hex must contain complete hex byte pairs")
    try:
        return bytes.fromhex(compact)
    except ValueError:
        raise ValueError(f"{label}: payload_hex must contain complete hex byte pairs") from None


def parse_event(record: Mapping[str, Any], line: int = 1) -> Event:
    """Normalize one raw or normalized decoder record."""
    if not isinstance(record, Mapping):
        raise ValueError(f"event {line}: expected an event object")
    direction_value = record.get("direction", record.get("dir"))
    opcode = record.get("opcode")
    direction = _direction(direction_value, f"event {line}")
    if type(opcode) is not int or opcode < 0:
        raise ValueError(f"event {line}: opcode must be a non-negative integer")
    payload_value = record.get("payload_hex", record.get("body_hex", ""))
    return Event(direction, opcode, _payload(payload_value, f"event {line}"), line)


def parse_capture(raw: bytes | str, label: str = "capture") -> tuple[Event, ...]:
    """Read JSONL (and, for convenience, a JSON array) into normalized events."""
    if isinstance(raw, str):
        raw = raw.encode("utf-8")
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        raise ValueError(f"{label}: expected UTF-8") from None
    if text.lstrip().startswith("["):
        try:
            rows = json.loads(text)
        except json.JSONDecodeError as exc:
            raise ValueError(f"{label}: invalid JSON array at line {exc.lineno}") from None
        if not isinstance(rows, list):
            raise ValueError(f"{label}: expected an event array")
        return tuple(parse_event(row, i) for i, row in enumerate(rows, 1))
    events: list[Event] = []
    for line, value in enumerate(text.splitlines(), 1):
        if not value.strip():
            continue
        try:
            row = json.loads(value)
        except json.JSONDecodeError:
            raise ValueError(f"{label} line {line}: invalid JSONL event") from None
        events.append(parse_event(row, line))
    return tuple(events)


def read_capture(path: Path) -> tuple[tuple[Event, ...], str]:
    try:
        raw = path.read_bytes()
    except OSError:
        raise ValueError(f"could not read capture: {path.name}") from None
    return parse_capture(raw, path.name), hashlib.sha256(raw).hexdigest()


def _masked(payload: bytes, width: int, offset: int) -> int:
    masks = {1: 0x5A, 2: 0xA569, 4: 0x96CA5395}
    end = offset + width
    if end > len(payload):
        raise ValueError("truncated")
    return int.from_bytes(payload[offset:end], "big") ^ masks[width]


def _packet23(payload: bytes) -> dict[str, Any]:
    if payload == b"\0" * 6:
        return {"status": "valid", "layout": "profile23_empty", "flag": 0,
                "record_count": 0, "common_blob_len": 0, "body_length": 6}
    if len(payload) < 6:
        return {"status": "truncated", "layout": "unknown", "body_length": len(payload)}
    candidates: list[tuple[str, int, int, int]] = []
    raw_count = payload[1]
    raw_blob = int.from_bytes(payload[2:6], "little")
    if raw_count <= 64:
        candidates.append(("raw", payload[0], raw_count, raw_blob))
    try:
        candidates.append(("encoded", _masked(payload, 1, 0), _masked(payload, 1, 1), _masked(payload, 4, 2)))
    except ValueError:
        pass
    for encoding, flag, count, blob_len in candidates:
        if count == 0:
            if blob_len == 0 and len(payload) == 6:
                return {"status": "valid", "layout": "profile23_empty", "encoding": encoding,
                        "flag": flag, "record_count": 0, "common_blob_len": 0, "body_length": 6}
            continue
        minimum = 2 + count * 62 + 4 + blob_len + 6
        if count <= 64 and blob_len <= 65536 and len(payload) >= minimum:
            return {"status": "valid", "layout": "profile23_populated", "encoding": encoding,
                    "flag": flag, "record_count": count, "common_blob_len": blob_len,
                    "record_prefix_bytes": count * 62, "body_length": len(payload),
                    "trailing_bytes": len(payload) - minimum}
    return {"status": "invalid", "layout": "unknown", "body_length": len(payload),
            "leading_hex": payload[:6].hex()}


def _packet135(payload: bytes) -> dict[str, Any]:
    if len(payload) != 5:
        return {"status": "invalid", "body_length": len(payload), "layout": "u8_local_index_u32_remain_lucci"}
    raw = (payload[0], int.from_bytes(payload[1:5], "little"))
    try:
        encoded = (_masked(payload, 1, 0), _masked(payload, 4, 1))
    except ValueError:  # pragma: no cover - length was checked above
        encoded = None
    # #885 pins the masked KR primitive.  Keep the unmasked interpretation in
    # the report too, since small synthetic probes are often written raw.
    index, remain = encoded
    return {"status": "valid", "layout": "u8_local_index_u32_remain_lucci",
            "local_index": index, "remain_lucci": remain, "body_length": 5,
            "raw_local_index": raw[0], "raw_remain_lucci": raw[1], "encoding": "encoded"}


def load_evidence(root: Path = ROOT) -> list[dict[str, Any]]:
    """Load the five pinned records and expose only safe provenance fields."""
    result = []
    for issue, relative in EVIDENCE_FILES.items():
        try:
            data = json.loads((root / relative).read_text(encoding="utf-8"))
        except (OSError, UnicodeError, json.JSONDecodeError) as exc:
            raise ValueError(f"evidence {issue}: unavailable") from exc
        if data.get("build") != "KR 00967" or data.get("schema") != EXPECTED_SCHEMAS[issue]:
            raise ValueError(f"evidence {issue}: schema/build drift")
        source = data.get("source")
        if isinstance(source, dict):
            sha = source.get("sha256")
            status = source.get("status")
            kind = source.get("kind")
        else:
            sha = data.get("image_sha256")
            status, kind = data.get("status"), source
        if not isinstance(sha, str):
            sha = data.get("image_sha256") or data.get("ida", {}).get("copy_sha256")
        result.append({"issue": issue, "schema": data["schema"], "build": data["build"],
                       "source": kind or "kr_static", "status": status or "confirmed",
                       "sha256": sha})
    return result


def _route(events: Iterable[Event], table: Mapping[str, tuple[int, ...]], order: tuple[int, ...]) -> dict[str, Any]:
    events = tuple(events)
    seen = {direction: [e.opcode for e in events if e.direction == direction and e.opcode in opcodes]
            for direction, opcodes in table.items()}
    sequence = [e.opcode for e in events if e.opcode in sum(table.values(), ())]
    flat = [opcode for values in seen.values() for opcode in values]
    required = [opcode for opcodes in table.values() for opcode in opcodes]
    positions = [order.index(opcode) for opcode in sequence]
    return {"observed": seen, "observed_opcodes": flat,
            "sequence": sequence, "order_valid": positions == sorted(positions),
            "missing": [opcode for opcode in required if opcode not in flat],
            "complete": all(opcode in flat for opcode in required),
            "active": bool(flat)}


def analyze_events(events: Iterable[Event], *, evidence: list[dict[str, Any]] | None = None,
                   capture_sha256: str | None = None) -> dict[str, Any]:
    events = tuple(events)
    p23 = [_packet23(e.payload) for e in events if e.direction == "S2C" and e.opcode == 23]
    p135 = [_packet135(e.payload) for e in events if e.direction == "S2C" and e.opcode == 135]
    shop = _route(events, SHOP_FLOW, SHOP_ORDER)
    mypage = _route(events, MYPAGE_FLOW, MYPAGE_ORDER)
    keepalive = [e.opcode for e in events if e.opcode in KEEPALIVE]
    profile_unlocked = any(item.get("layout") == "profile23_populated" and item.get("status") == "valid" for item in p23)
    shop_opened = profile_unlocked and shop["active"]
    mypage_opened = profile_unlocked and mypage["active"]
    tooltip_only = bool(keepalive) and not profile_unlocked and not shop["active"] and not mypage["active"]
    report = {
        "schema": "kre.f4_b1_probe_analyzer.v1", "build": "KR 00967",
        "evidence": evidence if evidence is not None else load_evidence(),
        "capture_sha256": capture_sha256,
        "event_count": len(events),
        "packet23": {"observed": len(p23), "frames": p23,
                      "profile23_empty": any(x.get("layout") == "profile23_empty" for x in p23),
                      "profile23_populated": any(x.get("layout") == "profile23_populated" for x in p23),
                      "profile_plus_f8_unlocked": profile_unlocked},
        "balance135": {"observed": len(p135), "frames": p135,
                        "valid": bool(p135) and all(x["status"] == "valid" for x in p135)},
        "shop": {**shop, "shop_opened": shop_opened,
                  "intent_14": any(e.direction == "S2C" and e.opcode == 20 for e in events),
                  "intent_14_basis": "S2C 20 observed; #876 records intent 14 as client context"},
        "mypage": {**mypage, "mypage_opened": mypage_opened},
        "fallback": {"observed": keepalive, "tooltip_only_keepalive": tooltip_only,
                      "opcodes": list(KEEPALIVE)},
        # Flat aliases make quick jq/Wine triage convenient.
        "shop_opened": shop_opened, "mypage_opened": mypage_opened,
        "profile23_empty": any(x.get("layout") == "profile23_empty" for x in p23),
        "profile23_populated": any(x.get("layout") == "profile23_populated" for x in p23),
        "warnings": [],
    }
    report["evidence_hashes"] = {entry["issue"]: entry["sha256"] for entry in report["evidence"]}
    report["balance_135"] = report["balance135"]
    report["fallback_tooltip_only"] = tooltip_only
    if any(x.get("status") != "valid" for x in p23):
        report["warnings"].append("one or more S2C 23 frames failed the documented envelope")
    if (shop["active"] or mypage["active"]) and not profile_unlocked:
        report["warnings"].append("Shop/MyPage packets observed without a valid populated S2C 23 unlock")
    return report


def analyze_capture(path: Path, *, evidence: list[dict[str, Any]] | None = None) -> dict[str, Any]:
    events, digest = read_capture(path)
    return analyze_events(events, evidence=evidence, capture_sha256=digest)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tcp-jsonl", required=True, type=Path, help="tcp-decoded.jsonl capture")
    parser.add_argument("--json", action="store_true", help="emit structured JSON")
    parser.add_argument("--out", type=Path, help="write the report to this path")
    args = parser.parse_args(argv)
    try:
        report = analyze_capture(args.tcp_jsonl)
        rendered = json.dumps(report, ensure_ascii=False, sort_keys=True, indent=2) + "\n"
        if args.out:
            args.out.write_text(rendered, encoding="utf-8")
        if args.json or not args.out:
            print(rendered, end="")
        return 0
    except (OSError, ValueError) as exc:
        if args.json:
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
