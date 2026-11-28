"""Fail-closed audit of the KR 00967 F4 profile-23 and shop anchors.

This is a source/evidence consistency check.  It does not claim that any of
the static candidates are server behaviour, and it deliberately emits only
repository-relative labels in diagnostics.
"""

from __future__ import annotations

import argparse
import ipaddress
import json
from pathlib import Path
import re
import sys
from typing import Any, Mapping


ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = {
    "gates": "docs/evidence/content/f4-shop-mypage-entry-gates-re.json",  # #857
    "packet23": "docs/evidence/content/f4-packet23-and-shop-handshake-re.json",  # #867
    "visual": "docs/evidence/content/f4-cosmetics-visual-projection-re.json",  # #845
}
COSMETICS = "rust/crates/kr-wire/src/kr00967/cosmetics.rs"
INVENTORY = "rust/crates/kr-wire/src/kr00967/inventory.rs"
ACCOUNT = "rust/crates/kr-wire/src/kr00967/account.rs"

# This is a policy invariant, not a claim that evidence is complete.
NO_PUB_REMOVALS = True


class AuditError(ValueError):
    """A missing, malformed, or drifted contract."""


def _unique_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for key, value in pairs:
        if key in out:
            raise AuditError("security: duplicate JSON key")
        out[key] = value
    return out


def _reject_constant(value: str) -> None:
    raise AuditError("invalid JSON constant")


def _security_scan(raw: bytes) -> None:
    """Reject host paths and addresses before they can enter an error/report."""
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise AuditError("invalid UTF-8 source") from exc
    host_path = "/" + "/".join(("home", "admin", ""))
    reserved_prefix = ".".join(("198", "18", ""))
    if host_path in text or reserved_prefix in text:
        raise AuditError("security policy violation")
    # Scan IP-looking tokens without echoing the token in the exception.
    for match in re.finditer(r"(?<![\w:])(?:\d{1,3}(?:\.\d{1,3}){3}|[0-9a-f:]{3,})(?![\w:])", text, re.I):
        token = match.group(0)
        try:
            address = ipaddress.ip_address(token.rstrip("."))
        except ValueError:
            continue
        if address.is_private or address.is_loopback or address.is_link_local or address.is_unspecified:
            raise AuditError("security policy violation")


def _read_json(root: Path, relative: str) -> dict[str, Any]:
    path = root / relative
    try:
        raw = path.read_bytes()
    except OSError as exc:
        raise AuditError(f"missing source: {Path(relative).name}") from exc
    _security_scan(raw)
    try:
        value = json.loads(
            raw.decode("utf-8"),
            object_pairs_hook=_unique_object,
            parse_constant=_reject_constant,
        )
    except AuditError:
        raise
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise AuditError(f"malformed JSON: {Path(relative).name}") from exc
    if not isinstance(value, dict):
        raise AuditError(f"malformed JSON: {Path(relative).name}")
    return value


def _read_text(root: Path, relative: str) -> str:
    path = root / relative
    try:
        raw = path.read_bytes()
    except OSError as exc:
        raise AuditError(f"missing source: {Path(relative).name}") from exc
    _security_scan(raw)
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise AuditError(f"invalid UTF-8 source: {Path(relative).name}") from exc


def _get(node: Mapping[str, Any], *keys: str, label: str) -> Any:
    current: Any = node
    for key in keys:
        if not isinstance(current, Mapping) or key not in current:
            raise AuditError(f"drift: missing {label}")
        current = current[key]
    return current


def _contains(node: Mapping[str, Any], *keys: str, text: str, label: str) -> None:
    value = _get(node, *keys, label=label)
    if not isinstance(value, str) or text not in value:
        raise AuditError(f"drift: {label}")


def _expect(node: Mapping[str, Any], *keys: str, value: Any, label: str) -> None:
    if _get(node, *keys, label=label) != value:
        raise AuditError(f"drift: {label}")


def _packet_map(packets: Any, label: str) -> dict[int, Mapping[str, Any]]:
    if not isinstance(packets, list):
        raise AuditError(f"drift: {label} is not a packet list")
    result: dict[int, Mapping[str, Any]] = {}
    for packet in packets:
        if not isinstance(packet, Mapping) or not isinstance(packet.get("opcode"), int):
            raise AuditError(f"drift: malformed {label} packet")
        opcode = packet["opcode"]
        if opcode in result:
            raise AuditError(f"drift: duplicate {label} opcode")
        result[opcode] = packet
    return result


def _check_evidence(gates: Mapping[str, Any], packet23: Mapping[str, Any], visual: Mapping[str, Any]) -> None:
    for doc, schema in (
        (gates, "kre.f4_shop_mypage_entry_gates_re.v1"),
        (packet23, "kre.f4_packet23_and_shop_handshake_re.v1"),
        (visual, "kre.f4_cosmetics_visual_projection_re.v1"),
    ):
        _expect(doc, "schema", value=schema, label=f"{schema} schema")
        _expect(doc, "build", value="KR 00967", label=f"{schema} build")
        _expect(doc, "source", "kind", value="kr_static", label=f"{schema} source kind")
        _expect(doc, "source", "status", value="confirmed", label=f"{schema} source status")

    # #857: footer IDs and the profile-ready gate.
    _expect(gates, "confirmed", "footer_commands", "shop", "id", value=6002, label="#857 Shop UI id")
    _expect(gates, "confirmed", "footer_commands", "mypage", "id", value=6017, label="#857 MyPage UI id")
    _contains(
        gates, "confirmed", "shared_gates", "profile_ready", "read",
        text="profile+0xF8", label="#857 profile +0xF8 read",
    )
    _contains(
        gates, "confirmed", "shared_gates", "profile_ready", "set",
        text="S→C 23", label="#857 profile-23 setter",
    )
    _contains(
        gates, "confirmed", "shared_gates", "profile_ready", "set",
        text="0x13E46ED", label="#857 profile flag write",
    )

    shop = _packet_map(_get(gates, "confirmed", "shop_entry", "packets", label="#857 Shop packets"), "#857 Shop")
    for opcode in (573, 297, 38, 109, 20):
        if opcode not in shop:
            raise AuditError(f"drift: #857 Shop opcode {opcode}")
    _contains(shop[573], "payload", text="u8 localIndex", label="#857 Shop 573 payload")
    _contains(shop[297], "payload_prefix", text="u8 ok", label="#857 Shop 297 payload")
    _contains(shop[38], "payload", text="u8 mode,u8 count", label="#857 Shop 38 payload")
    _contains(shop[109], "payload", text="u8 1", label="#857 Shop 109 payload")
    _contains(shop[20], "effect", text="intent CFxContext+0x230 bằng 14", label="#857 Shop 20 intent")

    mypage = _packet_map(_get(gates, "confirmed", "mypage_entry", "c2s", label="#857 MyPage packets"), "#857 MyPage")
    for opcode in (201, 702, 548, 69):
        if opcode not in mypage:
            raise AuditError(f"drift: #857 MyPage opcode {opcode}")
    _contains(gates, "confirmed", "item_actions", "slot_writer", text="519", label="#857 MyPage 519 writer")
    _contains(gates, "confirmed", "mypage_entry", "s2c_235", text="0xD69095", label="#857 MyPage 235 route")
    type_test = _get(gates, "confirmed", "item_actions", "c2s_566", "type_test", label="#857 566 type test")
    if not isinstance(type_test, str) or "type 35" not in type_test:
        raise AuditError("drift: #857 566 type-35 gate")
    _contains(
        gates, "confirmed", "item_actions", "c2s_566", "payload",
        text="Một u8", label="#857 566 one-byte payload",
    )

    # #867: packet 23's fail-closed zero-record shape and handshake repetition.
    _expect(
        packet23, "confirmed", "packet23", "leading",
        value="u8 flag, u8 record_count", label="#867 packet 23 leading",
    )
    _expect(
        packet23, "confirmed", "packet23", "zero_record_minimum", "bytes_hex",
        value="00 00 00 00 00 00", label="#867 packet 23 six-byte minimum",
    )
    _contains(
        packet23, "confirmed", "packet23", "zero_record_minimum", "layout",
        text="flag=0,count=0,common_blob_len=0", label="#867 packet 23 zero layout",
    )
    _contains(packet23, "confirmed", "packet23", "flag_set", text="+0xF8", label="#867 packet 23 +0xF8 gate")
    handshake = _get(packet23, "confirmed", "shop_handshake", label="#867 Shop handshake")
    for key, text in (("c2s_573", "u8 localIndex"), ("s2c_297", "u8 ok"), ("c2s_38", "u8 mode"), ("c2s_109", "u8 1")):
        _contains(handshake, key, text=text, label=f"#867 {key}")
    _contains(
        packet23, "confirmed", "mypage_and_items", "c2s_519",
        text="u8 index,u8 slot,u32 token", label="#867 MyPage 519",
    )
    _contains(packet23, "confirmed", "mypage_and_items", "s2c_235", text="u8 groups", label="#867 MyPage 235")

    # #845: the measured static readers and inventory/type-35 cross-reference.
    _expect(visual, "room_106", "base", "reader", value="0xAE3360(this,pkt)", label="#845 106 reader")
    _contains(visual, "pet", "428", text="0xD60B50", label="#845 428 reader")
    _contains(visual, "pet", "428", text="u16 roomSlot,u8 present", label="#845 428 header")
    _contains(visual, "inventory", "315", text="C->S 566", label="#845 566 cross-reference")


def _check_rust(cosmetics: str, inventory: str) -> None:
    # Public symbols and values are deliberately checked as source text: this
    # keeps the audit independent of a Rust toolchain and catches removals.
    required_cosmetics = (
        "pub static SLOT_ACCESSORY_106_ANCHORS",
        "opcode: 106,",
        "set_player_reader_va: 0xAE3360",
        "slot_accessory_reader_va: 0xAE3950",
        "pub static PET_VISUAL_ANCHORS",
        "Some(Pet428HeaderCandidate::OPCODE)",
        "pub const OPCODE: u16 = 428",
        "reader_va: 0xD60B50",
        "guard_va: 0x646A70",
        "Some(Inventory566::OPCODE)",
    )
    for needle in required_cosmetics:
        if needle not in cosmetics:
            raise AuditError(f"drift: cosmetics.rs missing {needle.split(':', 1)[0]}")
    required_inventory = (
        "pub struct Inventory566",
        "pub const OPCODE: u32 = 566",
        "let a = input.u8()?",
        "put(self.a.into(), Width::U8)",
    )
    for needle in required_inventory:
        if needle not in inventory:
            raise AuditError("drift: inventory.rs 566 single-byte framing")
    if "pub static SLOT_ACCESSORY_106_ANCHORS" not in cosmetics or "pub static PET_VISUAL_ANCHORS" not in cosmetics:
        raise AuditError("drift: public F4 anchor table removed")


def audit_repo(root: Path = ROOT) -> dict[str, Any]:
    """Audit *root* and return a compact, non-sensitive report."""
    root = Path(root)
    gates = _read_json(root, EVIDENCE["gates"])
    packet23 = _read_json(root, EVIDENCE["packet23"])
    visual = _read_json(root, EVIDENCE["visual"])
    cosmetics = _read_text(root, COSMETICS)
    inventory = _read_text(root, INVENTORY)
    _check_evidence(gates, packet23, visual)
    _check_rust(cosmetics, inventory)
    return {
        "ok": True,
        "build": "KR 00967",
        "evidence": ["#857", "#867", "#845"],
        "anchors": ["profile23_zero_record_6", "profile_plus_f8", "shop", "mypage", "106", "428", "566_type35_u8"],
        "no_pub_removals": NO_PUB_REMOVALS,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check the pinned repository sources")
    parser.add_argument("--json", action="store_true", help="emit a machine-readable result")
    args = parser.parse_args(argv)
    try:
        report = audit_repo()
    except AuditError as exc:
        result = {"ok": False, "error": str(exc)}
        if args.json:
            print(json.dumps(result, ensure_ascii=False, sort_keys=True))
        else:
            print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(report, ensure_ascii=False, sort_keys=True))
    else:
        print("PASS: F4 profile-23, Shop/MyPage gates, and visual anchors are consistent")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
