"""Phase B4 live-capture analyzer for KR 00967.

The analyzer consumes one decoded TCP frame per JSONL record.  It accepts the
raw decoder keys (``dir``/``body_hex``) and normalized keys
(``direction``/``payload_hex``).  Reports describe bytes observed in a Wine
capture only; static client anchors do not establish server acceptance or
authority.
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


HEX = re.compile(r"^[0-9a-fA-F]*$")

# f5_choco_commands.rs
CHOCO_PACKET_TYPE = 730
CHOCO_SEND_TYPE = 763
CHOCO_TEAM_SEND_TYPE = 259
GUILD_NOTICE_PACKET_TYPE = 614
GUILD_LIST_ID = 0x7003
CHOCO_SUBTYPES = tuple(range(8))
CHOCO_TYPES = {
    ("S2C", CHOCO_PACKET_TYPE): "CHOCOPacket",
    ("C2S", CHOCO_SEND_TYPE): "CHOCO_SEND",
    ("C2S", CHOCO_TEAM_SEND_TYPE): "CHOCO_TEAM_SEND",
}
NOTE_NAMES = {
    0x6001: "Box", 0x6002: "Send", 0x6003: "Process",
    0x6004: "Info", 0x6005: "Box2", 0x6006: "Accuse",
}
FRIEND_NAMES = {
    0x4001: "FriendList", 0x4002: "FriendInfo", 0x4003: "FriendAdd",
    0x4004: "FriendAccept", 0x4005: "FriendBlock", 0x4008: "FriendRemove",
}

# f5-plaza-and-messenger-wire-re.md.  These are packet types observed in the
# static dispatcher/writers; names remain descriptive and do not imply policy.
PLAZA_READERS = {496, *range(498, 519), 521, 522, 525, 643, 644}
# None denotes the counted body of 683.
PLAZA_WRITER_LENGTHS = {
    647: 0, 648: 0, 654: 8, 655: 3, 656: 4, 658: 2,
    679: 2, 680: 4, 681: 7, 683: None, 692: 1,
}

# f6_triggers.rs / f6_events.rs
F6_DIRECTIONS = {321: "S2C", 174: "C2S", 553: "S2C", 418: "S2C", 419: "S2C"}
UINT_MASKS = {1: 0x5A, 2: 0xA569, 4: 0x96CA5395}

# custom_map.rs and the B4 protocol record.  Subtype 31 is the default gap.
CUSTOM_MAP_TYPE = 666
CUSTOM_MAP_SUBTYPES = tuple(range(19, 31)) + tuple(range(32, 39))
CUSTOM_MAP_SUBTYPE_GAP = 31
ROOM_META_OPCODE = 273
TRANSFER_CANDIDATES = (121, 153)
STATIC_REFERENCES = (
    ("p292", "f5-plaza-and-messenger-wire-re",
     "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"),
    ("p307", "f5-choco-chat-friend-guild-commands-re",
     "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"),
    ("p316", "f6-event-trigger-and-reward-wire-re",
     "ab960c78a366845a117d1f3abfbe6e9e0e92fbf3a3ce14fb103794e02a355e27"),
    ("p283", "f6-f7-events-custommap-wire-flow-re",
     "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"),
)
PCR_ROOM_MARKER = re.compile(r"(?<![\w])pc[\s_-]*room[\s_-]*benefit(?![\w])", re.IGNORECASE)


@dataclass(frozen=True)
class Event:
    direction: str
    opcode: int
    payload: bytes
    line: int
    pcr_room_benefit: bool = False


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


def _has_pcr_marker(record: Mapping[str, Any]) -> bool:
    """Recognize an explicit PCRoomBenefit label without interpreting bytes."""
    return any(
        (value is True and PCR_ROOM_MARKER.fullmatch(key)) or
        (key not in {"payload_hex", "body_hex"} and isinstance(value, str)
         and PCR_ROOM_MARKER.search(value))
        for key, value in record.items()
    )


def parse_event(record: Mapping[str, Any], line: int = 1) -> Event:
    if not isinstance(record, Mapping):
        raise ValueError(f"event {line}: expected an event object")
    direction = _direction(record.get("direction", record.get("dir")), f"event {line}")
    opcode = record.get("opcode")
    if type(opcode) is not int or opcode < 0:
        raise ValueError(f"event {line}: opcode must be a non-negative integer")
    payload_value = record.get("payload_hex", record.get("body_hex", ""))
    return Event(direction, opcode, _payload(payload_value, f"event {line}"), line,
                 _has_pcr_marker(record))


def parse_capture(raw: bytes | str, label: str = "capture") -> tuple[Event, ...]:
    """Read JSONL (and a JSON array, for parity with the F4 analyzer)."""
    if isinstance(raw, str):
        raw = raw.encode("utf-8")
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError:
        raise ValueError(f"{label}: expected UTF-8") from None
    if text.lstrip().startswith("["):
        try:
            rows = json.loads(text)
        except json.JSONDecodeError:
            raise ValueError(f"{label}: invalid JSON array") from None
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


def _frame_status(length: int, expected: int, *, exact: bool = False) -> str:
    if length < expected:
        return "truncated"
    if exact and length != expected:
        return "length_mismatch"
    return "matches_static_boundary"


def _uint(body: bytes, offset: int, width: int = 1) -> int:
    return int.from_bytes(body[offset:offset + width], "big") ^ UINT_MASKS[width]


def _leading_marker(body: bytes, known: tuple[int, ...]) -> dict[str, Any]:
    """Report matches at offset zero without asserting placement or encoding."""
    if not body:
        return {"leading_byte": None, "marker_candidates": []}
    return {
        "leading_byte": body[0],
        "marker_candidates": [
            {"value": value, "encoding": encoding}
            for value, encoding in ((body[0], "literal"), (_uint(body, 0), "kr_masked"))
            if value in known
        ],
    }


def _note_envelope(body: bytes, command: int) -> dict[str, Any]:
    """Test the static inner codec only, without inferring an outer opcode."""
    if len(body) < 8:
        return {"frame_status": "truncated"}
    if _uint(body, 0, 4) != command:
        return {"frame_status": "command_mismatch"}
    length = _uint(body, 4, 4)
    return {"declared_payload_length": length,
            "frame_status": _frame_status(len(body), 8 + length, exact=True)}


def _frame(event: Event) -> dict[str, Any]:
    return {"line": event.line, "direction": event.direction, "opcode": event.opcode,
            "body_length": len(event.payload)}


def _f5_frame(event: Event) -> tuple[str, dict[str, Any]] | None:
    opcode = event.opcode
    frame = _frame(event)
    if name := CHOCO_TYPES.get((event.direction, opcode)):
        frame.update(name=name, outer_framing="unmeasured")
        if opcode != CHOCO_TEAM_SEND_TYPE:  # Team chat writer has no pinned subtype.
            frame.update(_leading_marker(event.payload, CHOCO_SUBTYPES))
        return "choco", frame
    if (event.direction, opcode) == ("C2S", GUILD_NOTICE_PACKET_TYPE):
        return "messenger", {**frame, "name": "GuildNotice",
                             **_leading_marker(event.payload, (1, 2, 3, 4))}
    name = FRIEND_NAMES.get(opcode)
    if opcode == GUILD_LIST_ID:
        name = "GuildList"
    elif opcode in NOTE_NAMES:
        name = f"Note{NOTE_NAMES[opcode]}"
        frame["inner_envelope_candidate"] = _note_envelope(event.payload, opcode)
    if name:
        return "messenger", {**frame, "name": name,
                             "match": "system_id_only; outer wire mapping unmeasured"}
    if event.direction == "S2C" and opcode in PLAZA_READERS:
        return "plaza", {**frame, "match": "static_dispatcher_opcode"}
    if event.direction == "C2S" and opcode in PLAZA_WRITER_LENGTHS:
        length = PLAZA_WRITER_LENGTHS[opcode]
        frame["match"] = "static_writer_type"
        if length is not None:
            frame["frame_status"] = _frame_status(len(event.payload), length, exact=True)
        return "plaza", frame
    return None


def _f6_frame(event: Event) -> dict[str, Any]:
    opcode = event.opcode
    body = event.payload
    size = len(body)
    result = {**_frame(event), "integer_profile": "kr_masked_candidate"}
    if opcode in (321, 174):
        result["frame_status"] = _frame_status(size, 4 if opcode == 321 else 10)
        if size < 4:
            return result
        auxiliary_a, auxiliary_b, event_id = _uint(body, 0), _uint(body, 1), _uint(body, 2, 2)
        result["prefix"] = {"auxiliary_a": auxiliary_a, "auxiliary_b": auxiliary_b,
                            "event_id": event_id}
        result["matches_static_guard"] = auxiliary_a <= 24 and event_id <= 0x14E
        if opcode == 321:
            result["entity_tail_length"] = size - 4
        elif size >= 10:
            count = _uint(body, 8, 2)
            result.update(x=_uint(body, 4, 2), y=_uint(body, 6, 2), cell_count=count,
                          frame_status=_frame_status(size, 10 + count * 4, exact=True))
    elif opcode == 553:
        result["frame_status"] = _frame_status(size, 4, exact=True)
        if size >= 4:
            result["fields"] = {"kind": _uint(body, 0), "value": _uint(body, 1, 2),
                                "phase": _uint(body, 3)}
    else:
        result["frame_status"] = _frame_status(size, 7)
        if size < 7:
            return result
        group, status, key = _uint(body, 0), _uint(body, 1, 2), _uint(body, 3, 4)
        result["prefix"] = {"group": group, "status": status, "key": key}
        result["branch_tail_length"] = size - 7
        has_item = status not in (0, 2, 3) if opcode == 418 else status == 1
        if not has_item:
            result["frame_status"] = _frame_status(size, 7, exact=True)
        else:
            result["matches_static_item_group"] = group in (0, 1)
            result["frame_status"] = _frame_status(size, 13)
            if size >= 13:
                text_length = _uint(body, 11, 2)
                result["item_prefix"] = {"extra": _uint(body, 7, 4), "text_length": text_length}
                result["frame_status"] = _frame_status(size, 13 + text_length, exact=True)
    return result


def _f7_frame(event: Event) -> dict[str, Any]:
    markers = _leading_marker(event.payload, (*CUSTOM_MAP_SUBTYPES, CUSTOM_MAP_SUBTYPE_GAP))
    for marker in markers["marker_candidates"]:
        marker["static_dispatch"] = ("default_gap" if marker["value"] == CUSTOM_MAP_SUBTYPE_GAP
                                     else "handled")
    return {**_frame(event), **markers, "outer_framing": "unmeasured"}


def analyze_events(events: Iterable[Event], *, capture_sha256: str | None = None) -> dict[str, Any]:
    event_count = 0
    f5 = {category: [] for category in ("choco", "messenger", "plaza")}
    f6_frames, f6_mismatches, pcr_excluded = [], [], []
    f7_frames, room_meta, transfers = [], [], []
    for event in events:
        event_count += 1
        if event.pcr_room_benefit:
            pcr_excluded.append({**_frame(event), "status": "excluded_by_policy"})
            continue
        if match := _f5_frame(event):
            category, frame = match
            f5[category].append(frame)
        if expected := F6_DIRECTIONS.get(event.opcode):
            if event.direction == expected:
                f6_frames.append(_f6_frame(event))
            else:
                f6_mismatches.append({**_frame(event), "expected_direction": expected})
        if event.opcode == CUSTOM_MAP_TYPE:
            f7_frames.append(_f7_frame(event))
        elif event.direction == "S2C":
            if event.opcode == ROOM_META_OPCODE:
                room_meta.append({**_frame(event), "status": "static_metadata_anchor_only"})
            elif event.opcode in TRANSFER_CANDIDATES:
                transfers.append({**_frame(event), "custom_map_mapping": "unknown"})
    return {
        "schema": "kre.b4_probe_analyzer.v1", "build": "KR 00967",
        "capture_sha256": capture_sha256, "event_count": event_count,
        "evidence_basis": "observed capture records; body interpretations are static candidates",
        "static_references": [
            {"task": task, "protocol": f"docs/protocol/{name}.md", "idb_sha256": sha,
             "source": "kr_static"}
            for task, name, sha in STATIC_REFERENCES
        ],
        "f5": {name: {"frames": frames, "observed": len(frames)} for name, frames in f5.items()},
        "f6": {
            "frames": f6_frames, "observed": len(f6_frames),
            "observed_opcodes": [f["opcode"] for f in f6_frames],
            "direction_mismatches": f6_mismatches,
            "pcr_room_benefit_excluded": len(pcr_excluded),
        },
        "f7": {
            "custom_map_type_666": {"frames": f7_frames, "observed": len(f7_frames),
                                    "handled_subtypes": list(CUSTOM_MAP_SUBTYPES),
                                    "default_gap_subtype": CUSTOM_MAP_SUBTYPE_GAP},
            "room_sync": {"opcode": ROOM_META_OPCODE, "frames": room_meta,
                          "observed": len(room_meta), "custom_map_mapping": "unknown"},
            "transfer_candidates": {"opcodes": list(TRANSFER_CANDIDATES), "frames": transfers,
                                    "observed": len(transfers)},
        },
        "pcr_room_benefit": {"policy": "excluded", "frames": pcr_excluded,
                            "detection": "explicit labels only; no pinned wire opcode"},
        "warnings": ["No server authority or acceptance is inferred from observed frames."],
    }


def analyze_capture(path: Path) -> dict[str, Any]:
    events, digest = read_capture(path)
    return analyze_events(events, capture_sha256=digest)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tcp-jsonl", required=True, type=Path, help="tcp-decoded.jsonl capture")
    parser.add_argument("--json", action="store_true", help="emit structured JSON")
    parser.add_argument("--out", type=Path, help="write the report to this path")
    args = parser.parse_args(argv)
    try:
        rendered = json.dumps(analyze_capture(args.tcp_jsonl), ensure_ascii=False, sort_keys=True, indent=2) + "\n"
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
