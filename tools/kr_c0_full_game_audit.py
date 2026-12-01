#!/usr/bin/env python3
"""Kiểm kê tĩnh và đối chiếu bằng chứng cho ma trận C0 của KR 00967."""

import argparse
from bisect import bisect_left
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import struct

ROOT = Path(__file__).resolve().parents[1]
CLASSIFICATION = "docs/content/classification.md"
CATALOG = "docs/content/classification.json"
MATRIX = "docs/evidence/content/c0-full-game-feature-matrix.json"
REPORT = "docs/content/c0-full-game-feature-matrix.md"
BUILD = "KR 00967"
PE_SHA256 = "cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b"
IMAGE_BASE = 0x400000
LIVE = "live_verified"
ACTIVE = "active_in_00967_target_pha_c"
EXCLUDED = "dormant_or_excluded_in_00967"
PHASES = tuple(f"C{i}" for i in range(1, 6))
CAFE = "ưu đãi phòng máy Nexon"
CAFE_TOKEN = "PCRoom" + "Benefit"
FORBIDDEN = re.compile(
    r"/home/" + r"admin/|198\.18\.|10\.0\.2\.|" + CAFE_TOKEN + r"|\(" + "local/"
)
RTTI = re.compile(rb"\.\?A[UV]([A-Za-z_][A-Za-z_0-9]{1,120})@@\x00")
# Các khoảng này lấy từ phép trừ và so sánh ngay trước lệnh nhảy tương ứng.
# Opcode ngoài các khoảng rời nhau, hoặc branch so sánh riêng, không nằm trong bảng.
TABLES = (
    ("stage", 0x125D190, 0x125D330, 1, 23, 0x125D9E0),
    ("base", 0xD68C90, 0xD68CF1, 2, 746, 0xD6B64C),
    ("prepare", 0xDC51F0, 0xDC5259, 97, 238, 0xDC55B8),
    ("prepare", 0xDC51F0, 0xDC5299, 425, 240, 0xDC55B8),
    ("room_base", 0xD5F5A0, 0xD5F616, 107, 44, 0xD5F740),
    ("game", 0xE5D3A0, 0xE5D409, 20, 255, 0xE5DCA9),
    ("game", 0xE5D3A0, 0xE5D449, 312, 222, 0xE5DCA9),
    ("game", 0xE5D3A0, 0xE5D473, 548, 185, 0xE5DCA9),
    ("plaza", 0x82A530, 0x82A584, 26, 250, 0x82A9E9),
    ("plaza", 0x82A530, 0x82A5C4, 421, 238, 0x82A9E9),
    ("shop", 0x1072B10, 0x1072B7C, 76, 189, 0x1072F29),
    ("shop", 0x1072B10, 0x1072BB9, 380, 68, 0x1072F29),
    ("shop", 0x1072B10, 0x1072BE3, 534, 178, 0x1072F29),
    ("custom_map", 0x5A3BF0, 0x5A3C44, 19, 20, 0x5A3D84),
    ("choco", 0x98A4E0, 0x98A52B, 0, 8, 0x98A5AA),
)
DIRECT_CASES = (
    ("room_base", 0xD5F5A0, 0xD5F5C4, 106),
    ("room_base", 0xD5F5A0, 0xD5F637, 428),
    ("prepare", 0xDC51F0, 0xDC522C, 398),
    ("prepare", 0xDC51F0, 0xDC5269, 705),
    ("prepare", 0xDC51F0, 0xDC52A0, 714),
    ("shop", 0x1072B10, 0x1072B4F, 345),
    ("shop", 0x1072B10, 0x1072B8C, 529),
    ("custom_map", 0x5A3BF0, 0x5A3C08, 666),
    ("choco", 0x98A4E0, 0x98A4F8, 730),
)
STAGE_BLOCK_CALLS = {
    1: (0x125D366, 0x125D3B8), 3: (0x125D40D,), 10: (0x125D462,),
    11: (0x125D53F, 0x125D594, 0x125D5F8, 0x125D64A, 0x125D69C),
    12: (0x125D6D4,), 13: (0x125D6FA,), 14: (0x125D725,), 16: (0x125D77A,),
    17: (0x125D7E1,), 19: (0x125D857,), 20: (0x125D8CD,),
    21: (0x125D943,), 23: (0x125D9A7,),
}
STAGE_OWNERS = {
    "login": "CLoginStage CLoginStageChina CSelectServerStage CSessionStage CCreditStage",
    "lobby": "CStage CSlotStage CLobbyStage CLobbyStageWithSquareUI CPrepareStage CPreparePlayStage",
    "battle": "CGameStage",
    "shop": "CShopStageNew",
    "player_market": "CUserMarketStage",
    "team_chat": "CChatStage CChattingStage",
    "trade_chat": "CExchangeStage",
    "plaza": "CLobbySquareStage CSquareStage",
    "spell_market": "CMagicBookMarketStage",
    "hidden_catch": "CHiddenCatchGameStage CHiddenCatchPrepareStage CHiddenCatchSinglePrepareStage",
    "custom_map": "CCustomMapStage",
    "take_care": "CTakeCareOfEventWidgetForLobbyStage CTakeCareOfEventWidgetForPrepareStage",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def va(value):
    return f"0x{value:X}"


def u32(data, offset=0):
    return struct.unpack_from("<I", data, offset)[0]


class PE:
    """Chỉ đọc vùng có byte trong PE32; ưu tiên section có dữ liệu khi RVA chồng lấn."""

    def __init__(self, data, expected_sha=PE_SHA256):
        self.data = data
        self.digest = sha(data)
        if self.digest != expected_sha:
            raise ValueError("SHA-256 của PE không khớp.")
        if len(data) < 64 or data[:2] != b"MZ":
            raise ValueError("Thiếu header MZ.")
        pe = u32(data, 0x3C)
        if pe + 24 > len(data) or data[pe:pe + 6] != b"PE\0\0\x4c\x01":
            raise ValueError("Cần PE x86.")
        count, = struct.unpack_from("<H", data, pe + 6)
        opt_size, = struct.unpack_from("<H", data, pe + 20)
        opt = pe + 24
        if opt_size < 96 or opt + opt_size + count * 40 > len(data):
            raise ValueError("Header PE bị cắt.")
        if data[opt:opt + 2] != b"\x0b\x01" or u32(data, opt + 28) != IMAGE_BASE:
            raise ValueError("Cần PE32 tại image base 0x400000.")
        self.sections = []
        for offset in range(opt + opt_size, opt + opt_size + 40 * count, 40):
            virtual, rva, raw, start = struct.unpack_from("<IIII", data, offset + 8)
            if start + raw > len(data):
                raise ValueError("Section PE vượt quá file.")
            if raw:
                self.sections.append(
                    (IMAGE_BASE + rva, start, min(virtual or raw, raw), u32(data, offset + 36))
                )

    def mapped(self, address, size=1):
        return any(base <= address <= base + length - size for base, _, length, _ in self.sections)

    def read(self, address, size):
        for base, start, length, _ in self.sections:
            if base <= address <= base + length - size:
                offset = start + address - base
                return self.data[offset:offset + size]
        raise ValueError(f"VA {va(address)} không có đủ byte trong PE.")

    def regions(self, executable=False):
        for base, start, length, flags in self.sections:
            if not executable or flags & 0x20000000:
                yield base, self.data[start:start + length]


def relative_branch(pe, address, opcode):
    raw = pe.read(address, 5)
    if raw[0] != opcode:
        raise ValueError(f"Không thấy lệnh nhánh mong đợi tại {va(address)}.")
    return address + 5 + struct.unpack("<i", raw[1:])[0]


def decode_table(pe, name, dispatcher, jump, first, count, default):
    raw = pe.read(jump, 7)
    if raw[:3] == b"\xff\x24\x8d":
        selector_instruction = pe.read(jump - 7, 7)
        if selector_instruction[:3] != b"\x0f\xb6\x88":
            raise ValueError(f"Không thấy lệnh đọc selector tại {va(jump - 7)}.")
        selector_va = u32(selector_instruction, 3)
        selectors = pe.read(selector_va, count)
    elif raw[:3] in (b"\xff\x24\x85", b"\xff\x24\x95"):
        selector_va = None
        selectors = range(count)
    else:
        raise ValueError(f"Không nhận ra bảng nhảy tại {va(jump)}.")
    pointer_va = u32(raw, 3)
    if selector_va is not None and pointer_va + 4 * (max(selectors) + 1) > selector_va:
        raise ValueError(f"Bảng con trỏ chồng bảng selector tại {va(jump)}.")
    targets = [u32(pe.read(pointer_va + 4 * index, 4)) for index in selectors]
    if not all(pe.mapped(address) for address in targets):
        raise ValueError(f"Bảng chứa đích không có byte tại {va(jump)}.")
    return {
        "table": name, "dispatcher_va": va(dispatcher), "jump_va": va(jump),
        "pointer_table_va": va(pointer_va), "selector_table_va": va(selector_va) if selector_va else None,
        "first": first, "last": first + count - 1, "default_va": va(default),
        "cases": {str(first + n): va(target) for n, target in enumerate(targets) if target != default},
    }


def decode_direct_case(pe, name, dispatcher, address, selector):
    code = pe.read(address, 13)
    if code[:2] == b"\x83\x7d":
        actual, jump = code[3], 4
    elif code[:2] == b"\x81\x7d":
        actual, jump = u32(code, 3), 7
    else:
        raise ValueError(f"Không thấy so sánh trực tiếp tại {va(address)}.")
    if actual != selector:
        raise ValueError(f"Sai giá trị so sánh tại {va(address)}.")
    if code[jump] == 0x74:
        target = address + jump + 2 + struct.unpack_from("<b", code, jump + 1)[0]
    elif code[jump:jump + 2] == b"\x0f\x84":
        target = address + jump + 6 + struct.unpack_from("<i", code, jump + 2)[0]
    else:
        raise ValueError(f"Không thấy nhánh bằng tại {va(address + jump)}.")
    if not pe.mapped(target):
        raise ValueError(f"Case trực tiếp trỏ ra ngoài vùng byte tại {va(address)}.")
    return {
        "table": name, "dispatcher_va": va(dispatcher), "compare_va": va(address),
        "opcode": selector, "case_va": va(target),
    }


def find_offsets(data, needle):
    offset = data.find(needle)
    while offset >= 0:
        yield offset
        offset = data.find(needle, offset + 1)


def scan_pe(path):
    pe = PE(path.read_bytes())
    tables = [decode_table(pe, *table) for table in TABLES]
    direct_cases = [decode_direct_case(pe, *case) for case in DIRECT_CASES]
    trampoline = relative_branch(pe, 0x125D29A, 0xE9)
    stage_calls = {
        str(number): {va(site): va(relative_branch(pe, site, 0xE8)) for site in sites}
        for number, sites in STAGE_BLOCK_CALLS.items()
    }
    regions = list(pe.regions())
    type_descriptors = {}
    for base, data in regions:
        for match in RTTI.finditer(data):
            # Tên MSVC TypeDescriptor nằm sau hai con trỏ x86, căn bốn byte.
            desc = base + match.start() - 8
            if match.start() >= 8 and desc % 4 == 0:
                type_descriptors.setdefault(match[1].decode("ascii"), set()).add(desc)
    stage_names = {name for name in type_descriptors if re.search(r"Stage(?:New|China|WithSquareUI)?$", name)}
    stage_owner = {name: owner for owner, names in STAGE_OWNERS.items() for name in names.split()}
    if stage_names != set(stage_owner):
        raise ValueError(f"RTTI stage chưa đối chiếu: {sorted(stage_names ^ set(stage_owner))}.")

    probes = {}
    audit_rows = feature_rows()
    for row in audit_rows:
        for address in row["vas"]:
            if not pe.mapped(int(address, 16)):
                raise ValueError(f"VA {address} của {row['id']} không có byte trong PE.")
    for token, kind in sorted({(p[1:], p[0]) for row in audit_rows for p in row["pe_probes"]}):
        if kind == "@":
            addrs = type_descriptors.get(token, ())
        elif kind == "~":
            # Tên ngắn trong byte mã dễ trùng; chỉ đếm chuỗi nguyên vẹn và tên kiểu liên quan.
            encoded = token.encode("ascii")
            pattern = re.compile(rb"(?i)(?:\A|\x00)(" + re.escape(encoded) + rb")\x00")
            addrs = [base + hit.start(1) for base, data in regions for hit in pattern.finditer(data)]
            names = re.compile(rf"(?:C)?{re.escape(token)}(?:Stage|Dlg|Component|Game)?$", re.I)
            addrs.extend(addr for name, locs in type_descriptors.items() if names.fullmatch(name) for addr in locs)
        else:
            addrs = [
                base + offset for base, data in regions
                for offset in find_offsets(data, token.encode("cp949") + b"\0")
            ]
        addrs = sorted(set(addrs))
        hits = {"count": len(addrs), "vas": [va(a) for a in addrs[:16]]}
        if kind == "!" and addrs:
            refs = set()
            for address in addrs:
                needle = struct.pack("<I", address)
                for base, data in pe.regions(executable=True):
                    for offset in find_offsets(data, needle):
                        if offset and (data[offset - 1] == 0x68 or 0xB8 <= data[offset - 1] <= 0xBF):
                            refs.add(base + offset - 1)
            hits.update(ref_count=len(refs), ref_vas=[va(a) for a in sorted(refs)[:16]])
        probes[kind + token] = hits

    return {
        "sha256": pe.digest, "image_base": va(IMAGE_BASE),
        "stage_trampoline": {
            "site_va": va(0x125D29A), "target_va": va(trampoline), "target_has_file_bytes": pe.mapped(trampoline),
        },
        "stage_calls": stage_calls, "tables": tables, "direct_cases": direct_cases,
        "rtti_descriptor_names": len(type_descriptors),
        "stages": {
            name: {"feature": stage_owner[name], "type_descriptor_vas": sorted(map(va, type_descriptors[name]))}
            for name in sorted(stage_names)
        },
        "probes": probes,
    }


def p(name):
    return f"docs/protocol/{name}.md"


def d(name):
    return f"docs/content/{name}.md"


def e(name):
    return f"docs/evidence/content/{name}.json"


def t(name):
    return f"docs/content/client-tables/{name}.json"


def words(value):
    return value.split() if value else []


def feature_rows():
    rows = []

    def add(key, name, classification, phase, detail, sources=(), *, modules="", anchors="",
            wire="", probes="", aliases="", state=None, candidate_phase=None, runtime=None):
        rows.append({
            "id": key, "name": name, "classification": classification, "phase": phase,
            "source": "kr_runtime" if classification == LIVE else "kr_static",
            "status": "confirmed" if classification == LIVE else
                      "unknown" if state in {"entrypoint_unproven", "historical_unproven"} else "candidate",
            "entrypoint": state or ("observed" if classification == LIVE else
                                    "static_handler_or_gate" if anchors or wire else "static_ui_or_type"),
            "runtime_locator": runtime, "candidate_phase": candidate_phase,
            "server_policy": "fail_closed" if classification == EXCLUDED else None,
            "sources": list(sources), "modules": words(modules), "vas": words(anchors),
            "opcodes": words(wire), "pe_probes": words(probes),
            "catalog_names": [part.strip() for part in aliases.split("|") if part.strip()],
            "gap_or_limit": detail,
        })

    def live(key, name, runtime, detail, *sources, **kwargs):
        add(key, name, LIVE, None, detail, sources, runtime=runtime, **kwargs)

    def active(phase, key, name, detail, *sources, **kwargs):
        add(key, name, ACTIVE, phase, detail, sources, **kwargs)

    def pending(phase, key, name, detail, *sources, **kwargs):
        add(key, name, EXCLUDED, None, detail, sources, state="entrypoint_unproven",
            candidate_phase=phase, **kwargs)

    def excluded(key, name, state, detail, *sources, **kwargs):
        add(key, name, EXCLUDED, None, detail, sources, state=state, **kwargs)

    # Tên mô-đun viết theo crate, đường dẫn tính từ src.
    room = "wire:kr00967/room service:room_service service:rules"
    equip = "wire:kr00967/inventory service:accounts/economy service:f4_extended_policy"
    pet = "wire:kr00967/f4_mypage_pet service:f4_mypage_equip_state service:accounts/economy"
    pve = "wire:kr00967/f3_pve service:f3_pve_runtime service:f3_stage_progression"
    social = "wire:kr00967/f5_social service:accounts/social service:account_worker/social"
    choco = "wire:kr00967/f5_choco_commands service:f5_choco_router service:f5_choco_bridge"
    events = "wire:kr00967/f6_events wire:kr00967/f6_triggers service:f6_event_dispatcher service:f6_runtime service:f6_policy"
    custom = "wire:kr00967/custom_map service:custom_map_store service:f7_custom_map_sync"
    f4 = d("f4-powerups-boosters-spec")
    f5 = d("f5-extended-social-matrix")
    f6 = d("f6-extended-events-spec")
    f3 = d("f3-extended-pve-matrix")
    f2 = d("f2-extended-modes-matrix")
    f2static = p("f2-f5-f3-ida-anchors")
    modes = p("f2f3f7-mode-gametype-and-team97-re")
    r33 = "r33-b2-bula00-17of17-complete-wine"
    b4 = p("b4-f5f6f7-live-ui-triggers-re")
    plaza = p("f5-plaza-and-messenger-wire-re")

    live("login", "Khởi tạo, đăng nhập và chọn kênh", "M0–M5; CP020/021; r41b",
         "Chỉ xác nhận tài khoản và kênh cục bộ trong phạm vi đã đo.", p("bootstrap-codec"),
         p("auth-session"), p("r41-b4-live-two-way-whisper-22-25-wine"),
         aliases="Đăng nhập", probes="@CLoginStage @CSelectServerStage")
    live("lobby", "Sảnh, tạo, vào và rời phòng, chọn đội và sẵn sàng", "M7; CP161/162; r41b",
         "Vòng đời thường và tự chuyển chủ khi chủ rời; thao tác quản trị chủ động ở C2.",
         p("room-membership"), p("multiplayer-team"), p("r41-b4-live-two-way-whisper-22-25-wine"),
         wire="C→S:81 C→S:82 C→S:86 S→C:107 S→C:110", aliases="Sảnh",
         probes="@CLobbyStage @CPrepareStage")
    live("battle", "Tải, di chuyển, bom, cứu, kết quả và trở lại phòng", "M0–F1; CP020/021; r40b",
         "Nghiệm thu nền trận thường và cấu hình đội đã ghi; luật FFA và nội dung đặc thù ở các hàng riêng.",
         p("load-phase"), p("bombs"), p("life-results"), p("r40-b1-room-cosmetics-106-wine"),
         aliases="일반모드 (thường) | Kết quả | Trận đấu",
         wire="C→S:104 S→C:121 C→S:99 S→C:153 S→C:175 S→C:180", probes="@CGameStage")
    live("f1_maps", "Họ map F1, ô, địa hình và script", "G1; đợt F1-a/F1-e",
         "Mốc M0–F1 đạt theo tracker; các ca đã đo không bao hàm từng biến thể map, trigger, kiểu ô hay quyền trong mode khác.",
         p("terrain"), p("f1e-remaining-families-wine"), d("f1-full-mechanic-clusters"),
         aliases="Map | Ô map")
    live("f1_items", "Nhân vật, item trận, phương tiện và chỉ số", "G1; đợt F1-b/F1-c/F1-d",
         "Ghi theo lát cắt đã nghiệm thu; danh mục pack không chứng minh từng SKU hay tổ hợp.",
         p("items-stats"), p("vehicles"), p("f1-aux-opcodes-and-classc"),
         d("f1-full-mechanic-clusters"), aliases="Nhân vật | Item")
    live("accounts_progression", "Hồ sơ, nhân vật sở hữu, EXP và Lucci", "M5–M6; F4-a",
         "Xác nhận projection số dư và level đã đo; chưa suy công thức thưởng Nexon.",
         e("f4a-progression-wine"), e("f4a-own291-level-wine"), p("lobby-profile"),
         aliases="Level | Hồ sơ / MyInfo | Chọn nhân vật", wire="S→C:135 S→C:291")
    live("shop", "Cửa hàng Lucci và túi đồ đã đo", "r22–r31d; F4-d",
         "Danh mục, mua Lucci, tải túi và trang bị 770/114 đã qua luồng ghi bền; giao dịch nâng cao tách riêng.",
         p("r27-b1-shop-buy-506-wine"), e("r28-b1-mypage-inventory224-wine"),
         e("r31-b1-equip-770-roundtrip-wine"), e("f4d-webshop-wine-e2e"),
         aliases="Cửa hàng | Túi đồ", probes="@CShopStageNew",
         wire="C→S:535 S→C:506 S→C:224 C→S:770 S→C:114")
    live("cosmetics", "Trang bị và chiếu avatar, nhân vật và bom", "r40a/r40b",
         "Hai client thấy ba SKU đã đo ở phòng và trong trận; các ô, ID, cấp, cảm xúc và Pet có giới hạn riêng.",
         p("r40-b1-room-cosmetics-106-wine"), e("r40-b1-room-cosmetics-106-wine"),
         aliases="Trang trí avatar | Trang trí nhân vật | Trang trí bom", wire="S→C:106",
         probes="@CSlotAccessoryPacket")
    # Hồ sơ r33 ghi 17/17 nhưng liệt kê 18 nhãn; Popcade B/C được trình bày chung.
    for key, display, protocol, aliases in (
        ("coloring", "Coloring", "r13-f2-coloring-zombie-and-b4-custommap-chat-wine", ""),
        ("zombie", "Zombie", "r13-f2-coloring-zombie-and-b4-custommap-chat-wine", ""),
        ("wriggle", "Wriggle", "r15-b4-custommap-tabs-and-f2-wriggle-clover-wine", ""),
        ("clover", "Clover", "r15-b4-custommap-tabs-and-f2-wriggle-clover-wine", ""),
        ("rabbit", "Rabbit", "r16-b4-lobbychat-clover148-and-f2-rabbit-superfighter-wine", ""),
        ("gumiho", "Gumiho", "r17-f2-superfighter-rescueet-gumiho-and-b4-tabs-wine", ""),
        ("rescueet", "RescueET", "r17-f2-superfighter-rescueet-gumiho-and-b4-tabs-wine", ""),
        ("hamster", "Hamster", "r18-f2-rescueet-hamster-snowy-and-b4-search-wine", ""),
        ("snowy_fields", "SnowyFields", "r18-f2-rescueet-hamster-snowy-and-b4-search-wine", "SnowyFields"),
        ("superfighter", "SuperFighter", "r19-f2-superfighter-capong-cahero-and-b4-search-wine",
         "슈퍼파이터 (Super Fighter; sự kiện cũ)"),
        ("capong", "CAPong", "r19-f2-superfighter-capong-cahero-and-b4-search-wine", ""),
        ("hero_multiplayer", "CA Hero trên map nhiều người", "r19-f2-superfighter-capong-cahero-and-b4-search-wine", ""),
        ("zzolman", "Zzolman", "r20-f2-zzolman-popcade-and-f3-monpen-monturtle-wine", ""),
        ("popcade_multiplayer", "PopcadeB và PopcadeC", "r20-f2-zzolman-popcade-and-f3-monpen-monturtle-wine",
         "팝케이드 (Popcade)"),
        ("baseball", "Baseball", "r29-b2-baseball03-wine", "Baseball"),
        ("kart", "Kart", "r32-b2-kart02-and-b3-mongolem01-wine", ""),
        ("bula", "Bula", r33, ""),
    ):
        live(f"b2_{key}", display, protocol.split("-", 1)[0] + " / B2",
             "Chỉ ghi nhận map và luồng nhiều người đã được báo cáo cho họ này.",
             p(protocol), p(r33), e(r33), aliases=aliases)
    live("coop_loss", "Co-op PvE toàn đội thua", "r35h / MonGolem01",
         "Phủ bắt đầu, quái gây sát thương, toàn đội chết, kết quả và trở về phòng.",
         p("r35-b3-coop-pve-full-lifecycle-result175-wine"), e("r35-b3-coop-pve-full-lifecycle-result175-wine"),
         aliases="몬스터모드 (monster) | Monster", wire="S→C:170 S→C:175 S→C:180 S→C:110")
    live("coop_boss_win", "Co-op hạ boss MonWarsBBR", "r42c / MonWarsBBR",
         "Boss biến mất, cả hai client thấy PERFECT!! rồi trở lại phòng; không suy chuỗi nhiều màn.",
         p("r42-b3-pve-boss-victory-175-wine"), e("r42-b3-pve-boss-victory-175-wine"),
         wire="S→C:204 C→S:129 S→C:205 S→C:175 S→C:180 S→C:110")
    live("lobby69", "Danh sách phòng thường cập nhật động", "r39a/r41b / B4",
         "Phủ dữ liệu danh sách phòng thường, không suy hợp đồng của các kênh khác.",
         p("r37-b4-lobby69-and-custommap-004e4290-wine"), e("r41-b4-live-two-way-whisper-22-25-wine"),
         wire="S→C:69")
    live("whisper", "Chat sảnh, phòng và thì thầm hai chiều", "r41b / B4",
         "Hai client thấy tin thì thầm gửi và nhận; không suy dịch vụ bạn bè hoặc CHOCO 763.",
         p("r41-b4-live-two-way-whisper-22-25-wine"), e("r41-b4-live-two-way-whisper-22-25-wine"),
         aliases="Chat", wire="C→S:22 S→C:25 S→C:28")
    live("choco_event", "Client tiêu thụ thông báo CHOCO", "r34d/r41b / B4",
         "Xác nhận consumer S→C 730 trong hồ sơ; định tuyến xã hội đầy đủ ở C4.",
         p("r34-b4-choco730-f6553-and-b3-pve-wine"), e("r34-b4-choco730-f6553-and-b3-pve-wine"),
         wire="S→C:730", anchors="0x98A4E0")
    live("lucky_event_notice", "Thông báo LuckyEvent", "r34d/r41b / B4",
         "Chỉ thông báo bắt đầu/kết thúc; không chứng minh nhận thưởng hoặc LuckyCard.",
         p("r34-b4-choco730-f6553-and-b3-pve-wine"), e("r34-b4-choco730-f6553-and-b3-pve-wine"),
         wire="S→C:553", anchors="0xE69D80")
    live("custom_map_tabs", "Mở tab và đọc phản hồi CustomMap", "r14/r15/r41b / B4",
         "Đã thấy phản hồi 666 trên client; tạo, lưu, tải và chơi nằm ở C5.",
         p("r14-b4-custommap666-chat-and-f2-mode6-36-wine"), e("r14-wine-probe"),
         p("r41-b4-live-two-way-whisper-22-25-wine"), wire="S→C:666", anchors="0x5A3BF0")

    active("C1", "pet_projection", "Chiếu Pet ở phòng và khi bắt đầu trận",
           "Nối PetTable với hồ sơ sở hữu và blob theo slot; đo tạo, đổi, gỡ trên hai client. Nhánh 428 ở trận rỗng sau cập nhật kho, chưa chứng minh đổi hình giữa trận.",
           p("f4-mypage-equip-519-and-pet-428-re"), p("f4-cosmetics-visual-projection-re"), t("pet-table"),
           modules=pet, anchors="0xAE3360 0xD60B50 0xDC7F30 0x1405920 0x1407460",
           wire="S→C:106 S→C:428 S→C:121", probes="@CUserPetMan @CPetOwnerPlayer", aliases="Pet")
    active("C1", "pet_care", "Nuôi, cho ăn, nâng cấp, niêm phong và Pet đôi",
           "Lần từng nút tới writer và xác định tiêu hao, điểm thân mật, cấp, Pet đôi và dữ liệu sau đăng nhập lại.",
           f6, f4, t("pet-table"), t("pet-random-table"), modules=pet,
           probes="@CPetWnd @CInventoryWndStrategyPetWnd !Pet_Uprade3_NoItem",
           aliases="Chăm sóc pet (애정도, 봉인, 듀얼펫)")
    active("C1", "gift", "Tặng và nhận quà (선물)",
           "Nối hai modal với giao dịch cục bộ có quyền sở hữu, biên nhận và chống phát lại; đo cả bên gửi và bên nhận.",
           p("f4-shop-buy-535-and-gift-wire-re"), f4, modules=equip,
           anchors="0x1038870 0x103C960 0x103D65B", probes="@CShopPresentDlg @CPresentReceiveDlg",
           aliases="Tặng quà và phiếu (선물하기, 쿠폰)")
    active("C1", "coupon", "Đổi phiếu cục bộ (쿠폰)",
           "Ba opcode là consumer cửa hàng; cần tìm request và kết quả đổi nhận một lần. Không gọi dịch vụ Nexon.",
           p("f4-inventory-cosmetics"), f4, modules=equip,
           anchors="0x1074130 0x1075900 0x107E660", wire="S→C:236 S→C:237 S→C:345",
           probes="@CShopCouponPresentDlg !CantUseCoupon")
    active("C1", "synthesis", "Hợp thành, cường hóa và dừng hạn (합성, 강화)",
           "Tách tổng hợp khỏi nâng cấp và dừng hạn; tìm công thức, vật tư, quyền sở hữu, request, lỗi và giao dịch nguyên tử.",
           f4, f6, modules=equip, probes="@CMagicMarketSynthesisWnd !MagicMarket/Bt_Synthesis @CRPGSkillUpgradeItem",
           aliases="Cường hóa và nâng cấp (강화) | Hợp thành và dừng thời gian (합성, 타임스톱)")
    active("C1", "collection", "Bộ sưu tập vật phẩm (컬렉션)",
           "Xác định điều kiện tính bộ, tiến độ và nhận thưởng; không suy từ việc đeo một món.",
           e("f4-ida-clusters"), d("f4-cosmetics-projection-spec"), modules=equip,
           anchors="0x172C618 0x927E20", probes="@CCAItemCollectionDlg @CCAItemCollectionMgr",
           aliases="Bộ sưu tập item")
    active("C1", "titles", "Danh hiệu (칭호)",
           "Xác định bảng điều kiện, cập nhật, thao tác gắn/tháo và hình chiếu cho peer.",
           d("f4-progression-rewards-catalog"), modules=equip,
           probes="@CTitleWnd @CTitleMissionView @CUserTitleUpdateNotifier", aliases="Danh hiệu (칭호)")
    active("C1", "cosmetics_extra", "Trang trí cấp, ID và cảm xúc",
           "Nối enum phụ kiện và quyền sở hữu; đo equip, tháo, hiển thị peer và kích hoạt cảm xúc.",
           p("f4-cosmetics-visual-projection-re"), e("f4-bc-spec-summary"), modules=equip,
           anchors="0xD2DAA0 0x1276D80", probes="@CGradeIconDrawer @CSlotViewerStrategyEmotion",
           aliases="Trang trí cấp | Cảm xúc / Emoticon | Trang trí ID")
    active("C1", "power_up", "Bộ tăng sức mạnh (파워업 키트)",
           "418 xác nhận UI kết quả; đo chọn, tháo và giới hạn chỉ số lúc Start với 0, 1 và 2 bộ.",
           f4, p("f6-event-trigger-and-reward-wire-re"), modules="wire:kr00967/f6_events service:f4_security_kits service:rules",
           anchors="0xD6AF22 0xD847C0", wire="S→C:418", probes="!PowerUpKitFail",
           aliases="Bộ tăng sức mạnh (파워업 키트)")
    pending("C1", "premium_ticket", "Vé ưu đãi (지존권)",
            "Chưa nối nhãn với nút và quyền chọn map. Đo vòng đời vé, giới hạn map và chốt thưởng trước khi mở.",
            f4, modules="service:f4_security_kits service:rules",
            aliases="Vé ưu đãi (지존권, EXP +50%, VÀNG x2)")
    active("C1", "secondary_password", "Mật khẩu cấp 2 và khóa túi",
           "Tách các case ItemLock khỏi xác thực cấp 2; giữ quyền theo phiên, giới hạn số lần thử và loại bỏ nội dung bí mật khỏi log.",
           f4, p("f4-inventory-cosmetics"), modules="wire:kr00967/inventory service:f4_security_kits",
           anchors="0xD6AC9C 0xD6ABF3 0xD6AC05", wire="S→C:245 S→C:377 S→C:378",
           probes="@CSecondaryPwdCreateDlg @CSecondaryPwdInputDlg @CItemLockPassCheckDlg",
           aliases="Mật khẩu cấp 2 (2차 비밀번호)")
    pending("C1", "erasers", "Xóa thành tích và làm lại Ladder",
            "Chưa có cạnh UI tới request; xác định phạm vi reset, biên nhận, giới hạn và dữ liệu xếp hạng được giữ.",
            d("f4-progression-rewards-catalog"), modules=equip,
            aliases="Xóa thành tích (전적 지우개, 래더 재도전권)")
    active("C1", "vault", "Két Lucci và giới hạn số dư",
           "Dấu lỗi két nằm ở nhánh chợ người chơi; cần tách khỏi wallet và đo gửi/rút, trần số dư và lỗi phát lại.",
           d("f4-progression-rewards-catalog"), p("f4-web-shop-backend"), modules=equip,
           probes="!UMErrFullLucciBank", aliases="Két VÀNG và giới hạn VÀNG (루찌 금고)")
    active("C1", "level_rewards", "Quà lên cấp và rương lên cấp",
           "Tách quà khỏi projection chỉ số; đo mở rương, điều kiện kho và khóa cấp trùng.",
           d("f4-progression-rewards-catalog"), p("f6-event-trigger-and-reward-wire-re"), modules=equip,
           anchors="0xD847C0 0xD852C0", wire="S→C:418 S→C:419", probes="!PurchaseItemBagByLevelUpTreasure",
           aliases="Quà lên cấp và rương lên cấp (레벨업 보물상자)")
    active("C1", "player_market", "Chợ người chơi và luồng cửa hàng nhúng",
           "Stage chợ có gate riêng. Xác định điều kiện vào, danh mục và giao dịch cục bộ; web shop thử không chứng minh mọi màn Dwarf/libcef.",
           p("f4-web-shop-backend"), modules="wire:kr00967/f4_shop_mypage service:web_shop service:accounts/economy",
           anchors="0x125D857 0x111AA20", probes="@CUserMarketStage",
           aliases="Web nhúng: Dwarf/libcef")

    active("C2", "random_map", "Chọn map ngẫu nhiên",
           "Tìm writer cho nhóm Random và seed/phạm vi khi bắt đầu; đo map được chọn và chiếu đúng map cho khách.",
           p("room-membership"), f2static, modules=room, anchors="0xE04CB0 0xE04DD0",
           probes="!LastSelectedDynamicMapRandomGroup")
    active("C2", "no_item", "Phòng không vật phẩm và các preset (노템전, 노샵, 기샵)",
           "Tách cờ phòng, hạn chế mua/mang/dùng/nhặt và cấu hình kênh. Nhãn NoItem của Hidden Catch không xác định cờ PvP.",
           f2, p("f2-f3-create-room-mode-wire-re"), modules=room,
           probes="!NoItem !HC_PrepareStage_NoItem", aliases="Luật phòng (노템전, 노샵, 기샵)")
    active("C2", "room_slots", "Đóng và mở ô",
           "Đo UI và trạng thái ô trên cả hai client, quyền chủ và các ô có người; 107 xóa người, không phải đóng ô.",
           p("room-membership"), f2, modules=room, wire="S→C:107",
           probes="!AIBattleCannotCloseSlot !AIBattleCannotOpenSlot")
    active("C2", "kick", "Đuổi và bỏ phiếu đuổi người chơi",
           "Nối nút đuổi với quyền chủ; tách hệ bỏ phiếu, thời hạn, ngưỡng và miễn đuổi. Chưa gán opcode vote.",
           p("room-membership"), f2, modules=room, probes="!BannedByLeader !ITE_VOTINGSYSTEM_VOTETOOLTIP00",
           aliases="Bỏ phiếu đuổi khỏi phòng (강퇴투표)")
    active("C2", "chief", "Chuyển chủ phòng và quyền siêu chủ",
           "Đã thấy tự chuyển khi chủ rời; tìm request khi chủ chủ động nhường, đồng bộ badge và xác thực quyền.",
           p("room-membership"), f2, modules=room, wire="S→C:110", anchors="0xDC6700",
           probes="!SuperChiefCanStart", aliases="Siêu chủ phòng (슈퍼방장)")
    active("C2", "room_password", "Mật khẩu phòng",
           "Đo tạo, đổi, xóa và vào phòng đúng/sai mật khẩu; phân biệt lỗi room ID cũ và tránh ghi bí mật.",
           p("room-membership"), p("f2-f3-create-room-mode-wire-re"), modules=room,
           probes="!Lobby/Dlg_LB-RoomPw")
    active("C2", "ffa", "Free 1v7 và nhiều phe",
           "Ca M4 âm ở bước khởi động. Đối chiếu roster, mã đội và điều kiện Start trên client trước khi thử lại; chốt thắng cá nhân.",
           p("multiplayer-team"), modes, modules=room, anchors="0x1389D10 0x1389D50",
           wire="C→S:97 S→C:110", aliases="Free 1v7")
    active("C2", "channels", "Kênh theo loại, Ladder và ghép trận",
           "Tách yêu cầu vào kênh, ghép đối thủ, preset, map thưởng và chốt điểm; không tái dùng kết quả đấu thường.",
           f2static, f2, d("f2-mode-catalog"), modules="service:lobby service:rules wire:kr00967/f2_modes",
           probes="@PWeeklyLadderUserInfoResult @CSelectServerStage",
           aliases="래더 (Ladder) | Ladder | Kênh theo loại (채널) | Ghép trận UXMatching")
    active("C2", "pvp_special", "Các mode thi đấu ngoài lát cắt B2",
           "Đối chiếu selector và mode component cho hồi sinh, nhím, bắt thủ lĩnh, bom giờ, ném tuyết, đấu rối và trận lớn. Cần điều kiện mở và ván đủ luật từng mode.",
           f2static, modes, f2, modules="wire:kr00967/f2_modes service:f2_mode_evaluators service:room_modes",
           anchors="0xC6C080 0xE67470", wire="S→C:185", probes="@CBigBattleRankingWnd @CConfusedFightRankingDlg",
           aliases="부활대전 (hồi sinh) | 고슴도치 (nhím) | 대장잡기 (bắt thủ lĩnh) | 시한폭탄 (bom hẹn giờ) | 눈싸움 (đấu ném tuyết; sự kiện cũ) | BigBattle | ConfusedFight | SnowyChamp")
    pending("C2", "tournament", "Giải đấu, phòng ưu tiên, đấu loạn 12 người và hạng mùa 1:1",
            "Tên và luật dự kiến đến từ catalog; cần chứng minh đường vào từng mục. BigBattle và CAJJang chưa đủ để gán lượt 12P hoặc 1:1.",
            f2, modules=room, aliases="Giải đấu (토너먼트) | Phòng ưu tiên (슈프림, 앞방 잡기) | Đấu loạn 12 người (대난투) | Xếp hạng 1:1 theo mùa (크아짱)")

    active("C3", "solo", "Chơi một mình và bắt đầu phòng 1P",
           "So màn chọn Solo với phòng PvE một người; xác định cổng 104, slot/spawn 121, chuyển stage và kết quả khi không có peer.",
           p("f2-f3-coop-room-start-gate-re"), p("f3-pve-start121-and-spawn-re"), modules=pve + " service:rules",
           anchors="0xDCAD80 0xDC7F30", wire="C→S:104 S→C:121",
           aliases="혼자놀기 (chơi một mình)")
    active("C3", "ai_battle", "AIBattle, độ khó theo sao và điểm mở nhân vật",
           "So hai độ khó trên cùng map, gắn selector 16/32 với AI, đo chuyển cấp và lưu điểm/mở nhân vật sau đăng nhập lại.",
           f3, f2static, modes, modules=pve, anchors="0xC6C080 0xEEF020",
           probes="@CAIBattleComponent @CPrepareStrategyAIBattle @CAIBattleSeason2LevelUpDlg",
           aliases="협공배틀 (đánh phối hợp) | AIBattle | Nhiệm vụ chơi với máy | Nhân vật ẩn mở bằng điểm (협공배틀 포인트, 로두마니)")
    active("C3", "tutorial", "Hướng dẫn tân thủ (Tutorial)",
           "Tìm cửa vào từ sảnh, điều kiện hoàn thành và bước trở lại sảnh; thử với hồ sơ mới mà không ép gửi Start.",
           f3, modes, modules=pve, anchors="0xEEF020", probes="@CTutorialComponent @CTutorialDlg",
           aliases="Hướng dẫn")
    active("C3", "stage_clear", "StageClear nhiều màn và màn thưởng",
           "Xác nhận chủ thể phát trigger, dữ liệu màn kế và reset/resume, rồi đi đủ nhiều màn tới kết quả cuối.",
           modes, p("f3-pve-monster-table-and-stage-progression-re"), t("stage-clear-event-npc"),
           modules=pve, anchors="0xF1AD20 0xF16BC0 0xEBA2D0", wire="S→C:121 S→C:175 S→C:180",
           probes="@CStageClearComponent @CMapScriptStageClear", aliases="Màn thưởng")
    active("C3", "ca_hero", "CA Hero: HP, kỹ năng, trang bị, thuốc và nhiệm vụ",
           "Tách tải map nhiều người B2 khỏi RPG: đo tăng/giảm HP, dùng thuốc, đổi trang bị, kỹ năng và ghi nhiệm vụ.",
           f3, modes, t("skill-tables"), modules=pve + " service:accounts/economy",
           anchors="0xEEF020", probes="@CRPGComponent @CRPGSkillUpgradeItem",
           aliases="크아 히어로 (CA Hero) | CAHero | RPG")
    active("C3", "monster_s2", "Monster mùa 2 và các biến thể boss",
           "Nối selector 22 với họ MonS2, đợt quái, AI, sát thương và thưởng; chưa đồng nhất MonWars event hay IamBoss với co-op B3.",
           f3, modes, t("mon-action"), modules=pve + " wire:kr00967/f3_monaction service:f3_monaction_relay",
           anchors="0x10087B0 0xEEF020", probes="@CMonSeason2Component @CIamBossComponent",
           aliases="Monster mùa 2 | IamBoss")
    active("C3", "popcade_solo", "PopcadeA một vị trí xuất phát",
           "Ca nhiều người bị từ chối. Tìm Start 1P hợp lệ; đo spawn, mục tiêu và về phòng, giữ riêng PopcadeB/C.",
           p(r33), modes, d("f2-f3-tile-grid-census"), modules=pve + " service:rules",
           anchors="0xFD5A20", probes="@CZzolmanComponent")
    active("C3", "hidden_catch", "Hidden Catch thường, thi đấu và một người",
           "Đo tạo phòng, điểm chọn đúng/sai, thứ tự màn máy xu và đường tiếp tục; không suy số màn từ số asset.",
           f3, f2static, modules=pve, anchors="0xC6C080",
           probes="@CHiddenCatchNormalComponent @CHiddenCatchCompetitionComponent @CHiddenCatchSingleComponent",
           aliases="히든 캐치 (Hidden Catch) | Hidden Catch")
    active("C3", "escape_scripts", "GolemRun, EscapeMaze và map script đặc thù",
           "Đo chìa/cửa, đá rơi, laser, sửa robot, bắt đuôi và đích qua màn. Tách quyền client, host và server theo trigger.",
           f3, p("f1e-dynamic-scripts"), modules=pve + " service:map_profile",
           anchors="0x6513B0 0xF16BC0 0x6ABA20 0x62A100", probes="@CMapScriptEscapeMaze @CMapScriptStageClear",
           aliases="Antarctic | IamWriggle | Airplane")
    pending("C3", "sandbox_client", "Nhãn Sandbox của client gốc",
            "Chưa nối với một mục chọn mode của build. Không suy Sandbox của client từ tùy chọn O1 của server.",
            d("f3-pve-catalog"), f3, modules=pve, aliases="SandBox")

    active("C4", "friends", "Bạn bè và trạng thái online",
           "Đo danh sách, lời mời, chấp nhận/xóa và online/offline của hai profile; 0x4003 là ID nội bộ Messenger.",
           plaza, b4, modules=social, anchors="0xA52120 0xA521D0 0xA529A0",
           aliases="Bạn bè / Messenger")
    active("C4", "notes", "Thư (쪽지)",
           "Tách hộp thư, gửi, đã đọc/xóa và giới hạn; 0x6002 là ID nội bộ, chưa xác nhận opcode ngoài.",
           plaza, f5, modules=social, anchors="0xA56040", aliases="Thư (쪽지)")
    active("C4", "guild", "Bang hội (길드): lập, vào, thành viên, chat, thông báo và huy hiệu",
           "Nối tạo bang, role, mời, danh sách, chat, huy hiệu và bang kín; không dùng hệ ID Messenger làm opcode ngoài.",
           f2static, b4, f5, modules=social + " " + choco,
           anchors="0xD769D0 0xD76DA0 0x4D6040 0xA57FD0 0x10D00F0",
           wire="S→C:467 S→C:474 S→C:478 C→S:633 C→S:614 C→S:763",
           probes="@CMakeGuildDlg @CGuildUserListWnd @CGuildMarkEditorDlg", aliases="Bang hội | Huy hiệu và bang kín (길드 마크, 비공개 길드)")
    active("C4", "plaza", "Quảng trường (광장): vào, xuất hiện, di chuyển, chat và rời",
           "Tên RTTI là CLobbySquareStage và CSquareStage. Đo join/leave, vị trí, chat, phụ kiện và Pet với hai client; không gán ý nghĩa chỉ từ trường đọc.",
           plaza, b4, f5, modules=social + " service:lobby",
           anchors="0x82A530 0x82DA60 0x8308B0 0x82F6F0 0x83CAD0 0x834060",
           wire="S→C:496 S→C:503 S→C:643 S→C:644 C→S:647 C→S:648 C→S:654",
           probes="@CLobbySquareStage @CSquareStage", aliases="Quảng trường (광장)")
    active("C4", "couple", "Cặp đôi (커플)",
           "Đo gửi/đồng ý/từ chối, tháo cặp, lưu trạng thái và chiếu nhẫn; không suy hướng của mọi subtype từ RTTI.",
           f2static, f5, modules=social, anchors="0x128D3C0 0xD88830 0x583530",
           wire="S→C:257 S→C:640 C→S:670", probes="@CCoupleManager", aliases="Couple")
    active("C4", "speaker", "Loa phóng thanh (확성기)",
           "Writer CHOCO có giới hạn 1–3 mục; cần UI cụ thể, xác thực, giới hạn tốc độ và quyền phát toàn kênh.",
           b4, plaza, modules=choco, anchors="0x4D61E0 0x4D62D0", wire="C→S:763")
    active("C4", "ranking", "Bảng xếp hạng (Ranking, CAJJang)",
           "Tìm request và trang dữ liệu, lọc mùa và cập nhật điểm; không coi RTTI của bảng Fishing/BigBattle là Ranking chung.",
           d("f5-social-catalog"), f2static, modules=social, probes="@CBigBattleRankingWnd @CConfusedFightRankingDlg",
           aliases="Xếp hạng CAJJang")
    active("C4", "trade_chat", "Phòng chat trao đổi và giao dịch giữa người chơi",
           "Xác định cổng vào CExchangeStage, hai bên xác nhận và hủy trước commit; tách giao dịch khỏi chat.",
           f5, p("f4-web-shop-backend"), modules=social + " service:accounts/economy",
           anchors="0x125D7E1 0x10DF8A0", probes="@CExchangeStage", aliases="Exchange | Phòng chat trao đổi (교환채팅방)")
    active("C4", "team_chat", "Định tuyến chat đội và CHOCO 763",
           "Nối nút, identity, cờ kênh, khung chat và quyền đọc đúng đội; 730 quan sát riêng ở B4.",
           b4, plaza, modules=choco, anchors="0xD58760 0x98A4E0 0x4D6670",
           wire="S→C:730 C→S:259 C→S:763", probes="@CChattingStage")

    active("C5", "event_trigger", "Lịch sự kiện và nhận thưởng trong trận",
           "Nối config theo mùa với entity và 321/174; đo điều kiện nhận và ghi thưởng một lần. 553 chỉ thông báo; 419 là consumer riêng.",
           b4, p("f6-event-trigger-and-reward-wire-re"), f6, modules=events,
           anchors="0xE6AA90 0xE6AC00 0xD852C0", wire="S→C:321 C→S:174 S→C:419",
           aliases="Sự kiện theo tiền tố Event")
    active("C5", "ca_pass", "CAPass và cửa hàng điểm",
           "Có cửa sổ, tài nguyên nút và dấu hàm nhận config/dữ liệu. Cần nối từ sảnh tới dispatcher, tiến độ, đổi điểm và mốc quà.",
           d("f6-events-catalog"), f6, b4, modules=events,
           probes="@CCAPassWnd @CCAPassMgr !CAPass/CAPassQuestBtn !CCAPassMgr::__OnUpdateCAPassConfig !CCAPassMgr::__OnUpdateCAPassUserData",
           aliases="CAPass")
    active("C5", "magic_market", "MagicMarket: chế tạo, phân giải và hợp thành theo mùa",
           "Có cửa sổ, nút và dấu hàm cập nhật menu; chưa biết request/công thức. Tách khỏi chợ sách phép và giao dịch túi C1.",
           d("f6-events-catalog"), f6, b4, modules=events + " service:accounts/economy",
           probes="@CMagicMarketDlg @CMagicMarketProductionWnd !GlobalUI/BtMagicMarket !CMagicMarketService::__OnUpdateSynthesisExceptList",
           aliases="MagicMarket")
    active("C5", "spell_market", "Chợ sách phép (마법거래소)",
           "Stage riêng có điều kiện vào. Đo đăng bán, mua, thu hồi và chốt giá; không gán opcode từ MagicMarket.",
           p("f4-web-shop-backend"), f6, modules=events + " service:accounts/economy",
           anchors="0x125D943 0x11543A0", probes="@CMagicBookMarketStage", aliases="Chợ sách phép (마법거래소)")
    active("C5", "lucky_card", "LuckyCard (뽀끼뽀끼) và đổi đậu may mắn",
           "Phân biệt nhánh thường/SF, chọn thẻ, quyết toán và đổi đậu. Chưa nối 553 với luồng này.",
           f6, d("f6-events-catalog"), modules=events,
           probes="@CLuckyCardITE @CLuckyCardSF !LuckyCard_SelectCard !LuckyCard_RewardStarLuckyBean",
           aliases="LuckyCard | Bốc thăm và đậu may mắn (뽀끼뽀끼, 럭키빈)")
    pending("C5", "attendance", "Điểm danh và quà quay lại",
            "Có tên tài nguyên và kiểu thông báo Messenger; chưa xác nhận cửa vào, lịch theo ngày và biên nhận.",
            f6, modules=events, probes="@CNMAttendanceEventEvent !OpenErrAttendanceKing",
            aliases="Điểm danh và quà quay lại (출석, 귀환 스탬프)")
    active("C5", "daily_quests", "Nhiệm vụ ngày và nhiệm vụ sự kiện",
           "Nối popup/danh sách với tiến độ từ kết quả đã chốt, điều kiện chuyển ngày và nút nhận thưởng.",
           f6, d("f6-events-catalog"), modules=events, probes="@CDailyMissionDlg @CDailyMissionMgr",
           aliases="Nhiệm vụ")
    pending("C5", "bingo", "Bingo và câu đố",
            "Mới thấy tài nguyên dialog thưởng Bingo. Tìm code mở từng trò, trạng thái bảng và gói nhận thưởng.",
            f6, modules=events, probes="!Dialog/DlgBinGoRewardPopup ~Bingo",
            aliases="Mini-game sự kiện (빙고, 주사위, 퀴즈)")
    pending("C5", "dice", "Xúc xắc",
            "Dấu asset xúc xắc chưa chứng minh trò được đăng ký. Tìm nút gieo, ID lượt và ACK tiến bước.",
            f6, modules=events, probes="!Quest/Marble_dice.bmp")
    active("C5", "fishing", "Câu cá và đổi cá",
           "Có các hộp thoại câu, xếp hạng và cửa hàng; cần nối thả/thu, đổi, quyền theo khu và chống nhận lặp.",
           f6, plaza, modules=events, probes="@CFishingClientManager @CFishingShopDialog @CFishingCatchBoxDialog",
           aliases="Câu cá")
    active("C5", "take_care", "Sự kiện TakeCareOfEvent",
           "Nối widget giữa sảnh/phòng, bộ đếm, nút nhận và thay đổi kho; giữ riêng chăm Pet thường.",
           f6, d("f6-events-catalog"), modules=events,
           probes="@CTakeCareOfEventWidgetForLobbyStage @CTakeCareOfEventDlgForConfirmRewardItem",
           aliases="Sự kiện TakeCareOfEvent")
    active("C5", "seasonal_dialogs", "DIYBomb, DTT, Partners và MonWars",
           "Có lớp hộp thoại hoặc bảng điểm từng nhánh; cần tìm gate mùa, gói xác nhận và phát thưởng riêng. Boss B3 chưa chứng minh màn MonWars.",
           f6, d("f6-events-catalog"), modules=events,
           probes="@CDIYBombDlg @CDTTDlg @CPartnersWnd @CMonWarsRankWnd", aliases="DIYBomb | DTT | Partners | MonWars")
    pending("C5", "seasonal_assets", "Các dấu hiệu mùa còn lại",
            "Kiểm riêng từng nhóm tài nguyên: nút, đường mở, nguồn tiến độ và quyền nhận. Chưa suy còn hoạt động từ tên pack.",
            f6, d("f6-events-catalog"), modules=events,
            probes="!GrowSprout/MP_Icon_Sprout !LineFriends/DTT_LineFriends_Logo !HoneyButterChip/HoneyButterBonusGamePopUp !etc/MineExplore_mm !RetroWriggle/Y2KWriggleResultBack !SelectionBox/DlgChoiceBox_CheckBox",
            aliases="HoneyButterChip | MineExplore | GrowSprout | LineFriends | RetroWriggle | SelectionBox | Các kiểu bốc thăm (알쏭달쏭 쾅쾅, 마법구슬, 선물상자)")
    active("C5", "custom_map", "CustomMap: sửa, lưu, tải lên, tìm, tải xuống và chơi",
           "Đã có envelope và subtype. Nối editor với lưu bền, quyền sửa/xóa, hash, đồng bộ khách, kiểm palette/lưới và trọn ván.",
           b4, p("f7-custommap-268-666-envelope-and-subtypes-re"), p("f7-custommap-room-load-and-sync-re"),
           d("f7-custom-map-spec"), t("custom-maps"), t("custom-tile-list"), t("custom-tile-index-list"),
           modules=custom, anchors="0x98C340 0x5A3BF0 0x5B11D0 0xD72FD0",
           wire="C→S:268 S→C:666 S→C:273", probes="@CCustomMapStage @CCustomMapUpload !Slot_Btn_MakeMap",
           aliases="CustomMap")

    for key, name, marker in (("tetris", "Tetris", "Tetris"), ("bz", "Bz", "Bz"),
                              ("digipang", "Digipang", "Digipang")):
        excluded(key, name, "historical_unproven",
                 "Không có đường stage/opcode được gán trong phạm vi đã kiểm. Kết quả tìm tên có giới hạn; không xác định được ngày Nexon gỡ. Không đăng ký route.",
                 d("f2-mode-catalog"), f2static, probes="~" + marker)
    excluded("nexon_cafe", CAFE, "excluded_policy",
             "PE vẫn có lớp quản lý và hiệu ứng ưu đãi. Từ chối cả khóa cấu hình đã tắt; không đăng ký opcode hoặc cấp thưởng.",
             d("f6-events-policy"), f6, probes="@CPCRoomMgr @CGOPCRoomLucciBonusEffect",
             modules="service:f6_policy", aliases=CAFE)
    excluded("nexon_billing", "Thanh toán Nexon và đổi phiếu từ xa", "excluded_policy",
             "PE còn các lớp giao diện Cash; không gọi, chuyển tiếp hoặc giả lập thanh toán, hóa đơn, dịch vụ đổi phiếu và nạp tiền thật.",
             f4, p("f4-shop-buy-535-and-gift-wire-re"), probes="@CCashInventoryDlg @CCashExchangeChinaDlg")
    excluded("nexon_identity", "Đăng nhập và xác minh danh tính qua Nexon", "excluded_policy",
             "Không kết nối NGM/Messenger hoặc xác minh tài khoản qua Nexon. Chỉ cho định danh và liên lạc cục bộ đã nghiệm thu.",
             p("auth-session"), f2static, probes="@CNMGetGameFriendTitleFunc @CSecondaryPwdWebAuthDlg")

    return rows


def module_path(key):
    crate, name = key.split(":", 1)
    return f"rust/crates/kr-{crate}/src/{name}.rs"


def catalog_name(value):
    return value.replace(CAFE_TOKEN, CAFE)


def classification_index(root, features):
    """Yêu cầu ánh xạ tường minh cho mọi Mode/Hệ thống từ hai nguồn."""
    owners = {}
    for feature in features:
        for name in feature.pop("catalog_names"):
            if name in owners:
                raise ValueError(f"Mục xếp loại có hai chủ: {name}.")
            owners[name] = feature["id"]
    inventory = {}
    counts = Counter()
    for row in json.loads((root / CATALOG).read_text(encoding="utf-8"))["rows"]:
        kind, name = row["kind"], catalog_name(row["name"])
        counts[kind] += 1
        if kind in {"mode", "system"}:
            key = (kind, name)
            if key in inventory:
                raise ValueError(f"Mục xếp loại JSON bị trùng: {key}.")
            inventory[key] = {"json": True, "markdown": False}
    kind = None
    for line in (root / CLASSIFICATION).read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            kind = {"## Mode": "mode", "## Hệ thống": "system"}.get(line)
        elif kind and line.startswith("| ") and not line.startswith("| Nội dung "):
            name = catalog_name(line.split("|")[1].strip())
            inventory.setdefault((kind, name), {"json": False, "markdown": False})["markdown"] = True
    known_names = {name for _, name in inventory}
    if known_names != owners.keys():
        raise ValueError(
            f"Thiếu ánh xạ xếp loại: {sorted(known_names - owners.keys())}; "
            f"mục ánh xạ cũ: {sorted(owners.keys() - known_names)}."
        )
    for item in features:
        item["catalog"] = [
            {"kind": kind, "name": name, **flags}
            for (kind, name), flags in sorted(inventory.items()) if owners[name] == item["id"]
        ]
    return dict(sorted(counts.items()))


def digest_object(value):
    return sha((json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode())


def verify_snapshot(snapshot, features):
    if snapshot["sha256"] != PE_SHA256 or snapshot["image_base"] != va(IMAGE_BASE):
        raise ValueError("Snapshot không đúng baseline PE.")
    if snapshot["stage_trampoline"] != {
        "site_va": "0x125D29A", "target_va": "0x205DA52", "target_has_file_bytes": False,
    }:
        raise ValueError("Trampoline stage không khớp baseline.")
    tables = snapshot["tables"]
    if len(tables) != len(TABLES):
        raise ValueError("Thiếu bảng stage hoặc bảng opcode.")
    for table, (name, dispatcher, jump, first, count, default) in zip(tables, TABLES):
        expected = (name, va(dispatcher), va(jump), first, first + count - 1, va(default))
        actual = tuple(table[k] for k in ("table", "dispatcher_va", "jump_va", "first", "last", "default_va"))
        if actual != expected:
            raise ValueError(f"Bảng {name} tại {va(jump)} không đúng phạm vi.")
        for key, target in table["cases"].items():
            if not first <= int(key) < first + count or target == va(default):
                raise ValueError(f"Case không hợp lệ: {name}/{key}.")
    if set(tables[0]["cases"]) != set(snapshot["stage_calls"]):
        raise ValueError("Có case stage chưa đối chiếu call site.")
    for stage, calls in snapshot["stage_calls"].items():
        expected = {va(site) for site in STAGE_BLOCK_CALLS[int(stage)]}
        if set(calls) != expected:
            raise ValueError(f"Thiếu call site của stage {stage}.")
    expected_stages = {name: key for key, names in STAGE_OWNERS.items() for name in names.split()}
    if {name: row["feature"] for name, row in snapshot["stages"].items()} != expected_stages:
        raise ValueError("RTTI stage thiếu ánh xạ.")
    expected_probes = {probe for row in features for probe in row["pe_probes"]}
    if snapshot["probes"].keys() != expected_probes:
        raise ValueError("Danh sách dấu PE chưa đầy đủ; hãy kiểm lại với --pe.")
    for name, probe in snapshot["probes"].items():
        for count, addresses in (("count", "vas"), ("ref_count", "ref_vas")):
            if count not in probe:
                continue
            values = probe[addresses]
            if (len(values) != min(16, probe[count]) or len(set(values)) != len(values)
                    or any(not re.fullmatch(r"0x[0-9A-F]+", value) for value in values)):
                raise ValueError(f"Bằng chứng PE không đúng số lượng hoặc VA cho {catalog_name(name)}.")
    # Các case làm đối chứng đồng thời với tài liệu protocol; không suy diễn từ số case Hex-Rays.
    for family, selector, target in (
        ("game", 185, "0xE5D765"), ("game", 321, "0xE5D9AE"), ("game", 553, "0xE5D99C"),
        ("base", 418, "0xD6AF22"), ("base", 419, "0xD6AF34"),
        ("prepare", 121, "0xDC5366"), ("custom_map", 31, None), ("plaza", 496, "0x82A612"),
    ):
        candidates = [t for t in tables if t["table"] == family and t["first"] <= selector <= t["last"]]
        if len(candidates) != 1 or candidates[0]["cases"].get(str(selector)) != target:
            raise ValueError(f"Case đối chứng không khớp: {family}/{selector}.")
    expected_direct = [(name, va(dispatcher), va(address), opcode)
                       for name, dispatcher, address, opcode in DIRECT_CASES]
    actual_direct = [tuple(row[k] for k in ("table", "dispatcher_va", "compare_va", "opcode"))
                     for row in snapshot["direct_cases"]]
    if actual_direct != expected_direct:
        raise ValueError("Thiếu đối chiếu các nhánh so sánh trực tiếp.")


def build(root, snapshot):
    features = feature_rows()
    ids = {row["id"] for row in features}
    if len(ids) != len(features) or not set(STAGE_OWNERS) <= ids:
        raise ValueError("ID tính năng bị trùng hoặc thiếu ánh xạ stage.")
    counts = classification_index(root, features)
    verify_snapshot(snapshot, features)
    input_paths = {CLASSIFICATION, CATALOG}
    for row in features:
        bucket, phase = row["classification"], row["phase"]
        if bucket == LIVE and (not row["runtime_locator"] or phase):
            raise ValueError(f"Mục nghiệm thu thiếu ca đo: {row['id']}.")
        if bucket == ACTIVE and (phase not in PHASES or not row["modules"]):
            raise ValueError(f"Mục pha C thiếu pha hoặc mô-đun: {row['id']}.")
        if bucket == EXCLUDED and phase:
            raise ValueError(f"Mục chưa mở không được gán pha triển khai: {row['id']}.")
        if not row["sources"]:
            raise ValueError(f"Thiếu nguồn cho {row['id']}.")
        if bucket == ACTIVE and row["pe_probes"] and not any(
            snapshot["probes"][probe]["count"] for probe in row["pe_probes"]
        ):
            raise ValueError(f"Không tìm thấy dấu PE nào cho {row['id']}.")
        input_paths.update(row["sources"])
    values = {
        "schema": "kre.c0-full-game-feature-matrix.v1", "build": BUILD, "task": "p463",
        "source": "kr_static", "status": "candidate",
        "scope": "Kiểm kê toàn bộ mục Mode/Hệ thống trong bảng xếp loại, RTTI stage tên đơn và các bảng dispatch được chỉ định.",
        "limit": "Không đo thêm runtime. Không chứng minh mọi nút, vết gọi gián tiếp, điều kiện mùa hoặc đường chạy bên ngoài bảng được quét.",
        "review": "waived",
        "input_sha256": {path: sha((root / path).read_bytes()) for path in sorted(input_paths)},
        "catalog_row_counts": counts,
        "coverage_counts": dict(sorted(Counter(row["phase"] or row["classification"] for row in features).items())),
        "pe_scan_sha256": digest_object(snapshot),
        "pe_scan": snapshot,
        "features": features,
    }
    return values


def linked(path, label=None):
    return f"[{label or Path(path).stem}]({os.path.relpath(path, Path(REPORT).parent)})"


def render(matrix):
    scan = matrix["pe_scan"]
    rows = matrix["features"]
    counts = matrix["catalog_row_counts"]
    classified = sum(len(row["catalog"]) for row in rows)
    coverage = matrix["coverage_counts"]
    lines = [
        "# C0 — Ma trận kiểm toán toàn bộ hệ thống game KR 00967", "",
        "<!-- Sinh bằng tools/kr_c0_full_game_audit.py. -->", "",
        f"Ma trận đối chiếu **{classified}/{classified} mục Mode và Hệ thống** trong hợp của "
        f"{linked(CLASSIFICATION, 'bảng xếp loại')} và JSON nguồn, với **{len(rows)} hàng tính năng**. "
        "Đơn vị kiểm là hệ thống hoặc lát cắt hành vi. Mục tiêu 100% áp dụng cho danh mục đã đối chiếu; "
        "phép đọc tĩnh chưa xác nhận mọi nút có thể bấm, mọi điều kiện theo mùa hay tất cả hành vi của server Nexon.", "",
        f"Danh mục nguồn còn có {counts['map']} hàng họ map, {counts['item']} hàng item, "
        f"{counts['ship']} hàng phương tiện và {counts['character']} hàng nhân vật. "
        "Ma trận gộp các biến thể theo hệ thống; nghiệm thu phần khung M0–F1 được giữ theo lát cắt đã ghi. "
        "Các nội dung chỉ có trong pack không tự thành một chế độ hoặc một đường wire.", "",
        f"PE đã unpack, build `{BUILD}`, image base `{scan['image_base']}`, SHA-256 `{scan['sha256']}`. "
        f"{linked(MATRIX, 'JSON chuẩn')} giữ nguồn, ca đo, VA, opcode, ánh xạ catalog và SHA-256 từng nguồn. "
        "Tự kiểm theo miễn review của chủ dự án; lượt này chỉ đọc PE và bằng chứng đã commit.", "",
        "- `live_verified`: Có nghiệm thu Wine đã lưu; chỉ áp dụng cho luồng và phạm vi ghi ở mỗi hàng.",
        "- `active_in_00967_target_pha_c`: Có đường xử lý, UI hoặc cấu trúc điều khiển tĩnh; pha C ghi phép đo còn thiếu. "
        "Một lớp hay chuỗi có tham chiếu chưa đủ chứng minh đường chạy từ nút đến handler.",
        "- `dormant_or_excluded_in_00967`: Chặn theo policy hoặc chưa chứng minh được cửa vào. "
        "Các mục chưa chứng minh có ghi pha cần khảo sát và giữ mặc định đóng; chúng có thể được mở lại khi có bằng chứng. "
        "Không tìm thấy tên/route không xác lập năm Nexon gỡ tính năng.", "",
        f"Phân bố: **{coverage[LIVE]}** hàng đã nghiệm thu; "
        + ", ".join(f"**{coverage[phase]}** hàng {phase}" for phase in PHASES)
        + f"; **{coverage[EXCLUDED]}** hàng mặc định đóng hoặc ngoài phạm vi.", "",
        "## Đối chiếu stage và bảng nhận gói", "",
        f"Đã quét **{scan['rtti_descriptor_names']} tên RTTI dạng đơn** và ánh xạ toàn bộ "
        f"**{len(scan['stages'])} tên stage hoặc widget có hậu tố stage** trong phạm vi mẫu MSVC x86. "
        "Tên và VA ở đây là TypeDescriptor; chúng không tự chứng minh vtable, constructor hoặc đường vào.", "",
        f"Factory `0x125D190` có jump `{scan['stage_trampoline']['site_va']}` tới "
        f"`{scan['stage_trampoline']['target_va']}` "
        + ("có byte trong PE." if scan["stage_trampoline"]["target_has_file_bytes"] else "không có byte file trong ảnh unpack.")
        + " Bảng cục bộ tại `0x125D330` đọc được: 23 selector, 13 nhánh riêng và 10 selector về mặc định. "
        "Các số selector dưới đây là chỉ mục của bảng cục bộ, không suy đồng nhất với mã stage gửi qua luồng khác.", "",
        "| Selector | Case VA | Đích gọi trực tiếp đã kiểm |", "|---:|---|---|",
    ]
    for key, calls in scan["stage_calls"].items():
        text = ", ".join(f"`{site} → {target}`" for site, target in calls.items())
        lines.append(f"| {key} | `{scan['tables'][0]['cases'][key]}` | {text} |")
    lines.extend(["", "| RTTI stage | VA mô tả kiểu | Hàng tính năng |", "|---|---|---|"])
    for name, entry in scan["stages"].items():
        locations = ", ".join(f"`{address}`" for address in entry["type_descriptor_vas"])
        lines.append(f"| `{name}` | {locations} | `{entry['feature']}` |")
    lines.extend([
        "", "Các dòng sau đếm nhánh không đi thẳng vào địa chỉ mặc định trong từng bảng. "
        "Có thể còn nhánh so sánh riêng, fallback tới stage cha, stub và case có guard. "
        "Bảng 730/666 dùng chỉ mục subtype sau khi đã kiểm opcode ngoài.", "",
        "| Bảng | Jump VA | Khoảng chỉ mục | Nhánh khác mặc định |", "|---|---|---|---:|",
    ])
    for table in scan["tables"][1:]:
        lines.append(f"| `{table['table']}` | `{table['jump_va']}` | "
                     f"{table['first']}–{table['last']} | {len(table['cases'])} |")
    lines.extend(["", "Các nhánh so sánh trực tiếp đã đối chiếu:",
                  "", "| Dispatcher | Opcode | VA so sánh → case |", "|---|---:|---|"])
    for case in scan["direct_cases"]:
        lines.append(f"| `{case['table']}` | {case['opcode']} | "
                     f"`{case['compare_va']} → {case['case_va']}` |")
    lines.extend([
        "", "Các dấu PE bên dưới lấy trực tiếp từ token hoặc RTTI. Dấu tham chiếu tức thời x86 "
        "chỉ là ứng viên tham chiếu mã; không chứng minh liên kết từ nút đến dispatcher.", "",
        "Hồ sơ r33 ghi **17/17** họ nhiều người nhưng liệt kê 18 nhãn. "
        "Ma trận giữ đủ 18 nhãn, trình bày PopcadeB và PopcadeC trong một hàng. "
        "Đây là cách trình bày của C0; chưa xác định cách đếm của hồ sơ r33.", "",
    ])
    groups = [(LIVE, "Đã nghiệm thu sống"), *((phase, f"{phase} — Đường xử lý và phần còn thiếu")
              for phase in PHASES), (EXCLUDED, "Mặc định đóng hoặc ngoài phạm vi")]
    for group, title in groups:
        lines.extend([f"## {title}", "",
                      "| Tính năng | Nguồn và dấu kiểm | Mô-đun hiện có | Phạm vi hoặc việc còn thiếu |",
                      "|---|---|---|---|"])
        for row in rows:
            if (row["phase"] or row["classification"]) != group:
                continue
            refs = ", ".join(linked(path) for path in row["sources"])
            if row["runtime_locator"]:
                refs = row["runtime_locator"] + "; " + refs
            locators = [f"`{value}`" for value in row["opcodes"] + row["vas"]]
            for probe in row["pe_probes"]:
                hit = scan["probes"][probe]
                if hit["count"]:
                    locator = f"`{probe[1:]}` tại `{hit['vas'][0]}`"
                    if hit.get("ref_vas"):
                        locator += f" (ứng viên tham chiếu: `{hit['ref_vas'][0]}`)"
                    locators.append(locator)
                else:
                    locators.append(f"không thấy `{probe[1:]}`")
            if locators:
                refs += "; " + ", ".join(locators)
            modules = ", ".join(linked(module_path(module), module.replace(":", "/")) for module in row["modules"])
            gap = row["gap_or_limit"]
            if row["candidate_phase"]:
                gap = f"Khảo sát tại {row['candidate_phase']}. " + gap
            lines.append(f"| {row['name']} | {refs} | {modules or '—'} | {gap} |")
        lines.append("")
    lines.extend([
        "## Tái lập", "", "```bash",
        "python3 tools/kr_c0_full_game_audit.py --check",
        'python3 tools/kr_c0_full_game_audit.py --check --pe "$KR_PE"',
        'python3 tools/kr_c0_full_game_audit.py --write --pe "$KR_PE"',
        "```", "",
        "`--check` không cần PE hoặc pack: kiểm hợp danh mục, cấu trúc và digest snapshot, "
        "hash nguồn, rồi so hai đầu ra theo byte. Thêm `--pe` để đọc lại PE đúng SHA-256 "
        "và so kết quả trực tiếp. `--write` yêu cầu PE để tránh ghi nhận snapshot không được tái lập.", "",
    ])
    return "\n".join(lines)


def generate(root, pe_path, write=False):
    report_file, matrix_file = root / REPORT, root / MATRIX
    if pe_path:
        snapshot = scan_pe(pe_path)
    else:
        saved = json.loads(matrix_file.read_text(encoding="utf-8"))
        snapshot = saved["pe_scan"]
        if digest_object(snapshot) != saved["pe_scan_sha256"]:
            raise ValueError("Digest snapshot PE đã thay đổi.")
    matrix = build(root, snapshot)
    outputs = {
        matrix_file: json.dumps(matrix, ensure_ascii=False, indent=2) + "\n",
        report_file: render(matrix),
    }
    for path, content in outputs.items():
        if FORBIDDEN.search(content):
            raise ValueError(f"Đầu ra có chuỗi bị cấm: {path.name}.")
        if not write and content.encode() != path.read_bytes():
            raise ValueError(f"Đầu ra không đồng bộ: {path.name}.")
    if write:
        for path, content in outputs.items():
            path.write_bytes(content.encode())
    return matrix


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--check", action="store_true", help="Kiểm hai đầu ra đã commit.")
    action.add_argument("--write", action="store_true", help="Sinh lại báo cáo và JSON từ PE.")
    parser.add_argument("--pe", type=Path, help="Đường dẫn PE KR 00967 đã unpack, chỉ đọc.")
    args = parser.parse_args(argv)
    if args.write and args.pe is None:
        parser.error("--write cần --pe.")
    try:
        matrix = generate(ROOT, args.pe, write=args.write)
    except (OSError, ValueError, KeyError, TypeError, struct.error) as error:
        parser.exit(1, f"C0: {error}\n")
    print(f"C0: {len(matrix['features'])} hàng tính năng, {len(matrix['pe_scan']['stages'])} kiểu stage.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
