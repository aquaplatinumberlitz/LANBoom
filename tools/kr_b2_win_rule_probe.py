"""Analyze a KR 00967 Phase B2 Wine TCP capture.

The analyzer reports packet observations and static layout references. Use one
client connection per capture: packet order alone does not establish round
membership, client acceptance, or live server win rules.
"""

from __future__ import annotations

import argparse
from collections import Counter
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import sys
from typing import Any, Iterable, Mapping


SCHEMA = "kre.b2_win_rule_probe.v1"
BUILD = "KR 00967"
START121 = ("S2C", 121)
STAGE_FLOW = (("S2C", 106), START121, ("C2S", 99), ("S2C", 153))
END_FLOW = (("S2C", 175), ("S2C", 180), ("S2C", 241))
KR_UINT_MASK = {1: 0x5A, 2: 0xA569, 4: 0x96CA5395}

ROLE_COMMAND = (
    "kind:u8; 0(a:u8,b:u8), 2/3(slot:u8,table_a:u8,table_b:u8), "
    "4(slot:u8,count:u8,entries[count]:(a:u8,b:u8,value:u32,tail:u16)), 5(slot:u8)"
)
ROLE_SYNC = (
    "0/7(slot:u8), 2(slot_a:u8,slot_b:u8), 3(slot:u8,flag:u8), 4/5(value:u32,a:u8,b:u8), "
    "6(slot:u8,optional count:u8 and grid[count]:(x:u8,y:u8,value:u32)), "
    "8(slot:u8,value:u32,opaque nonempty bonus_wire)"
)

# These names and fields are the exact typed layouts currently present in
# f2_inround.rs.  They describe wire readers only; they do not assign mode
# authority or a server scoring formula.
@dataclass(frozen=True)
class Layout:
    codec: str
    fields: str
    selector_width: int = 0


F2_INROUND = {
    ("S2C", 110): Layout("PackedState110", "slot:u8, packed_state:u32"),
    ("S2C", 186): Layout("ComponentEvent186", "field_a:u8, field_b:u8, value:u32"),
    ("C2S", 159): Layout("CatchTick159", "slot:u8"),
    ("S2C", 182): Layout("HamsterSync182 / RabbitSync182", (
        "slot:u16, a:u16, b:u16, key:u16, value:u16; Rabbit adds flag:u8"
    )),
    ("C2S", 182): Layout("ZombieCommand182", ROLE_COMMAND, 1),
    ("S2C", 185): Layout("RebirthToGhost", "selector:u8 (re-exported from f2_modes)", 1),
    ("S2C", 212): Layout("ZombieSync212", f"subtype:u8; 1(slot:u8); {ROLE_SYNC}", 1),
    ("S2C", 357): Layout("GumihoSync357", (
        f"subtype:u8; 1(slot:u8,flag:u8,secondary_slot:u8 if flag != 0), 9(slot:u8); {ROLE_SYNC}"
    ), 1),
    ("C2S", 236): Layout("GumihoCommand236", ROLE_COMMAND, 1),
    ("S2C", 351): Layout("ColoringSync351", (
        "subtype:u16; tile=(key:u16,x:u16,y:u16,color_a:u8,color_b:u8); "
        "1(token:u16), 2(tile,values:u32[2]), 3(a:u32,b:u32,count:u32,coordinates[count]:u32[2]), "
        "4(counts:u32[2]), 5(count:u16,tiles[count]:tile), 6(slot:u8,value:u32), "
        "7(slot:u8,stamp:u32,duration:u32)"
    ), 2),
    ("C2S", 229): Layout("ColoringCommand229", "kind:u16; 1(token:u16,x:u16,y:u16), 2(values:u32[4])", 2),
    ("S2C", 659): Layout("SuperFighterSync659", (
        "command:u32; 2/21100/21200(entity:u32), 21400(token:u32,pairs:5 × u8[2]), 21500(token:u32)"
    ), 4),
    ("C2S", 256): Layout("SuperFighterReport256", (
        "kind:u8(1|2), token_low_byte:u8, list_value:u32, pairs:u32[2] to end of body"
    ), 1),
    ("S2C", 353): Layout("CapongSync353", (
        "subtype:u16; 0(count:u16,values[count]:u16), 1(scores:u32[2]), 2(value:u32), "
        "4(coord_a:u16,coord_b:u16,a:u32,b:u32), 5(object_index:u32,value:u32), "
        "6(a:u32,b:u32,flag:u8), 7(object_index:u32,coord_a:u32,coord_b:u32,flag:u8), "
        "8(x:u32,y:u32), 9(value:u32)"
    ), 2),
    ("C2S", 231): Layout("CapongCommand231", (
        "kind:u16; 2(value:u32,x:u16,y:u16), 3(a:u32,b:u32,x:u16,y:u16,flag:u8)"
    ), 2),
}

RESULT_LAYOUTS = {
    "175": {
        "native_envelope": "length:u32, encoded serialized_blob[length]; inner result stays opaque",
        "typed_projection": (
            "category:u8 (0..6), outcome:u8 (0..4), bonus:u32, flags:u8; flags bits 0..4 enable "
            "team_scores:u32[2] (category 4 or 6), banner(code:u16,value:u32), rank:u16, mvp_slot:u8, "
            "mission_clear:bool; count:u8, participants[count](slot:u8,identity:u32,score:u32,rank:u16,"
            "flags:u8 (bit 0 MVP, bit 1 mission clear), progression:u8[4]), "
            "extension_length:u16, opaque extension"
        ),
    },
    "180": {
        "special_reader": "consumes no fields",
        "inround_control": "control:u8, policy:u8, flag:u8, mode:u32 if flag != 0",
        "typed_normal_wrapper": "policy:u8, flag:u8, mode:u32 if flag != 0; otherwise reserved:u8 = 0",
    },
    "241": {"role": "lobby refresh; can also appear before a round"},
}

EVALUATOR_CATEGORIES = {
    "infection": {"modes": ["Zombie", "Gumiho"], "state": "role slots; full conversion or human round-end"},
    "team_score_two": {"modes": ["Coloring", "CAPong"], "state": "team scores; exactly two teams"},
    "slot_score": {"modes": ["Hamster", "Rabbit", "Wriggle"], "state": "per-slot scores (or grouped team totals)"},
    "cooperative_objective": {"modes": ["Popcade"], "state": "objectives completed versus required"},
    "team_score_multi": {"modes": ["SuperFighter", "Baseball", "Bula"], "state": "team scores; at least two teams"},
    "kart_finish": {"modes": ["Kart"], "state": "laps and first finish group"},
}


@dataclass(frozen=True)
class Event:
    direction: str
    opcode: int
    payload: bytes | None
    line: int

    @property
    def key(self) -> tuple[str, int]:
        return self.direction, self.opcode


@dataclass(frozen=True)
class Capture:
    events: tuple[Event, ...]
    malformed: tuple[str, ...]
    sha256: str

    def __iter__(self):
        return iter(self.events)

    def __len__(self):
        return len(self.events)

    def __getitem__(self, index):
        return self.events[index]


def _direction(value: Any) -> str:
    if not isinstance(value, str):
        raise ValueError("direction must be C2S or S2C")
    key = value.strip().upper().replace(" ", "")
    aliases = {"C2S": "C2S", "C->S": "C2S", "S2C": "S2C", "S->C": "S2C"}
    if key not in aliases:
        raise ValueError("direction must be C2S or S2C")
    return aliases[key]


def _payload(value: Any) -> bytes:
    if isinstance(value, str):
        try:
            return bytes.fromhex(value)
        except ValueError:
            pass
    raise ValueError("payload_hex/body_hex must contain complete hex byte pairs")


def parse_event(record: Mapping[str, Any], line: int = 1) -> Event:
    if not isinstance(record, Mapping):
        raise ValueError("expected an event object")
    direction = _direction(record.get("direction", record.get("dir")))
    opcode = record.get("opcode")
    if type(opcode) is not int or opcode < 0:
        raise ValueError("opcode must be a non-negative integer")
    # A missing body still permits an opcode observation. Keep it distinct
    # from an explicitly empty body, such as the modeled special 180 branch.
    payload = None
    for field in ("payload_hex", "body_hex"):
        if field in record:
            payload = _payload(record[field])
            break
    return Event(direction, opcode, payload, line)


def parse_capture(raw: bytes | str) -> Capture:
    """Parse JSONL, retaining valid rows when other lines are malformed."""
    if isinstance(raw, str):
        raw = raw.encode("utf-8")
    events: list[Event] = []
    malformed: list[str] = []
    if raw.startswith(b"\xef\xbb\xbf"):
        body = raw[3:]
    else:
        body = raw
    for line, value in enumerate(body.splitlines(), 1):
        if not value.strip():
            continue
        try:
            row = json.loads(value.decode("utf-8"))
            events.append(parse_event(row, line))
        except UnicodeDecodeError:
            malformed.append(f"line {line}: expected UTF-8")
        except (json.JSONDecodeError, RecursionError):
            malformed.append(f"line {line}: invalid JSONL event")
        except ValueError as exc:
            malformed.append(f"line {line}: {exc}")
    return Capture(tuple(events), tuple(malformed), hashlib.sha256(raw).hexdigest())


def _status(observed: bool) -> str:
    return "observed" if observed else "not_observed"


def _opcode_summary(events: list[Event], selector_width: int = 0) -> dict[str, Any]:
    bodies = [event.payload for event in events if event.payload is not None]
    row = {"status": _status(bool(events)), "count": len(events),
           "body_length_counts": dict(Counter(map(len, bodies))),
           "missing_body_count": len(events) - len(bodies)}
    if events:
        row.update(first_line=events[0].line, last_line=events[-1].line)
    if selector_width:
        selectors = [int.from_bytes(body[:selector_width], "big") ^ KR_UINT_MASK[selector_width]
                     for body in bodies if len(body) >= selector_width]
        row.update(selector_counts=dict(Counter(selectors)),
                   short_selector_count=len(bodies) - len(selectors))
    return row


def _progression(events: tuple[Event, ...], flow: tuple[tuple[str, int], ...]) -> dict[str, Any]:
    """Find an ordered subsequence; keep the longest prefix if incomplete."""
    # Keep a preceding room setup across rounds, but never reuse a load ACK
    # or result observed before the next start to complete a later round.
    setup_steps = flow.index(START121) if START121 in flow else 0
    matched: list[Event] = []
    best: list[Event] = []
    for event in events:
        if event.key == START121:
            del matched[setup_steps:]
        if event.key == flow[len(matched)]:
            matched.append(event)
            if len(matched) > len(best):
                best = matched.copy()
            if len(matched) == len(flow):
                break
    return {"status": _status(len(best) == len(flow)),
            "matched": [{"opcode": event.opcode, "line": event.line} for event in best],
            "remaining": [opcode for _, opcode in flow[len(best):]]}


def analyze_events(events: Iterable[Event], *, malformed: Iterable[str] = (),
                   capture_sha256: str | None = None) -> dict[str, Any]:
    normalized = tuple(events)
    buckets: dict[tuple[str, int], list[Event]] = {key: [] for key in (*STAGE_FLOW, *F2_INROUND, *END_FLOW)}
    for event in normalized:
        if event.key in buckets:
            buckets[event.key].append(event)

    def summarize(keys: Iterable[tuple[str, int]]) -> dict[str, Any]:
        return {f"{direction}_{opcode}": _opcode_summary(buckets[direction, opcode])
                for direction, opcode in keys}

    stage_progression = _progression(normalized, STAGE_FLOW)
    round_end = _progression(normalized, END_FLOW)
    malformed_rows = list(malformed)
    warnings = ["malformed capture records were skipped"] if malformed_rows else []
    if round_end["status"] == "not_observed":
        warnings.append("ordered S2C 175 → 180 → 241 was not observed between start boundaries")

    return {
        "schema": SCHEMA,
        "build": BUILD,
        "capture_sha256": capture_sha256,
        "event_count": len(normalized),
        "observation": _status(bool(normalized)),
        "malformed_records": {"count": len(malformed_rows), "errors": malformed_rows[:32]},
        "stage_progression": {**stage_progression, "opcodes": summarize(STAGE_FLOW)},
        "in_round": {
            "status": _status(any(buckets[key] for key in F2_INROUND)),
            "opcodes": {
                f"{direction}_{opcode}": {
                    **_opcode_summary(buckets[direction, opcode], layout.selector_width),
                    "codec": layout.codec,
                    "static_fields": layout.fields,
                }
                for (direction, opcode), layout in F2_INROUND.items()
            },
            "layout_source": "f2_inround.rs (KR 00967)",
            "scope": "Matches by direction and opcode anywhere in the capture; "
                     "selector counts decode only the KR integer prefix. Shared opcodes and body lengths "
                     "do not identify the active component or validate the packet body.",
        },
        "round_end": {**round_end, "opcodes": summarize(END_FLOW), "static_layouts": RESULT_LAYOUTS,
                      "layout_sources": ["f2_inround.rs", "f2_result175.rs"]},
        "static_evaluators": {"source": "f2_mode_evaluators.rs", "status": "design",
                              "observation": "not_observed",
                              "categories": EVALUATOR_CATEGORIES},
        "authority_note": (
            "Static evaluator definitions do not establish live Wine server parity. "
            "Observing end-of-round 175/180/241 is a prerequisite for comparison; the packet "
            "sequence alone does not prove client acceptance, the winning rule, or scoring authority."
        ),
        "warnings": warnings,
    }


def analyze_capture(path: Path) -> dict[str, Any]:
    try:
        raw = path.read_bytes()
    except OSError:
        raise ValueError("could not read capture") from None
    capture = parse_capture(raw)
    return analyze_events(capture.events, malformed=capture.malformed, capture_sha256=capture.sha256)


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
            try:
                args.out.write_text(rendered, encoding="utf-8")
            except OSError:
                raise ValueError("could not write report") from None
        if args.json or not args.out:
            print(rendered, end="")
        return 0
    except ValueError as exc:
        if args.json:
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
