"""Audit the KR 00967 F4 B1 static evidence and its overlapping Rust codecs."""

from __future__ import annotations

import argparse
import ipaddress
import json
from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = {
    "#867": "docs/evidence/content/f4-packet23-and-shop-handshake-re.json",
    "#876": "docs/evidence/content/f4-shop-catalog-and-lucci-check-re.json",
    "#880": "docs/evidence/content/f4-mypage-equip-519-and-pet-428-re.json",
    "#885": "docs/evidence/content/f4-shop-buy-535-and-gift-wire-re.json",
}
WIRE = Path("rust/crates/kr-wire/src/kr00967")
ACCOUNT = WIRE / "account.rs"
COSMETICS = WIRE / "cosmetics.rs"
INVENTORY = WIRE / "inventory.rs"
BUILD = "KR 00967"
IDB_SHA = "6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1"
SCHEMAS = {
    "#867": "kre.f4_packet23_and_shop_handshake_re.v1",
    "#876": "kre.f4_shop_catalog_and_lucci_check_re.v1",
    "#880": "kre.f4_mypage_equip_519_pet_428_re.v1",
    "#885": "kre-f4-shop-buy-535-gift-229-lucci135-v1",
}

# The evidence schemas encode most wire facts as prose. Compare complete
# contract clauses (ignoring whitespace), rather than accepting substrings
# that would also match altered field orders, guards or contradictory suffixes.
HANDSHAKE = {
    "c2s_573": "0x1037BF6: u8 localIndex",
    "s2c_297": "0x1037EF0: u8 ok; 0 => error/busy clear, nonzero => catalog then 38 and 109",
    "c2s_38": "0x1037D00: u8 mode,u8 count,count×(encoded str name,u32 value),u8 localIndex",
    "c2s_109": "0xD73AF0: u8 1",
}

# The later pass resolves +0x80 for 229 and adds result codes. The older
# shorthand is pinned separately; it isn't a second full decoder contract.
SHOP_FINDINGS = {
    "c2s535": (
        ["0x107105E", "0x10723F0"],
        "After guard 0x1043D20(0xCA7200()) != 0: u32 stage+0xDD60, u32 recordCount, then each record "
        "8*u32, 2*u8, 2*encoded-string. Getters in order: 1199CE0, 1199F40, 1199FE0, 1199E00(quantity), "
        "1199F20(period), 1199E80, 1199EA0, 1199DC0, 1199F80(currency), 119A0C0, 1199D60, 119A060.",
    ),
    "c2s535-side": (
        ["0x10723F0", "0x11A4180"],
        "Auxiliary 726 precedes 535 for a nonempty side list; payload u32 context, u32 count, count*(u32,str). "
        "Client clears selected records and manager selection after the 535 writer.",
    ),
    "c2s524-direct": (
        ["0x103C960", "0x103D65B"],
        "Direct gift writer: u32 itemKey, encoded recipient string, optional u8 under 0x1220830, "
        "encoded message string, optional pass string, optional two TPA strings, u8 0, optional u8 "
        "item-derived field, optional u8 0x1245DD0 field. Empty guarded strings remain serialized when "
        "their guards are true.",
    ),
    "c2s524-retry": (
        ["0x11A5450", "0x1073160"],
        "Result 229/4 confirmation resend reads u32, two or three encoded strings, optional two TPA strings, "
        "then u8 1, optional u8 0, optional u8 0x1245DD0 and emits 524. A 525 path is guarded by 0x54BC80, "
        "which is false in this IDB.",
    ),
    "s2c229": (
        ["0x1072C96", "0x1073160", "0x11A5450"],
        "Reader starts with u8 result. Results 0/2/37/47/48 optionally read bool,u32 itemKey then always read "
        "eight u16 values through +0x80; 4 reads u32 plus strings and may resend 524; 6/9/15/24 read u32; "
        "60 reads bool. Other listed error results show UI without additional payload in the consumer.",
    ),
    "s2c229-ui": (
        ["0x11A5450", "0x103C960"],
        "Static dialog keys include ErrorBuying, ErrorBuying2, ProcessOther, NotRegisteredUser, "
        "RejectLucciPresent, SoldOut, SellCountItemLimit, ErrorBuyingLimitCount, ErrorUnderRebuyDay, GiftUnderAge, "
        "CantPresentExceed, GiftLimitOver, CannotPresentFor, CannotPresentForLevel, PresentDependenceFail, "
        "and NewShop_MultipleBuySuccess/Fail. Client-side pre-send keys include LowCashBalance, LowLucci, "
        "LowGCoupon, CantPresentItemByCAPoint and CantPresentPCRoom.",
    ),
    "s2c135": (
        ["0xD690CB", "0xD6CED0", "0x13E4950"],
        "Payload is exactly u8 localIndex then u32 remainLucci. Setter clamps to 0..sub_13E5150(index); "
        "no item or inventory delta is read.",
    ),
    "inventory-separate": (
        ["0xD76860", "0xD6D370", "0xD6D410"],
        "Inventory refresh is separate: 219 loads groups, 224 replaces groups, 225 reads token/string slot "
        "pairs; 313..317 are separate item readers.",
    ),
}


class AuditError(ValueError):
    """Failure with a diagnostic that contains only audit-owned labels."""


def require(condition, label):
    if not condition:
        raise AuditError(label)


IP_LITERAL = re.compile(
    r"(?<![\w.])(?:[0-9]{1,3}\.){3}[0-9]{1,3}(?!\w|\.[0-9])"
    r"|(?<![\w:])(?=[0-9a-fA-F:.]*:[0-9a-fA-F:.]*:)[0-9a-fA-F:.]+(?![\w:])"
)


def reject_private(text, label, *, rust=False):
    require(not re.search(r"/(?:home|Users|root)/", text, re.I), f"{label}: private metadata")
    for match in IP_LITERAL.finditer(text):
        token = match[0].rstrip(".")
        if rust and token == "::":  # Rust path separator.
            continue
        try:
            ipaddress.ip_address(token)
        except ValueError:
            continue
        raise AuditError(f"{label}: address literal")


def read_text(root, relative, label):
    relative = Path(relative)
    try:
        path = root / relative
        require(not any((root / part).is_symlink()
                        for part in (relative, *relative.parents) if part != Path(".")),
                f"{label}: expected a regular repository file")
        require(path.is_file(), f"{label}: missing source")
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError):
        raise AuditError(f"{label}: cannot read UTF-8 source") from None


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON key")
    return result


def invalid_constant(_):
    raise AuditError("invalid JSON constant")


def scan_json(node, label):
    # Scan decoded values and keys so JSON escaping cannot hide metadata.
    if isinstance(node, str):
        reject_private(node, label)
    elif isinstance(node, list):
        for child in node:
            scan_json(child, label)
    elif isinstance(node, dict):
        for key, child in node.items():
            reject_private(key, label)
            scan_json(child, label)


def pin(actual, expected, label):
    """Check a typed subset for objects, with ordered, exact arrays and leaves."""
    require(type(actual) is type(expected), f"{label}: missing field or wrong type")
    if isinstance(expected, dict):
        for key, value in expected.items():
            pin(actual.get(key), value, f"{label}.{key}")
    elif isinstance(expected, list):
        require(len(actual) == len(expected), f"{label}: length drift")
        for index, (got, want) in enumerate(zip(actual, expected)):
            pin(got, want, f"{label}[{index}]")
    elif isinstance(expected, str):
        require(" ".join(actual.split()) == " ".join(expected.split()), f"{label}: value drift")
    else:
        require(actual == expected, f"{label}: value drift")


def read_evidence(root, label):
    source = read_text(root, EVIDENCE[label], label)
    try:
        data = json.loads(source, object_pairs_hook=unique_object, parse_constant=invalid_constant)
    except AuditError as exc:
        raise AuditError(f"{label}: {exc}") from None
    except (ValueError, RecursionError):
        raise AuditError(f"{label}: malformed JSON evidence") from None
    try:
        scan_json(data, label)
    except RecursionError:
        raise AuditError(f"{label}: excessively nested JSON evidence") from None
    provenance = {"kind": "kr_static", "status": "confirmed", "artifact": "kr-full.exe.i64", "sha256": IDB_SHA}
    if label == "#885":
        provenance = {"source": "kr_static", "status": "confirmed", "image_sha256": IDB_SHA,
                      "ida": {"copy_sha256": IDB_SHA, "read_only": True}}
    else:
        provenance = {"source": provenance}
    pin(data, {"schema": SCHEMAS[label], "build": BUILD, "image_base": "0x400000", **provenance}, label)
    return data


def check_evidence(docs):
    pin(docs["#867"], {
        "confirmed": {
            "packet23": {
                "entry": "0xD6903B → virtual +0xEC → 0xD6F100 → 0x13E4100",
                "leading": "u8 flag, u8 record_count",
                "record": "u16,u8,u32,u8,u32,u8,u32,u8,u8,u32,u32,u8,u32,u8,u16,u8,fixed20(virtual +0x4C),"
                          "u8,u8,u32,blob(virtual +0x5C),u8,u8,u32",
                "common_tail": "u32 common_blob_len + common_blob (virtual +0x5C); then 0x703B30 branch: "
                               "if 0 read record_count×u32; flag==0 reads two lists/record (u16 count + count×u8), "
                               "flag!=0 reads one list/record (u32 count + count×u8,u32); 0x703870 branch, "
                               "if true, reads one fixed20/record via +0x4C and parses locally.",
                "zero_record_minimum": {
                    "bytes_hex": "00 00 00 00 00 00",
                    "layout": "flag=0,count=0,common_blob_len=0",
                },
                "flag_set": "0x13E46E2–0x13E46ED: push 1; this+0xF8; 0x55FD30, only after all readers and cleanup.",
                "record_fixed_before_blob_bytes": 62,
                "record_fixed_bytes_excluding_blob": 68,
                "classification": "kr_static/confirmed; server acceptance and runtime fixture unknown",
            },
            "shop_handshake": HANDSHAKE,
            "mypage_and_items": {
                "c2s_519": "0x108F390/0x11CF540: u8 index,u8 slot,u32 token,encoded str; guarded trailing u8,u8. "
                           "0x11CF9C0 uses token 0 for clear/reference cleanup.",
                "s2c_235": "0xD69095 → 0xD6D810→0x11CE0E0: u8 groups; group u8 count; record optional u8 + "
                           "(u32,2×encoded str), then u32,u8,u32,u32,u32,u8,u8,u16,2×encoded str; "
                           "trailing u8 tail in 0xD6D810.",
                "s2c_235_reader": "0xD6D810 calls 0x11CE0E0 then reads u8 tail; stage 11/12 tail!=0 and "
                                  "0x850D20()==0 routes to 0xD73C50(1,slot,0).",
                "c2s_535": "0x10723F0: u32 stageContext,u32 recordCount; record=8×u32,2×u8,2×encoded str",
                "s2c_229": "0x1072C96→0x1073160→0x11A5450: leading u8 result; result 0/2/37/47/48 have "
                           "guarded u8,u32 plus +0x80 blob; result 9 and 6 read u32; result 4 reads "
                           "u32,2 encoded str and guard-dependent strings; errors are UI branches.",
            },
        },
        "unknown": [
            "Server acceptance and exact runtime order for packet 23, including whether a zero-record fixture is "
            "emitted by KR server.",
            "Runtime edge 573→297→38/109→20 and CShopStageNew construction.",
            "Equip/unequip UI binding and server acceptance for 519/566; purchase semantics and subtype mapping for "
            "229/535/524.",
            "MyPage ACK and peer-visible persistence; native browser route.",
        ],
    }, "#867")

    catalog = docs["#876"]
    pin(catalog, {
        "classification": {"unknown": "server acceptance, wire subtype semantics and source writer of CFxContext+0x230"},
        "s2c_20": {
            "dispatch": "0xD68DAC",
            "handler": "0xD6E890",
            "fixed_reads": [
                "u8 slot -> 0x13E2380",
                "u8 value_a -> same slot",
                "u32 value_b -> 0x13E2440",
                "u32 remain_lucci -> 0x13E4950",
                "u32 value_d -> 0x13E4BC0",
                "u32 value_e -> 0x13E4A30",
            ],
            "optional_reads": "D95C30 guard: u8 + 4*u32 + reader+76 string; later guarded u32/u32/u8/u32, "
                              "+80 string, +92 blobs and nested lists.",
            "intent": {
                "getter": "0x1243BC0 reads CFxContext+0x230 (this+560), no packet reader",
                "if_14": "0x12562F0(14), then 0x1243BA0(14), 0x1037EA0 -> manager state 1",
                "manager_297": "0x1037EF0 handles S->C 297 and sets manager state 0; it does not write +0x230",
                "writer_status": "unknown; do not attribute +0x230 to a packet field or 0x1037EF0",
            },
        },
        "catalog": {
            "reset": "0x11E2620 clears fields 15/16 and resets list at +17 via 0x48EC80",
            "loaders": [
                "0x11E2650: flag u8, value u32, blob +92, u16 count of u32/u16 pairs",
                "0x11E2B30: flag u8, value u32, blob +92, u16 count of u32/u32 pairs",
            ],
            "c2s38": {
                "writer": "0x1037D00",
                "count": "0x13B07C0(0x55C7E0())",
                "name_or_hash": "0x13B0A00(i)",
                "value_pair": "0x13B09C0(i) = context[i+80]",
                "layout": "u8 mode, u8 count, repeated encoded string + u32, u8 localIndex",
                "separation": "38 source is local 0x13B... table, not the list reset by 0x11E2620",
                "source_load_status": "unknown",
            },
        },
        "cshop_onpacket": {
            "va": "0x1072B10", "vtable": "0x178337C", "ctor": "0x106DF70",
            "acceptance": "unknown; handlers are client dispatch evidence only",
        },
        "lucci_checks": {
            "va": "0x11A95F0",
            "callers": ["0x103D900", "0x103E470", "0x12B2240"],
            "price": "0x11D10D0(a4,a2,0)",
            "money_categories": {
                "0": "caller cash a5; Lowcashbalance",
                "1": "caller Lucci a6 from 0x13E4930; LowLucci",
                "2": "caller GC coupon a7; Lowgcoupon",
                "5": "caller Capoint a8; Lowcapoint",
            },
            "writers": "return code gates client paths before 535/524; does not prove server acceptance",
        },
        "runtime_next": "wine-f4-b1: capture 573->297->38/109->20, intent 14, 535/524 with item and wallet "
                        "controls, and CShopStageNew 229 replies; retain server acceptance as unknown until observed.",
    }, "#876")
    handlers = catalog["cshop_onpacket"].get("handlers")
    require(isinstance(handlers, list), "#876: missing Shop handler table")
    handler_map = {}
    for row in handlers:
        require(isinstance(row, list) and len(row) == 2 and type(row[0]) is int
                and isinstance(row[1], str) and re.fullmatch(r"0x[0-9A-F]{1,8}", row[1]),
                "#876: malformed Shop handler")
        require(row[0] not in handler_map, "#876: duplicate Shop opcode")
        handler_map[row[0]] = row[1]
    pin(handler_map.get(229), SHOP_FINDINGS["s2c229"][0][0], "#876 Shop handler 229")

    pin(docs["#880"], {
        "confirmed": {
            "mypage_routes": {
                "writer": "0xD73C50 (sites 0xD73E52/0xD7406B/0xD740FD/0xD7418A)",
                "201": "encoded name[0], u8 1; profile-ready branch",
                "702": "u8 1 after pending-index scan at stages 11/12/14",
                "548": "empty packet after selected index",
                "69": "encoded name[index], u8 1, u8 index; stores index via 0x1242560",
                "reply_69": "0xD68C90 case 69 -> 0xD2F670: u16,u8 group count, groups of up to 11 blob records",
            },
            "inventory_dispatch": {
                "235": "0xD6D810 -> 0x11CE0E0; u8 groups, u8 recordCount, optional extended u32+2 strings, "
                       "then u32/u8/u32/u32/u32/u8/u8/u16+2 strings, guarded blocks, u8 tail",
            },
            "equip_519": {
                "send": "0x108F390 -> 0x11CF540; u8 index,u8 slot,u32 token,encoded name",
                "guard_bytes": "0x8750F0 adds catalogValue and derivedValue",
                "clear": "0x11CF9C0 loops 8 references and sends token 0 when 0x11CFB40 mismatch",
                "post_send": "UI virtual +0xA8 called with 3",
                "ack": "No static 519->235 ACK edge or server acceptance proof",
            },
            "pet_428": {
                "dispatch": "0xD5F5A0 case 428 -> 0xD60B50 under 0x646A70",
                "wire": "u16 roomSlot,u8 present,[pet blob when present != 0]",
                "refresh": "virtual +0x2C8: room 0xDE1F60->0xD62FA0; game 0xD60CB0 is empty",
                "store": "roomManager+0x378, stride 8, bounds checked",
            },
            "notification_566": {
                "site": "0x11AECE0 type-35 catalog branch",
                "flags": "+0x38 bit 1 -> 0x13E4790(index,1); 0x200 -> 0x13E2380(index,0); "
                         "0x400 -> 0x13E2440(index,0)",
                "wire": "C->S 566 carries u8 index only; no direct static edge to 106/291/428",
            },
        },
        "unknown": [
            "Server acceptance, ACK/persistence semantics, token/slot enum and exact item subtype meanings.",
            "Runtime order and peer propagation among 235, 291, 106, 428 and 566; whether 428 changes an in-game "
            "pet image.",
            "Live behavior for catalog miss, sparse slots, equip/clear, relogin and remote observer.",
        ],
        "runtime": {"source": "kr_runtime", "status": "pending", "probe": "wine-f4-b1"},
    }, "#880")

    buy = docs["#885"]
    pin(buy, {
        "primitives": {
            "u8": "0x14EBC50 or 0x14EBEE0; virtual +0x34; one encoded byte",
            "u16": "reader virtual +0x40; XOR 0xA569, big-endian",
            "u32": "0x14EBD90; virtual +0x3C; XOR 0x96CA5395, big-endian",
            "string": "0x14EC5E0 -> 0x14EC600; u16 byte length then encoded chunks",
        },
        "runtime": {
            "status": "unknown",
            "required_run": "wine-f4-b1",
            "unknowns": [
                "server acceptance", "request/reply pairing", "subtype business meaning",
                "post-purchase 135 and inventory ordering", "wallet and inventory persistence",
                "quantity/period server validation",
            ],
        },
    }, "#885")
    findings = buy.get("findings")
    require(isinstance(findings, list), "#885: missing findings")
    by_id = {}
    for row in findings:
        require(isinstance(row, dict) and isinstance(row.get("id"), str), "#885: malformed finding")
        require(row["id"] not in by_id, "#885: duplicate finding ID")
        by_id[row["id"]] = row
    for key, (locators, summary) in SHOP_FINDINGS.items():
        pin(by_id.get(key), {"va": locators, "status": "confirmed", "summary": summary}, f"#885 {key}")


# Compare the relevant Rust declarations without compiling. Tokenizing keeps
# comments and unrelated occurrences of an opcode from satisfying a check.
RUST_TOKEN = re.compile(
    r'//[^\n]*|/\*|"(?:\\.|[^"\\])*"|[A-Za-z_0-9]+|::|->|[^\s]'
)
COMMENT_DELIMITER = re.compile(r"/\*|\*/")


def tokens(source):
    result = []
    offset = 0
    while hit := RUST_TOKEN.search(source, offset):
        offset = hit.end()
        if hit[0] == "/*":
            depth = 1
            for end in COMMENT_DELIMITER.finditer(source, offset):
                depth += 1 if end[0] == "/*" else -1
                if depth == 0:
                    offset = end.end()
                    break
            require(depth == 0, "unclosed Rust comment")
        elif not hit[0].startswith("//"):
            result.append(hit[0])
    return tuple(result)


def positions(source, target):
    return [i for i, token in enumerate(source)
            if token == target[0] and source[i:i + len(target)] == target]


def rust_block(source, declaration, label, *, opening="{", closing="}"):
    start = tokens(declaration) + (opening,)
    hits = positions(source, start)
    require(len(hits) == 1, f"{label}: Rust declaration missing or ambiguous")
    begin = hits[0] + len(start)
    depth = 1
    for i in range(begin, len(source)):
        token = source[i]
        depth += (token == opening) - (token == closing)
        if depth == 0:
            return source[begin:i]
    raise AuditError(f"{label}: unclosed Rust declaration")


def rust_clause(source, marker, expected, label):
    # Anchor a clause by its name so a second row with the same name fails.
    hits = positions(source, tokens(marker))
    target = tokens(expected)
    require(len(hits) == 1 and source[hits[0]:hits[0] + len(target)] == target,
            f"{label}: Rust anchor drift")


def rust_body(source, declaration, expected, label):
    require(rust_block(source, declaration, label) == tokens(expected), f"{label}: Rust layout drift")


def check_rust(root, docs):
    sources = {}
    for file in (COSMETICS, INVENTORY, ACCOUNT):
        source = read_text(root, file, file.name)
        reject_private(source, file.name, rust=True)
        sources[file] = tokens(source)
    cosmetics, inventory, account = (sources[file] for file in (COSMETICS, INVENTORY, ACCOUNT))
    shop = rust_block(cosmetics, "pub static F4_SHOP_ANCHORS: &[F4ShopAnchor] = &",
                      "F4 Shop", opening="[", closing="]")
    catalog = docs["#876"]
    dispatcher = catalog["cshop_onpacket"]["va"].strip()
    handler = catalog["s2c_20"]["handler"].strip()
    gate = rust_block(cosmetics,
                      "pub const SHOP_STAGE_GATE_ANCHORS: ShopStageGateAnchors = ShopStageGateAnchors",
                      "Shop stage gate")
    rust_clause(gate, "dispatcher_va:", f"dispatcher_va: {dispatcher},", "Shop stage gate")
    for label, name, clause in (
        ("Shop dispatcher", "CShopStageNew", f"None, F4AnchorSite::ShopStageDispatcher({dispatcher}),"),
        ("S→C 20", "sub_D6E890", f"Some(20), F4AnchorSite::ServerToClientHandler({handler}),"),
        ("C→S 566", "sub_11AECE0", "Some(Inventory566::OPCODE), F4AnchorSite::ClientToServerBuilder(0x11AFA5D),"),
    ):
        marker = f'F4ShopAnchor::static_site("{name}",'
        rust_clause(shop, marker, marker + clause, label)
    rust_clause(shop, 'name: "lucci135"',
                'name: "lucci135", opcode: Some(135), '
                'site: F4AnchorSite::ServerToClientHandler(0xD6CED0), status: ProjectionStatus::Measured,', "S→C 135")

    reader = rust_block(inventory, "impl<'a> Reader<'a>", "Inventory reader")
    for width, size in ((8, 1), (16, 2), (32, 4)):
        rust_body(reader, f"fn u{width}(&mut self) -> io::Result<u{width}>",
                  f"Ok(uint(self.take({size})?, Width::U{width})? as u{width})",
                  f"Inventory reader u{width}")
    rust_body(reader, "fn text(&mut self) -> io::Result<String>", """
        let len = usize::from(self.u16()?);
        text949x::decode(&decode_bytes(self.take(len)?)?)
    """, "Inventory reader text")
    writer = rust_block(inventory, "impl Writer", "Inventory writer")
    rust_body(writer, "fn fields(&mut self, fields: &[(u64, Width)]) -> io::Result<()>", """
        for &(value, width) in fields { self.bytes(&put(value, width)?)?; }
        Ok(())
    """, "Inventory writer fields")
    rust_body(writer, "fn text(&mut self, text: &str) -> io::Result<()>", """
        if text.len() > MAX_BODY * 3 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "inventory text too large",));
        }
        let bytes = text949x::encode(text)?;
        let len = u16::try_from(bytes.len()).map_err(io::Error::other)?;
        self.fields(&[(len.into(), Width::U16)])?;
        self.bytes(&encode_bytes(&bytes)?)
    """, "Inventory writer text")

    stage20 = rust_block(inventory, "impl Stage20ProfileSetterCandidate", "S→C 20")
    rust_clause(stage20, "pub const OPCODE", "pub const OPCODE: u32 = 20;", "S→C 20")
    rust_body(stage20, "pub fn decode(body: &[u8], has_sub_d95c30: bool) -> io::Result<Self>", """
        let mut input = Reader::new(body)?;
        let flags_or_a = input.u8()?;
        let b = input.u8()?;
        let mut values = [0; 4];
        for value in &mut values { *value = input.u32()?; }
        let sub_d95c30 = if has_sub_d95c30 {
            let tag = input.u8()?;
            let mut words = [0; 4];
            for word in &mut words { *word = input.u32()?; }
            Some(Stage20SubD95C30 { tag, words, name: input.text()?, })
        } else { None };
        input.finish()?;
        Ok(Self { flags_or_a, b, values, sub_d95c30, })
    """, "S→C 20 decode")
    rust_body(stage20, "pub fn encode(&self) -> io::Result<Vec<u8>>", """
        let mut output = Writer::default();
        output.fields(&[(self.flags_or_a.into(), Width::U8), (self.b.into(), Width::U8),])?;
        for value in self.values { output.fields(&[(value.into(), Width::U32)])?; }
        if let Some(extra) = &self.sub_d95c30 {
            output.fields(&[(extra.tag.into(), Width::U8)])?;
            for word in extra.words { output.fields(&[(word.into(), Width::U32)])?; }
            output.text(&extra.name)?;
        }
        Ok(output.0)
    """, "S→C 20 encode")

    rust_body(account, "pub fn lucci135(local_idx: u8, remain_lucci: u32) -> io::Result<Vec<u8>>", """
        if local_idx > 1 { return Err(io::Error::other("unsupported local slot for lucci135")); }
        let mut out = put(u64::from(local_idx), Width::U8)?;
        out.extend(put(u64::from(remain_lucci), Width::U32)?);
        Ok(out)
    """, "S→C 135 encode")
    rust_body(account, "pub fn decode_lucci135(payload: &[u8]) -> io::Result<(u8, u32)>", """
        if payload.len() != 5 { return Err(io::Error::other("unsupported lucci135 payload length")); }
        let local_idx = uint(&payload[..1], Width::U8)? as u8;
        if local_idx > 1 { return Err(io::Error::other("unsupported local slot for lucci135")); }
        let remain_lucci = uint(&payload[1..5], Width::U32)? as u32;
        Ok((local_idx, remain_lucci))
    """, "S→C 135 decode")

    pet = rust_block(cosmetics, "pub static PET_VISUAL_ANCHORS: &[PetVisualAnchor] = &",
                     "S→C 428", opening="[", closing="]")
    marker = "PetVisualAnchor::static_candidate(Some(Pet428HeaderCandidate::OPCODE),"
    rust_clause(pet, marker, marker + """
        PetVisualSite::Update428 {
            reader_va: 0xD60B50, guard_va: 0x646A70, game_callback_va: 0xD60CB0,
        }, ),
    """, "S→C 428")
    header = rust_block(cosmetics, "impl Pet428HeaderCandidate", "S→C 428 header")
    for name, value in (
        ("OPCODE", ": u16 = 428"),
        ("HEADER_LEN", ": usize = 3"),
        ("STATUS", ": VisualProjectionAnchorStatus = VisualProjectionAnchorStatus::StaticCandidatePendingCapture"),
    ):
        marker = f"pub const {name}"
        rust_clause(header, marker, f"{marker}{value};", "S→C 428 header")
    rust_body(header, "pub const fn encode_header(self) -> [u8; Self::HEADER_LEN]", """
        let [lo, hi] = self.room_slot.to_le_bytes();
        [lo, hi, self.present]
    """, "S→C 428 header encode")
    rust_body(header, "pub fn decode_header(header: &[u8]) -> Result<Self, CodecError>", """
        match *header {
            [lo, hi, present] => Ok(Self { room_slot: u16::from_le_bytes([lo, hi]), present, }),
            _ if header.len() < Self::HEADER_LEN => Err(CodecError::TruncatedEof),
            _ => Err(CodecError::InvalidLength),
        }
    """, "S→C 428 header decode")

    notification = rust_block(inventory, "impl Inventory566", "C→S 566")
    rust_clause(notification, "pub const OPCODE", "pub const OPCODE: u32 = 566;", "C→S 566")
    rust_body(notification, "pub fn decode(body: &[u8]) -> io::Result<Self>", """
        let mut input = Reader::new(body)?;
        let a = input.u8()?;
        input.finish()?;
        Ok(Self { a })
    """, "C→S 566 decode")
    rust_body(notification, "pub fn encode(self) -> io::Result<Vec<u8>>",
              "put(self.a.into(), Width::U8)", "C→S 566 encode")


def audit_repo(root=ROOT):
    """Return a report only after the evidence and supported Rust surfaces pass."""
    root = Path(root)
    docs = {label: read_evidence(root, label) for label in EVIDENCE}
    check_evidence(docs)
    check_rust(root, docs)
    return {
        "ok": True,
        "build": BUILD,
        "evidence": list(EVIDENCE),
        "scope": "kr_static wire consistency; B1 runtime acceptance remains unverified",
        "shop": {
            "c2s": [573, 38, 109, 535, 524],
            "s2c": [297, 20, 229, 135],
            "on_nonzero_297": [38, 109],
            "context_intent": 14,
            "context_intent_offset": 0x230,
        },
        "mypage": {"c2s": [201, 702, 548, 69, 519, 566], "s2c": [69, 235, 428], "notification_type": 35},
        "fixed_payload_offsets": {
            "s2c_20": {"slot": 0, "value_a": 1, "value_b": 2, "remain_lucci": 6, "value_d": 10, "value_e": 14},
            "s2c_135": {"local_index": 0, "remain_lucci": 1},
            "s2c_428": {"room_slot": 0, "present": 2},
            "c2s_519": {"index": 0, "slot": 1, "token": 2, "name": 6},
            "c2s_535": {"stage_context": 0, "record_count": 4, "records": 8},
        },
        "rust_checked": {
            "20": "fixed prefix and first guarded extension",
            "135": "five-byte balance payload",
            "428": "decoded three-byte header only",
            "566": "one-byte payload",
            "shop_dispatcher": "static anchor",
        },
    }


class ArgumentParser(argparse.ArgumentParser):
    def error(self, _message):
        # argparse normally echoes unrecognized arguments verbatim.
        super().error("invalid arguments; see --help")


def main(argv=None):
    parser = ArgumentParser(prog="kr_f4_shop_mypage_wire_audit.py", description=__doc__)
    parser.add_argument("--check", action="store_true", help="check the evidence and Rust source (default)")
    parser.add_argument("--json", action="store_true", help="print the result as JSON, including on drift")
    args = parser.parse_args(argv)
    try:
        report = audit_repo()
    except AuditError as exc:
        if args.json:
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(report, ensure_ascii=False))
    else:
        print("PASS: F4 B1 Shop/MyPage evidence and overlapping Rust layouts agree; "
              "B1 runtime acceptance remains unverified.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
