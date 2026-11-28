"""Audit the KR 00967 F6 trigger and reward anchors without running the client.

The Rust codecs are bounded candidates. The newer 418 handler and 174 layout
come from the observed, mismatched IDB in #896 and remain evidence only.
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
FLOW = CONTENT / "f6-f7-events-custommap-wire-flow-re.json"
TRIGGERS = CONTENT / "f6-event-trigger-and-reward-wire-re.json"
WIRE = Path("rust/crates/kr-wire/src/kr00967/f6_events.rs")
RUNTIME = Path("rust/crates/kr-service/src/f6_runtime.rs")
POLICY = Path("rust/crates/kr-service/src/f6_policy.rs")
EXCLUDED = "PCRoomBenefit"
EXCLUSION = f"{EXCLUDED} is excluded by policy."
WIRE_STATUS = "policy_runtime_only_pending_client_capture"
PENDING = "F6EventWireStatus :: StaticCandidatePendingCapture"

# Canonical evidence pins also cover fields without Rust codecs, including
# reward branches and the recorded IDB mismatch. Review drift before repinning.
EVIDENCE_PINS = {
    "#858": (FLOW, "c392f488e61b079304b95a6bd8c845f56394352a9b57ab6e73c338d505d643d1"),
    "#896": (TRIGGERS, "ef1ae2e09d4bccd77d419d21a4335ce9f984083a576ab5c5e2efacce6bcafa36"),
}

# A token pin catches additions and bypasses even when the old anchor still
# exists. Only the ordinary inline unit-test module is outside the policy pin.
RUST_PINS = {
    WIRE: "9d396de37217cb6b76f2a3c7517cf47fd3cc7310299bf9deac194dd381162c24",
    RUNTIME: "d53053f483c0eae373bc3981ac272ef58216009ca01a1e2afc56ed040481f6f3",
    POLICY: "dcf2dbbceb9a980a98694b93aae9fb2f1e0072611bff20dd3afd5b3849607929",
}
RUST_TOKEN = re.compile(
    r'(?P<comment>//[^\n]*)|"(?:\\.|[^"\\])*"|\w+|'
    r'\.\.=|\.\.|::|->|=>|==|!=|<=|>=|&&|\|\||\+=|-=|[^ \t\n\r]',
)


class AuditError(ValueError):
    """An input could not be verified against the reviewed contract."""


class ArgumentParser(argparse.ArgumentParser):
    def error(self, _message):
        # argparse otherwise echoes unexpected arguments verbatim.
        super().error("expected --check and/or --json")


def require(condition, label):
    if not condition:
        raise AuditError(f"{label}: missing or drifted anchor")


def read_input(root, relative, label):
    try:
        return (root / relative).read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise AuditError(f"{label}: cannot read {relative.as_posix()}") from None


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


def reject_constant(_value):
    raise ValueError("invalid JSON number")


def digest(value):
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def load_evidence(root):
    records = {}
    for issue, (path, pin) in EVIDENCE_PINS.items():
        raw = read_input(root, path, issue)
        try:
            record = json.loads(raw, object_pairs_hook=unique_object, parse_constant=reject_constant)
            canonical = json.dumps(record, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
        except (ValueError, RecursionError):
            raise AuditError(f"{issue}: malformed evidence JSON") from None
        require(digest(canonical) == pin, f"{issue} pinned evidence")
        records[issue] = record
    return records["#858"], records["#896"]


def rust_tokens(source):
    # A small lexer for the reviewed source forms, not a Rust parser. Keep
    # strings intact (including the trigger note) and retain unknown syntax
    # as tokens so it requires review.
    return [match[0] for match in RUST_TOKEN.finditer(source) if not match.lastgroup]


def policy_production(tokens):
    marker = ["#", "[", "cfg", "(", "test", ")", "]", "mod", "tests", "{"]
    starts = [i for i, token in enumerate(tokens) if token == "#" and
              tokens[i:i + len(marker)] == marker]
    require(len(starts) == 1, "f6_policy.rs inline test boundary")
    start = starts[0]
    depth = 1
    for i in range(start + len(marker), len(tokens)):
        depth += (tokens[i] == "{") - (tokens[i] == "}")
        if depth == 0:
            return tokens[:start] + tokens[i + 1:]
    raise AuditError("f6_policy.rs inline test boundary: unclosed module")


def find_one(source, pattern, label):
    matches = re.findall(pattern, source)
    require(len(matches) == 1, label)
    return matches[0]


def check_wire(flow, detail, wire):
    old = flow["f6"]
    dispatch = detail["dispatch"]
    for stage, expected in (
        ("GameStage", old["cgame_dispatch"]["va"]),
        ("LobbyStage", dispatch["419"]["dispatcher"]),
    ):
        require(find_one(wire, rf"Self :: {stage} => (0x[0-9A-F]+) ,", stage) == expected,
                f"{stage} dispatcher VA")
    require(dispatch["321"]["dispatcher"] == dispatch["553"]["dispatcher"]
            == old["cgame_dispatch"]["va"]
            and dispatch["418"]["dispatcher"] == dispatch["419"]["dispatcher"],
            "#858/#896 dispatcher agreement")

    trigger = old["event_321"]
    event_id = detail["s2c_321"]["guard"]["event_id"]
    upper = f"0x{event_id[1]:X}"
    response = trigger["c2s_opcode"]
    require(event_id == [0, 0x14E]
            and trigger["guard"] == f"event_id <= {upper} and matching stage entity accepts"
            and detail["s2c_321"]["entity_accept"]["required_return"] == "nonzero"
            and detail["c2s_174"]["constructor"] == trigger["builder_va"]
            and response == 174,
            "#858/#896 321->174 event ID, entity guard and constructor")
    note = f'"Event ID <= {upper}; accepting stage entity triggers C->S {response}."'
    require(find_one(wire, r':: unmeasured \( GameStage , 321 , (0x[0-9A-F]+) , ("[^"]+") , \)',
                     "321 Rust trigger anchor") == (trigger["handler_va"], note)
            and trigger["handler_va"] == dispatch["321"]["handler"],
            "321 Rust handler VA or 321->174 bound")

    stage_553 = old["stage_553"]
    lobby = old["lobby_418_419"]
    require(lobby["opcodes"] == [418, 419]
            and dispatch["418"]["handler"] == "0xD847C0"
            and dispatch["419"]["handler"] == lobby["handler_va"] == "0xD852C0",
            "#858/#896 known 418 handler split")
    require(find_one(wire, r":: unmeasured \( LobbyStage , 419 , (0x[0-9A-F]+) ,",
                     "419 Rust anchor") == dispatch["419"]["handler"]
            and stage_553["handler_va"] == dispatch["553"]["handler"],
            "419/553 Rust handler VA")
    for opcode, name, stage, handler, old_widths, new_fields, fields, decoder in (
        (553, "Stage553EventCandidate", "GameStage", stage_553["handler_va"], stage_553["reader"],
         detail["s2c_553"]["body"], ("flag_a", "value", "flag_b"), "decode"),
        (418, "Lobby418PrefixCandidate", "LobbyStage", lobby["handler_va"], lobby["prefix"],
         detail["lobby_common"]["body_prefix"], ("kind", "param", "value"), "decode_prefix"),
    ):
        label = f"{opcode} Rust candidate"
        widths = [field.split()[0] for field in new_fields]
        schema = " ".join(f"pub {field} : {width} ," for field, width in zip(fields, widths))
        size = sum(int(width[1:]) // 8 for width in widths)
        require(widths == old_widths and len(widths) == len(fields)
                and f"pub struct {name} {{ {schema} }}" in wire, f"{label} field order/width")
        require(f"impl {name} {{ pub const OPCODE : u16 = {opcode} ; "
                f"pub const STATUS : F6EventWireStatus = {PENDING} ;" in wire
                and f"stage : {stage} , opcode : {name} :: OPCODE , handler_va : {handler} ," in wire,
                f"{label} opcode, stage, handler or status")
        body = "body" if opcode == 553 else "prefix"
        require(f"fn {decoder} ( {body} : & [ u8 ] ) -> Result < Self , CodecError > "
                f"{{ let {body} = exact_body :: < {size} > ( {body} ) ? ;" in wire,
                f"{label} exact byte count")
    require(stage_553["body_bytes"] == detail["s2c_553"]["body_bytes"] == 4,
            "#858/#896 553 byte count")


def check_policy(flow, detail, wire, runtime, policy):
    require(EXCLUSION in flow["limitations"] and detail["exclusions"] == [EXCLUSION],
            "#858/#896 PCRoomBenefit policy exclusion")
    require(all(EXCLUDED.casefold() not in code.casefold() for code in (wire, runtime)),
            "PCRoomBenefit must not be a wire anchor or runtime reward path")
    for name in ("SYSTEM_NAMES", "EXTENDED_SYSTEM_NAMES"):
        entries = find_one(policy, rf'const {name} : \[ & str ; \d+ \] = \[ ([^\]]+) \] ;',
                           f"f6_policy.rs {name} allowlist")
        require(EXCLUDED.casefold() not in entries.casefold(),
                "PCRoomBenefit must not be on either policy allowlist")
    require(f'const EXCLUDED_SYSTEM : & str = "{EXCLUDED}" ;' in policy
            and "if system . eq_ignore_ascii_case ( EXCLUDED_SYSTEM ) { "
                "return Err ( QuotaRejection :: ExcludedSystem ) ; }" in policy
            and "if name . eq_ignore_ascii_case ( EXCLUDED_SYSTEM ) { return Err" in policy
            and "key . eq_ignore_ascii_case ( EXCLUDED_SYSTEM )" in policy,
            "PCRoomBenefit policy claim, configuration and season-key rejection")
    require(f'const WIRE_STATUS : & str = "{WIRE_STATUS}" ;' in runtime
            and "pub enum F6Reward < ' a > { Lucci { amount : i64 , } , "
                "Item { sku_id : & ' a str , grant : ItemGrant , quantity : u32 , } , }" in runtime,
            "runtime trusted reward fields or wire status")


def audit(root=ROOT):
    root = Path(root)
    flow, detail = load_evidence(root)
    source = detail["source"]
    require(flow["build"] == "KR00967" and detail["build"] == "KR 00967"
            and source["requested_idb_sha256"] == flow["source_artifact"]["sha256"]
            and source["observed_idb_sha256_before_open"] != source["requested_idb_sha256"]
            and source["runtime"] == "not run", "#858/#896 build, IDB identity and capture scope")

    raw = {path: read_input(root, path, path.name) for path in RUST_PINS}
    tokens = {path: rust_tokens(value) for path, value in raw.items()}
    tokens[POLICY] = policy_production(tokens[POLICY])
    code = {path: " ".join(value) for path, value in tokens.items()}
    check_policy(flow, detail, code[WIRE], code[RUNTIME], code[POLICY])
    require(f"`{EXCLUDED}` remains excluded by `F6EventPolicy`." in raw[RUNTIME],
            "runtime PCRoomBenefit exclusion provenance")
    check_wire(flow, detail, code[WIRE])
    for path, pin in RUST_PINS.items():
        require(digest(code[path]) == pin, f"{path.name} reviewed Rust tokens")

    lobby = detail["lobby_common"]
    lucky = detail["s2c_553"]
    return {
        "status": "pass",
        "build": "KR 00967",
        "evidence": {issue: path.as_posix() for issue, (path, _) in EVIDENCE_PINS.items()},
        "sources": [path.as_posix() for path in RUST_PINS],
        "trigger": {
            "s2c_opcode": 321,
            "c2s_opcode": 174,
            "event_id_range": detail["s2c_321"]["guard"]["event_id"],
            "auxiliary_a_range": detail["s2c_321"]["guard"]["auxiliary_a"],
            "entity_acceptance_required": True,
            "c2s_body": detail["c2s_174"]["body"],
            "c2s_body_bytes": detail["c2s_174"]["tail"]["body_bytes"],
            "rust_scope": "anchor_only",
        },
        "rewards": {
            "553": {
                "body": lucky["body"], "body_bytes": lucky["body_bytes"],
                "kind": lucky["kind"], "phase": lucky["phase"],
                "rust_scope": "static_candidate_body",
            },
            **{
                opcode: {
                    "rust_handler": flow["f6"]["lobby_418_419"]["handler_va"],
                    "observed_handler": detail["dispatch"][opcode]["handler"],
                    "body_prefix": lobby["body_prefix"],
                    "conditional_tail": lobby["conditional_tail"],
                    "tail_status": detail[f"s2c_{opcode}"]["tail_status"],
                    "status_keys": detail[f"s2c_{opcode}"]["status_keys"],
                    "inventory_record_offsets": {
                        key: lobby["inventory_record"][key] for key in ("value_offset", "flag_offset")
                    },
                    "rust_scope": "static_candidate_prefix" if opcode == "418" else "anchor_only",
                }
                for opcode in ("418", "419")
            },
        },
        "policy": {
            EXCLUDED: {"excluded": True, "enableable": False},
            "reward_variants": ["Lucci", "Item"],
            "claim_authority": "trusted_server_caller",
            "wire_status": WIRE_STATUS,
        },
        "limits": {
            "idb_identity": "#896 recorded mismatch; details apply to the observed IDB only",
            "runtime_capture": "pending",
            "reply_linkage_to_174": "unknown",
            "original_server_authority": "unknown",
        },
    }


def main(argv=None, *, root=ROOT):
    parser = ArgumentParser(prog="kr_f6_event_trigger_audit.py", description=__doc__,
                            allow_abbrev=False)
    parser.add_argument("--check", action="store_true", help="validate the pinned inputs (default)")
    parser.add_argument("--json", action="store_true", help="emit a machine-readable audit result")
    args = parser.parse_args(argv)
    try:
        result = audit(root)
    except AuditError as error:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(error)}, sort_keys=True))
        else:
            print(f"F6 event trigger audit: {error}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(result, sort_keys=True))
    else:
        print("F6 event trigger audit: PASS (static anchors; #896 IDB mismatch, live capture pending)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
