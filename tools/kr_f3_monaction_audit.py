"""Audit the pinned B3 static PvE evidence against the KR 00967 Rust candidates.

The audit checks source anchors only. A pass does not establish live packet
routing, original server authority, or a mapping from scripts to server waves.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
CONTENT = Path("docs/evidence/content")
BOSS = CONTENT / "f3-pve-boss-hp-damage-transition-re.json"
AUTHORITY = CONTENT / "f3-pve-monaction-204-authority-re.json"
MONSTER_TABLE = CONTENT / "f3-pve-monster-table-and-stage-progression-re.json"
WIRE = Path("rust/crates/kr-wire/src/kr00967/f3_pve.rs")
RUNTIME = Path("rust/crates/kr-service/src/f3_pve_runtime.rs")

# Canonical JSON pins cover evidence-only anchors too, including the FxMap
# samples, unknown semantics, and the recorded IDB mismatch in #881/#883.
EVIDENCE_PINS = {
    "#870": (BOSS, "d7431dd85dbe4b986fcb593b0486a9ed7e52a92e9641d002f86fb27e24055f69"),
    "#881": (AUTHORITY, "6975f6934a3932922f8ae3f85bf6ae1670222c327458bde5b07d68a8425e5db0"),
    "#883": (MONSTER_TABLE, "78703043ccb3e3bf3dc81a01c1d028556a3c6347484c37c0e0ecead81c52be00"),
}

STATIC_STATUS = "F3WireStatus::StaticCandidatePendingCapture"
JUMP_BRANCHES = {
    132: "6,0xE5D691",
    153: "12,0xE5D4CE",
    175: "30,0xE5D67F",
    180: "34,0xE5D610",
    196: "40,0xE5D741",
    197: "41,0xE5D79B",
    198: "42,0xE5D7AD",
    199: "43,0xE5D7F5",
}

# Review these declarations before updating a pin. Token digests are scoped to
# candidate codecs and the runtime that consumes them. They catch code inserted
# around a guard (e.g. an early return) even if the guard text is still present.
RUST_PINS = {
    WIRE: {
        "pub enum F3WireStatus": "8a9d23ce2d9eacb3dd88dcdd3561d4728d574dcb3fb3ebddb3f70caa0c90bd78",
        "impl F3JumpTableEntry": "6fc6fc6fffef1e472b303e8d6ffcf012d92b9d407bbe98aa28debe34e63272a5",
        "pub fn f3_stage_jump_entry(": "1bb82d21fa416195778fa0664761ea188e2c8f01f03df698c88823a75cc8f44d",
        "pub struct MonActionDelegationCandidate": "884b16f7a9e6388ee72e02b2d0a6a285c83b86990c2d7509a097e1fe20060495",
        "impl MonActionDelegationCandidate": "538566a3aa06a6c6c14eae1cf1c88b38af33d2b4783a9a5869e2334459c2e281",
        "impl MonActionStepReportCandidate": "d45eb215b28d0e4b3835e7a855f62e76072f9ed85a4768555a1144c433e3f958",
        "impl<'a> MonActionReader<'a>": "fe16ffb228017d19d7564b6fee1bbe144d901b45c0e36d5eaa1ccc037d235394",
        "fn append_mon_action_string(": "75248d5ad33831d7c9525f34f46f0ce32af18544a24905008ccce62702415c2b",
        "fn validate_selector(": "ef2cea15ae52bd8443096a74192ad1aeb2b0a0e1f914900bd06fe2a6271496c0",
        "pub enum MonActionStep132Payload": "d638a778a7b23f59ca51b91eae654b9507173385429873caad97391b0b049222",
        "impl MonActionStep132Payload": "bf913101faf6a2b2237dfc29514ac096064a933502789b6d29af2482d501bedf",
        "impl MonActionStep132Candidate": "a5f7f63a95fcced72a3a0b9a3f2ef404f906772f46ee2576ec6f9c3e9973b337",
        "pub enum MonActionStep180Payload": "f63a3d5ec27dde974cdcadf0b8fc0695cb87ab9f8892e28f641efded509a3316",
        "impl MonActionStep180Payload": "6c72bdd4371bc7126a54326a67488fbe8db58227d43118861bbdaa3b2c89764b",
        "impl MonActionStep180Candidate": "be29b166e339a646a996f90cab6c86718f5a36d90411d8b02e72f08ef001ff83",
        "fn exact_body<": "19da785a2937835e84001c30c0a6d6ebdd5eefe981e8670ee0eb79d0e578bfca",
        "impl MonsterAttackReqCandidate": "3c07b17c45ff3b306178df1932aa6c47646b2fcd3cdfa05cfad69f9a8ce57f04",
    },
    RUNTIME: {
        "impl Limits": "0c949a1319b89766b4a7888e4ad870ab9176d288d432fac2c2418fb14190b0fb",
        "pub fn inspect_f3_stage_jump(": "82607315f4c592e70299f241647f6ce95b5aa75a309da3cf53eae6150d99bd95",
        "pub enum MonActionBodyCandidate": "d3f3adfa39a0835d828a8be335b958bad1fc1fd8bf6c68506064a85961321a34",
        "impl MonActionBodyCandidate": "5b281bee229701f51dfb9a07bcc01259f2be60834c8e683a338ff919e6289f22",
        "pub fn validate_mon_action_body(": "aed2431eb527f51e13c38e1b4f142aa5dba274ac6f1262b7ae600e783cc6237a",
        "impl DispatchEvidence": "f9bb86f1c47173b195d124658a61bfb356357c82bc19c21dd3aaba13f6b3e763",
        "impl F3PveRuntime": "d1638df3f7d0403d44de17bff0fcc99990c107872f4c1eee6c11eb8fc05a20b2",
        "impl F3PveRegistry": "be0d825f82d14a9c8c69cc23d9f1a6e4a7d858714e264df76a8b25372ec2ae6f",
    },
}

# This is a source anchor check, not a Rust parser. Keep strings intact and
# ignore comments and formatting in the declarations under audit.
RUST_LEXEME = re.compile(
    r'(?P<comment>//[^\n]*|/\*.*?\*/)|"(?:\\.|[^"\\])*"|\w+|'
    r'::|=>|->|\.\.=|\.\.|&&|\|\||==|!=|>=|<=|\+=|-=|[^\s]',
    re.DOTALL,
)


class AuditError(ValueError):
    """A required source or anchor is unreadable, missing, or changed."""


def require(condition, label):
    if not condition:
        raise AuditError(f"{label}: missing or drifted anchor")


def digest(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def read_input(root, relative, label):
    try:
        return (root / relative).read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise AuditError(f"{label}: cannot read {relative.as_posix()}") from None


def unique_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("duplicate JSON key")
    return result


def reject_constant(_value):
    raise ValueError("invalid JSON number")


def load_evidence(root):
    records = {}
    for issue, (relative, expected) in EVIDENCE_PINS.items():
        raw = read_input(root, relative, issue)
        try:
            record = json.loads(raw, object_pairs_hook=unique_object, parse_constant=reject_constant)
            canonical = json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
        except (ValueError, RecursionError):
            raise AuditError(f"{issue}: malformed evidence JSON") from None
        require(digest(canonical) == expected, f"{issue} pinned evidence ({relative.as_posix()})")
        records[issue] = record
    return records


def strip_comments(source):
    # Blanking rather than deleting prevents two tokens from being joined.
    def blank(match):
        if match.lastgroup == "comment":
            return re.sub(r"[^\n]", " ", match[0])
        return match[0]

    return RUST_LEXEME.sub(blank, source)


def rust_item(source, declaration, suffix=r"(?=\s|$)"):
    starts = list(re.finditer(r"^" + re.escape(declaration) + suffix, source, re.MULTILINE))
    require(len(starts) == 1, f"Rust {declaration}")
    start = starts[0].start()
    depth = 0
    for token in RUST_LEXEME.finditer(source, start):
        if token[0] == "{":
            depth += 1
        elif token[0] == "}":
            depth -= 1
            if depth == 0:
                return source[start:token.end()]
    raise AuditError(f"Rust {declaration}: missing closing brace")


def rust_digest(source):
    return digest("\n".join(match[0] for match in RUST_LEXEME.finditer(source)))


def compact(text):
    return re.sub(r"\s+", "", text)


def initializer(source, pattern, label):
    matches = re.findall(pattern, source, re.MULTILINE | re.DOTALL)
    require(len(matches) == 1, label)
    row = matches[0]
    return compact(row) if isinstance(row, str) else tuple(map(compact, row))


def check_dispatch(wire, records):
    authority = records["#881"]
    boss = records["#870"]["static_anchors"]
    table = records["#883"]
    provenance = rust_item(wire, "impl F3JumpTableProvenance")
    bias = int(authority["ida"]["index_formula"].split(",")[0].split("-")[1])
    actual = initializer(provenance, r"pub const C_GAME_STAGE: Self\s*=\s*Self\s*\{(.*?)\};",
                         "C_GAME_STAGE provenance")
    require(actual == (
        f"on_packet_va:{authority['ida']['dispatcher_va']},"
        f"jump_table_va:{authority['ida']['jump_table_va']},"
        f"opcode_index_subtrahend:{bias},hex_rays_cases:[9,80,135,136,177],"
        f"status:{STATIC_STATUS},"
    ), "C_GAME_STAGE opcode bias, VA or status")

    dispatch = {row["wire"]: row for row in authority["dispatch"]}
    reports = [int(key.removeprefix("c2s_")) for key in authority["writers"]
               if authority["writers"][key].get("prefix")]
    provenance = rust_item(wire, "impl F3MonActionProvenance")
    actual = initializer(provenance, r"pub const CP405_STATIC: Self\s*=\s*Self\s*\{(.*?)\};",
                         "CP405_STATIC provenance")
    require(actual == (
        f"owner_gate_va:{authority['authority']['owner_gate_va']},"
        f"delegation_opcode:{dispatch[204]['wire']},"
        f"step_report_opcodes:[{','.join(map(str, sorted(reports)))}],status:{STATIC_STATUS},"
    ), "204/132/180 CP405_STATIC provenance")

    entries = initializer(wire, r"^pub static C_GAME_STAGE_JUMP_ENTRIES\s*:\s*"
                          r"&\[F3JumpTableEntry\]\s*=\s*&\[(.*?)\];",
                          "C_GAME_STAGE_JUMP_ENTRIES")
    row_pattern = r"F3JumpTableEntry::(handler|fallback|new)\((\d+)(?:,([^()]+))?\),"
    rows = list(re.finditer(row_pattern, entries))
    require("".join(row[0] for row in rows) == entries, "jump table row")
    indexed = {}
    for row in rows:
        kind, case, args = row.groups()
        opcode = int(case) + bias
        require(opcode not in indexed, "duplicate jump table opcode")
        indexed[opcode] = (kind, args)
    require(list(indexed) == sorted(indexed), "jump table opcode order")

    transitions = {row["wire"]: row["va"].split(" -> ")[0] for row in boss["s2c_transition"]}
    expected = {**transitions, 132: authority["s2c_handlers"]["132"]["va"],
                153: table["s2c"]["153"]["va"][0]}
    for opcode, handler in expected.items():
        kind, args = indexed.get(opcode, (None, None))
        require(kind == "handler" and args == f"{JUMP_BRANCHES[opcode]},{handler}",
                f"S2C {opcode} jump table handler")
    # The shared component reader receives 204 after fallback. The recorded
    # subset omits default 203/205; 306 is outside this opcode-minus-20 table.
    require(indexed.get(204) == ("fallback", None), "S2C 204 jump table fallback")
    for opcode in (203, 205, 306):
        require(opcode not in indexed, f"S2C {opcode} recorded jump table scope")

    # Compare the overlapping client observations without assigning wire
    # meaning to the generic HP or sequential stage rules in the runtime.
    require(dispatch[204]["fields"] == boss["owner_204"]["fields"]
            and dispatch[204]["va"] == boss["owner_204"]["va"], "204 client delegation")
    spawn_fields = ["u8 owner_slot" if field == "u8 owner_or_slot" else field
                    for field in dispatch[203]["fields"]]
    require(dispatch[203]["va"] == boss["spawn_203"]["va"] == table["s2c"]["203"]["va"][0]
            and spawn_fields == boss["spawn_203"]["fields"] == table["s2c"]["203"]["fields"],
            "203 spawn/lookup")
    require(dispatch[205]["va"] == boss["remove_205"]["va"]
            and [field.split()[0] for field in dispatch[205]["fields"]]
            == [field.split()[0] for field in boss["remove_205"]["fields"]], "205 opaque update")
    require(dispatch[306]["va"] == authority["ida"]["opcode_306_va"], "306 separate dispatcher")
    require(transitions[180] == table["s2c"]["180"]["va"][0]
            and authority["s2c_handlers"]["180"]["dispatch_case"] + bias == 180, "180 stage context")
    getters = boss["boss_hp_ui"]["object_getters"]
    require([int(getters[key].removeprefix("vtable+")) for key in ("current", "max", "phase_candidate")]
            == table["static_anchors"]["boss_hp_ui"]["virtual_offsets_bytes"], "boss HP/phase getters")

    # The wire uses a local opcode tag for the 204 candidate, and a typed
    # payload instead of a stored kind field for the two C2S candidates.
    for name, fields, local_field in (
        ("MonActionDelegationCandidate", dispatch[204]["fields"], "pubopcode:u32,"),
        ("MonActionStep132Candidate", authority["writers"]["c2s_132"]["prefix"], ""),
        ("MonActionStep180Candidate", authority["writers"]["c2s_180"]["prefix"], ""),
    ):
        expected = local_field
        for field in fields:
            width, field_name = field.split()
            if field_name == "kind":
                expected += f"pubpayload:{name.removesuffix('Candidate')}Payload,"
            else:
                expected += f"pub{'owner_slot' if field_name == 'slot' else field_name}:{width},"
        layout = rust_item(wire, f"pub struct {name}").split("{", 1)[1].removesuffix("}")
        require(compact(layout) == expected, f"{name} field layout")


def audit(root=ROOT):
    root = Path(root)
    records = load_evidence(root)
    sources = {}
    for relative, pins in RUST_PINS.items():
        source = strip_comments(read_input(root, relative, relative.name))
        for declaration, expected in pins.items():
            suffix = "" if declaration.endswith(("(", "<")) else r"(?=\s|$)"
            item = rust_item(source, declaration, suffix)
            require(rust_digest(item) == expected, f"{relative.name} {declaration}")
        sources[relative] = source

    check_dispatch(sources[WIRE], records)
    runtime = sources[RUNTIME]
    limits = initializer(runtime, r"^pub const MAX_STAGES:\s*u16\s*=\s*(.*?);\s*"
                         r"pub const MAX_WAVES:\s*u16\s*=\s*(.*?);\s*"
                         r"pub const MAX_MONSTERS_PER_WAVE:\s*usize\s*=\s*(.*?);\s*"
                         r"pub const MAX_MONSTER_HP:\s*u32\s*=\s*(.*?);", "runtime limits")
    require(limits == ("64", "64", "128", "10_000_000"), "runtime stage/wave/spawn/HP limits")
    return {
        "status": "pass",
        "build": "KR 00967",
        "evidence": {issue: path.as_posix() for issue, (path, _) in EVIDENCE_PINS.items()},
        "sources": [WIRE.as_posix(), RUNTIME.as_posix()],
        "checks": [
            "S2C 204 ownership delegation; C2S 132 MonHost and C2S 180 reports",
            "S2C 132 event handler and S2C 180 stage selection",
            "S2C 203 spawn, 205 opaque update and 306 CreateBoxMon static anchors",
            "Boss HP getters, opaque damage evidence and runtime HP/attack guards",
            "FxMap monster definitions, triggers and runtime wave/stage guards",
        ],
        "limits": {
            "runtime_capture": "pending",
            "original_server_authority": "unknown",
            "203_205_306": "static evidence only; no codec in the MonAction body validator",
            "hp_and_wave_rules": "local runtime policy; no original server rule inferred",
            "idb_identity": "#881 and #883 retain the recorded mismatch",
        },
    }


def main(argv=None, *, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate the pinned inputs (default)")
    parser.add_argument("--json", action="store_true", help="emit a machine-readable result")
    args = parser.parse_args(argv)
    try:
        result = audit(root)
    except AuditError as error:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(error)}, sort_keys=True))
        else:
            print(f"F3 MonAction audit: {error}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(result, sort_keys=True))
    else:
        print("F3 MonAction audit: PASS (static evidence; live capture pending)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
