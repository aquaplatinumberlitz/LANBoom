#!/usr/bin/env python3
"""Generate `rust/crates/kr-service/src/f6_hidden_rewards.rs` with two disjoint
hidden-cosmetic reward pools derived directly from stock KR 00967 assets:

1. `EGG_HIDDEN_FXSTOCK_POOL`: unique sprite-mapped items present in stock KR
   `fxstock0..3.ini` strictly under hidden `tab=(255, 0)` (not sold in any
   visible Shop tab). Used for Egg Smash (`CBasketDlg`, `tag == "basket"`).
2. `BINGBING_CLIENT_ONLY_POOL`: client-only sprites present in KR `CharTE.idx`,
   `EmoTE.idx`, and `fx.idx` (`Item/ItemPet001..094`) that have NO `fxstock`
   row at all (including `Bomb147` and `Bomb219`). Registered as synthetic
   `CSysItem` records (`900_000..`) in `S->C 51` and used for BingBing
   (`CBingBingDlg`, `tag == "bingbing"`).
"""

from __future__ import annotations

import json
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
KR = pathlib.Path("/home/admin/boom/clients/kr-00967")
SRV_SSI = REPO / "server/shop-ssi1"
RECOVERED_MAP = REPO / "tools/kr_sysitem_recovered_map.json"
OUT_RS = REPO / "rust/crates/kr-service/src/f6_hidden_rewards.rs"

sys.path.insert(0, "/home/admin/boom/repos/boom-re/tools")
sys.path.insert(0, str(REPO / "tools"))
import content_census as census  # noqa: E402
import idf  # noqa: E402
import shop_l10n_audit as sa  # noqa: E402

# Verified `Icon/A{cc}_` -> BomberAttr `char_id` mapping from `recover_kr_sysitem_map.py`.
CHAR_CODE_TO_ID = {
    "00": 0, "01": 1, "02": 6, "03": 2, "04": 4, "05": 3, "06": 5, "07": 7,
    "08": 8, "09": 9, "10": 120, "11": 121, "12": 122, "13": 123,
    "14": 3000, "15": 3001, "16": 3002, "17": 124, "18": 125, "19": 126,
    "20": 127, "21": 128, "22": 10, "23": 3003, "24": 3004, "25": 129,
    "26": 11, "27": 130, "28": 131, "29": 151,
}

SYNTH_ID_START = 900_000
VALID_CATS = (3, 10, 12, 14, 18, 19)

CAT_LABELS = {
    3: ("Biểu cảm ẩn", "Hidden Emotion"),
    4: ("Hiệu ứng hiếm", "Rare Fanfare"),
    10: ("Khung phòng ẩn", "Hidden SlotDeco"),
    12: ("Phụ kiện ẩn", "Hidden CharDeco"),
    14: ("Bom nước ẩn", "Hidden Bomb"),
    18: ("Khung tên ẩn", "Hidden IDDeco"),
    19: ("Trang phục ẩn", "Hidden Avatar"),
    59: ("Thú cưng hiếm", "Rare Pet"),
}

SLOT_LAYER_VI = {
    1: "Nền phòng ẩn",
    4: "Cờ/Khung ẩn",
    6: "Sàn phòng ẩn",
    7: "Hiệu ứng phòng ẩn",
}
SLOT_LAYER_EN = {
    1: "Hidden Backdrop",
    4: "Hidden Slot Frame",
    6: "Hidden Slot Floor",
    7: "Hidden Slot FX",
}
CHAR_DECO_VI = {
    "A": "Mũ/Nón ẩn",
    "B": "Kính/Mắt ẩn",
    "D": "Cánh/Áo choàng ẩn",
    "E": "Hào quang ẩn",
    "G": "Vòng sáng ẩn",
    "I": "Vệt di chuyển ẩn",
}
CHAR_DECO_EN = {
    "A": "Hidden Headwear",
    "B": "Hidden Glasses",
    "D": "Hidden Wings/Cape",
    "E": "Hidden Aura",
    "G": "Hidden Ground Ring",
    "I": "Hidden Motion Trail",
}


def list_pack(stem: str, keyname: str) -> list[str]:
    _, ents, _ = idf.parse_idx(
        idf.decrypt_idx((KR / f"{stem}.idx").read_bytes(), idf.KEYS[keyname])
    )
    return [e[0] for e in ents]


def rs_str(s: str) -> str:
    return json.dumps(s, ensure_ascii=False)


def main() -> None:
    rm = json.loads(RECOVERED_MAP.read_text(encoding="utf-8"))
    by_id = {e["item_id"]: e for e in rm["entries"]}

    kr_rows = []
    for i in range(4):
        kr_rows.extend(sa.parse_fxstock_ssi1(KR / f"fxstock{i}.ini"))

    # Gather ALL item IDs present in live server shop-ssi1 as well to avoid collisions.
    srv_ids = set()
    for i in range(4):
        for r in sa.parse_fxstock_ssi1(SRV_SSI / f"fxstock{i}.ini"):
            srv_ids.add(r["item_id"])
    kr_ids = {r["item_id"] for r in kr_rows}

    # 1. Determine visible vs hidden-only sprites in stock KR fxstock0..3.ini
    vis_ic: set[str] = set()
    all_ic: set[str] = set()
    vis_ids: set[tuple[int, int]] = set()
    egg_by_sprite: dict[str, tuple[int, int, str, str]] = {}

    bomb_vis_idx: set[int] = set()
    bomb_all_idx: set[int] = set()
    id_vis_idx: set[int] = set()
    id_all_idx: set[int] = set()
    pet_all_idx: set[int] = set()
    fanf_all_idx: set[int] = set()

    for r in kr_rows:
        t, iid = r["item_type"], r["item_id"]
        is_vis = r["tab"][0] != 255
        if is_vis:
            vis_ids.add((t, iid))
        rec = by_id.get(iid)
        ic = rec["icon"] if rec else r["icon"]
        if ic:
            low = ic.lower()
            all_ic.add(low)
            if is_vis:
                vis_ic.add(low)
        if t == 14:
            m = re.match(r"^(?:Item|Icon)/Bomb(\d+)$", r["icon"], re.I)
            idx = int(m.group(1)) if m else (rec["field_80"] if rec else None)
            if idx is not None:
                bomb_all_idx.add(idx)
                if is_vis:
                    bomb_vis_idx.add(idx)
        elif t == 18:
            m = re.search(r"(\d+)", r["icon"])
            idx = int(m.group(1)) if m else (rec["field_80"] if rec else None)
            if idx is not None:
                id_all_idx.add(idx)
                if is_vis:
                    id_vis_idx.add(idx)
        elif t == 59:
            m = re.match(r"^Item/(?:Item)?Pet(\d+)$", r["icon"], re.I)
            if m:
                pet_all_idx.add(int(m.group(1)))
            elif 600_001 <= iid <= 600_094:
                pet_all_idx.add(iid - 600_000)
            elif iid == 150_151:
                pet_all_idx.add(4)
        elif t == 4:
            m = re.match(r"^Item/Fanfare(\d+)$", r["icon"], re.I)
            if m:
                fanf_all_idx.add(int(m.group(1)))

    # Collect one canonical hidden `tab=(255,0)` item_id per hidden sprite for EGG_HIDDEN_FXSTOCK_POOL.
    # Only include items whose `item_id` is strictly hidden in ALL fxstock rows and whose resolved
    # icon/sprite is NOT also sold in a visible tab.
    egg_seen_ids: set[int] = set()
    for r in kr_rows:
        t, iid = r["item_type"], r["item_id"]
        if t not in VALID_CATS or (t, iid) in vis_ids or r["tab"][0] != 255:
            continue
        if iid not in srv_ids or iid in egg_seen_ids:
            continue
        rec = by_id.get(iid)
        # Require a verified sprite mapping (or explicit numbered icon for Bomb/IDDeco/CharDeco).
        if t == 14:
            m = re.match(r"^(?:Item|Icon)/Bomb(\d+)$", r["icon"], re.I)
            idx = int(m.group(1)) if m else (rec["field_80"] if rec else None)
            if idx is None or idx in bomb_vis_idx:
                continue
            sp_key = f"bomb:{idx:03d}"
            lvi = f"Bom nước ẩn #{idx:03d}"
            len_ = f"Hidden Bomb #{idx:03d}"
        elif t == 18:
            m = re.search(r"(\d+)", r["icon"])
            idx = int(m.group(1)) if m else (rec["field_80"] if rec else None)
            if idx is None or idx <= 0 or idx in id_vis_idx:
                continue
            sp_key = f"iddeco:{idx:04d}"
            lvi = f"Khung tên ẩn #{idx:04d}"
            len_ = f"Hidden IDDeco #{idx:04d}"
        elif rec is not None:
            ic_low = rec["icon"].lower()
            if ic_low in vis_ic:
                continue
            sp_key = f"cat{t}:{ic_low}"
            if t == 10:
                lvi = f"{SLOT_LAYER_VI.get(rec['field_68'], 'Khung phòng ẩn')} #{rec['field_56']:04d}"
                len_ = f"{SLOT_LAYER_EN.get(rec['field_68'], 'Hidden SlotDeco')} #{rec['field_56']:04d}"
            elif t == 12:
                ltr = chr(ord("A") + rec["field_68"]) if 0 <= rec["field_68"] <= 8 else "X"
                lvi = f"{CHAR_DECO_VI.get(ltr, 'Phụ kiện ẩn')} #{rec['field_80']:04d}"
                len_ = f"{CHAR_DECO_EN.get(ltr, 'Hidden CharDeco')} #{rec['field_80']:04d}"
            elif t == 19:
                lvi = f"Trang phục ẩn #{rec['field_80']:04d}"
                len_ = f"Hidden Avatar #{rec['field_80']:04d}"
            elif t == 3:
                ltr = chr(ord("A") + rec["field_68"]) if 0 <= rec["field_68"] <= 8 else "H"
                lvi = f"Biểu cảm ẩn {ltr}{rec['field_80']:03d}"
                len_ = f"Hidden Emotion {ltr}{rec['field_80']:03d}"
            else:
                lvi, len_ = CAT_LABELS[t]
        else:
            continue

        if sp_key in egg_by_sprite:
            continue
        egg_by_sprite[sp_key] = (iid, t, lvi, len_)
        egg_seen_ids.add(iid)

    egg_entries = sorted(egg_by_sprite.values(), key=lambda x: (x[1], x[0]))

    # 2. Collect ALL valid client-only sprites NOT in stock KR fxstock0..3.ini for BINGBING_CLIENT_ONLY_POOL.
    ch = list_pack("CharTE", "charte")
    em = list_pack("EmoTE", "emote")
    fx = list_pack("fx", "fx")
    fx_pets = {
        int(m.group(1))
        for n in fx
        for m in [re.match(r"^Item/ItemPet(\d+)$", n, re.I)]
        if m
    }

    bb_rows: list[tuple[int, int, int, int, int, str, str, str]] = []
    # (synth_id, item_type, field_56, field_68, field_80, icon, label_vi, label_en)
    next_id = SYNTH_ID_START

    def alloc_id() -> int:
        nonlocal next_id
        while next_id in kr_ids or next_id in srv_ids:
            next_id += 1
        sid = next_id
        next_id += 1
        return sid

    # 2a. Bomb (cat=14): require real `BombDeco/BombNNN`, `Icon/BombNNNicon`,
    # AND presence in `ObjectTable/CharTEObjectTable` (excludes unreferenced
    # placeholders such as `Bomb067` and `Bomb068`).
    ch_lower = {n.lower() for n in ch}
    ch_pack = census.Pack(KR, "CharTE")
    obj_table_lower = ch_pack.read("ObjectTable/CharTEObjectTable").lower()
    bombs = sorted({
        int(m.group(1))
        for n in ch
        for m in [re.match(r"^BombDeco/Bomb(\d+)$", n, re.I)]
        if m
    })
    for idx in bombs:
        if idx <= 0 or idx > 999 or idx in bomb_all_idx:
            continue
        if f"icon/bomb{idx:03d}icon" not in ch_lower:
            continue
        if f"bombdeco/bomb{idx:03d}".encode("ascii") not in obj_table_lower:
            continue
        bb_rows.append((
            alloc_id(), 14, 0, 0, idx, "Item/Bomb",
            f"Bom nước hiếm #{idx:03d}",
            f"Rare Bomb #{idx:03d}",
        ))

    # 2b. SlotDeco (cat=10): Icon/Slot{sl:02}_{id:04}icon
    slots = sorted({
        (int(m.group(1)), int(m.group(2)), n)
        for n in em
        for m in [re.match(r"^Icon/Slot(\d+)_(\d+)icon$", n, re.I)]
        if m
    })
    seen_slot_pairs: set[tuple[int, int]] = set()
    for sl, deco_id, name in slots:
        if sl not in (1, 4, 6, 7) or deco_id <= 0 or deco_id > 65535:
            continue
        if name.lower() in all_ic or (sl, deco_id) in seen_slot_pairs:
            continue
        seen_slot_pairs.add((sl, deco_id))
        bb_rows.append((
            alloc_id(), 10, deco_id, sl, 0, "Icon/SlotDeco",
            f"{SLOT_LAYER_VI[sl]} hiếm #{deco_id:04d}",
            f"{SLOT_LAYER_EN[sl].replace('Hidden ', 'Rare ')} #{deco_id:04d}",
        ))

    # 2c. AvatarDeco (cat=19): Icon/A{cc:02}_{slot}_{seq:04}icon
    avats = sorted({
        (m.group(1), int(m.group(2)), int(m.group(3)), n)
        for n in ch
        for m in [re.match(r"^Icon/A(\d{2})_(\d+)_(\d+)icon$", n, re.I)]
        if m
    })
    seen_avat: set[tuple[int, int, int]] = set()
    for cc, slot, seq, name in avats:
        if cc not in CHAR_CODE_TO_ID or seq <= 0:
            continue
        if name.lower() in all_ic:
            continue
        cid = CHAR_CODE_TO_ID[cc]
        if (cid, slot, seq) in seen_avat:
            continue
        seen_avat.add((cid, slot, seq))
        bb_rows.append((
            alloc_id(), 19, cid, slot, seq, "Item/AvatarDeco",
            f"Trang phục hiếm A{cc}_{seq:04d}",
            f"Rare Avatar A{cc}_{seq:04d}",
        ))

    # 2d. CharDeco (cat=12): Icon/CharDeco_{letter}{num:04}icon
    chars = sorted({
        (m.group(1).upper(), int(m.group(2)), n)
        for n in ch
        for m in [re.match(r"^Icon/CharDeco_([A-Za-z])(\d+)icon$", n, re.I)]
        if m
    })
    seen_char: set[tuple[int, int]] = set()
    for ltr, num, name in chars:
        if ltr not in "ABCDEFGHI" or num <= 0:
            continue
        if name.lower() in all_ic:
            continue
        lidx = ord(ltr) - ord("A")
        if (lidx, num) in seen_char:
            continue
        seen_char.add((lidx, num))
        bb_rows.append((
            alloc_id(), 12, 0, lidx, num, f"Item/CharDeco_{ltr}{num:04d}",
            f"{CHAR_DECO_VI.get(ltr, 'Phụ kiện hiếm')} {ltr}{num:04d}",
            f"{CHAR_DECO_EN.get(ltr, 'Rare CharDeco').replace('Hidden ', 'Rare ')} {ltr}{num:04d}",
        ))

    # 2e. IDDeco (cat=18): Icon/ItemIDdeco_C{num:04}
    iddecos = sorted({
        int(m.group(1))
        for n in em
        for m in [re.match(r"^Icon/ItemIDdeco_C(\d+)$", n, re.I)]
        if m
    })
    for num in iddecos:
        if num <= 0 or num in id_all_idx:
            continue
        bb_rows.append((
            alloc_id(), 18, num, 0, 0, f"Item/IDDeco_C{num:04d}",
            f"Khung tên hiếm #{num:04d}",
            f"Rare IDDeco #{num:04d}",
        ))

    # 2f. Emotion (cat=3): Icon/Emotion_{letter}{num:03}icon
    emos = sorted({
        (m.group(1).upper(), int(m.group(2)), n)
        for n in em
        for m in [re.match(r"^Icon/Emotion_([A-Za-z])(\d+)icon$", n, re.I)]
        if m
    })
    seen_emo: set[tuple[int, int]] = set()
    for ltr, num, name in emos:
        if ltr not in "ABCDEFGHI" or name.lower() in all_ic:
            continue
        lidx = ord(ltr) - ord("A")
        if (lidx, num) in seen_emo:
            continue
        seen_emo.add((lidx, num))
        bb_rows.append((
            alloc_id(), 3, 0, lidx, num, "Item/Emotion",
            f"Biểu cảm hiếm {ltr}{num:03d}",
            f"Rare Emotion {ltr}{num:03d}",
        ))

    # 2g. Fanfare (cat=4): Icon/Fanfare{num:03}icon
    fanfs = sorted({
        int(m.group(1))
        for n in em
        for m in [re.match(r"^Icon/Fanfare(\d+)icon$", n, re.I)]
        if m
    })
    for num in fanfs:
        if num >= 999 or num in fanf_all_idx:
            continue
        bb_rows.append((
            alloc_id(), 4, num, 0, 0, f"Item/Fanfare{num:03d}",
            f"Hiệu ứng hiếm #{num:03d}",
            f"Rare Fanfare #{num:03d}",
        ))

    # 2h. Pet (cat=59): Icon/ItemPetcarrier{num:03} backed by fx.idx `Item/ItemPet{num:03}`
    pets = sorted({
        int(m.group(1))
        for n in ch
        for m in [re.match(r"^Icon/ItemPetcarrier(\d+)$", n, re.I)]
        if m
    })
    for num in pets:
        if num <= 0 or num > 94 or num in pet_all_idx or num not in fx_pets:
            continue
        bb_rows.append((
            alloc_id(), 59, num, 0, 0, f"Item/ItemPet{num:03d}",
            f"Thú cưng hiếm #{num:03d}",
            f"Rare Pet #{num:03d}",
        ))

    # Strict invariants before emitting Rust source
    egg_id_set = {x[0] for x in egg_entries}
    bb_id_set = {x[0] for x in bb_rows}
    assert len(egg_id_set) == len(egg_entries), "duplicate egg ID"
    assert len(bb_id_set) == len(bb_rows), "duplicate bingbing ID"
    assert egg_id_set.isdisjoint(bb_id_set), "egg & bingbing ID overlap"
    assert bb_id_set.isdisjoint(kr_ids) and bb_id_set.isdisjoint(srv_ids), "bingbing ID collision"
    assert max(bb_id_set) < 990_000, f"bingbing ID range overflow: {max(bb_id_set)}"
    bb_bombs = {x[4] for x in bb_rows if x[1] == 14}
    assert 147 in bb_bombs and 219 in bb_bombs, "Bomb147 and Bomb219 must be in BingBing pool"
    assert 67 not in bb_bombs and 68 not in bb_bombs, "Bomb067 and Bomb068 placeholders must be excluded"

    # Full icon round-trip verification across CharTE + EmoTE + fx + FxDesktop.
    em_lower = {n.lower() for n in em}
    fx_lower = {n.lower() for n in fx}
    fd_lower = {n.lower() for n in census.Pack(KR, "FxDesktop").entries}
    id_to_cc = {v: k for k, v in CHAR_CODE_TO_ID.items()}
    for iid, _t, _lvi, _len in egg_entries:
        rec = by_id.get(iid)
        if rec is not None:
            ic_l = rec["icon"].lower()
            assert ic_l in ch_lower or ic_l in em_lower or ic_l in fx_lower or ic_l in fd_lower, (
                f"egg item {iid} missing icon {rec['icon']}"
            )
    for _sid, it, f56, f68, f80, _icon, _lvi, _len in bb_rows:
        if it == 14:
            assert f"icon/bomb{f80:03d}icon" in ch_lower and f"bombdeco/bomb{f80:03d}" in ch_lower
        elif it == 10:
            assert f"icon/slot{f68:02d}_{f56:04d}icon" in em_lower
        elif it == 19:
            assert f"icon/a{id_to_cc[f56]}_{f68:02d}_{f80:04d}icon" in ch_lower
        elif it == 12:
            assert f"icon/chardeco_{chr(ord('a') + f68)}{f80:04d}icon" in ch_lower
        elif it == 18:
            assert f"icon/itemiddeco_c{f56:04d}" in em_lower
        elif it == 3:
            assert f"icon/emotion_{chr(ord('a') + f68)}{f80:03d}icon" in em_lower
        elif it == 4:
            assert f"icon/fanfare{f56:03d}icon" in em_lower
        elif it == 59:
            assert f"item/itempet{f56:03d}" in fx_lower and f"icon/itempetcarrier{f56:03d}" in ch_lower

    # Emit Rust file
    lines = [
        "//! Generated by `tools/gen_f6_hidden_rewards.py` from stock KR 00967 assets.",
        "//! Do not hand-edit; re-run the generator if `fxstock0..3.ini` or recovered maps change.",
        "",
        "/// Hidden `tab=(255, 0)` item already present in stock KR `fxstock0..3.ini` (`S->C 51`).",
        "/// Used as the Egg Smash (`CBasketDlg`) reward pool.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub struct EggHiddenEntry {",
        "    pub sys_item_id: u32,",
        "    pub label_vi: &'static str,",
        "    pub label_en: &'static [u8],",
        "}",
        "",
        "/// Client-only cosmetic sprite present in KR `CharTE`/`EmoTE`/`fx` with NO row in",
        "/// stock KR `fxstock0..3.ini`. Registered into `S->C 51` under `900_000..` and used",
        "/// as the BingBing (`CBingBingDlg`) reward pool.",
        "#[derive(Clone, Copy, Debug, PartialEq, Eq)]",
        "pub struct BingBingClientOnlyEntry {",
        "    pub sys_item_id: u32,",
        "    pub item_type: u8,",
        "    pub field_56: u32,",
        "    pub field_68: u32,",
        "    pub field_80: u32,",
        "    pub icon: &'static [u8],",
        "    pub label_vi: &'static str,",
        "    pub label_en: &'static [u8],",
        "}",
        "",
        f"pub const EGG_HIDDEN_FXSTOCK_POOL: &[EggHiddenEntry] = &[",
    ]
    for iid, _t, lvi, len_ in egg_entries:
        lines.append(
            f"    EggHiddenEntry {{ sys_item_id: {iid}, label_vi: {rs_str(lvi)}, label_en: b{rs_str(len_)} }},"
        )
    lines.append("];")
    lines.append("")
    lines.append("pub const BINGBING_CLIENT_ONLY_POOL: &[BingBingClientOnlyEntry] = &[")
    for sid, it, f56, f68, f80, icon, lvi, len_ in bb_rows:
        lines.append(
            f"    BingBingClientOnlyEntry {{ sys_item_id: {sid}, item_type: {it}, field_56: {f56}, field_68: {f68}, field_80: {f80}, icon: b{rs_str(icon)}, label_vi: {rs_str(lvi)}, label_en: b{rs_str(len_)} }},"
        )
    lines.append("];")
    lines.append("")
    OUT_RS.write_text("\n".join(lines), encoding="utf-8")

    from collections import Counter
    print(f"Wrote {OUT_RS}")
    print(f"  EGG_HIDDEN_FXSTOCK_POOL: {len(egg_entries)} items")
    print("    by cat:", sorted(Counter(x[1] for x in egg_entries).items()))
    print(f"  BINGBING_CLIENT_ONLY_POOL: {len(bb_rows)} items (IDs {SYNTH_ID_START}..={max(bb_id_set)})")
    print("    by cat:", sorted(Counter(x[1] for x in bb_rows).items()))
    print(f"  Bomb147 in BingBing: {147 in bb_bombs}, Bomb219 in BingBing: {219 in bb_bombs}")


if __name__ == "__main__":
    main()
