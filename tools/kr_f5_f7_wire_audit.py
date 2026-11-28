"""Check the KR 00967 F5/F7 static anchors without enabling wire routes."""

import argparse
import ipaddress
import json
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE_F7 = "docs/evidence/content/f7-custommap-room-load-and-sync-re.json"
EVIDENCE_FLOW = "docs/evidence/content/f6-f7-events-custommap-wire-flow-re.json"
EVIDENCE_F5 = "docs/evidence/content/f5-plaza-and-messenger-wire-re.json"
CUSTOM_MAP_RS = "rust/crates/kr-wire/src/kr00967/custom_map.rs"
F5_SOCIAL_RS = "rust/crates/kr-wire/src/kr00967/f5_social.rs"
CHOCO_CHAT_RS = "rust/crates/kr-service/src/choco_chat.rs"
BUILD = "KR00967"
EXCLUDED = "PCRoomBenefit"
EXCLUSION = "PCRoomBenefit is excluded by policy."
SUBTYPES = (*range(19, 31), *range(32, 39))
GAP = [31]
CUSTOM_MAP_CLASSES = {
    "P_REQ_CHECK_HASH_VALUE", "P_REQ_PUBLISH", "P_REQ_LOAD", "P_REQ_LOAD_SEARCH", "P_REQ_GOOD",
}
UNMEASURED = "CustomMapWireStatus::UnmeasuredWireContract"

# #866's sparse case map is evidence only. Rust's Plaza registry contains map
# families; its CHOCO registry contains RTTI names, not numeric opcodes.
PLAZA_CASES = {
    "496": "0x82DA60", "498": "0x82F6B0", "499": "0x830430", "500": "0x830520",
    "501": "0x830640", "502": "0x8307C0", "503": "0x8308B0", "504": "0x831380",
    "505": "0x8313D0", "506": "0x831760", "507": "0x831890", "508": "0x831B80",
    "509": "0x831F10", "510": "0x8321E0", "511": "0x8323A0", "512": "0x832510",
    "513": "0x832680", "514": "0x8326F0", "515": "0x832810", "516": "0x832B30",
    "517": "0x832C20", "518": "0x833590", "521": "0x831CB0", "522": "0x831B90",
    "525": "0x82DE80", "643": "0x83C840", "644": "0x82F6F0",
}
CHOCO_GATES = {
    "P_CHOCO_CHATMSG": [0, 3, 4],
    "P_CHOCO_GUILDCHATMSG": [1, 4, 5],
    "P_CHOCO_SHOUTMSG": [2, 5, 6],
    "P_CHOCO_WHISPERMSG": [3, 6, 7],
    "P_CHOCO_TEAMCHATMSG": None,
    "P_RES_CHOCO_EVENT": None,
}
CHOCO_SEND = {"chat_guild_shout_whisper": 763, "team_chat": 259}

PRIVATE = re.compile(
    r"/(?:home|Users|root)/|\bocid1\.|-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----", re.I,
)
IP_LITERAL = re.compile(
    r"(?<![\w.])(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?!\w|\.[0-9])"
    r"|(?<![\w:])(?=[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*:)[0-9A-Fa-f:.]+(?![\w:])"
)


class AuditError(ValueError):
    """An error safe to print without echoing input values."""


def require(condition, message):
    if not condition:
        raise AuditError(message)


def reject_private(text, label, *, source_text=False):
    require(not PRIVATE.search(text), f"{label}: private metadata")
    for match in IP_LITERAL.finditer(text):
        token = match[0].rstrip(".")
        if source_text and token == "::":  # Rust path separator.
            continue
        try:
            address = ipaddress.ip_address(token)
        except ValueError:
            continue
        if isinstance(address, ipaddress.IPv6Address):
            address = address.ipv4_mapped or address
        require(address.is_global and not address.is_multicast, f"{label}: private metadata")


def read_text(root, relative):
    path = root / relative
    for candidate in (path, *path.parents):
        if candidate == root:
            break
        require(not candidate.is_symlink(), f"{relative}: expected a regular repo file")
    try:
        require(path.is_file(), f"{relative}: expected a regular repo file")
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise AuditError(f"{relative}: cannot read UTF-8 input") from None
    reject_private(text, relative, source_text=True)
    return text


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON key")
    return result


def invalid_constant(_):
    raise AuditError("invalid JSON constant")


def strings(value):
    """Walk decoded strings and object keys, including escaped spellings."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for key, child in value.items():
            yield key
            yield from strings(child)
    elif isinstance(value, list):
        for child in value:
            yield from strings(child)


def read_evidence(root, relative, schema, status, *, exclusion):
    try:
        doc = json.loads(read_text(root, relative), object_pairs_hook=unique_object,
                         parse_constant=invalid_constant)
        require(isinstance(doc, dict) and
                (doc.get("schema"), doc.get("build"), doc.get("source"), doc.get("status"))
                == (schema, BUILD, "kr_static", status), f"{relative}: evidence identity drift")
        limitations = doc.get("limitations")
        require(isinstance(limitations, list) and all(isinstance(row, str) for row in limitations),
                f"{relative}: malformed limitations")
        mentions = []
        for value in strings(doc):
            reject_private(value, relative)
            if EXCLUDED.casefold() in value.casefold():
                mentions.append(value)
        expected = [EXCLUSION] if exclusion else []
        require(mentions == expected and limitations.count(EXCLUSION) == int(exclusion),
                f"{relative}: PCRoomBenefit exclusion invariant drift")
        return doc
    except (json.JSONDecodeError, RecursionError):
        raise AuditError(f"{relative}: malformed JSON evidence") from None


def rust_block(source, declaration, close, label):
    """Extract a named source block; reject missing or ambiguous declarations."""
    hits = re.findall(r"(?ms)^" + declaration + r"(.*?)^" + close, source)
    require(len(hits) == 1, f"{label}: Rust declaration missing or ambiguous")
    return hits[0]


def compact(source):
    return re.sub(r"\s+", "", re.sub(r"(?m)//[^\n]*", "", source))


def va(value):
    require(isinstance(value, str) and re.fullmatch(r"0x[0-9A-Fa-f]{1,8}", value) is not None,
            "malformed evidence address")
    return int(value, 16)


def check_custom_map(room, flow, source):
    for label, dispatcher in (("#877", room["dispatcher"]), ("#858", flow["dispatcher"])):
        require(type(dispatcher["packet_type"]) is int and dispatcher["packet_type"] == 666
                and dispatcher["status"] == "confirmed", f"{label}: Type 666 dispatcher drift")
        handled, gap = dispatcher["handled_subtypes"], dispatcher["default_gap"]
        require(isinstance(handled, list) and all(type(item) is int for item in handled)
                and handled == list(SUBTYPES), f"{label}: Type 666 handled subtype drift")
        require(isinstance(gap, list) and all(type(item) is int for item in gap)
                and gap == GAP, f"{label}: Type 666 default gap drift")

    handlers = room["dispatcher"]["handlers"]
    require(isinstance(handlers, dict) and handlers.keys() == {str(item) for item in SUBTYPES}
            and handlers == flow["handlers"], "#877/#858: Type 666 handler drift")
    for address in handlers.values():
        va(address)

    def anchor_fields(dispatcher, room_opcode, reader, constructor, handler):
        require(type(room_opcode) is int, "malformed CustomMap room metadata opcode")
        return {
            "dispatcher_va": va(dispatcher["va"]),
            "packet_type": dispatcher["packet_type"],
            "subtype_range": (SUBTYPES[0], SUBTYPES[-1]),
            "upload_ctor_va": va(constructor), "upload_handler_va": va(handler),
            "room_meta_opcode": room_opcode, "room_meta_reader_va": va(reader),
        }

    room_meta = room["room_and_stage"]
    room_upload = room["ui_and_upload"]
    flow_meta = flow["room_map"]
    flow_upload = flow["upload"]
    fields = anchor_fields(room["dispatcher"], room_meta["source_opcode"],
                           room_meta["room_metadata_reader_va"], room_upload["upload_constructor"],
                           room_upload["ui_handler"])
    require(fields == anchor_fields(flow["dispatcher"], flow_meta["source_opcode"],
                                    flow_meta["reader_va"], flow_upload["ctor_va"],
                                    flow_upload["handler_va"]), "#877/#858: CustomMap locator drift")
    fields.update(usermap_rtti_va=va(flow_meta["usermap_rtti"]),
                  usermap_vtable_va=va(flow_meta["usermap_vtable"]))
    block = rust_block(
        source, r"pub const CUSTOM_MAP_TYPE_666_ANCHORS\s*:\s*CustomMapType666Anchors\s*="
        r"\s*CustomMapType666Anchors\s*\{", r"\};", "CustomMap dispatcher",
    )
    # All fields in this initializer are single lines; the two bounds share a
    # tuple. Compare the whole initializer so extra or stale fields cannot hide drift.
    expected = {key: f"0x{value:X}" if key.endswith("_va") else str(value)
                for key, value in fields.items()}
    expected["status"] = UNMEASURED
    rows = [compact(line).removesuffix(",").split(":", 1) for line in block.splitlines() if compact(line)]
    require(all(len(row) == 2 for row in rows) and len(rows) == len(expected)
            and dict(rows) == {key: compact(value) for key, value in expected.items()},
            "Rust CustomMap dispatcher, subtype range or unmeasured status drift")

    rust_packets = rust_block(
        source, r"pub static CUSTOM_MAP_PACKET_ANCHORS\s*:\s*&\[CustomMapPacketAnchor\]\s*="
        r"\s*&\[", r"\];", "CustomMap packets",
    )
    packets = {}
    row_format = (r'CustomMapPacketAnchor\{name:"([A-Z_]+)",reader_va:(0x[0-9A-F]+),'
                  r'writer_va:(0x[0-9A-F]+),status:' + UNMEASURED + r',\},')
    packet_text = compact(rust_packets)
    while packet_text:
        match = re.match(row_format, packet_text)
        require(match is not None, "Rust CustomMap packet anchor format or unmeasured status drift")
        name, reader, writer = match.groups()
        require(name not in packets, "duplicate Rust CustomMap packet anchor")
        packets[name] = (va(reader), va(writer))
        packet_text = packet_text[match.end():]
    require(packets.keys() == CUSTOM_MAP_CLASSES, "Rust CustomMap packet class inventory drift")
    for doc in (room, flow):
        layouts = doc["packet_layouts"]
        require(isinstance(layouts, list) and len(layouts) == len(packets)
                and all(row["status"] == "confirmed" for row in layouts)
                and {row["class"]: (va(row["reader"]), va(row["writer"])) for row in layouts} == packets,
                "CustomMap evidence/Rust reader or writer drift")

    route = compact(rust_block(source, r"impl CustomMapWireRoute\s*\{", r"\}", "CustomMap route"))
    reject = "matchself.status(){CustomMapWireStatus::Unmeasured=>Err(CustomMapError::UnmeasuredWireContract),}"
    require(route == (
        "pubconstfnstatus(self)->CustomMapWireStatus{"
        "matchself{Self::Upload|Self::Select=>CustomMapWireStatus::Unmeasured,}}"
        "pubconstfnvalidate_dispatch(self)->Result<(),CustomMapError>{" + reject + "}"
        "pubconstfnencode(self,_map:&CustomMap)->Result<Vec<u8>,CustomMapError>{" + reject + "}"
    ), "Rust CustomMap route no longer rejects unmeasured wire")


def check_f5(evidence, wire_source, service_source):
    dispatcher = evidence["dispatcher"]
    require(dispatcher["class"] == "CLobbySquareStage" and va(dispatcher["va"]) == 0x82A530
            and dispatcher["cases"] == PLAZA_CASES, "#866: Plaza dispatcher or case drift")
    choco = evidence["choco"]
    require(va(choco["dispatcher_va"]) == 0x98A4E0 and va(choco["event_handler_va"]) == 0x98A620
            and type(choco["packet_type_in"]) is int and choco["packet_type_in"] == 730
            and choco["subtypes"] == "0..7" and choco["send_types"] == CHOCO_SEND
            and all(type(value) is int for value in choco["send_types"].values()),
            "#866: CHOCO dispatcher, subtype range or opcode drift")
    classes = choco["classes"]
    require(isinstance(classes, list) and len(classes) == len(CHOCO_GATES)
            and {row["name"]: row.get("gates") for row in classes} == CHOCO_GATES,
            "#866: CHOCO class or subtype gate drift")
    for row in classes:
        gates = row.get("gates", [])
        require(isinstance(gates, list) and all(type(gate) is int for gate in gates),
                "#866: malformed CHOCO subtype gate")

    registry = compact(rust_block(
        wire_source, r"pub static F5_SOCIAL_ANCHORS\s*:\s*&\[F5SocialAnchor\]\s*=\s*&\[",
        r"\];", "F5 registry",
    ))
    names = re.findall(r'F5SocialAnchor::choco_packet\("([A-Z_]+)"\),', registry)
    families = re.findall(r"F5SocialAnchor::plaza_family\(LOBBY_SQUARE_FAMILIES\[(\d+)\]\),", registry)
    require(len(names) == len(CHOCO_GATES) and set(names) == CHOCO_GATES.keys()
            and sorted(families) == list("012345"), "Rust F5 CHOCO or Plaza anchor inventory drift")

    constructors = compact(rust_block(wire_source, r"impl F5SocialAnchor\s*\{", r"\}", "F5 constructors"))
    require(
        'Self::unmeasured_provenance(F5SocialGroup::ChocoChat,name,'
        'F5AnchorSite::PacketRtti{namespace:"CHOCOPacket",},)' in constructors
        and "Self::unmeasured_provenance(F5SocialGroup::Plaza,family.name,"
        "F5AnchorSite::PlazaMapFamily(family),)" in constructors
        and "opcode:None,name:Some(name),site,wire_contract:F5WireContract::UnmeasuredWireContract,"
        in constructors,
        "Rust F5 CHOCO and Plaza anchors must remain unmeasured",
    )
    require(re.search(
                r'F5SocialAnchor\{group:F5SocialGroup::ChocoChat,direction:F5Direction::ServerToClient,'
                r'opcode:None,name:Some\("CChattingStage::OnResConnectToSvr"\),'
                r'site:F5AnchorSite::ChatStageHandler\{[^{}]*\},'
                r'wire_contract:F5WireContract::UnmeasuredWireContract,\},', registry)
            and registry.count("F5SocialGroup::ChocoChat") == 1
            and "F5SocialGroup::Plaza" not in registry,
            "Rust F5 registry added or promoted a CHOCO or Plaza wire entry")
    service = compact(service_source)
    require("[F5SocialGroup::ChocoChat,F5SocialGroup::Note,F5SocialGroup::Plaza,]"
            ".into_iter().flat_map(f5_social_anchors_for_group)" in service
            and "ifanchor.wire_contract==F5WireContract::UnmeasuredWireContract"
            "{summary.unmeasured_wire_anchors+=1;}" in service,
            "Rust CHOCO service anchor projection drift")


def audit(root=ROOT):
    root = Path(root)
    try:
        room = read_evidence(root, EVIDENCE_F7, "boom.f7.custommap_room_load_sync_re.v1",
                             "confirmed", exclusion=True)
        flow = read_evidence(root, EVIDENCE_FLOW, "boom.f6f7.events_custommap_wire_flow_re.v1",
                             "confirmed", exclusion=True)
        f5 = read_evidence(root, EVIDENCE_F5, "boom.f5.plaza_messenger_wire_re.v1",
                           "candidate", exclusion=False)
        sources = [read_text(root, path) for path in (CUSTOM_MAP_RS, F5_SOCIAL_RS, CHOCO_CHAT_RS)]
        require(all(EXCLUDED.casefold() not in source.casefold() for source in sources),
                "PCRoomBenefit exclusion invariant drift in Rust anchor sources")
        check_custom_map(room, flow["f7"], sources[0])
        check_f5(f5, *sources[1:])
    except (KeyError, TypeError, AttributeError, ValueError) as error:
        if isinstance(error, AuditError):
            raise
        raise AuditError("malformed anchor input") from None
    return {
        "status": "pass",
        "build": BUILD,
        "custom_map": {"packet_type": 666, "handled_subtypes": list(SUBTYPES), "default_gap": GAP},
        "f5": {"plaza_cases": sorted(map(int, PLAZA_CASES)), "choco_input": 730, "choco_send": CHOCO_SEND,
               "numeric_anchors": "evidence_only"},
        "rust_wire_status": "unmeasured",
        "exclusion": EXCLUSION,
    }


def main(argv=None, *, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="run the read-only check (default)")
    parser.add_argument("--json", action="store_true", help="print the result as JSON")
    args = parser.parse_args(argv)
    try:
        result = audit(root)
    except AuditError as error:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(error)}, sort_keys=True))
        else:
            print(f"F5/F7 wire audit: {error}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(result, sort_keys=True))
    else:
        print("F5/F7 wire audit OK: Type 666 and Plaza/CHOCO static anchors; Rust wire unmeasured")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
