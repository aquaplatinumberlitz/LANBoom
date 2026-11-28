"""Audit KR 00967 F5 static command evidence and Rust's unmeasured anchors."""

import argparse
import ipaddress
import json
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
FRAMING = "docs/evidence/content/f5-choco-packet-framing-re.json"
MESSENGER = "docs/evidence/content/f5-plaza-and-messenger-wire-re.json"
COMMANDS = "docs/evidence/content/f5-choco-chat-friend-guild-commands-re.json"
WIRE = "rust/crates/kr-wire/src/kr00967/f5_social.rs"
SERVICE = "rust/crates/kr-service/src/choco_chat.rs"
BUILD = "KR00967"
IDB_SHA256 = "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"

# Client-side static evidence. None of these values enables a Rust wire route.
DISPATCHER = "0x98A4E0"
SUBTYPES = list(range(8))
SEND_TYPES = {"chat_guild_shout_whisper": 763, "team_chat": 259}
GEOMETRY = {
    "reader_va": "0x14EB510", "writer_va": "0x14EC1E0",
    "prefix_bytes": 1, "header_bytes": 36, "body_offset": 37, "minimum_frame_bytes": 37,
    "length_field": "header-derived body length; exact slot locator pending CHOCO capture",
    "length_endian": "unknown for CHOCO; do not infer from generic runtime fixture",
}
BODY_CODEC = {
    "crypt_va": "0x14ED2B0",
    "key_init": "sequence XOR 0x53351D9C",
    "per_block_key_step": "subtract 0x63CAACE3",
    "block": "u32 XOR key XOR previous block; tail XOR low key bytes",
    "checksum_reader": ["0x14A5860 8-bit table", "0x14A5810 32-bit table"],
    "checksum_writer": ["0x14A5B80 8-bit trailer", "0x14A5BB0 big-endian 32-bit trailer"],
    "status": "kr_static/confirmed shared transport; CHOCO mode/sequence pending",
}
PLAZA_CASES = {
    "496": "0x82DA60", "498": "0x82F6B0", "499": "0x830430", "500": "0x830520",
    "501": "0x830640", "502": "0x8307C0", "503": "0x8308B0", "504": "0x831380",
    "505": "0x8313D0", "506": "0x831760", "507": "0x831890", "508": "0x831B80",
    "509": "0x831F10", "510": "0x8321E0", "511": "0x8323A0", "512": "0x832510",
    "513": "0x832680", "514": "0x8326F0", "515": "0x832810", "516": "0x832B30",
    "517": "0x832C20", "518": "0x833590", "521": "0x831CB0", "522": "0x831B90",
    "525": "0x82DE80", "643": "0x83C840", "644": "0x82F6F0",
}
PLAZA_FAMILIES = (
    "LobbySquare", "LobbyCaffe", "LobbyClothing", "LobbyJewelry", "LobbyPet", "Square",
)
CHOCO_PACKETS = (
    # Name suffix, vtable, constructor, writer, reader, object size, subtype gates.
    ("CHAT", "0x16EE2E4", "0x4D5E80", "0x4D5EF0", "0x4D5F20", 28, [0, 3, 4]),
    ("GUILDCHAT", "0x16EE2F0", "0x4D5FD0", "0x4D6040", "0x4D6090", 32, [1, 4, 5]),
    ("SHOUT", "0x16EE2FC", "0x4D6160", "0x4D61E0", "0x4D62D0", 32, [2, 5, 6]),
    ("WHISPER", "0x16EE308", "0x4D6430", "0x4D64B0", "0x4D6500", 52, [3, 6, 7]),
    ("TEAMCHAT", "0x16EE314", "0x4D6600", "0x4D6670", "0x4D66A0", 28, None),
    ("EVENT", "0x16EE320", "0x4D6720", "0x4D6750", "0x4D67A0", 8, None),
)
BYTE_STRING = "ANSI/byte string"
FRIEND_IDS = {
    "list": 0x4001, "info": 0x4002, "add_request": 0x4003,
    "accept": 0x4004, "block": 0x4005, "remove_or_category_delete": 0x4008,
}
NOTE_IDS = {
    "box": 0x6001, "send": 0x6002, "process_read_or_delete": 0x6003,
    "info": 0x6004, "box2": 0x6005, "accuse": 0x6006,
}
FRIEND_LAYOUT = ["u32", "string[64]", "five u32", "two string[64]", "u32", "string[256]", "u8"]
GUILD_LAYOUT = [
    "+16:u64", "+24:string[64]", "+88:string[64]", "+152:object",
    "+164:u8", "+168:u8", "+172:u32", "+176:u32",
]
NOTE_SLOTS = ((100, 1024), (1252, 2048), (3300, 256), (3556, 256))


class AuditError(ValueError):
    """A diagnostic that contains only known labels and repository paths."""


def require(condition, message):
    if not condition:
        raise AuditError(message)


def expect(actual, expected, label):
    """Compare contract values recursively, without bool/int or float/int coercion."""
    message = f"{label}: drift"
    require(type(actual) is type(expected), message)
    if isinstance(expected, dict):
        require(actual.keys() == expected.keys(), message)
        for key, value in expected.items():
            expect(actual[key], value, f"{label}.{key}")
    elif isinstance(expected, list):
        require(len(actual) == len(expected), message)
        for index, (item, value) in enumerate(zip(actual, expected)):
            expect(item, value, f"{label}[{index}]")
    else:
        require(actual == expected, message)


def selected(doc, label, **fields):
    require(isinstance(doc, dict), f"{label}: expected an object")
    for key, value in fields.items():
        expect(doc.get(key), value, f"{label}.{key}")


ADDRESS = re.compile(
    r"(?<![\w.])(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?!\w|\.[0-9])"
    r"|(?<![\w:])(?=[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*:)[0-9A-Fa-f:.]+(?![\w:])"
)
HOST_PATH = re.compile(r"/(?:home|Users|root)/|\b[A-Z]:\\+Users\\+", re.I)


def reject_private(text, label, *, rust=False):
    require(not HOST_PATH.search(text), f"{label}: host path in input")
    for match in ADDRESS.finditer(text):
        address = match[0].rstrip(".")
        if rust and address == "::":
            continue  # Rust path separator.
        try:
            ipaddress.ip_address(address)
        except ValueError:
            continue
        raise AuditError(f"{label}: IP literal in input")


def read_text(root, relative):
    path = root
    try:
        for part in Path(relative).parts:
            path /= part
            require(not path.is_symlink(), f"{relative}: symlink input")
        require(path.is_file(), f"{relative}: expected a regular repo file")
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise AuditError(f"{relative}: cannot read UTF-8 input") from None


def unique_fields(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON key")
    return result


def reject_constant(_):
    raise AuditError("invalid JSON constant")


def check_json_strings(value, label):
    if isinstance(value, str):
        reject_private(value, label)
    elif isinstance(value, dict):
        for key, child in value.items():
            reject_private(key, label)
            check_json_strings(child, label)
    elif isinstance(value, list):
        for child in value:
            check_json_strings(child, label)


def read_evidence(root, relative, label, schema, status):
    raw = read_text(root, relative)
    try:
        doc = json.loads(raw, object_pairs_hook=unique_fields, parse_constant=reject_constant)
        check_json_strings(doc, label)
    except AuditError as error:
        raise AuditError(f"{relative}: {error}") from None
    except (ValueError, RecursionError):
        raise AuditError(f"{relative}: malformed JSON evidence") from None
    selected(doc, label, schema=f"boom.f5.{schema}.v1", build=BUILD, source="kr_static", status=status)
    selected(doc.get("source_artifact"), f"{label}.source_artifact",
             kind="IDA database copy", sha256=IDB_SHA256, image_base="0x400000")
    return doc


def check_framing(doc):
    selected(doc.get("framing"), "#849.framing", frame_geometry=GEOMETRY, body_codec=BODY_CODEC,
             status="kr_static/confirmed geometry; CHOCO association candidate", unknown=[
                 "CHOCOPacket-specific fixed magic/prefix (no constant check found in reader)",
                 "exact length slot/endianness in the 36-byte header for CHOCO",
                 "whether CHOCO uses 8-bit or 32-bit checksum mode",
                 "CHOCOPacket sequence source and reset/reconnect behavior",
             ])
    anchors = doc["framing"].get("confirmed")
    require(isinstance(anchors, list), "#849.framing.confirmed: expected a list")
    for role, fields in (
        ("CCHOCOMan dispatcher", {"va": DISPATCHER, "packet_type": 730, "subtypes": "0..7"}),
        ("CSendPacket constructor", {"va": "0x1164C10", "observed_types": [763, 259]}),
        ("CReceivedPacketBase reader", {"va": GEOMETRY["reader_va"],
                                        "observed": "1-byte type + 36-byte header; body starts at +37; "
                                                    "rejects incomplete header/body"}),
        ("CSendPacketBase writer", {"va": GEOMETRY["writer_va"],
                                    "observed": "writes 1-byte type + 36-byte header + body at +37"}),
        ("body crypt/XOR chain", {"va": BODY_CODEC["crypt_va"]}),
        ("8-bit checksum table", {"va": "0x14A5860"}),
        ("32-bit checksum table", {"va": "0x14A5810"}),
    ):
        rows = [row for row in anchors if isinstance(row, dict) and row.get("role") == role]
        require(len(rows) == 1, f"#849.framing.confirmed: expected one {role}")
        selected(rows[0], f"#849 {role}", **fields)
    selected(doc["framing"].get("observed_send_mapping"), "#849.framing.observed_send_mapping",
             type_763=["P_CHOCO_CHATMSG", "P_CHOCO_GUILDCHATMSG",
                       "P_CHOCO_SHOUTMSG", "P_CHOCO_WHISPERMSG"],
             type_259=["P_CHOCO_TEAMCHATMSG"],
             event_handler={"va": "0x98A620", "send_constructor": "not observed"})
    selected(doc.get("connect"), "#849.connect", stage_handler_va="0xD58760",
             connect_callee_va="0x13AD4D0", reader=["u8 ok", "u8", "u32", "u32 ip", "u16 port"])


def packet_name(suffix):
    return "P_RES_CHOCO_EVENT" if suffix == "EVENT" else f"P_CHOCO_{suffix}MSG"


def string_field(offset):
    return {"offset": offset, "type": BYTE_STRING, "encoding": "ANSI/byte"}


def check_packets(framing, messenger, commands):
    selected(messenger.get("choco"), "#866.choco", dispatcher_va=DISPATCHER, packet_type_in=730,
             subtypes="0..7", send_types=SEND_TYPES, event_handler_va="0x98A620",
             status="kr_static/confirmed inner widths and gates; wire/framing association unknown")
    selected(commands.get("outer"), "#889.outer", in_type=730, dispatcher_va=DISPATCHER,
             accepted_subtypes=SUBTYPES, send_type_763=["chat", "guild_chat", "shout", "whisper"],
             send_type_259=["team_chat"],
             framing="see P268; CHOCO association, header slot, checksum mode and sequence unknown")
    payloads = (
        (["one field via +0x4C"], "one field", [string_field(4)]),
        (["one field via +0x4C", "u32 via +0x44"], "field then u32",
         [string_field(4), {"offset": 28, "type": "u32", "encoding": "little-endian"}]),
        (["four u8", "count u8 <=3", "count elements via +0x4C"], "four u8, count u8 1..3, count blobs",
         [{"offset": 4, "type": "u8[4]"}, {"offset": 8, "type": "vector of entries", "count": "u8, 1..3"}]),
        (["two fields via +0x4C"], "two fields", [string_field(4), string_field(28)]),
        (["one field via +0x4C"], "one field", [string_field(4)]),
        (["type 0", "u8 +4 <=1", "u8 +5 <=1"], "type 0; two u8 each <=1",
         [{"offset": offset, "type": "u8", "range": "0..1"} for offset in (4, 5)]),
    )
    early, middle, latest = [], [], []
    for (suffix, vt, ctor, writer, reader, size, gates), (reads, payload, fields) in zip(CHOCO_PACKETS, payloads):
        name = packet_name(suffix)
        row = {"class": name, "vtable_va": vt, "writer_va": writer, "reader_va": reader,
               "reader": reads, "status": "candidate"}
        middle_row = {"name": name, "vtable": vt, "writer": writer, "reader": reader, "payload": payload}
        latest_row = {"name": name, "vtable": vt, "ctor": ctor, "writer": writer, "reader": reader,
                      "size_bytes": size, "fields": fields, "status": "confirmed"}
        if gates is not None:
            row["subtype_gates"] = middle_row["gates"] = latest_row["subtype_gates"] = gates
        if suffix == "WHISPER":
            latest_row.update(status="confirmed_layout_candidate_direction", direction_candidate={
                "ui_send_handler": "0x98A9D0, subtype 7", "receive_handler": "0x98A8E0, subtype 6",
            })
        early.append(row)
        middle.append(middle_row)
        latest.append(latest_row)
    expect(framing.get("choco_packets"), early, "#849.choco_packets")
    expect(messenger["choco"].get("classes"), middle, "#866.choco.classes")
    expect(commands.get("choco"), latest, "#889.choco")


def hex_id(value):
    return f"0x{value:04X}"


def check_messenger(framing, messenger, commands):
    early_cases = {key: value for key, value in PLAZA_CASES.items() if not 508 <= int(key) <= 518}
    selected(framing.get("plaza"), "#849.plaza", dispatcher_va="0x82A530", cases=early_cases,
             init_va="0x828460", status="kr_static/confirmed anchors; body candidate")
    selected(messenger.get("dispatcher"), "#866.dispatcher", va="0x82A530", cases=PLAZA_CASES,
             init_va="0x828460", **{"class": "CLobbySquareStage"},
             status="kr_static/confirmed dispatch; semantics candidate")

    early, middle = framing.get("friend_guild_note"), messenger.get("messenger")
    send_id = NOTE_IDS["send"]
    slots = [f"+{offset}:{size}" for offset, size in NOTE_SLOTS]
    friend_add = FRIEND_IDS["add_request"]
    require(isinstance(early, dict), "#849.friend_guild_note: expected an object")
    require(isinstance(middle, dict), "#866.messenger: expected an object")
    selected(early.get("friend"), "#849.friend", system_id=friend_add,
             request_new_friend_data_layout=FRIEND_LAYOUT,
             collections=["object +13", "object +16"])
    selected(middle.get("friend"), "#866.friend", system_id=hex_id(friend_add), layout=FRIEND_LAYOUT,
             collections=["+13", "+16"], add_accept_route="unknown server route/response")
    selected(early.get("guild"), "#849.guild", system_id=28675, layout=GUILD_LAYOUT)
    selected(middle.get("guild"), "#866.guild", system_id="0x7003", layout=GUILD_LAYOUT)
    selected(early.get("note"), "#849.note", system_id=send_id,
             overload_offsets=[f"+{offset} blob[{size}]" for offset, size in NOTE_SLOTS],
             note_info_layout=["five u32", "u8", "u16", "five flag bytes", "blob/string[1024]",
                               "string[64]", "string[64]", "string[2048]", "string[256]", "string[256]", "object"],
             note_info_ex_layout=["three u32", "u16", "six flag bytes", "string[2048]", "string[256]",
                                  "string[256]", "object", "collection"])
    selected(middle.get("note"), "#866.note", system_id=hex_id(send_id), blob_offsets=slots,
             note_info_reader="0xA3F7D0", note_info_ex_reader="0xA403A0")

    friend_fields = {
        "list": {"reader": "0xA52120", "iterator": "0xA521D0", "collections": ["object +13", "object +16"]},
        "info": {},
        "add_request": {"ctor": "0xA529A0", "data_reader": "0xA46970", "data_fields": [
            "u32", "string[64]", "u32[5]", "string[64]", "string[64]", "u32", "string[256]", "u8",
        ]},
        "accept": {"ctor": "0xA52D60", "scalar_fields": 3},
        "block": {"ctor": "0xA53050", "scalar_fields": 7},
        "remove_or_category_delete": {"ctor": "0xA540F0", "scalar_fields": 8},
    }
    friends = {name: {"system_id": hex_id(value), "decimal": value, **friend_fields[name]}
               for name, value in FRIEND_IDS.items()}
    expect(commands.get("friend"), {
        **friends, "status": "IDs/layout confirmed; operation semantics, ACK/error unknown; "
                             "remove may be block 0x4005 or delete-from-category 0x4008",
    }, "#889.friend")

    expect(commands.get("guild"), {
        "chat": {"type": SEND_TYPES["chat_guild_shout_whisper"], "class": "P_CHOCO_GUILDCHATMSG",
                 "subtypes": [1, 4, 5], "fields": [BYTE_STRING, "u32"]},
        "list": {"system_id": "0x7003", "decimal": 28675, "ctor": "0xA57FD0", "reader": "0xA42180",
                 "entry_reader": "0xA41DF0", "entry_fields": [
                     "u64 +16", "string[64] +24", "string[32] +88", "u32 +120", "string[256] +124",
                     "u32 +380", "+384", "u8 +388", "+392",
                 ]},
        "member": {"reader": "0xA42C10/0xA42CC0", "writer": "0xA42D80/0xA42E60", "fields": [
            "u64 +16", "string[64] +24", "+88", "object +152", "u8 +164", "+168", "u32 +172", "+176",
        ]},
        "notice": {"packet_type": 614, "writers": ["0x10D00F0", "0x10D3790", "0x10D38A0"],
                   "subcommands": {"1": ["u8", "u32", "u32"], "2": ["u8", "u32", "string", "string"],
                                   "3": ["u8", "u32", "u32"], "4": ["u8", "u32", "u32", "string", "string"]}},
        "status": "static layout confirmed; route/permission/ACK unknown",
    }, "#889.guild")
    expect(commands.get("note"), {
        **{name: hex_id(value) for name, value in NOTE_IDS.items()},
        "send_ctor": "0xA56040", "send_overloads": ["0xA560B0", "0xA56210"], "send_blob_offsets": slots,
        "info_reader": "0xA3F7D0", "info_writer": "0xA3F580", "info_ctor": "0xA56C90",
        "info_fields": ["u32[5]", "u8", "u16", "u8[5]", "blob/string[1024,64,64,2048,256,256]", "object"],
        "info_ex_reader": "0xA403A0",
        "info_ex_fields": ["u32[3]", "u16", "u8[6]", "string[2048,256,256]", "object", "collection"],
        "process_response_reader": "0xA56AF0", "process_response_fields": ["u8", "u32"],
        "process_ctor": "0xA56960", "process_scalar_fields": 2,
        "status": "IDs/layout confirmed; read vs delete and ACK/error unknown",
    }, "#889.note")
    expect(commands.get("messenger_envelope"), {
        "encoder": "0xA3B080", "decoder": "0xA3B1D0",
        "header": "u32 serializable type/marker plus u32 length placeholder",
        "strings": "UTF-16LE via 0xA3A440/0xA3B800", "status": "confirmed",
    }, "#889.messenger_envelope")
    expect(commands.get("unknowns"), [
        "outer CHOCO header length slot/endian", "CHOCO checksum/sequence mode",
        "live wire opcode mapping", "server acceptance and all ACK/error values",
        "friend accept/remove semantics", "note read/delete distinction",
    ], "#889.unknowns")
    selected(commands.get("verification"), "#889.verification", runtime="not run")


# Match the small Rust declarations that represent this evidence. Comments
# and whitespace must not satisfy a check or cause drift on their own.
RUST_TOKEN = re.compile(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*.*?\*/|::|->|=>|[\w]+|\S', re.S)


def tokens(source):
    return [token for token in RUST_TOKEN.findall(source) if not token.startswith(("//", "/*"))]


def rust_block(source, declaration, close, label):
    prefix = tokens(declaration)
    starts = [index for index, token in enumerate(source) if token == prefix[0]
              and source[index:index + len(prefix)] == prefix]
    require(len(starts) == 1, f"{label}: Rust declaration missing or ambiguous")
    start = starts[0] + len(prefix)
    depth = 1
    for index in range(start, len(source)):
        token = source[index]
        depth += (token == prefix[-1]) - (token == close)
        if depth == 0:
            return source[start:index]
    raise AuditError(f"{label}: unterminated Rust declaration")


def registry_rows(body):
    """Split the registry initializer on outer commas only."""
    rows, depth, start = [], 0, 0
    for index, token in enumerate(body):
        if token == "," and depth == 0:
            rows.append(body[start:index])
            start = index + 1
        depth += (token in ("{", "[", "(")) - (token in ("}", "]", ")"))
    require(depth == 0 and start == len(body), "Rust F5 registry: malformed initializer")
    return rows


def check_rust(wire, service):
    wire, service = tokens(wire), tokens(service)
    registry = rust_block(wire, "pub static F5_SOCIAL_ANCHORS: &[F5SocialAnchor] = &[",
                          "]", "Rust F5 registry")
    connect = """
        F5SocialAnchor {
            group: F5SocialGroup::GROUP,
            direction: F5Direction::ServerToClient,
            opcode: None,
            name: Some("CChattingStage::OnResConnectToSvr"),
            site: F5AnchorSite::ChatStageHandler {
                handler_va: 0xD58760,
                connect_callee_va: 0x13AD4D0,
            },
            wire_contract: F5WireContract::CONTRACT,
        }
    """
    expected = [
        connect.replace("GROUP", "Chat").replace("CONTRACT", "KrStaticConfirmed(F5ConfirmedBody::ChatServerConnectReply)"),
        'F5SocialAnchor::unmeasured_provenance(F5SocialGroup::Note, "Note", F5AnchorSite::CatalogSystem("Mail"),)',
        *(f"F5SocialAnchor::plaza_family(LOBBY_SQUARE_FAMILIES[{i}])" for i in range(len(PLAZA_FAMILIES))),
        connect.replace("GROUP", "ChocoChat").replace("CONTRACT", "UnmeasuredWireContract"),
        *(f'F5SocialAnchor::choco_packet("{packet_name(row[0])}")' for row in CHOCO_PACKETS),
    ]
    # Guild invite and couple anchors are unrelated. The audited entries
    # must stay opcode-free, including the separate connect reply body.
    relevant = {"Chat", "ChocoChat", "Note", "Plaza", "choco_packet", "plaza_family", "ChatStageHandler", "PacketRtti"}
    actual = [row for row in registry_rows(registry) if relevant.intersection(row)]
    expect(actual, [tokens(row) for row in expected], "Rust CHOCO, Note and Plaza anchor registry")

    helpers = rust_block(wire, "impl F5SocialAnchor {", "}", "Rust F5 anchor helpers")
    for declaration, body, label in (
        ("const fn unmeasured_provenance(group: F5SocialGroup, name: &'static str, site: F5AnchorSite,) -> Self {",
         """Self { group, direction: F5Direction::Unknown, opcode: None, name: Some(name), site,
                   wire_contract: F5WireContract::UnmeasuredWireContract, }""", "unmeasured provenance"),
        ("const fn plaza_family(family: LobbySquareFamily) -> Self {",
         "Self::unmeasured_provenance(F5SocialGroup::Plaza, family.name, F5AnchorSite::PlazaMapFamily(family),)",
         "Plaza family"),
        ("const fn choco_packet(name: &'static str) -> Self {",
         """Self::unmeasured_provenance(F5SocialGroup::ChocoChat, name,
                                      F5AnchorSite::PacketRtti { namespace: "CHOCOPacket", },)""", "CHOCO RTTI"),
    ):
        label = f"Rust {label}"
        expect(rust_block(helpers, declaration, "}", label), tokens(body), label)

    families = rust_block(wire, "pub const LOBBY_SQUARE_FAMILIES: [LobbySquareFamily; 6] = [",
                          "]", "Rust Plaza families")
    family_prefix = tokens("LobbySquareFamily::new(")
    expect([row[len(family_prefix)] if row[:len(family_prefix)] == family_prefix
            and len(row) > len(family_prefix) else None for row in registry_rows(families)],
           [f'"{name}"' for name in PLAZA_FAMILIES], "Rust Plaza families")
    expect(rust_block(service, "pub enum F5PlazaZone {", "}", "Rust service Plaza zones"),
           tokens("".join(f"{name}," for name in PLAZA_FAMILIES)), "Rust service Plaza zones")

    connect_impl = rust_block(wire, "impl ChatServerConnectReply {", "}", "Rust connect reply")
    expect(rust_block(connect_impl, "pub fn decode(body: &[u8]) -> io::Result<Self> {", "}", "Rust connect reply"),
           tokens("""
               let mut reader = Reader::new(body)?;
               let reply = match NonZeroU8::new(reader.u8()?) {
                   None => Self::Failed,
                   Some(ok) => Self::Endpoint {
                       ok,
                       second_byte: reader.u8()?,
                       first_number: reader.u32()?,
                       ip: reader.u32()?,
                       port: reader.u16()?,
                   },
               };
               reader.finish()?;
               Ok(reply)
           """), "Rust connect reply read order")
    label = "Rust service anchor projection"
    expect(rust_block(service, "fn f5_choco_anchors() -> impl Iterator<Item = &'static F5SocialAnchor> {",
                      "}", label),
           tokens("""[F5SocialGroup::ChocoChat, F5SocialGroup::Note, F5SocialGroup::Plaza,]
                     .into_iter().flat_map(f5_social_anchors_for_group)"""), label)
    summary = rust_block(service, "pub fn f5_choco_anchor_summary() -> F5ChocoAnchorSummary {",
                         "}", "Rust service anchor summary")
    label = "Rust service unmeasured anchor count"
    expect(rust_block(summary, "if anchor.wire_contract == F5WireContract::UnmeasuredWireContract {", "}", label),
           tokens("summary.unmeasured_wire_anchors += 1;"), label)
    expect(rust_block(service, "pub enum F5ChatRoute {", "}", "Rust local chat routes"),
           tokens("Whisper(i64), Guild, Megaphone(F5MegaphoneScope),"), "Rust local chat routes")
    expect(rust_block(service, "fn f5_enabled(&self, kind: F5MessageKind) -> bool {", "}", "Rust local policy"),
           tokens("""
               match kind {
                   F5MessageKind::Whisper => self.f5_policy.whisper,
                   F5MessageKind::Guild => self.f5_policy.guild_chat,
                   F5MessageKind::Megaphone(scope) => {
                       self.f5_policy.megaphone.is_some_and(|policy| match scope {
                           F5MegaphoneScope::Global => policy.global,
                           F5MegaphoneScope::Channel => policy.channel,
                       })
                   }
                   F5MessageKind::OfflineNote => self.f5_policy.note_inbox_cap.is_some(),
               }
           """), "Rust service policy gates")


def audit(root=ROOT):
    root = Path(root)
    framing = read_evidence(root, FRAMING, "#849", "choco_packet_framing_re", "confirmed")
    messenger = read_evidence(root, MESSENGER, "#866", "plaza_messenger_wire_re", "candidate")
    commands = read_evidence(root, COMMANDS, "#889", "choco_chat_friend_guild_commands_re", "candidate")
    check_framing(framing)
    check_packets(framing, messenger, commands)
    check_messenger(framing, messenger, commands)
    wire, service = (read_text(root, relative) for relative in (WIRE, SERVICE))
    reject_private(wire, WIRE, rust=True)
    reject_private(service, SERVICE, rust=True)
    check_rust(wire, service)
    return {
        "status": "pass",
        "build": BUILD,
        "evidence": ["#849", "#866", "#889"],
        "framing": {
            **{field: GEOMETRY[field] for field in ("prefix_bytes", "header_bytes", "body_offset")},
            "body_codec": "shared transport XOR",
            "choco_association": "candidate",
        },
        "choco": {"in_type": 730, "send_types": dict(SEND_TYPES), "accepted_subtypes": list(SUBTYPES)},
        "plaza_cases": sorted(map(int, PLAZA_CASES)),
        "messenger": {
            "friend_ids": dict(FRIEND_IDS), "guild_list_id": 0x7003,
            "guild_notice_type": 614, "note_ids": dict(NOTE_IDS),
        },
        "rust_wire_status": "unmeasured",
        "runtime": "not run",
    }


def main(argv=None, *, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="run the read-only audit (default)")
    parser.add_argument("--json", action="store_true", help="print a JSON result, including on failure")
    args = parser.parse_args(argv)
    try:
        result = audit(root)
    except AuditError as error:
        if args.json:
            print(json.dumps({"status": "fail", "error": str(error)}, sort_keys=True))
        else:
            print(f"F5 CHOCO audit: {error}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(result, sort_keys=True))
    else:
        print("F5 CHOCO audit OK: #849/#866/#889 static evidence; Rust CHOCO wire remains unmeasured")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
