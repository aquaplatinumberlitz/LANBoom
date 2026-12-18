#!/usr/bin/env python3
"""F6-03 L10n & Sprite Polish tool (isolated on feat/f6-full).

Fixes 5 visual/text polish issues verified on v14 Wine screenshots:
  1. `csysstr.ssd`:
     - `TimeLimitShop_PeriodItemName`: `%1$s(%2$d ngày)` -> `%1$s (%2$d ngày)`
     - `MagicMarket_ProductionRewardName`: shortened so it fits inside `MagicMarket/S_ToolTip`
     - `MagicMarket_SynthesisTitleSub`: shortened so it fits cleanly inside the Synthesis frame
  2. `MagicMarket/S_BtUndo` & `MagicMarket/S_BtHide` (+ `Dialog/Dlg_TLShop_Btn_Undo` & `Hide`):
     - Rebuilt from a 100% spotless KO 74x88 4-state blue button cleanplate.
     - Identical font (`NotoSans-Black`), exact same size/baseline/stroke/disabled-state across
       VI (`KHÔI PHỤC` / `ẨN HẾT`) and EN (`RESTORE` / `HIDE ALL`), synced to KO style.
  3. `MagicMarket/Img_Enterbg` (`320x226`):
     - Rebuilt from original KO sprite with pure `(12, 223, 255)` title cleanplate (zero erase marks).
     - Synchronized crisp white + dark-blue outlined header for VI (`NHẬP SỐ LƯỢNG`) & EN (`ENTER QUANTITY`).
  4. `MagicMarket/BtOk` (`102x150`, 5 states):
     - Rebuilt from 100% spotless KO 102x150 blank cyan button (zero residual Korean bar marks).
     - Rendered with native v14 `BLUE_5ROW_STYLES` for VI (`XÁC NHẬN`) & EN (`OK`).
"""

from __future__ import annotations

import argparse
import json
import struct
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "tools"))
sys.path.insert(0, "/home/admin/boom/repos/boom-re-l10n/tools")

import f6_bingbing_assets as fba  # noqa: E402
import l10n_949x as c949x  # noqa: E402

i16 = fba.i16

FONT_BLACK = "/usr/share/fonts/noto/NotoSans-Black.ttf"
FONT_BOLD = "/usr/share/fonts/noto/NotoSans-Bold.ttf"
FONT_FALLBACK = "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf"

DEFAULT_KR_DIR = Path("/home/admin/boom/clients/kr-00967")
DEFAULT_OVERRIDES = REPO_ROOT / "tools/l10n_v5_overrides.json"

CSYSSTR_FIXES = {
    "vi": {
        "TimeLimitShop_PeriodItemName": "%1$s (%2$d ngày)",
        "MagicMarket_ProductionRewardName": "* Ngẫu nhiên 1 trong %1$d món",
        "MagicMarket_SynthesisTitleSub": "Món ghép hạn trên 1000 ngày thành vĩnh viễn.",
        "DailyMission_ToolTipCoin": "Nhiệm vụ làm mới lúc 00:00 mỗi ngày!",
        "DailyMission_RemainCoin": "Giọt đang có",
        "DailyMission_NotEnoughPoint": "Thiếu giọt rồi, chưa mua được.",
        "DailyMission_PurchaseResult02": "Thiếu giọt rồi, chưa mua được.",
        "DailyMission_TapMission": "Nhiệm Vụ",
        "DailyMission_TapShop": "Cửa Hàng",
        "DMPoint": "Giọt",
        "DailyMission_Guide_NormalWin": "Thắng 1 trận ở Chế độ thường.",
        "DailyMission_Guide_ShopPurchase": "Mua đồ tại Siêu thị / Cửa hàng.",
        "DailyMission_Guide_FishingMinnow": "Câu cá tại hồ Quảng trường.",
        "DailyMission_Mission_ShopPurchase": "Mua đồ ở Siêu thị",
        "DTT_MyPoint": "Điểm",
        "DTT_SpinCount": "%d CD",
        "DTT_SlotLockCount": "%d CD",
        "DTT_SeasonPointCategory_00": "Tất cả",
        "DTT_SeasonPointCategory_01": "Vật phẩm",
        "DTT_SeasonPointCategory_02": "Trang bị",
        "DTT_SeasonPointCategory_03": "Thú cưng",
        "DTT_SeasonPointCategory_04": "Đặc biệt",
        "stock:8000281": "Vé BingBing",
        "CAPass_Shop_Price": "Giá",
        "CAPass_Shop_TitlePrice": "Cần:",
        "CAPass_Shop_TitleRemainCoin": "Còn:",
        "MagicBookMarket_CheckboxPrice": "%d Xu",
        "MagicBookMarket_MarketBuyDescMsg": "Kiểm tra kỹ nguyên liệu trước khi mua. Mua rồi không hủy hay hoàn tiền được.",
        "LuckyCard_SelectCard": "Chọn 1 trong 3 đôi tất may mắn để nhận quà ngay!",
    },
    "en": {
        "MagicMarket_ProductionRewardName": "* Random 1 of %1$d items",
        "MagicMarket_SynthesisTitleSub": "Items fused over 1,000 days become permanent.",
        "DailyMission_ToolTipCoin": "Missions reset daily at 00:00!",
        "DailyMission_TapMission": "Missions",
        "DailyMission_TapShop": "Shop",
        "DMPoint": "Drop",
        "DTT_MyPoint": "Points",
        "DTT_SpinCount": "%d CD",
        "DTT_SlotLockCount": "%d CD",
        "DTT_SeasonPointCategory_00": "All",
        "DTT_SeasonPointCategory_01": "Items",
        "DTT_SeasonPointCategory_02": "Gear",
        "DTT_SeasonPointCategory_03": "Pets",
        "DTT_SeasonPointCategory_04": "Special",
        "stock:8000281": "BingBing Ticket",
        "MagicBookMarket_CheckboxPrice": "%d Cash",
    },
}

# Exact 4-state royal-blue button typography matching KO `원래대로` / `모두숨기기`
BTN_4ROW_STYLES = (
    ((255, 255, 255, 255), (12, 42, 110, 255), 1),  # normal
    ((255, 255, 255, 255), (10, 32, 96, 255), 1),   # hover
    ((155, 195, 238, 255), (28, 65, 132, 255), 1),  # disabled
    ((255, 255, 255, 255), (12, 42, 110, 255), 1),  # pressed
)

# Exact 5-state glossy cyan button typography matching v14 `BLUE_5ROW_STYLES`
BTN_5ROW_STYLES = (
    ((255, 255, 255, 255), (10, 46, 114, 255), 2),
    ((255, 255, 255, 255), (8, 36, 102, 255), 2),
    ((150, 196, 236, 255), (26, 66, 130, 255), 1),
    ((255, 255, 255, 255), (10, 46, 114, 255), 2),
    ((255, 255, 255, 255), (10, 46, 114, 255), 2),
)


def load_font(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    path = FONT_BOLD if bold else FONT_BLACK
    if not Path(path).is_file():
        path = FONT_FALLBACK
    return ImageFont.truetype(path, size)


def decode_first_frame(raw: bytes) -> Image.Image:
    parsed = i16.parse(raw)
    (h, w) = parsed["sizes"][0]
    rgba, _, _ = i16.decode_image(parsed["images"][0], w, h)
    return Image.frombytes("RGBA", (w, h), rgba)


def encode_single_frame(orig_raw: bytes, img: Image.Image) -> bytes:
    rgba = img.convert("RGBA")
    return i16.encode(orig_raw, [rgba.tobytes()])


def build_clean_74x88_blue_btn(kr_dir: Path) -> tuple[bytes, Image.Image]:
    """Reconstruct a 100% spotless 74x88 4-state blue button from KO `MagicMarket/S_BtUndo`."""
    orig_raw = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "MagicMarket/S_BtUndo")
    assert orig_raw is not None, "KO MagicMarket/S_BtUndo missing"
    im = decode_first_frame(orig_raw).copy()
    px = im.load()
    # Every row inside x=4..70 is horizontally constant (verified std=0.00).
    for row in range(4):
        y0 = row * 22
        for y in range(y0 + 3, y0 + 19):
            ref = px[4, y]
            for x in range(4, 70):
                px[x, y] = ref
    return orig_raw, im


def build_clean_102x150_cyan_btn(kr_dir: Path) -> tuple[bytes, Image.Image]:
    """Synthesize a 100% authentic spotless 102x150 5-state cyan button from KO BtYes + BtOk."""
    orig_mm_ok = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "MagicMarket/BtOk")
    assert orig_mm_ok is not None, "KO MagicMarket/BtOk missing"
    yes_raw = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", "Etc/BtYes")
    ok_raw = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", "Etc/BtOk")
    assert yes_raw is not None and ok_raw is not None, "KO Etc/BtYes or Etc/BtOk missing"
    yes_im = decode_first_frame(yes_raw).copy()
    ok_im = decode_first_frame(ok_raw)
    # BtYes ('예') has clean untouched background at x=0..42 & 60..102;
    # BtOk ('확   인') has clean untouched center gap at x=42..60.
    yes_im.paste(ok_im.crop((42, 0, 60, 150)), (42, 0))
    return orig_mm_ok, yes_im


def build_clean_enterbg(kr_dir: Path) -> tuple[bytes, Image.Image]:
    """Rebuild 100% spotless KO `MagicMarket/Img_Enterbg` with exact `(12, 223, 255)` title cleanplate."""
    orig_raw = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "MagicMarket/Img_Enterbg")
    assert orig_raw is not None, "KO MagicMarket/Img_Enterbg missing"
    im = decode_first_frame(orig_raw).copy()
    draw = ImageDraw.Draw(im)
    # KO title band x=16..304, y=15..50 is exact uniform solid RGB (12, 223, 255).
    draw.rectangle((16, 15, 304, 50), fill=(12, 223, 255, 255))
    return orig_raw, im


def render_4row_btn(cleanplate: Image.Image, text: str, font_size: int = 10, bold: bool = True) -> Image.Image:
    """Render synchronized 4-state 74x88 button with fixed font, size, and shared baseline."""
    im = cleanplate.copy()
    font = load_font(font_size, bold=bold)
    # Measure cap-height reference using ASCII uppercase so baseline is 100% identical
    # between `KHÔI PHỤC` (diacritics above/below) and `ẨN HẾT`!
    probe = ImageDraw.Draw(im)
    ref_bbox = probe.textbbox((0, 0), "ABCD", font=font, stroke_width=1)
    ref_h = ref_bbox[3] - ref_bbox[1]
    for row in range(4):
        y0 = row * 22
        fg, st, sw = BTN_4ROW_STYLES[row]
        bbox = probe.textbbox((0, 0), text, font=font, stroke_width=sw)
        tw = bbox[2] - bbox[0]
        tx = round((74 - tw) / 2 - bbox[0])
        # Center the uppercase cap-body vertically in the 22px cell; shift down 1px on pressed (row 3)
        ty = round(y0 + (22 - ref_h) / 2 - ref_bbox[1]) + (1 if row == 3 else 0)
        # Render via 2x supersampled RGBA overlay for crisp anti-aliased strokes without ugly fringing
        layer = Image.new("RGBA", im.size, (0, 0, 0, 0))
        ldraw = ImageDraw.Draw(layer)
        # Subtle 1px drop shadow on active states matching KO feel
        if row != 2:
            ldraw.text((tx, ty + 1), text, font=font, fill=(8, 28, 84, 180), stroke_width=sw, stroke_fill=(8, 28, 84, 180))
        ldraw.text((tx, ty), text, font=font, fill=fg, stroke_width=sw, stroke_fill=st)
        im = Image.alpha_composite(im, layer)
    return im


def render_5row_ok_btn(cleanplate: Image.Image, text: str, font_size: int = 12) -> Image.Image:
    """Render synchronized 5-state 102x150 `MagicMarket/BtOk` button."""
    im = cleanplate.copy()
    font = load_font(font_size, bold=False)
    probe = ImageDraw.Draw(im)
    ref_bbox = probe.textbbox((0, 0), "ABCD", font=font, stroke_width=2)
    ref_h = ref_bbox[3] - ref_bbox[1]
    for row in range(5):
        y0 = row * 30
        fg, st, sw = BTN_5ROW_STYLES[row]
        bbox = probe.textbbox((0, 0), text, font=font, stroke_width=sw)
        tw = bbox[2] - bbox[0]
        tx = round((102 - tw) / 2 - bbox[0])
        ty = round(y0 + (30 - ref_h) / 2 - ref_bbox[1]) + (1 if row == 1 else 0)
        layer = Image.new("RGBA", im.size, (0, 0, 0, 0))
        ldraw = ImageDraw.Draw(layer)
        if row != 2:
            ldraw.text((tx, ty + 1), text, font=font, fill=(6, 32, 92, 160), stroke_width=sw, stroke_fill=(6, 32, 92, 160))
        ldraw.text((tx, ty), text, font=font, fill=fg, stroke_width=sw, stroke_fill=st)
        im = Image.alpha_composite(im, layer)
    return im


def render_enterbg(cleanplate: Image.Image, title: str, font_size: int = 17) -> Image.Image:
    """Render crisp outlined title on spotless `MagicMarket/Img_Enterbg`."""
    im = cleanplate.copy()
    font = load_font(font_size, bold=False)
    layer = Image.new("RGBA", im.size, (0, 0, 0, 0))
    ldraw = ImageDraw.Draw(layer)
    ref_bbox = ldraw.textbbox((0, 0), "ABCD", font=font, stroke_width=3)
    ref_h = ref_bbox[3] - ref_bbox[1]
    tx = 22
    # Center visually in the y=14..52 title band matching KO `수량 입력 창`
    ty = round(14 + (38 - ref_h) / 2 - ref_bbox[1])
    # Soft blue drop shadow + rich dark-blue stroke + crisp white fill
    ldraw.text((tx + 1, ty + 2), title, font=font, fill=(0, 62, 148, 175), stroke_width=3, stroke_fill=(0, 62, 148, 175))
    ldraw.text((tx, ty), title, font=font, fill=(255, 255, 255, 255), stroke_width=3, stroke_fill=(0, 82, 176, 255))
    return Image.alpha_composite(im, layer)


def build_all_sprites(kr_dir: Path) -> dict[str, dict[str, tuple[bytes, Image.Image]]]:
    """Return {lang: {'FxContents:MagicMarket/...': (orig_raw, rendered_img), ...}}."""
    raw_btn4, clean_btn4 = build_clean_74x88_blue_btn(kr_dir)
    raw_hide4 = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "MagicMarket/S_BtHide")
    raw_dm_undo = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "DailyMission/S_BtUndo")
    raw_dm_hide = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", "DailyMission/S_BtHide")
    raw_tl_undo = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "Dialog/Dlg_TLShop_Btn_Undo")
    raw_tl_hide = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "Dialog/Dlg_TLShop_Btn_Hide")
    assert raw_hide4 and raw_dm_undo and raw_dm_hide and raw_tl_undo and raw_tl_hide

    raw_ok5, clean_ok5 = build_clean_102x150_cyan_btn(kr_dir)
    raw_bg, clean_bg = build_clean_enterbg(kr_dir)

    raw_dtt_bg = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT/DTT_ImgMainBg")
    raw_dtt_ss_bg = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT_seasonShop/DTT_ImgMainBg")
    raw_blb_bg = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/S_DlgBigLuckBoxBg")
    raw_mc_bg = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/MarbleCoin_Dlg_Back")
    assert raw_dtt_bg and raw_dtt_ss_bg and raw_blb_bg and raw_mc_bg
    dtt_bg_base = decode_first_frame(raw_dtt_bg)
    dtt_ss_bg_base = decode_first_frame(raw_dtt_ss_bg)
    blb_bg_base = decode_first_frame(raw_blb_bg)
    mc_bg_base = decode_first_frame(raw_mc_bg)

    def patch_dtt_bg_footer(base_im: Image.Image, line1: str, line2: str) -> Image.Image:
        im = base_im.copy()
        # Erase Korean Nexon website probability notice cleanly using exact ambient translucent pixel
        ambient = im.getpixel((185, 495))
        px = im.load()
        for y in range(474, 518):
            for x in range(188, 488):
                px[x, y] = ambient
        draw = ImageDraw.Draw(im)
        font = load_font(11, bold=True)
        cx = 338
        for text, ty in ((line1, 480), (line2, 496)):
            bb = draw.textbbox((0, 0), text, font=font)
            tw = bb[2] - bb[0]
            tx = cx - tw // 2
            draw.text((tx + 1, ty + 1), text, font=font, fill=(6, 18, 48, 220))
            draw.text((tx, ty), text, font=font, fill=(185, 225, 255, 235))
        return im

    def patch_bigluckbox_bg(
        base_im: Image.Image, title: str, sub: str, foot1: str, foot2: str
    ) -> Image.Image:
        # `Shop/S_DlgBigLuckBoxBg` stores inverted alpha (`0` = opaque, `255` = transparent).
        # Work in standard RGB, cleanplate the 3 Korean text bands by tiling clean adjacent
        # star wallpaper, render crisp VI/EN typography, then restore exact original alpha!
        orig_a = base_im.getchannel("A")
        rgb = base_im.convert("RGB")
        px = rgb.load()
        cx = 344
        # 1) Title band (`선물상자`): tile clean golden-star strip from x=212..250 horizontally across x=250..446
        for y in range(214, 266):
            for x in range(250, 446):
                src_x = 212 + ((x - 250) % 36)
                px[x, y] = px[src_x, y]
        # 2) Subheader band (`HOT 신상아이템!`): keep original golden `★★` stars on both sides!
        # Only cleanplate the inner text span `x=290..396`, `y=274..294` using clean orange star strip `x=196..244`.
        for y in range(274, 294):
            for x in range(290, 398):
                src_x = 196 + ((x - 290) % 44)
                px[x, y] = px[src_x, y]
        # 3) Footer band (Korean probability disclaimer): tile clean deep-orange star strip from y=489..504 (above bottom corner triangles!)
        for y in range(489, 518):
            src_y = 489 + ((y - 489) % 14)
            for x in range(220, 468):
                src_x = 204 + ((x - 220) % 24)
                px[x, y] = px[src_x, src_y]

        draw = ImageDraw.Draw(rgb)
        # Render Title (`HỘP QUÀ` / `GIFT BOX`) matching bold golden KO `선물상자` style
        tfont = load_font(34, bold=False)
        tbb = draw.textbbox((0, 0), title, font=tfont)
        tw, th = tbb[2] - tbb[0], tbb[3] - tbb[1]
        tx = cx - tw // 2 - tbb[0]
        ty = 239 - th // 2 - tbb[1]
        draw.text((tx + 2, ty + 3), title, font=tfont, fill=(92, 22, 0), stroke_width=4, stroke_fill=(92, 22, 0))
        draw.text((tx, ty), title, font=tfont, fill=(255, 226, 66), stroke_width=3, stroke_fill=(110, 28, 0))

        # Render Subheader (`VẬT PHẨM HOT!`) cleanly centered between original golden `★★` stars
        sfont = load_font(12, bold=False)
        sbb = draw.textbbox((0, 0), sub, font=sfont)
        sw, sh = sbb[2] - sbb[0], sbb[3] - sbb[1]
        sx = cx - sw // 2 - sbb[0]
        sy = 284 - sh // 2 - sbb[1]
        draw.text((sx + 1, sy + 1), sub, font=sfont, fill=(92, 24, 0), stroke_width=2, stroke_fill=(92, 24, 0))
        draw.text((sx, sy), sub, font=sfont, fill=(255, 244, 128), stroke_width=2, stroke_fill=(128, 34, 0))

        # Render Footer 2 lines cleanly centered
        ffont = load_font(10, bold=True)
        for text, fy in ((foot1, 491), (foot2, 504)):
            fbb = draw.textbbox((0, 0), text, font=ffont)
            fw = fbb[2] - fbb[0]
            fx = cx - fw // 2 - fbb[0]
            draw.text((fx, fy), text, font=ffont, fill=(88, 20, 0))

        out_im = rgb.convert("RGBA")
        out_im.putalpha(orig_a)
        return out_im

    def patch_marblecoin_bg(base_im: Image.Image, title: str, sub: str, foot: str) -> Image.Image:
        # `Shop/MarbleCoin_Dlg_Back` (`571x578`, inverted alpha `0` = opaque).
        orig_a = base_im.getchannel("A")
        rgb = base_im.convert("RGB")
        px = rgb.load()
        cx = 285
        # 1) Title (`뽀끼뽀끼`): erase x=192..388, y=139..181 with exact bright-hood red sampled at y=183 (`x` matched)
        for y in range(139, 182):
            for x in range(192, 389):
                px[x, y] = px[x, 183]
        # 2) Subheader (`따끈따끈신상!!`): erase x=241..337, y=187..204 (keeps original golden stars!)
        for y in range(187, 205):
            c = px[238, y]
            for x in range(241, 338):
                px[x, y] = c
        # 3) Footer bar: erase x=104..468, y=557..572 with exact row red from x=102
        for y in range(557, 573):
            c = px[102, y]
            for x in range(104, 469):
                px[x, y] = c

        draw = ImageDraw.Draw(rgb)
        # Render chunky golden Title (`MỞ GẤU` / `GOM-GOM`) matching KO `뽀끼뽀끼` style
        tfont = load_font(34, bold=False)
        tbb = draw.textbbox((0, 0), title, font=tfont)
        tw, th = tbb[2] - tbb[0], tbb[3] - tbb[1]
        tx = cx - tw // 2 - tbb[0]
        ty = 160 - th // 2 - tbb[1]
        draw.text((tx + 2, ty + 3), title, font=tfont, fill=(105, 18, 0), stroke_width=4, stroke_fill=(105, 18, 0))
        draw.text((tx, ty), title, font=tfont, fill=(255, 232, 68), stroke_width=3, stroke_fill=(136, 30, 0))

        # Render Subheader (`QUÀ HOT!!` / `HOT PRIZES!`) cleanly centered between original golden stars
        sfont = load_font(12, bold=False)
        sbb = draw.textbbox((0, 0), sub, font=sfont)
        sw, sh = sbb[2] - sbb[0], sbb[3] - sbb[1]
        sx = cx - sw // 2 - sbb[0]
        sy = 195 - sh // 2 - sbb[1]
        draw.text((sx + 1, sy + 1), sub, font=sfont, fill=(110, 14, 0), stroke_width=2, stroke_fill=(110, 14, 0))
        draw.text((sx, sy), sub, font=sfont, fill=(255, 240, 120), stroke_width=1, stroke_fill=(132, 22, 0))

        # Render single-line Footer centered inside y=557..572
        ffont = load_font(10, bold=True)
        fbb = draw.textbbox((0, 0), foot, font=ffont)
        fw, fh = fbb[2] - fbb[0], fbb[3] - fbb[1]
        fx = cx - fw // 2 - fbb[0]
        fy = 564 - fh // 2 - fbb[1]
        draw.text((fx, fy), foot, font=ffont, fill=(255, 206, 150))

        out_im = rgb.convert("RGBA")
        out_im.putalpha(orig_a)
        return out_im

    out: dict[str, dict[str, tuple[bytes, Image.Image]]] = {}
    specs = {
        "vi": {
            "undo": ("KHÔI PHỤC", 10, True),
            "hide": ("ẨN HẾT", 10, True),
            "ok": ("XÁC NHẬN", 11),
            "title": ("NHẬP SỐ LƯỢNG", 17),
            "dtt_footer": ("Quay Săn Đồ Hiếm nhận quà & Điểm mùa!", "100% miễn phí — đổi CD Boom bằng Vàng."),
            "blb_bg": (
                "HỘP QUÀ",
                "VẬT PHẨM HOT!",
                "Mở Hộp quà miễn phí nhận thưởng trực tiếp trên LANBoom!",
                "Đổi Hộp quà bằng Vàng tại Cửa Hàng Thời Gian.",
            ),
            "mc_bg": (
                "MỞ GẤU",
                "QUÀ CỰC HOT!",
                "Mở Gấu miễn phí — đổi Chìa bằng Vàng tại Cửa Hàng Thời Gian.",
            ),
        },
        "en": {
            "undo": ("RESTORE", 10, True),
            "hide": ("HIDE ALL", 10, True),
            "ok": ("OK", 12),
            "title": ("ENTER QUANTITY", 17),
            "dtt_footer": ("Spin Drop The Tem for rewards & Season Points!", "100% Free-to-Play — get Boom CD with Lucci."),
            "blb_bg": (
                "GIFT BOX",
                "HOT ITEMS!",
                "Open free Gift Boxes to win LANBoom rewards!",
                "Get Gift Boxes with free Lucci in Time Shop.",
            ),
            "mc_bg": (
                "GOM-GOM",
                "HOT PRIZES!",
                "Crack free Jars — get Keys with Lucci in Time Shop.",
            ),
        },
    }
    for lang, sp in specs.items():
        undo_im = render_4row_btn(clean_btn4, *sp["undo"])
        hide_im = render_4row_btn(clean_btn4, *sp["hide"])
        ok_im = render_5row_ok_btn(clean_ok5, *sp["ok"])
        bg_im = render_enterbg(clean_bg, *sp["title"])
        dtt_bg_im = patch_dtt_bg_footer(dtt_bg_base, *sp["dtt_footer"])
        dtt_ss_bg_im = patch_dtt_bg_footer(dtt_ss_bg_base, *sp["dtt_footer"])
        blb_bg_im = patch_bigluckbox_bg(blb_bg_base, *sp["blb_bg"])
        mc_bg_im = patch_marblecoin_bg(mc_bg_base, *sp["mc_bg"])
        out[lang] = {
            "FxContents:MagicMarket/S_BtUndo": (raw_btn4, undo_im),
            "FxContents:MagicMarket/S_BtHide": (raw_hide4, hide_im),
            "FxContents:MagicMarket/Img_Enterbg": (raw_bg, bg_im),
            "FxContents:MagicMarket/BtOk": (raw_ok5, ok_im),
            "FxContents:DailyMission/S_BtUndo": (raw_dm_undo, undo_im),
            "FxContents:DailyMission/S_BtHide": (raw_dm_hide, hide_im),
            "fx:Dialog/Dlg_TLShop_Btn_Undo": (raw_tl_undo, undo_im),
            "fx:Dialog/Dlg_TLShop_Btn_Hide": (raw_tl_hide, hide_im),
            "fx:DTT/DTT_ImgMainBg": (raw_dtt_bg, dtt_bg_im),
            "fx:DTT_seasonShop/DTT_ImgMainBg": (raw_dtt_ss_bg, dtt_ss_bg_im),
            "FxStage:Shop/S_DlgBigLuckBoxBg": (raw_blb_bg, blb_bg_im),
            "FxStage:Shop/MarbleCoin_Dlg_Back": (raw_mc_bg, mc_bg_im),
        }
    return out


def save_preview_sheet(kr_dir: Path, built: dict, out_path: Path) -> None:
    keys = [
        "FxContents:MagicMarket/S_BtUndo",
        "FxContents:MagicMarket/S_BtHide",
        "FxContents:MagicMarket/Img_Enterbg",
        "FxContents:MagicMarket/BtOk",
        "fx:Dialog/Dlg_TLShop_Btn_Undo",
        "fx:Dialog/Dlg_TLShop_Btn_Hide",
    ]
    rows = []
    for full in keys:
        pack, entry = full.split(":", 1)
        ko_raw = fba.extract_pack_entry(kr_dir / f"{pack}.idx", kr_dir / f"{pack}.idd", entry)
        assert ko_raw is not None
        ko_im = decode_first_frame(ko_raw)
        en_im = built["en"][full][1]
        vi_im = built["vi"][full][1]
        rows.append((full, [("KO", ko_im), ("EN", en_im), ("VI", vi_im)]))

    y = 20
    placed = []
    max_w = 1200
    for label, triplet in rows:
        scale = 2 if "Enterbg" in label else 3
        y += 30
        row_h = max(im.height * scale for _, im in triplet)
        row_w = sum(im.width * scale + 28 for _, im in triplet) + 40
        max_w = max(max_w, row_w)
        placed.append((label, scale, y, triplet))
        y += row_h + 26

    sheet = Image.new("RGBA", (max_w, y + 20), (24, 26, 32, 255))
    draw = ImageDraw.Draw(sheet)
    for label, scale, ry, triplet in placed:
        draw.text((20, ry - 24), f"{label} ({scale}x)", fill=(255, 230, 120, 255))
        x = 20
        for lang_lbl, im in triplet:
            sim = im.resize((im.width * scale, im.height * scale), Image.NEAREST)
            draw.text((x, ry - 12), lang_lbl, fill=(160, 220, 255, 255))
            sheet.alpha_composite(sim, (x, ry + 4))
            x += sim.width + 28

    out_path.parent.mkdir(parents=True, exist_ok=True)
    sheet.save(out_path)


def patch_csysstr_ssd(ssd_path: Path, lang: str) -> dict[str, tuple[str, str]]:
    """Patch target keys in a 949x-encoded `csysstr.ssd` in-place."""
    fixes = CSYSSTR_FIXES.get(lang, {})
    if not fixes:
        return {}
    orig = ssd_path.read_bytes()
    raw = c949x.ssi_read(orig)
    count = struct.unpack_from("<H", raw, 0)[0]
    p = 2
    out = bytearray(raw[:2])
    changed: dict[str, tuple[str, str]] = {}
    seen_keys: set[str] = set()
    for _ in range(count):
        k_bytes, p = c949x.lstr(raw, p)
        v_bytes, p = c949x.lstr(raw, p)
        k_str = c949x.decode(k_bytes)
        seen_keys.add(k_str)
        if k_str in fixes:
            old_str = c949x.decode(v_bytes)
            new_str = fixes[k_str]
            v_bytes = c949x.encode(new_str)
            changed[k_str] = (old_str, new_str)
        out += c949x.packed(k_bytes) + c949x.packed(v_bytes)
    if p != len(raw):
        raise ValueError(f"{ssd_path}: trailing bytes after pair table ({p} != {len(raw)})")
    # Append any missing non-stock keys (e.g. DTT_SeasonPointCategory_00..04)
    added = 0
    for k_str, new_str in fixes.items():
        if k_str.startswith("stock:") or k_str in seen_keys:
            continue
        out += c949x.packed(c949x.encode(k_str)) + c949x.packed(c949x.encode(new_str))
        changed[k_str] = ("<missing>", new_str)
        added += 1
    if added:
        struct.pack_into("<H", out, 0, count + added)
    ssd_path.write_bytes(c949x.ssi_write(orig, bytes(out)))
    return changed


def update_overrides_json(path: Path) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    for lang, mapping in CSYSSTR_FIXES.items():
        bucket = data.setdefault(lang, {})
        for k, v in mapping.items():
            bucket[k] = v
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def patch_ca_exe_unlock_flag(ca_exe: Path, target_va: int) -> str:
    """Unlock a `return false` (`xor al, al`) gate in `CA.exe` by flipping `32 c0` -> `b0 01`."""
    data = bytearray(ca_exe.read_bytes())
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    n_sec = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_sz = struct.unpack_from("<H", data, pe_off + 20)[0]
    image_base = struct.unpack_from("<I", data, pe_off + 52)[0]
    sec_off = pe_off + 24 + opt_sz
    file_off = None
    for i in range(n_sec):
        s = sec_off + i * 40
        vsz, va, rsz, rptr = struct.unpack_from("<4I", data, s + 8)
        lo = image_base + va
        if lo <= target_va < lo + max(vsz, rsz):
            file_off = rptr + (target_va - lo)
            break
    assert file_off is not None, f"VA {hex(target_va)} not found in PE sections"
    orig = b"\x55\x8b\xec\x51\x89\x4d\xfc\x32\xc0\x8b\xe5\x5d\xc3"
    patched = b"\x55\x8b\xec\x51\x89\x4d\xfc\xb0\x01\x8b\xe5\x5d\xc3"
    cur = bytes(data[file_off : file_off + len(orig)])
    if cur == patched:
        return "already-patched"
    assert cur == orig, f"Unexpected bytes at {hex(target_va)}: {cur.hex()}"
    data[file_off : file_off + len(patched)] = patched
    ca_exe.write_bytes(data)
    return "patched"


def patch_ca_exe_unlock_dailymission(ca_exe: Path) -> str:
    """Unlock `CDailyMissionMgr` toolbar button `BtDailyCa` (`kind 8`, VA `0x00496107`)."""
    return patch_ca_exe_unlock_flag(ca_exe, 0x00496100)


def patch_ca_exe_unlock_dtt_season_shop(ca_exe: Path) -> str:
    """Unlock `CDropTheTemMgr::IsSeasonShopEnabled` (`CDTTSeasonShopDlg`, VA `0x005cc037`)."""
    return patch_ca_exe_unlock_flag(ca_exe, 0x005CC030)


def patch_fxstock_names(game_dir: Path, lang: str) -> list[str]:
    """Patch specific `fxstock0..3.ini` item display names (949x) such as `VQMM_Glory` -> `Vé BingBing`."""
    renames = {
        "vi": {"VQMM_Glory": "Vé BingBing"},
        "en": {"VQMM_Glory": "BingBing Ticket"},
    }.get(lang, {})
    if not renames:
        return []
    patched = []
    for ini_path in sorted(game_dir.glob("fxstock*.ini")):
        orig = ini_path.read_bytes()
        raw = c949x.ssi_read(orig)
        n = struct.unpack_from("<I", raw, 0)[0]
        out, p = bytearray(raw[:4]), 4
        changed_here = False
        for _ in range(n):
            ln = struct.unpack_from("<I", raw, p + 5)[0]
            name_b = raw[p + 9 : p + 9 + ln]
            q = p + 9 + ln
            icon = struct.unpack_from("<I", raw, q + 12)[0]
            end = p + 129 + ln + icon
            name_s = c949x.decode(name_b)
            if name_s in renames:
                new_s = renames[name_s]
                name_b = c949x.encode(new_s)
                changed_here = True
                patched.append(f"{ini_path.name}: {name_s!r} -> {new_s!r}")
            out += raw[p : p + 5] + c949x.packed(name_b) + raw[q:end]
            p = end
        if p != len(raw):
            raise ValueError(f"{ini_path}: trailing bytes")
        if changed_here:
            ini_path.write_bytes(c949x.ssi_write(orig, bytes(out)))
    return patched


def _extract_rust_raw_bytes(rs_path: Path, const_name: str) -> bytes:
    """Extract `const <NAME>: &[u8] = br#\"...\"#;` from Rust source (single source of truth)."""
    text = rs_path.read_text(encoding="utf-8")
    marker = f"const {const_name}: &[u8] = br#\""
    start = text.index(marker) + len(marker)
    end = text.index("\"#;", start)
    return text[start:end].encode("utf-8")


def build_capass_tab_sprite(template_raw: bytes, label: str, font_size: int = 11) -> bytes:
    """Render a 5-state 121x51 CAPass category tab (reusing `CAMission/BT_Tap` i16 frame table).

    `CAMission/BT_Tap` is 121x51 (2-row checkbox/radio button: top 26px = unchecked, bottom 25px = checked).
    We paint clean purple/magenta glossy tabs (`96x24` centered inside 121px or full `96x25` left-aligned)
    with crisp outlined VI/EN labels so all 4 tabs (`TRANG CHỦ`, `PHẦN THƯỞNG`, `NHIỆM VỤ`, `CỬA HÀNG XU`)
    sit cleanly without overlapping the right-side title banner.
    """
    parsed = i16.parse(template_raw)
    w, h = 121, 51
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(im)
    font = load_font(font_size, bold=False)

    # Top half (y=0..25): unselected rich dark-purple tab; bottom half (y=26..50): active gold-magenta tab
    states = [
        (0, 24, (74, 38, 114, 255), (168, 112, 224, 255), (242, 232, 255, 255), (36, 14, 66, 255)),
        (26, 50, (255, 198, 42, 255), (255, 244, 178, 255), (72, 24, 96, 255), (255, 248, 210, 255)),
    ]
    probe = ImageDraw.Draw(im)
    ref_bbox = probe.textbbox((0, 0), "ABCD", font=font, stroke_width=2)
    ref_h = ref_bbox[3] - ref_bbox[1]
    bbox = probe.textbbox((0, 0), label, font=font, stroke_width=2)
    tw = bbox[2] - bbox[0]
    tx = round((90 - tw) / 2 - bbox[0])

    for y0, y1, fill_c, border_c, fg_c, stroke_c in states:
        draw.rounded_rectangle((1, y0 + 1, 89, y1 - 1), radius=7, fill=fill_c, outline=border_c, width=2)
        ty = round(y0 + ((y1 - y0) - ref_h) / 2 - ref_bbox[1])
        draw.text((tx, ty), label, font=font, fill=fg_c, stroke_width=2, stroke_fill=stroke_c)

    # `CAMission/BT_Tap` uses 1-bit colorkey transparency (no alpha channel): snap semi-transparent edge pixels.
    px = im.load()
    for yy in range(h):
        for xx in range(w):
            r, g, b, a = px[xx, yy]
            px[xx, yy] = (r, g, b, 255) if a >= 128 else (0, 0, 0, 0)

    # Encode with exact same 5-frame metadata as CAMission/BT_Tap (referencing single 121x51 atlas)
    return encode_single_frame(template_raw, im)


def build_capass_slotbg_sprite(kr_dir: Path) -> bytes:
    """Render a compact 84x66 purple-framed reward slot card (`CAPass/SlotBg`) for PointShop."""
    tpl = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CAMission/Img_Cover")
    assert tpl is not None
    orig = decode_first_frame(tpl)
    w, h = orig.size
    im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(im)
    cw, ch = min(w - 2, 82), min(h - 2, 64)
    draw.rounded_rectangle((0, 0, cw, ch), radius=6, fill=(48, 26, 78, 255), outline=(176, 124, 232, 255), width=2)
    draw.rounded_rectangle((4, 4, cw - 4, ch - 4), radius=4, fill=(32, 16, 56, 255), outline=(96, 62, 144, 255), width=1)
    # Snap alpha in case Img_Cover is 1-bit colorkey
    px = im.load()
    for yy in range(h):
        for xx in range(w):
            r, g, b, a = px[xx, yy]
            px[xx, yy] = (r, g, b, 255) if a >= 128 else (0, 0, 0, 0)
    return encode_single_frame(tpl, im)


def build_capass_dialog_bg(kr_dir: Path, title: str) -> bytes:
    """Build a spotless 320x226 glossy blue CAPass popup dialog (no input box or MagicMarket text)."""
    raw_bg, clean_bg = build_clean_enterbg(kr_dir)
    im = clean_bg.copy()
    draw = ImageDraw.Draw(im)
    # Paint over the `< [   ] >` quantity input box in the lower cyan body (y=120..168, x=20..300)
    # using the exact native cyan body color sampled cleanly from the cleanplate.
    body_c = im.getpixel((30, 185))
    draw.rectangle((18, 120, 302, 168), fill=body_c)
    im = render_enterbg(im, title, font_size=15)
    return encode_single_frame(raw_bg, im)


def build_capass_assets(kr_dir: Path, lang: str) -> dict[str, bytes]:
    """Build F6-09 CAPass tab sprites + slot card + clean dialogs + pre-mounted Lua UI scripts."""
    tpl = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CAMission/BT_Tap")
    assert tpl is not None
    labels = {
        "vi": ["TRANG CHỦ", "PHẦN THƯỞNG", "NHIỆM VỤ", "CỬA HÀNG XU"],
        "en": ["HOME", "REWARDS", "QUESTS", "COIN SHOP"],
    }[lang]
    dlg_titles = {
        "vi": ("XÁC NHẬN ĐỔI QUÀ", "NHẬN THƯỞNG"),
        "en": ("CONFIRM EXCHANGE", "REWARD RECEIVED"),
    }[lang]
    out: dict[str, bytes] = {}
    for idx, lbl in enumerate(labels):
        out[f"CAPass/Tab{idx}"] = build_capass_tab_sprite(tpl, lbl, font_size=9 if len(lbl) > 10 else 10)
    out["CAPass/SlotBg"] = build_capass_slotbg_sprite(kr_dir)
    out["CAPass/DlgBuy"] = build_capass_dialog_bg(kr_dir, dlg_titles[0])
    out["CAPass/DlgReward"] = build_capass_dialog_bg(kr_dir, dlg_titles[1])

    rs_path = REPO_ROOT / "rust/crates/kr-service/src/f6_live_events.rs"
    ui_lua = _extract_rust_raw_bytes(rs_path, "CAPASS_UIDATA_LUA")
    gs_lua = _extract_rust_raw_bytes(rs_path, "CAPASS_GAMESTART_LUA")
    for name in ("Quest/cCAPassUIData", "Quest/cCAPassUIData.luc", "Quest/cCAPassUIData.lua"):
        out[name] = ui_lua
    for name in ("Quest/cCAPassGameStart", "Quest/cCAPassGameStart.luc", "Quest/cCAPassGameStart.lua"):
        out[name] = gs_lua
    return out


def encode_new_i16(frames: list[Image.Image], unk: int = 0) -> bytes:
    """Encode 1..N equal-sized RGBA frames into a crisp CDataI16Alpha v2 (`0xC0` BGR24 + RLE mask) blob."""
    assert frames, "frames must not be empty"
    w, fh = frames[0].size
    nfr = len(frames)
    total_h = fh * nfr
    atlas = Image.new("RGBA", (w, total_h), (0, 0, 0, 0))
    for idx, fr in enumerate(frames):
        rgba_fr = fr.convert("RGBA")
        if rgba_fr.size != (w, fh):
            rgba_fr = rgba_fr.resize((w, fh), Image.LANCZOS)
        atlas.paste(rgba_fr, (0, idx * fh))

    raw = atlas.tobytes()
    pixels: list[bytes | None] = []
    for p in range(0, len(raw), 4):
        r, g, b, a = raw[p : p + 4]
        if a < 128:
            pixels.append(None)
        else:
            pixels.append(bytes((b, g, r)))

    color = bytearray()
    for start in range(0, len(pixels), 63):
        chunk = pixels[start : start + 63]
        j = 0
        while j < len(chunk):
            transparent = chunk[j] is None
            k = j + 1
            while k < len(chunk) and (chunk[k] is None) == transparent:
                k += 1
            color.append((0x80 if transparent else 0) | (k - j))
            if not transparent:
                color.extend(b"".join(chunk[j:k]))  # type: ignore[arg-type]
            j = k

    img_data = b"\xc0" + color
    out = bytearray()
    out.extend(struct.pack("<4I", nfr, 2, 1, unk))
    out.extend(struct.pack("<II", total_h, w))
    for i in range(nfr):
        out.extend(
            struct.pack("<12i", 0, 0, -1, 0, 0, i * fh, w, (i + 1) * fh, w, fh, 0, 0)
        )
    out.extend(struct.pack("<I", len(img_data)))
    out.extend(img_data)
    return bytes(out)


def _draw_glossy_btn_frames(
    w: int,
    h: int,
    label: str,
    palette: tuple[tuple[int, int, int], tuple[int, int, int], tuple[int, int, int]],
    font_size: int = 12,
    states: int = 5,
) -> list[Image.Image]:
    """Render glossy Boom-style multi-state button frames (`normal, hover, disabled, pressed, focus`)."""
    top_rgb, bot_rgb, border_rgb = palette
    font = load_font(font_size, bold=False)
    frames: list[Image.Image] = []
    for st in range(states):
        im = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        if st == 2:
            t_col, b_col, bd_col = (130, 145, 165), (92, 106, 126), (55, 68, 86)
            fg = (210, 222, 236, 255)
        elif st == 1:
            t_col = tuple(min(255, c + 24) for c in top_rgb)
            b_col = tuple(min(255, c + 18) for c in bot_rgb)
            bd_col = border_rgb
            fg = (255, 255, 255, 255)
        elif st == 3:
            t_col = tuple(max(0, c - 18) for c in top_rgb)
            b_col = tuple(max(0, c - 18) for c in bot_rgb)
            bd_col = border_rgb
            fg = (255, 248, 210, 255)
        else:
            t_col, b_col, bd_col = top_rgb, bot_rgb, border_rgb
            fg = (255, 255, 255, 255)

        d.rounded_rectangle((1, 1, w - 2, h - 2), radius=9, fill=b_col + (255,), outline=bd_col + (255,), width=2)
        d.rounded_rectangle((3, 3, w - 4, h // 2 + 2), radius=7, fill=t_col + (255,))
        bbox = d.textbbox((0, 0), label, font=font, stroke_width=2)
        tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
        tx = round((w - tw) / 2 - bbox[0])
        ty = round((h - th) / 2 - bbox[1]) + (1 if st == 3 else 0)
        d.text((tx, ty), label, font=font, fill=fg, stroke_width=2, stroke_fill=bd_col + (255,))
        frames.append(im)
    return frames


def _draw_dice_face(val: int, size: int = 64) -> Image.Image:
    im = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((4, 4, size - 4, size - 4), radius=12, fill=(252, 252, 255, 255), outline=(28, 62, 130, 255), width=3)
    d.rounded_rectangle((8, 8, size - 8, size // 2), radius=8, fill=(255, 255, 255, 190))
    c, lo, hi = size // 2, size // 4 + 3, size - size // 4 - 3
    pips = {
        1: [(c, c)],
        2: [(lo, lo), (hi, hi)],
        3: [(lo, lo), (c, c), (hi, hi)],
        4: [(lo, lo), (hi, lo), (lo, hi), (hi, hi)],
        5: [(lo, lo), (hi, lo), (c, c), (lo, hi), (hi, hi)],
        6: [(lo, lo), (hi, lo), (lo, c), (hi, c), (lo, hi), (hi, hi)],
    }[val]
    r = 6 if val == 1 else 5
    col = (225, 42, 54, 255) if val in (1, 4) else (24, 54, 128, 255)
    for px, py in pips:
        d.ellipse((px - r, py - r, px + r, py + r), fill=col, outline=(15, 28, 68, 255), width=1)
    return im


def build_camarble_board_image(lang: str = "vi") -> Image.Image:
    """Build 800x600 `Quest/Marble_main_Back2` aligned to exact IDA `sub_C473D0` 22 tile coords."""
    tiles = [
        (109, 129), (189, 117), (266, 124), (351, 133), (434, 116), (522, 112),
        (589, 125), (670, 162), (716, 238), (714, 308), (714, 381), (655, 428),
        (563, 439), (472, 463), (386, 468), (291, 454), (198, 456), (111, 445),
        (45, 402), (25, 327), (36, 253), (43, 181),
    ]
    im = Image.new("RGBA", (800, 600), (14, 72, 158, 255))
    d = ImageDraw.Draw(im)
    for y in range(600):
        t = y / 599.0
        r = int(20 + 26 * (1 - t))
        g = int(112 + 78 * (1 - t))
        b = int(204 + 44 * (1 - t))
        d.line((0, y, 799, y), fill=(r, g, b, 255))

    d.rounded_rectangle((8, 8, 791, 591), radius=22, fill=(18, 92, 184, 235), outline=(255, 218, 86, 255), width=4)
    d.rounded_rectangle((18, 68, 781, 540), radius=26, fill=(24, 138, 224, 255), outline=(145, 226, 255, 255), width=3)

    title = "CỜ TỶ PHÚ BOOM" if lang == "vi" else "CA MARBLE BOARD"
    f_title = load_font(24, bold=False)
    d.rounded_rectangle((220, 14, 580, 58), radius=16, fill=(255, 168, 24, 255), outline=(120, 48, 0, 255), width=3)
    tb = d.textbbox((0, 0), title, font=f_title, stroke_width=2)
    d.text((round(400 - (tb[2] - tb[0]) / 2 - tb[0]), round(36 - (tb[3] - tb[1]) / 2 - tb[1])), title, font=f_title, fill=(255, 255, 255, 255), stroke_width=2, stroke_fill=(110, 42, 0, 255))

    d.rounded_rectangle((112, 198, 668, 398), radius=22, fill=(12, 68, 146, 245), outline=(120, 214, 255, 255), width=3)
    f_sub = load_font(13, bold=True)
    d.text((135, 216), "PHẦN THƯỞNG MỐC" if lang == "vi" else "MILESTONE REWARDS", font=f_sub, fill=(255, 232, 118, 255), stroke_width=1, stroke_fill=(8, 32, 82, 255))
    d.text((135, 240), "Mốc 1 (1 lượt): +2.500 Vàng + Kim x5" if lang == "vi" else "Slot 1 (1 roll): +2,500 Lucci + Needle x5", font=load_font(11, bold=True), fill=(224, 245, 255, 255))
    d.text((135, 258), "Mốc 2 (3 lượt): +5.000 Vàng + Búa x2" if lang == "vi" else "Slot 2 (3 rolls): +5,000 Lucci + Hammer x2", font=load_font(11, bold=True), fill=(224, 245, 255, 255))
    d.text((238, 286), "LƯỢT ĐÃ TUNG" if lang == "vi" else "ROLLS", font=load_font(10, bold=True), fill=(170, 224, 255, 255))
    d.text((442, 216), "TUNG XÚC XẮC NHẬN QUÀ!" if lang == "vi" else "ROLL DICE FOR REWARDS!", font=f_sub, fill=(255, 232, 118, 255), stroke_width=1, stroke_fill=(8, 32, 82, 255))
    d.text((442, 240), "Chơi trận nhận thêm +1 xúc xắc" if lang == "vi" else "Finish matches for +1 dice", font=load_font(11, bold=True), fill=(210, 242, 255, 255))
    d.text((612, 274), "XÚC XẮC" if lang == "vi" else "DICE", font=load_font(10, bold=True), fill=(170, 224, 255, 255))

    pts = [(x + 20, y + 20) for (x, y) in tiles]
    for i in range(len(pts)):
        d.line((pts[i], pts[(i + 1) % len(pts)]), fill=(255, 224, 96, 220), width=7)

    f_num = load_font(12, bold=False)
    f_mini = load_font(9, bold=True)
    for idx, (tx, ty) in enumerate(tiles, start=1):
        cx, cy = tx + 20, ty + 20
        if idx == 1:
            fill, bd = (255, 198, 36, 255), (146, 62, 0, 255)
            tag = "START"
        elif idx % 2 == 0:
            fill, bd = (86, 214, 118, 255), (16, 104, 48, 255)
            tag = "+1K"
        else:
            fill, bd = (102, 192, 255, 255), (16, 68, 146, 255)
            tag = "+1.5K"
        d.rounded_rectangle((cx - 24, cy - 22, cx + 24, cy + 22), radius=10, fill=fill, outline=bd, width=2)
        ns = str(idx)
        nb = d.textbbox((0, 0), ns, font=f_num, stroke_width=1)
        d.text((round(cx - (nb[2] - nb[0]) / 2 - nb[0]), cy - 17), ns, font=f_num, fill=(255, 255, 255, 255), stroke_width=1, stroke_fill=bd)
        tb2 = d.textbbox((0, 0), tag, font=f_mini)
        d.text((round(cx - (tb2[2] - tb2[0]) / 2 - tb2[0]), cy + 3), tag, font=f_mini, fill=(14, 34, 72, 255))

    hint = "Bấm TUNG XÚC XẮC để di chuyển quanh 22 ô thưởng  |  Đóng góc phải dưới" if lang == "vi" else "Click ROLL DICE to advance around 22 tiles  |  Close bottom-right"
    d.text((34, 560), hint, font=load_font(12, bold=True), fill=(235, 248, 255, 255))
    return im


def build_f6_11_minigame_assets(
    kr_dir: Path,
    lang: str = "vi",
) -> tuple[dict[str, bytes], dict[str, bytes], dict[str, bytes]]:
    """Build F6-11 sprites for LuckyCard (VN), CAMarble (VI/EN), and Bingo (VN)."""
    desktop_out: dict[str, bytes] = {}
    contents_out: dict[str, bytes] = {}
    fx_out: dict[str, bytes] = {}
    vn116_dir = Path("/home/admin/boom/clients/vn-116")

    if (vn116_dir / "fx.idx").is_file() and (vn116_dir / "fx.idd").is_file():
        for entry in (
            "Dialog/DlgBinGoRewardPopup",
            "Dialog/DlgBinGoRewardNumber",
            "Dialog/DlgBinGoRewardBtOk",
        ):
            raw = fba.extract_pack_entry(vn116_dir / "fx.idx", vn116_dir / "fx.idd", entry)
            if raw:
                fx_out[entry] = raw
        lc_map = [
            ("LuckyCard/LuckyCard_1P2P", "Quest/Luckycard_1P2P"),
            ("LuckyCard/LuckyCard_CardButton", "Quest/LuckyCard_CardButton"),
            ("LuckyCard/LuckyCard_Count", "Quest/LuckyCard_Count"),
            ("LuckyCard/LuckyCard_Dlg_Back", "Quest/LuckyCard_Dlg_Back"),
            ("LuckyCard/LuckyCard_ResultButton", "Quest/LuckyCard_ResultButton"),
        ]
        for lc_name, q_name in lc_map:
            raw = fba.extract_pack_entry(vn116_dir / "fx.idx", vn116_dir / "fx.idd", lc_name)
            if raw:
                contents_out[lc_name] = raw
                desktop_out[q_name] = raw

    orig_bar = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", "GlobalUI/Marble_GlobalBar_Bt")
    if orig_bar is not None:
        bar_im = decode_first_frame(orig_bar).copy()
        bd = ImageDraw.Draw(bar_im)
        bg_col = bar_im.getpixel((10, 2))
        lbl = "CỜ TỶ PHÚ" if lang == "vi" else "MARBLE"
        f_bar = load_font(12, bold=False)
        for st in range(5):
            y0 = st * 29
            bd.rectangle((8, y0, 84, y0 + 28), fill=bg_col)
            fg = (150, 190, 230, 255) if st == 2 else ((255, 248, 160, 255) if st == 1 else (255, 255, 255, 255))
            stroke = (10, 38, 96, 255)
            bb = bd.textbbox((0, 0), lbl, font=f_bar, stroke_width=2)
            tx = round(8 + (76 - (bb[2] - bb[0])) / 2 - bb[0])
            ty = round(y0 + (29 - (bb[3] - bb[1])) / 2 - bb[1]) + (1 if st == 3 else 0)
            bd.text((tx, ty), lbl, font=f_bar, fill=fg, stroke_width=2, stroke_fill=stroke)
        bar_blob = encode_single_frame(orig_bar, bar_im)
        desktop_out["Quest/Marble_GlobalBar_Bt"] = bar_blob
        desktop_out["GlobalUI/Marble_GlobalBar_Bt"] = bar_blob

    board_blob = encode_new_i16([build_camarble_board_image(lang)])
    desktop_out["Quest/Marble_main_Back2"] = board_blob
    desktop_out["Quest/Marble_main_Back"] = board_blob
    desktop_out["Quest/Marble_main_Back3"] = board_blob

    bt1_lbl = "TUNG XÚC XẮC" if lang == "vi" else "ROLL DICE"
    bt1_wait = "ĐANG TUNG..." if lang == "vi" else "ROLLING..."
    desktop_out["Quest/Marble_main_Bt_1"] = encode_new_i16(
        _draw_glossy_btn_frames(124, 38, bt1_lbl, ((255, 194, 46), (235, 118, 12), (128, 46, 0)), font_size=12, states=5)
    )
    desktop_out["Quest/Marble_main_Bt_1_1"] = encode_new_i16(
        _draw_glossy_btn_frames(124, 38, bt1_wait, ((140, 158, 182), (102, 118, 140), (54, 68, 86)), font_size=12, states=1)
    )
    desktop_out["Quest/Marble_main_Bt_2"] = encode_new_i16(
        _draw_glossy_btn_frames(86, 32, "QUÀ MỐC 1" if lang == "vi" else "REWARD 1", ((78, 220, 120), (26, 158, 72), (12, 86, 38)), font_size=11, states=5)
    )
    desktop_out["Quest/Marble_main_Bt_3"] = encode_new_i16(
        _draw_glossy_btn_frames(86, 32, "QUÀ MỐC 2" if lang == "vi" else "REWARD 2", ((174, 112, 255), (112, 54, 212), (56, 20, 124)), font_size=11, states=5)
    )
    desktop_out["Quest/Marble_main_Bt_4"] = encode_new_i16(
        _draw_glossy_btn_frames(86, 32, "QUÀ MỐC 3" if lang == "vi" else "REWARD 3", ((255, 108, 126), (206, 42, 66), (118, 14, 32)), font_size=11, states=5)
    )
    desktop_out["Quest/Marble_Dlg_NM-ListBt_Exit"] = encode_new_i16(
        _draw_glossy_btn_frames(36, 32, "X", ((255, 102, 102), (206, 36, 46), (112, 14, 22)), font_size=14, states=5)
    )

    pawn = Image.new("RGBA", (42, 42), (0, 0, 0, 0))
    pd = ImageDraw.Draw(pawn)
    pd.ellipse((4, 4, 38, 38), fill=(255, 58, 72, 255), outline=(255, 255, 255, 255), width=3)
    pd.ellipse((11, 10, 31, 26), fill=(255, 232, 198, 255))
    pd.ellipse((15, 15, 19, 20), fill=(25, 25, 35, 255))
    pd.ellipse((23, 15, 27, 20), fill=(25, 25, 35, 255))
    desktop_out["Quest/Marble_main_Uni"] = encode_new_i16([pawn])

    arrow = Image.new("RGBA", (24, 24), (0, 0, 0, 0))
    ad = ImageDraw.Draw(arrow)
    ad.polygon([(12, 22), (2, 8), (8, 8), (8, 2), (16, 2), (16, 8), (22, 8)], fill=(255, 230, 32, 255), outline=(140, 72, 0, 255))
    desktop_out["Quest/Marble_main_arrow"] = encode_new_i16([arrow])

    stamp = Image.new("RGBA", (84, 32), (0, 0, 0, 0))
    sd = ImageDraw.Draw(stamp)
    sd.rounded_rectangle((2, 2, 82, 30), radius=6, fill=(210, 28, 42, 225), outline=(255, 235, 180, 255), width=2)
    st_lbl = "ĐÃ NHẬN" if lang == "vi" else "CLAIMED"
    f_st = load_font(11, bold=False)
    sb = sd.textbbox((0, 0), st_lbl, font=f_st)
    sd.text((round((84 - (sb[2] - sb[0])) / 2 - sb[0]), round((32 - (sb[3] - sb[1])) / 2 - sb[1])), st_lbl, font=f_st, fill=(255, 250, 225, 255))
    desktop_out["Quest/Marble_main_Stamp"] = encode_new_i16([stamp])

    digit_frames: list[Image.Image] = []
    f_dig = load_font(20, bold=False)
    for dch in "0123456789":
        di = Image.new("RGBA", (20, 28), (0, 0, 0, 0))
        dd = ImageDraw.Draw(di)
        db = dd.textbbox((0, 0), dch, font=f_dig, stroke_width=2)
        dd.text((round((20 - (db[2] - db[0])) / 2 - db[0]), round((28 - (db[3] - db[1])) / 2 - db[1])), dch, font=f_dig, fill=(255, 244, 130, 255), stroke_width=2, stroke_fill=(14, 42, 112, 255))
        digit_frames.append(di)
    desktop_out["Quest/Marble_Main_Count"] = encode_new_i16(digit_frames)

    dice_faces = [_draw_dice_face(v, 64) for v in range(1, 7)]
    desktop_out["Quest/Marble_dice"] = encode_new_i16(dice_faces)
    for idx, df in enumerate(dice_faces, start=1):
        desktop_out[f"Quest/Marble_dice_{idx}"] = encode_new_i16([df])

    cm_lua = b"function Init()\r\n  return 0\r\nend\r\n"
    for name in ("Quest/cCAMarble2", "Quest/cCAMarble2.luc", "Quest/cCAMarble2.lua"):
        contents_out[name] = cm_lua

    # Mirror Quest/Marble_* with exact `.bmp` / `.png` suffixes (CCtrlButton/CCAMarbleGameDlg
    # look up exact string names including `.bmp`/`.png` in PackFS!) into both FxDesktop and fx.
    extra_ext: dict[str, bytes] = {}
    for k, v in desktop_out.items():
        if k.startswith("Quest/Marble_"):
            extra_ext[k + ".bmp"] = v
            if k in ("Quest/Marble_main_Back2",) or k.startswith("Quest/Marble_dice_"):
                extra_ext[k + ".png"] = v
    desktop_out.update(extra_ext)
    for k, v in desktop_out.items():
        if k.startswith("Quest/Marble_"):
            fx_out[k] = v

    return desktop_out, contents_out, fx_out


def apply_to_game_dir(game_dir: Path, kr_dir: Path, lang: str = "vi") -> None:
    built = build_all_sprites(kr_dir)[lang]
    by_pack: dict[str, dict[str, bytes]] = {}
    for full, (orig_raw, im) in built.items():
        pack, entry = full.split(":", 1)
        by_pack.setdefault(pack, {})[entry] = encode_single_frame(orig_raw, im)

    # F6-09 CAPass labeled tabs + pre-mounted Lua scripts (zero WDA first-click race!)
    by_pack.setdefault("FxContents", {}).update(build_capass_assets(kr_dir, lang))

    # F6-11 Minigames (LuckyCard + CAMarble + Bingo) sprites
    f6_11_desktop, f6_11_contents, f6_11_fx = build_f6_11_minigame_assets(kr_dir, lang)
    by_pack.setdefault("FxDesktop", {}).update(f6_11_desktop)
    by_pack.setdefault("FxContents", {}).update(f6_11_contents)
    by_pack.setdefault("fx", {}).update(f6_11_fx)

    # F6-10 MagicBookMarket & UserMarket native Vietnamese sprites restored from vn-116/fx.idx
    vn116_dir = Path("/home/admin/boom/clients/vn-116")
    if (vn116_dir / "fx.idx").is_file() and (vn116_dir / "fx.idd").is_file():
        mbm_entries = [
            "MagicBookMarket/Stage",
            "UserMarket/Stage",
            "MagicBookMarket/MagicBookMarket_MoneyCount",
            "MagicBookMarket/MagicBookMarket_Chara00",
            "MagicBookMarket/MagicBookMarket_BtRechaCash",
            "MagicBookMarket/MagicBookMarket_TabSecretMarket",
            "MagicBookMarket/MagicBookMarket_BtItemSlot",
            "MagicBookMarket/MagicBookMarket_BtIMagicRegistration",
            "MagicBookMarket/MagicBookMarket_DlgmethodBuy",
            "MagicBookMarket/MagicBookMarket_DlgmethodRegistration",
            "UserMarket/UM_MoneyCount",
            "UserMarket/UM_MyItemPage",
            "UserMarket/UM_IconHOT",
            "UserMarket/UM_IconSale",
            "UserMarket/UM_Chara01",
            "UserMarket/UM_BtItemSlot01",
            "UserMarket/UM_BtItemSlot02",
            "UserMarket/UM_ScrNumBack",
            "UserMarket/UM_BtBuy",
            "UserMarket/UM_BtStop",
            "UserMarket/UM_BtHigh",
            "UserMarket/UM_BtLow",
            "UserMarket/UM_BtBack",
            "UserMarket/UM_TabMain",
            "UserMarket/UM_TabMyItem",
            "UserMarket/UM_BtItemRegistration",
            "UserMarket/UM_BtLucci",
            "UserMarket/UM_DlgLucci",
            "UserMarket/UM_BtLucciMax",
            "UserMarket/UM_DlgSaleRegistration",
            "UserMarket/UM_DlgSelectPopUp",
            "UserMarket/UM_DlgBuy",
        ]
        fx_pack = by_pack.setdefault("fx", {})
        stage_pack = by_pack.setdefault("FxStage", {})
        for entry in mbm_entries:
            raw = fba.extract_pack_entry(vn116_dir / "fx.idx", vn116_dir / "fx.idd", entry)
            if raw:
                fx_pack[entry] = raw
                if entry.endswith("/Stage"):
                    stage_pack[entry] = raw

    for pack, replacements in by_pack.items():
        idx_p = game_dir / f"{pack}.idx"
        idd_p = game_dir / f"{pack}.idd"
        fba.upsert_pack_entries(idx_p, idd_p, replacements)
        print(f"Patched {pack}.idx/.idd ({len(replacements)} entries): {sorted(replacements)}")

    ssd_path = game_dir / "csysstr.ssd"
    changed = patch_csysstr_ssd(ssd_path, lang)
    print(f"Patched {ssd_path} ({len(changed)} strings):")
    for k, (old_v, new_v) in sorted(changed.items()):
        print(f"  {k}: {old_v!r} -> {new_v!r}")

    stock_changes = patch_fxstock_names(game_dir, lang)
    if stock_changes:
        print("Patched fxstock names:", stock_changes)

    ca_exe = game_dir / "CA.exe"
    if ca_exe.is_file():
        st = patch_ca_exe_unlock_dailymission(ca_exe)
        print(f"CA.exe DailyMission unlock (0x00496107): {st}")
        st2 = patch_ca_exe_unlock_dtt_season_shop(ca_exe)
        print(f"CA.exe DTT SeasonShop unlock (0x005cc037): {st2}")


def main() -> None:
    ap = argparse.ArgumentParser(description="F6-03 L10n & MagicMarket/TLShop sprite polish")
    ap.add_argument("--kr-dir", type=Path, default=DEFAULT_KR_DIR)
    ap.add_argument("--preview", type=Path, help="Write KO|EN|VI comparison contact sheet PNG")
    ap.add_argument("--apply-game-dir", type=Path, help="Patch FxContents/fx packs + csysstr.ssd in target game dir")
    ap.add_argument("--lang", choices=("vi", "en"), default="vi")
    ap.add_argument("--update-overrides", action="store_true", help="Write string fixes into tools/l10n_v5_overrides.json")
    args = ap.parse_args()

    built = build_all_sprites(args.kr_dir)
    if args.preview:
        save_preview_sheet(args.kr_dir, built, args.preview)
        print(f"Saved preview sheet: {args.preview}")
    if args.update_overrides:
        update_overrides_json(DEFAULT_OVERRIDES)
        print(f"Updated overrides: {DEFAULT_OVERRIDES}")
    if args.apply_game_dir:
        apply_to_game_dir(args.apply_game_dir, args.kr_dir, args.lang)


if __name__ == "__main__":
    main()
