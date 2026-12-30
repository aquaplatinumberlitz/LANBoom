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
import hashlib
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
        "ChoiceGachaponCard0": "Chọn thẻ nhân vật để lật! Tốn 1 lượt BingBing mỗi lần.",
        "FindGachaponCoupon0": "Nhận vé BingBing từ Nhiệm vụ hàng ngày hoặc Tiệm Phiếu nha!",
        "ShuffleGachapon0": "Bấm SẮP XẾP LẠI để xáo thẻ nhân vật nha!",
        "SoldOutCoupon": "Hết vé rồi! Nhận thêm từ Nhiệm vụ hàng ngày hoặc Tiệm Phiếu nha.",
        "WelcomeGachapon0": "Quay BingBing thử vận may ngay nha!",
        "TimeLimitShop_PeriodItemName": "%1$s (%2$d ngày)",
        "MagicMarket_ProductionRewardName": "* Ngẫu nhiên 1 trong %1$d món",
        "MagicMarket_SynthesisTitleSub": "Món ghép hạn trên 1000 ngày thành vĩnh viễn.",
        "DailyMission_ToolTipCoin": "Nhiệm vụ Reset lúc 00:00 mỗi ngày!",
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
        "DTT_InitDate": "Reset: %04d/%02d/%02d",
        "DTT_RefreshTime": "phút nữa sẽ Reset",
        "DTT_ConfirmRefreshList": "Reset sẽ đổi danh sách đồ và tốn %d CD Boom.\r\nVẫn Reset nha?",
        "DTT_SlotLock_HelpMsg03": "<font style=bold>Khóa tự mở khi:</font>\r\n* Bạn đóng cửa sổ Thả Item\r\n* Danh sách tự đổi (nút Reset không tính)\r\n* Bạn nhận được món đang khóa\r\n* Tính năng ngừng đột ngột",
        "DTT_ConfirmBuySeasonPoint": "Dùng %d Điểm Season để đổi [%s] chứ?",
        "DTT_ErrNotEnoughSeasonPoint": "Điểm Season chưa đủ để đổi vật phẩm này.",
        "DTT_SeasonPointCollectionItem": "Đồ đổi Điểm Season",
        "DTT_SeasonPointDescription": "Tích lũy Điểm Season khi quay để đổi vật phẩm hiếm!",
        "DTT_SeasonPointCategory_00": "Tất cả",
        "DTT_SeasonPointCategory_01": "Vật phẩm",
        "DTT_SeasonPointCategory_02": "Trang bị",
        "DTT_SeasonPointCategory_03": "Thú cưng",
        "DTT_SeasonPointCategory_04": "Đặc biệt",
        "stock:8000281": "Vé BingBing",
        "MPCharSlot09": "Bóng mờ",
        "RPGDecoSlot09": "Bóng mờ",
        "PremiumSlotAdvMotionBlur": "Bóng mờ Plus",
        "statov_motioneffect": "Hiệu ứng Bóng mờ",
        "NeedMotionBlur": "Bóng mờ Plus phải xài chung với Bóng mờ.\r\nBạn muốn mua Bóng mờ hông?",
        "SureToDelMotionBlur": "Xóa Bóng mờ rồi thì Bóng mờ Plus cũng hết xài được.\r\nBạn vẫn muốn xóa hả?",
        "CAPass_Shop_Price": "Giá",
        "CAPass_Shop_TitlePrice": "Cần:",
        "CAPass_Shop_TitleRemainCoin": "Còn:",
        "MagicBookMarket_Material1": "N.Liệu 1",
        "MagicBookMarket_Material2": "N.Liệu 2",
        "MagicBookMarket_MagicBookPrice": "Giá sách",
        "MagicBookMarket_SoldItem": "%s đã mua sách %s. Bạn nhận được %d XU tiền bán sách.",
        "MagicBookMarket_CheckboxPrice": "%d Xu",
        "MagicBookMarket_MarketBuyDescMsg": "Kiểm tra kỹ nguyên liệu trước khi mua. Mua rồi không hủy hay hoàn tiền được.",
        "ItemPeriodChangeDlg_CouponDate": "Còn lại",
        "ExchangeDlgItem": "Đồ nhận",
        "ExchangeDlgLucci": "VÀNG nhận",
        "LuckyCard_SelectCard": "Chọn 1 trong 3 đôi vớ may mắn để nhận quà ngay!",
        "CCFesta_NoticeChatMsg": "[Lễ Hội Sáng Tạo]",
        "CCFesta_NoticeEndRemainEventTime": "Lễ Hội Sáng Tạo sắp kết thúc!",
        "CCFesta_NoticeOpenTimeMsg": "[Lễ Hội Sáng Tạo] Đấu trường đang mở! Vào chơi tích điểm lên hạng nha!",
        "CCFesta_NoticeStartRemainEventTime": "Lễ Hội Sáng Tạo sắp bắt đầu!",
        "CCFesta_Opentooltip": "Lễ Hội Sáng Tạo đang mở!",
        "CCFesta_NotInHappy": "Hiện chưa trong khung giờ Lễ Hội Sáng Tạo.",
        "CCFesta_CheckVote": "Bạn muốn bình chọn cho bản đồ Lễ Hội này chứ?",
        "CCFesta_VoteSuccess": "Bình chọn bản đồ Lễ Hội thành công!",
        "CCFesta_VoteChangeSuccess": "Đã đổi bình chọn bản đồ Lễ Hội thành công!",
        "CCFesta_NotExistTicket": "Bạn chưa có Phiếu bình chọn Lễ Hội (chơi trận để nhận).",
        "CCFesta_AlreadyVotedMap": "Bạn đã bình chọn cho bản đồ Lễ Hội này rồi.",
        "CustomMap_Festa_Desc": "Chơi bản đồ Lễ Hội Sáng Tạo để tích điểm lên hạng và nhận Phiếu bình chọn!",
        **{f"CCFestaNotice_GradeReward{i}": "Đạt mốc hạng tiếp theo để nhận thưởng Lễ Hội Sáng Tạo!" for i in range(1, 12)},
        **{f"CCFestaNotice_WinCountReward{i}": "Thắng trận Lễ Hội để tích điểm lên hạng cực nhanh!" for i in range(1, 12)},
        **{f"CCFestaNotice_PlayTimeReward{i}": "Thi đấu Lễ Hội Sáng Tạo để nhận Phiếu bình chọn bản đồ!" for i in range(1, 12)},
    },
    "en": {
        "ChoiceGachaponCard0": "Pick a character card to flip! Costs 1 BingBing ticket per spin.",
        "FindGachaponCoupon0": "Get BingBing tickets from Daily Missions or the Coupon Shop!",
        "ShuffleGachapon0": "Press Shuffle to mix up the character cards!",
        "SoldOutCoupon": "Out of tickets! Get more from Daily Missions or the Coupon Shop.",
        "WelcomeGachapon0": "Spin Lucky BingBing and test your luck!",
        "CCFesta_NoticeChatMsg": "[Creator Festa]",
        "CCFesta_NoticeEndRemainEventTime": "Creator Festa is ending soon!",
        "CCFesta_NoticeOpenTimeMsg": "[Creator Festa] Arena is LIVE! Join now to earn Festa Points & Rank!",
        "CCFesta_NoticeStartRemainEventTime": "Creator Festa starts soon!",
        "CCFesta_Opentooltip": "Creator Festa is LIVE!",
        "CCFesta_NotInHappy": "Creator Festa is currently closed.",
        "CCFesta_CheckVote": "Vote for this Creator Festa map?",
        "CCFesta_VoteSuccess": "Festa map vote submitted!",
        "CCFesta_VoteChangeSuccess": "Festa map vote updated!",
        "CCFesta_NotExistTicket": "You need a Festa Vote Ticket (play a Festa match to earn one).",
        "CCFesta_AlreadyVotedMap": "You already voted for this Creator Festa map.",
        "CustomMap_Festa_Desc": "Play Creator Festa maps to earn Festa Points, climb ranks, and vote!",
        **{f"CCFestaNotice_GradeReward{i}": "Reach the next Festa tier to earn Creator Festa rewards!" for i in range(1, 12)},
        **{f"CCFestaNotice_WinCountReward{i}": "Win Creator Festa matches to earn bonus Festa Points!" for i in range(1, 12)},
        **{f"CCFestaNotice_PlayTimeReward{i}": "Play Creator Festa matches to earn Map Vote Tickets!" for i in range(1, 12)},
        "MagicMarket_ProductionRewardName": "* Random 1 of %1$d items",
        "MagicMarket_SynthesisTitleSub": "Items fused over 1,000 days become permanent.",
        "DailyMission_ToolTipCoin": "Missions reset daily at 00:00!",
        "DailyMission_TapMission": "Missions",
        "DailyMission_TapShop": "Shop",
        "DMPoint": "Drop",
        "DTT_MyPoint": "Points",
        "DTT_SpinCount": "%d CD",
        "DTT_SlotLockCount": "%d CD",
        "DTT_InitDate": "Reset: %04d/%02d/%02d",
        "DTT_RefreshTime": "min until Reset",
        "DTT_SeasonPointCategory_00": "All",
        "DTT_SeasonPointCategory_01": "Items",
        "DTT_SeasonPointCategory_02": "Gear",
        "DTT_SeasonPointCategory_03": "Pets",
        "DTT_SeasonPointCategory_04": "Special",
        "stock:8000281": "BingBing Ticket",
        "MagicBookMarket_Material1": "Mat. 1",
        "MagicBookMarket_Material2": "Mat. 2",
        "MagicBookMarket_MagicBookPrice": "Price",
        "MagicBookMarket_SoldItem": "%s bought %s book. You received %d Cash.",
        "MagicBookMarket_CheckboxPrice": "%d Cash",
        "ItemPeriodChangeDlg_CouponDate": "Time left",
        "ExchangeDlgItem": "Received",
        "ExchangeDlgLucci": "Lucci",
        "LuckyCard_SelectCard": "Pick 1 of 3 lucky stockings to claim your prize!",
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
    # Guard against `i16.encode()` bug on `0xC1` (inverted alpha where `a_raw == 0` means 100% OPAQUE!):
    # `i16.encode()` treats `(0, 0, 0, a_raw=0)` as a transparent RLE skip run (`0x80`), punching holes
    # through opaque pure-black pixels (e.g., the LED checkerboard inside F6-05 `000` counter boxes!).
    # Nudging `(0, 0, 0, 0)` -> `(1, 1, 2, 0)` preserves 100% opaque black with zero bleed-through.
    parsed = i16.parse(orig_raw)
    if parsed["images"] and parsed["images"][0] and (parsed["images"][0][0] & 0xC1) == 0xC1:
        ba = bytearray(rgba.tobytes())
        for i in range(0, len(ba), 4):
            if ba[i] == 0 and ba[i + 1] == 0 and ba[i + 2] == 0 and ba[i + 3] == 0:
                ba[i] = 1
                ba[i + 1] = 1
                ba[i + 2] = 2
        return i16.encode(orig_raw, [bytes(ba)])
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
    raw_dtt_shop_back = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT_seasonShop/Shop_Back")
    raw_dtt_btn_shop = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT_seasonShop/Btn_SeasonShop")
    raw_dtt_ref_high = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT/DTT_BtRefreshHigh")
    raw_dtt_ref_low = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "DTT/DTT_BtRefreshLower")
    raw_blb_bg = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/S_DlgBigLuckBoxBg")
    raw_mc_bg = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/MarbleCoin_Dlg_Back")
    raw_shop_main_bg = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/ShopMainBG")
    raw_shop_s_main = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/S_Main")
    assert (
        raw_dtt_bg
        and raw_dtt_ss_bg
        and raw_dtt_shop_back
        and raw_dtt_btn_shop
        and raw_dtt_ref_high
        and raw_dtt_ref_low
        and raw_blb_bg
        and raw_mc_bg
        and raw_shop_main_bg
        and raw_shop_s_main
    )
    dtt_bg_base = decode_first_frame(raw_dtt_bg)
    dtt_ss_bg_base = decode_first_frame(raw_dtt_ss_bg)
    dtt_shop_back_base = decode_first_frame(raw_dtt_shop_back)
    dtt_btn_shop_base = decode_first_frame(raw_dtt_btn_shop)
    dtt_ref_high_base = decode_first_frame(raw_dtt_ref_high)
    dtt_ref_low_base = decode_first_frame(raw_dtt_ref_low)
    blb_bg_base = decode_first_frame(raw_blb_bg)
    mc_bg_base = decode_first_frame(raw_mc_bg)
    shop_main_bg_base = decode_first_frame(raw_shop_main_bg)
    shop_s_main_base = decode_first_frame(raw_shop_s_main)

    def _draw_neon_title(vis: Image.Image, text: str, cx: int, cy: int, font_size: int) -> Image.Image:
        """Render crisp synthwave cyan-to-lavender neon title with dark navy outline & soft glow."""
        font = load_font(font_size, bold=False)
        w, h = vis.size
        layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        bb = d.textbbox((0, 0), text, font=font, stroke_width=4)
        tw, th = bb[2] - bb[0], bb[3] - bb[1]
        tx = round(cx - tw / 2 - bb[0])
        ty = round(cy - th / 2 - bb[1])
        # Soft cyan outer glow + dark navy thick outline matching original KR `드랍더템`
        d.text((tx, ty + 2), text, font=font, fill=(14, 34, 96, 255), stroke_width=6, stroke_fill=(44, 186, 255, 175))
        d.text((tx, ty), text, font=font, fill=(255, 255, 255, 255), stroke_width=4, stroke_fill=(12, 34, 92, 255))
        # Apply vertical cyan -> white -> pink-lavender neon gradient inside letter fill
        mask_im = Image.new("L", (w, h), 0)
        md = ImageDraw.Draw(mask_im)
        md.text((tx, ty), text, font=font, fill=255)
        grad = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        gp = grad.load()
        y_top = max(0, ty + bb[1])
        y_bot = min(h - 1, ty + bb[3])
        span = max(1, y_bot - y_top)
        for yy in range(y_top, y_bot + 1):
            t = (yy - y_top) / span
            if t < 0.55:
                k = t / 0.55
                col = (int(66 + 174 * k), int(236 + 14 * k), 255, 255)
            else:
                k = (t - 0.55) / 0.45
                col = (int(240 + 10 * k), int(250 - 94 * k), 255, 255)
            for xx in range(max(0, tx + bb[0] - 2), min(w, tx + bb[2] + 2)):
                gp[xx, yy] = col
        layer.paste(grad, (0, 0), mask_im)
        return Image.alpha_composite(vis, layer)

    def patch_dtt_bg_clean(base_im: Image.Image, title: str, line1: str, line2: str) -> Image.Image:
        """Rebuild `DTT/DTT_ImgMainBg` 100% from original KR glass pixels (ZERO Nano Banana seam/artifact!)."""
        r, g, b, a_raw = base_im.split()
        a_vis = a_raw.point(lambda v: 255 - v)
        vis = Image.merge("RGBA", (r, g, b, a_vis))
        vpx = vis.load()
        # 1) Erase Korean `드랍더템` glyphs AND outer cyan halo (`x=52..334, y=78..172`) using exact
        #    original KR glass scanlines while keeping both white 4-point stars, equalizer bars (y<=83),
        #    and top concentric CD glow rings (y<=84) completely untouched!
        for y in range(78, 173):
            left_px = vpx[40, y]   # inside top-left diagonal glass sheen
            right_px = vpx[342, y] # main dark-blue glass outside diagonal sheen
            diag_x = 191.0 - 1.18 * y
            for x in range(52, 335):
                # Keep left star (cx=62, cy=83) & right star (cx=321, cy=83) intact
                if abs(x - 62) + abs(y - 83) <= 13:
                    continue
                if abs(x - 321) + abs(y - 83) <= 13:
                    continue
                # Keep equalizer bars (x=88..134, y<=84) & top CD ring (x=200..294, y<=85) intact,
                # and softly feather their bottom edge across y=85..90 so there is ZERO hard horizontal cut!
                in_top_deco = 86 <= x <= 136 or 202 <= x <= 292
                if y <= 84 and in_top_deco:
                    continue
                # Compute exact clean glass color at (x, y)
                if x <= diag_x - 2:
                    clean = left_px
                elif x >= diag_x + 2:
                    clean = right_px
                else:
                    t = (x - (diag_x - 2)) / 4.0
                    clean = tuple(int(left_px[c] * (1.0 - t) + right_px[c] * t) for c in range(4))
                # Softly feather top 6px (y=78..83) outside kept icons & bottom 6px (y=85..90) under kept icons
                if y < 84:
                    cur = vpx[x, y]
                    ft = (y - 78) / 6.0
                    vpx[x, y] = tuple(int(cur[c] * (1.0 - ft) + clean[c] * ft) for c in range(4))
                elif in_top_deco and y <= 90:
                    cur = vpx[x, y]
                    ft = (y - 84) / 6.0
                    vpx[x, y] = tuple(int(cur[c] * (1.0 - ft) + clean[c] * ft) for c in range(4))
                else:
                    vpx[x, y] = clean
        # 2) Erase ONLY Korean footer (`x=174..502, y=476..524`) sampling clean per-scanline KR pixel
        for y in range(476, 525):
            amb = vpx[168, y]
            for x in range(174, 502):
                vpx[x, y] = amb

        # 3) Draw crisp neon title (`THẢ ITEM` / `DROP THE TEM`) sitting right under the equalizer & CD ring
        #    matching the exact height & y-band (`y=84..154`) of original KR `드랍더템`!
        vis = _draw_neon_title(vis, title, cx=192, cy=110, font_size=50 if len(title) <= 10 else 34)
        text_layer = Image.new("RGBA", vis.size, (0, 0, 0, 0))
        td = ImageDraw.Draw(text_layer)
        font = load_font(11, bold=True)
        cx = 338
        for text, ty in ((line1, 482), (line2, 498)):
            bb = td.textbbox((0, 0), text, font=font, stroke_width=1)
            tw = bb[2] - bb[0]
            tx = round(cx - tw / 2 - bb[0])
            td.text((tx, ty), text, font=font, fill=(198, 236, 255, 255), stroke_width=1, stroke_fill=(6, 18, 48, 255))
        vis = Image.alpha_composite(vis, text_layer)

        vr, vg, vb, va = vis.split()
        return Image.merge("RGBA", (vr, vg, vb, va.point(lambda v: 255 - v)))

    def patch_dtt_season_shop_back(base_im: Image.Image, title: str) -> Image.Image:
        """Rebuild `DTT_seasonShop/Shop_Back` 100% from original KR glass scanlines (ZERO seam!)."""
        r, g, b, a_raw = base_im.split()
        a_vis = a_raw.point(lambda v: 255 - v)
        vis = Image.merge("RGBA", (r, g, b, a_vis))
        vpx = vis.load()
        # Original KR `Shop_Back` is 100% horizontally uniform across x=198..475 (both RGB and alpha!),
        # keeping the original glowing top blue border & left/right pairs of cyan stars intact!
        for y in range(0, 56):
            ref = vpx[515, y]
            for x in range(198, 476):
                vpx[x, y] = ref
        vis = _draw_neon_title(vis, title, cx=337, cy=28, font_size=28)
        vr, vg, vb, va = vis.split()
        return Image.merge("RGBA", (vr, vg, vb, va.point(lambda v: 255 - v)))

    def patch_dtt_btn_season_shop(base_im: Image.Image, top_lbl: str, main_lbl: str) -> Image.Image:
        """Rebuild 5-state `DTT_seasonShop/Btn_SeasonShop` (`162x305`, `0xC1`) from original KR gold button."""
        r, g, b, a_raw = base_im.split()
        a_vis = a_raw.point(lambda v: 255 - v)
        vis = Image.merge("RGBA", (r, g, b, a_vis))
        vpx = vis.load()
        f_top = load_font(10, bold=True)
        f_main = load_font(18, bold=False)
        # Per-state main text colors matching original KR golden button states (0=norm,1=hover,2=dis,3=press,4=focus)
        main_styles = (
            ((152, 62, 10, 255), (255, 236, 178, 255)),
            ((134, 52, 6, 255), (235, 206, 148, 255)),
            ((158, 108, 76, 255), (222, 188, 158, 255)),
            ((160, 68, 12, 255), (255, 246, 202, 255)),
            ((160, 68, 12, 255), (255, 248, 210, 255)),
        )
        layer = Image.new("RGBA", vis.size, (0, 0, 0, 0))
        ld = ImageDraw.Draw(layer)
        for st in range(5):
            y0 = st * 61
            # 1) Cleanplate top dark-brown `시즌 포인트` span (`x=12..87, y=y0+5..y0+22`) using exact brown interior at x=88
            for y in range(y0 + 5, y0 + 23):
                ref = vpx[88, y]
                for x in range(12, 88):
                    vpx[x, y] = ref
            # 2) Cleanplate bottom gold `시즌상점가기` span (`x=10..152, y=y0+25..y0+55`) smoothly from edge pixels
            #    (preserving 100% of the rounded outer rim and warm diagonal gold bevel!)
            for y in range(y0 + 25, y0 + 56):
                c_l = vpx[8, y]
                c_r = vpx[154, y]
                for x in range(10, 152):
                    t = (x - 10) / 142.0
                    vpx[x, y] = tuple(int(c_l[k] * (1.0 - t) + c_r[k] * t) for k in range(4))
            # Render `ĐIỂM SEASON` cleanly centered in x=10..87 (matching `SP` color on the right)
            tb = ld.textbbox((0, 0), top_lbl, font=f_top)
            tw, th = tb[2] - tb[0], tb[3] - tb[1]
            tx = round(10 + (78 - tw) / 2 - tb[0])
            ty = round(y0 + 13 - th / 2 - tb[1])
            top_col = (210, 194, 168, 255) if st == 2 else (255, 238, 198, 255)
            ld.text((tx, ty), top_lbl, font=f_top, fill=top_col)
            # Render `SHOP 4 MÙA` cleanly centered in x=8..154, y=y0+25..y0+55
            fg, st_col = main_styles[st]
            mb = ld.textbbox((0, 0), main_lbl, font=f_main, stroke_width=2)
            mw, mh = mb[2] - mb[0], mb[3] - mb[1]
            mx = round(81 - mw / 2 - mb[0])
            my = round(y0 + 40 - mh / 2 - mb[1]) + (1 if st == 3 else 0)
            ld.text((mx, my), main_lbl, font=f_main, fill=fg, stroke_width=2, stroke_fill=st_col)
        vis = Image.alpha_composite(vis, layer)
        vr, vg, vb, va = vis.split()
        return Image.merge("RGBA", (vr, vg, vb, va.point(lambda v: 255 - v)))

    def patch_dtt_refresh_btn(base_im: Image.Image, label: str, is_high: bool) -> Image.Image:
        """Rebuild 5-state `DTT_BtRefreshHigh` / `Lower` (`105x140`, `0xC1`) preserving 100% original KR rim/curves!"""
        r, g, b, a_raw = base_im.split()
        a_vis = a_raw.point(lambda v: 255 - v)
        vis = Image.merge("RGBA", (r, g, b, a_vis))
        vpx = vis.load()
        font = load_font(12, bold=True)
        fg_map = (
            ((66, 20, 128, 255), (62, 18, 120, 255), (96, 86, 114, 255), (54, 14, 110, 255), (66, 20, 128, 255))
            if is_high
            else ((20, 44, 136, 255), (18, 38, 124, 255), (84, 92, 114, 255), (16, 32, 112, 255), (20, 44, 136, 255))
        )
        layer = Image.new("RGBA", vis.size, (0, 0, 0, 0))
        ld = ImageDraw.Draw(layer)
        for st in range(5):
            y0 = st * 28
            # Cleanplate ONLY flat interior text span (`x=34..92, y=y0+5..y0+21`) sampling from clean interior
            # column `x=33` (just right of the CD icon) — NEVER touches rounded corners or bottom white highlight!
            for y in range(y0 + 5, y0 + 22):
                col = vpx[33, y]
                for x in range(34, 93):
                    vpx[x, y] = col
            bb = ld.textbbox((0, 0), label, font=font)
            tw, th = bb[2] - bb[0], bb[3] - bb[1]
            tx = round(34 + (58 - tw) / 2 - bb[0])
            ty = round(y0 + 13 - th / 2 - bb[1]) + (1 if st == 3 else 0)
            ld.text((tx, ty), label, font=font, fill=fg_map[st])
        vis = Image.alpha_composite(vis, layer)
        vr, vg, vb, va = vis.split()
        return Image.merge("RGBA", (vr, vg, vb, va.point(lambda v: 255 - v)))

    def patch_shop_bubble_banner(base_im: Image.Image, lang_key: str, is_s_main: bool) -> Image.Image:
        """Rebuild `Shop/ShopMainBG` & `Shop/S_Main` speech bubble (`Chơi vui hơn / với item!`)."""
        orig_a = base_im.getchannel("A")
        rgb = base_im.convert("RGB")
        px = rgb.load()
        if is_s_main:
            bg = px[95, 26]
            for y in range(27, 107):
                for x in range(48, 142):
                    px[x, y] = bg
            y_start = 47 if lang_key == "vi" else 45
        else:
            for y in range(150, 238):
                bg = px[32, y]
                for x in range(34, 158):
                    r0, g0, b0 = px[x, y]
                    if abs(r0 - bg[0]) > 3 or abs(g0 - bg[1]) > 3 or abs(b0 - bg[2]) > 3:
                        px[x, y] = bg
            y_start = 174 if lang_key == "vi" else 171
        dr = ImageDraw.Draw(rgb)
        lines = ("Chơi vui hơn", "với item!") if lang_key == "vi" else ("More fun", "with items!")
        f = load_font(15 if lang_key == "vi" else 17, bold=False)
        line_gap = 21 if lang_key == "vi" else 23
        for idx, line in enumerate(lines):
            bb = dr.textbbox((0, 0), line, font=f)
            tw = bb[2] - bb[0]
            tx = 95 - tw // 2 - bb[0]
            ty = y_start + idx * line_gap - bb[1]
            dr.text((tx, ty + 1), line, font=f, fill=(232, 246, 255))
            dr.text((tx, ty), line, font=f, fill=(10, 48, 128))
        out_im = rgb.convert("RGBA")
        out_im.putalpha(orig_a)
        return out_im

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

    def patch_marblecoin_bg(base_im: Image.Image, lang_key: str, foot: str) -> Image.Image:
        # `Shop/MarbleCoin_Dlg_Back` (`571x578`, inverted alpha `0` = opaque).
        # Composite the Nano Banana localized 3D artwork (`marblecoin_{vi,en}.jpg`) onto the
        # interior opaque machine pixels (`a_vis >= 240`) so outer transparency & alpha edges
        # remain 100% pixel-identical to original KR `0xC1`!
        orig_a = base_im.getchannel("A")
        vis_a = orig_a.point(lambda v: 255 - v)
        rgb = base_im.convert("RGB")
        nb_path = REPO_ROOT / f"tools/assets/f6_cleanplates/marblecoin_{lang_key}.jpg"
        if nb_path.is_file():
            nb = Image.open(nb_path).convert("RGB").resize(rgb.size, Image.LANCZOS)
            # Blend Nano Banana artwork inside the opaque title+ribbon (y=120..215) and bottom red bar (y=548..576)
            # plus keep 100% original bears, bowl, rainbow rays, and 0..500 gauge crisp!
            rpx, npx, apx = rgb.load(), nb.load(), vis_a.load()
            for y in range(rgb.height):
                in_title = 128 <= y <= 212
                in_foot = 550 <= y <= 576
                if not (in_title or in_foot):
                    continue
                for x in range(rgb.width):
                    if apx[x, y] >= 240:
                        if in_title and 155 <= x <= 415:
                            rpx[x, y] = npx[x, y]
                        elif in_foot and 90 <= x <= 480:
                            rpx[x, y] = npx[x, y]

        draw = ImageDraw.Draw(rgb)
        cx = 285
        # Render crisp single-line Footer centered inside y=555..572
        ffont = load_font(10, bold=True)
        fbb = draw.textbbox((0, 0), foot, font=ffont)
        fw, fh = fbb[2] - fbb[0], fbb[3] - fbb[1]
        fx = cx - fw // 2 - fbb[0]
        fy = 563 - fh // 2 - fbb[1]
        draw.text((fx + 1, fy + 1), foot, font=ffont, fill=(88, 12, 0))
        draw.text((fx, fy), foot, font=ffont, fill=(255, 224, 175))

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
            "dtt_main": ("THẢ ITEM", "Quay Thả Item săn đồ hiếm & Điểm Season!", "100% miễn phí — đổi CD Boom bằng Vàng."),
            "dtt_season_title": "SHOP 4 MÙA",
            "dtt_btn_shop": ("ĐIỂM SEASON", "SHOP 4 MÙA"),
            "dtt_reset": "RESET",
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
            "dtt_main": ("DROP THE TEM", "Spin Drop The Tem for rewards & Season Points!", "100% Free-to-Play — get Boom CD with Lucci."),
            "dtt_season_title": "SEASON SHOP",
            "dtt_btn_shop": ("SEASON PTS", "SEASON SHOP"),
            "dtt_reset": "RESET",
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
        dtt_bg_im = patch_dtt_bg_clean(dtt_bg_base, *sp["dtt_main"])
        dtt_ss_bg_im = patch_dtt_bg_clean(dtt_ss_bg_base, *sp["dtt_main"])
        dtt_shop_back_im = patch_dtt_season_shop_back(dtt_shop_back_base, sp["dtt_season_title"])
        dtt_btn_shop_im = patch_dtt_btn_season_shop(dtt_btn_shop_base, *sp["dtt_btn_shop"])
        dtt_ref_high_im = patch_dtt_refresh_btn(dtt_ref_high_base, sp["dtt_reset"], is_high=True)
        dtt_ref_low_im = patch_dtt_refresh_btn(dtt_ref_low_base, sp["dtt_reset"], is_high=False)
        blb_bg_im = patch_bigluckbox_bg(blb_bg_base, *sp["blb_bg"])
        mc_bg_im = patch_marblecoin_bg(mc_bg_base, lang, sp["mc_bg"][2])
        shop_main_bg_im = patch_shop_bubble_banner(shop_main_bg_base, lang, is_s_main=False)
        shop_s_main_im = patch_shop_bubble_banner(shop_s_main_base, lang, is_s_main=True)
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
            "fx:DTT_seasonShop/Shop_Back": (raw_dtt_shop_back, dtt_shop_back_im),
            "fx:DTT_seasonShop/Btn_SeasonShop": (raw_dtt_btn_shop, dtt_btn_shop_im),
            "fx:DTT/DTT_BtRefreshHigh": (raw_dtt_ref_high, dtt_ref_high_im),
            "fx:DTT/DTT_BtRefreshLower": (raw_dtt_ref_low, dtt_ref_low_im),
            "FxStage:Shop/S_DlgBigLuckBoxBg": (raw_blb_bg, blb_bg_im),
            "FxStage:Shop/MarbleCoin_Dlg_Back": (raw_mc_bg, mc_bg_im),
            "FxStage:Shop/ShopMainBG": (raw_shop_main_bg, shop_main_bg_im),
            "FxStage:Shop/S_Main": (raw_shop_s_main, shop_s_main_im),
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


def _pe_va_to_raw(data: bytes, target_va: int) -> int:
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    n_sec = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_sz = struct.unpack_from("<H", data, pe_off + 20)[0]
    image_base = struct.unpack_from("<I", data, pe_off + 52)[0]
    sec_off = pe_off + 24 + opt_sz
    for i in range(n_sec):
        s = sec_off + i * 40
        vsz, va, rsz, rptr = struct.unpack_from("<4I", data, s + 8)
        lo = image_base + va
        if lo <= target_va < lo + max(vsz, rsz):
            return rptr + (target_va - lo)
    raise ValueError(f"VA {hex(target_va)} not found in PE sections")


def patch_offline_map_thumbnails(ca_exe: Path) -> str:
    """Keep native map cards; use the no-preview path on the offline 00967 copy."""
    data = bytearray(ca_exe.read_bytes())
    start = _pe_va_to_raw(data, 0x005B7210)
    routine = data[start:start + 0x175]
    # Only this thumbnail routine calls the missing viewer on card creation.
    # Fall through to its existing early return; do not change the shared viewer.
    branch = 0x005B723E - 0x005B7210
    old, new = bytes.fromhex("7505"), bytes.fromhex("9090")
    current = routine[branch:branch + 2]
    routine[branch:branch + 2] = old
    if (current not in (old, new) or hashlib.sha256(routine).hexdigest() !=
            "8291ae7617790f63a7bf5420f836ea77a856ec3fab30ca5655de49fe29d0febf"):
        raise ValueError("Unexpected 00967 CustomMap thumbnail routine")
    if current == new:
        return "already-patched"
    data[start + branch:start + branch + 2] = new
    ca_exe.write_bytes(data)
    return "patched"


def patch_ca_exe_two_dropdowns(ca_exe: Path) -> str:
    """Consolidate Lobby F6 buttons into 2 clean server-controlled dropdowns (Group 0 + Group 1).

    - Dropdown #1 (Group 0, native `sub_BF4EA0`): Basket, MMarble, MarbleCoin, BigLuckBox,
      TLShop, BingBing, DropTheTem (7 items, toggled individually by `S->C 719` group 0).
    - Dropdown #2 (Group 1, `sub_BF3500` + `sub_BF3D10`): DailyMission (`1,8`), CAMission (`1,9`),
      plus folded MagicMarket (`6006`, gated by `kind 11`), CAPass (`6046`, gated by `kind 12`),
      MagicBookMarket (`6023`, gated by `kind 13`), and CAMarble (`6037`, gated by `kind 10`).
    - Suppresses the 4 cluttered standalone bar buttons (`6006`, `6046`, `6023`, `6037`) so the
      Lobby bottom toolbar stays spotless with only 2 dropdowns!
    """
    data = bytearray(ca_exe.read_bytes())

    def rel32(from_va: int, to_va: int) -> bytes:
        return struct.pack("<i", to_va - (from_va + 5))

    cave_va = 0x0225D200
    str_va = 0x0225D4C0

    # 1. Build null-terminated sprite path + control label strings at `str_va`
    s_blob = bytearray()
    str_addrs: dict[str, int] = {}
    for key, text in (
        ("mm", b"F6Menu/MagicMarket\x00"),
        ("cp", b"F6Menu/CAPass\x00"),
        ("mb", b"F6Menu/MagicBook\x00"),
        ("cm", b"F6Menu/CAMarble\x00"),
        ("mm_lbl", b"MagicMarket Button\x00"),
        ("cp_lbl", b"CAPass Button\x00"),
        ("mb_lbl", b"MagicBook Button\x00"),
        ("cm_lbl", b"CAMarble Button\x00"),
    ):
        str_addrs[key] = str_va + len(s_blob)
        s_blob.extend(text)

    # Folded Dropdown #2 items:
    # - `gate_kind`: checked by `sub_491940(gate_kind)` (`S->C 719` group 1)
    # - `swap_kind`: unique ID (`>= 0x10`) stored in `[ecx+0xBE24]` by `sub_BF38A0`
    #   so we never collide with native `kind 7..10` (`Vote/Bt_Vote_Quest2`).
    folded_items = (
        (11, 0x10, 6006, "mm", "mm_lbl"),
        (12, 0x11, 6046, "cp", "cp_lbl"),
        (13, 0x12, 6023, "mb", "mb_lbl"),
        (10, 0x13, 6037, "cm", "cm_lbl"),
    )

    # 2. Build x86 code cave at `cave_va`
    code = bytearray()

    def cur_va() -> int:
        return cave_va + len(code)

    # Helper `add_btn(esi=CGlobalUI*, edi=cmd_id, ebx=cstr_ptr)`
    add_btn_va = cur_va()
    code += bytes.fromhex("8bce81c188b30000")              # mov ecx, esi; add ecx, 0xB388
    code += b"\xe8" + rel32(cur_va(), 0x00BF74D0)          # call sub_BF74D0 -> eax = dropdown*
    code += bytes.fromhex("5083ec188bcc53")                # push eax; sub esp, 0x18; mov ecx, esp; push ebx
    code += b"\xe8" + rel32(cur_va(), 0x00447420)          # call sub_447420 (std::string ctor)
    code += bytes.fromhex("8b4c241857")                    # mov ecx, [esp+0x18]; push edi
    code += b"\xe8" + rel32(cur_va(), 0x00BF5D40)          # call sub_BF5D40 (add dropdown button, retn 0x1C)
    code += bytes.fromhex("58c3")                          # pop eax; ret

    # Entry 1: `f6_dropdown2_hook` (called from 0xBF387A replacing `call sub_BFA690`)
    hook_va = cur_va()
    code += b"\xe8" + rel32(cur_va(), 0x00BFA690)          # call original sub_BFA690 (ecx preserved!)
    code += bytes.fromhex("5657538b75ec")                  # push esi; push edi; push ebx; mov esi, [ebp-0x14]
    for gate_kind, swap_kind, cmd_id, skey, _lkey in folded_items:
        code += b"\xe8" + rel32(cur_va(), 0x00BFAFE0)      # call sub_BFAFE0
        code += bytes.fromhex("8bc86a") + bytes([gate_kind])  # mov ecx, eax; push imm8(gate_kind)
        code += b"\xe8" + rel32(cur_va(), 0x00491940)      # call sub_491940
        code += bytes.fromhex("84c0")                      # test al, al
        jz_skip = len(code)
        code += b"\x74\x00"                                # jz next (patched dynamically)
        code += bytes.fromhex("81be24be0000") + struct.pack("<I", swap_kind)  # cmp [esi+0xBE24], swap_kind
        je_skip = len(code)
        code += b"\x74\x00"                                # je next (skip currently active bar button)
        code += b"\xbf" + struct.pack("<I", cmd_id)        # mov edi, cmd_id (5B)
        code += b"\xbb" + struct.pack("<I", str_addrs[skey])  # mov ebx, str_va (5B)
        code += b"\xe8" + rel32(cur_va(), add_btn_va)      # call add_btn (5B)
        code[jz_skip + 1] = len(code) - (jz_skip + 2)
        code[je_skip + 1] = len(code) - (je_skip + 2)
    code += bytes.fromhex("5b5f5ec3")                      # pop ebx; pop edi; pop esi; ret

    # Entry 2: `f6_dropdown2_swap_ext` (hooked at `sub_BF38A0` `0x00BF397D` `ja`)
    # Handles `swap_kind` `0x10..0x13` using Nexon's native button-swap tail at `0x00BF3B3D`.
    swap_ext_va = cur_va()
    code += bytes.fromhex("8b4b08")                        # mov ecx, [ebx+8] (kind arg)
    for _gate_kind, swap_kind, cmd_id, skey, lkey in folded_items:
        code += b"\x83\xf9" + bytes([swap_kind])           # cmp ecx, swap_kind (3B)
        jne_pos = len(code)
        code += b"\x75\x00"                                # jne next (patched below)
        code += b"\xc7\x85\x44\xff\xff\xff" + struct.pack("<I", cmd_id)  # mov [ebp-0xBC], cmd_id
        code += b"\x68" + struct.pack("<I", str_addrs[skey])             # push sprite_cstr
        code += bytes.fromhex("8d8d08ffffff")                            # lea ecx, [ebp-0xF8]
        code += b"\xe8" + rel32(cur_va(), 0x00455630)                    # call std::string::assign(cstr)
        code += b"\x68" + struct.pack("<I", str_addrs[lkey])             # push label_cstr
        code += bytes.fromhex("8d8df0feffff")                            # lea ecx, [ebp-0x110]
        code += b"\xe8" + rel32(cur_va(), 0x00455630)                    # call std::string::assign(cstr)
        code += b"\xe9" + rel32(cur_va(), 0x00BF3B3D)                    # jmp sub_BF38A0 swap tail
        code[jne_pos + 1] = len(code) - (jne_pos + 2)
    code += b"\xe9" + rel32(cur_va(), 0x00BF3B13)          # jmp sub_BF38A0 return-false path

    # Entry 3: `f6_dropdown2_dispatch` (default branch of `sub_BF3D10`)
    # First swaps the Dropdown #2 active button via `sub_BF38A0(swap_kind)` for our 4 folded commands,
    # then forwards the command to `CGlobalUI::OnCommand` (`sub_BE5940`).
    dispatch_va = cur_va()
    code += bytes.fromhex("8b4508")                        # mov eax, [ebp+8] (cmd_id)
    jmp_done_positions: list[int] = []
    for _gate_kind, swap_kind, cmd_id, _skey, _lkey in folded_items:
        code += b"\x3d" + struct.pack("<I", cmd_id)        # cmp eax, cmd_id
        jne_pos = len(code)
        code += b"\x75\x00"                                # jne next
        code += b"\x6a" + bytes([swap_kind])               # push swap_kind
        code += bytes.fromhex("8b4df0")                    # mov ecx, [ebp-0x10]
        code += b"\xe8" + rel32(cur_va(), 0x00BF38A0)      # call sub_BF38A0 (swap active button!)
        jmp_done_positions.append(len(code))
        code += b"\xeb\x00"                                # jmp forward
        code[jne_pos + 1] = len(code) - (jne_pos + 2)
    forward_off = len(code)
    for jp in jmp_done_positions:
        code[jp + 1] = forward_off - (jp + 2)
    code += bytes.fromhex("8b4df081c1ac000000ff7508")      # mov ecx, [ebp-0x10]; add ecx, 172; push [ebp+8]
    code += b"\xe8" + rel32(cur_va(), 0x00BE5940)          # call sub_BE5940 (CGlobalUI::OnCommand)
    code += b"\xe9" + rel32(cur_va(), 0x00BF3FEE)          # jmp sub_BF3D10 epilogue

    # Code cave complete (fits cleanly before `str_va`)
    assert cave_va + len(code) <= str_va, f"Cave overflow: {len(code)} bytes (max {str_va - cave_va})"
    patches: list[tuple[int, bytes, bytes]] = [
        # Allow Dropdown #2 whenever >=1 Group 1 button is active
        (0x00BF3C91, bytes.fromhex("837de001"), bytes.fromhex("837de000")),
        # Suppress standalone MagicMarket (6006) bar button & re-show
        (0x00BF0FA3, bytes.fromhex("740d"), bytes.fromhex("eb0d")),
        (0x00BF494A, bytes.fromhex("740b"), bytes.fromhex("eb0b")),
        # Suppress standalone CAPass (6046) bar button
        (0x00BEEA76, bytes.fromhex("0f84bd020000"), bytes.fromhex("e9be02000090")),
        # Suppress standalone MagicBookMarket (6023) bar button
        (0x00BEF7F0, bytes.fromhex("538bdc83ec08"), bytes.fromhex("31c0c2080090")),
        # Suppress standalone CAMarble (6037) bar button
        (0x00BE9ECE, bytes.fromhex("0f84c0010000"), bytes.fromhex("e9c101000090")),
        # Hook Dropdown #2 populator (`sub_BF3500`)
        (0x00BF387A, bytes.fromhex("e8116e0000"), b"\xe8" + rel32(0x00BF387A, hook_va)),
        # Hook Dropdown #2 active button swapper (`sub_BF38A0` default `ja 0xbf3b13`)
        (0x00BF397D, bytes.fromhex("0f8790010000"), b"\x0f\x87" + struct.pack("<i", swap_ext_va - (0x00BF397D + 6))),
        # Hook Dropdown #2 click dispatcher (`sub_BF3D10` default branch)
        (0x00BF3D48, bytes.fromhex("0f87a0020000"), b"\x0f\x87" + struct.pack("<i", dispatch_va - (0x00BF3D48 + 6))),
        (0x00BF4010, struct.pack("<I", 0x00BF3FEE), struct.pack("<I", dispatch_va)),
        # Expand Dropdown #1 frame height by +23px (`sub_BF4C60`: skip `sub eax, 1`) and shift
        # button y by +23px (`sub_BF4EA0`: `add ecx, 3` -> `add ecx, 26`) so all 6 rows including
        # `THẢ ITEM` sit seamlessly inside the native white-bordered `MenuDlg_MMarbleBack` frame!
        (0x00BF4D3F, bytes.fromhex("83e801"), bytes.fromhex("909090")),
        (0x00BF5359, bytes.fromhex("83c103"), bytes.fromhex("83c11a")),
        # Shift `CUserTitleUpdateNotifier` ("! CẬP NHẬT DANH HIỆU") from x=556 -> x=626 so it sits
        # cleanly over `CÁ NHÂN` (`626..696`) and NEVER overlaps Dropdown #2 (`545..615`)!
        (0x009080A2, bytes.fromhex("c745f42c020000"), bytes.fromhex("c745f472020000")),
        # Write code cave & string table in verified zero slack
        (cave_va, b"\x00" * len(code), bytes(code)),
        (str_va, b"\x00" * len(s_blob), bytes(s_blob)),
    ]

    already = True
    for va, orig, new in patches:
        off = _pe_va_to_raw(data, va)
        cur = bytes(data[off : off + len(orig)])
        if cur != new:
            already = False
            assert cur == orig, f"Unexpected bytes at VA {hex(va)}: got {cur.hex()}, expected {orig.hex()}"
    if already:
        return "already-patched"

    for va, _orig, new in patches:
        off = _pe_va_to_raw(data, va)
        data[off : off + len(new)] = new
    ca_exe.write_bytes(data)
    return "patched"


def patch_shop_tooltip_dashes(ca_exe: Path) -> str:
    """Shorten Shop tooltip dashed separator strings in-place so they never overflow the box edge."""
    data = bytearray(ca_exe.read_bytes())
    specs = (
        (0x01729BB8, 50, 40),
        (0x01729BEC, 40, 34),
        (0x01729C18, 34, 30),
    )
    already = True
    for va, old_len, new_len in specs:
        off = _pe_va_to_raw(data, va)
        orig = b"-" * old_len + b"\x00"
        new = b"-" * new_len + b"\x00" * (old_len - new_len + 1)
        cur = bytes(data[off : off + len(orig)])
        if cur != new:
            already = False
            assert cur == orig, f"Unexpected tooltip dash buffer at {hex(va)}: got {cur!r}"
    if already:
        return "already-patched"
    for va, old_len, new_len in specs:
        off = _pe_va_to_raw(data, va)
        data[off : off + old_len + 1] = b"-" * new_len + b"\x00" * (old_len - new_len + 1)
    ca_exe.write_bytes(data)
    return "patched"


def patch_ca_exe_all_f6(ca_exe: Path) -> dict[str, str]:
    """Apply all mandatory F6 binary patches to `CA.exe` (fail loudly if missing)."""
    if not ca_exe.is_file():
        raise FileNotFoundError(f"Missing CA.exe for mandatory F6 patches: {ca_exe}")
    statuses = {
        "dailymission": patch_ca_exe_unlock_dailymission(ca_exe),
        "dtt_season_shop": patch_ca_exe_unlock_dtt_season_shop(ca_exe),
        "offline_map_thumbnails": patch_offline_map_thumbnails(ca_exe),
        "two_dropdowns": patch_ca_exe_two_dropdowns(ca_exe),
        "shop_tooltip_dashes": patch_shop_tooltip_dashes(ca_exe),
    }
    print(f"CA.exe DailyMission unlock (0x00496107): {statuses['dailymission']}")
    print(f"CA.exe DTT SeasonShop unlock (0x005cc037): {statuses['dtt_season_shop']}")
    print(f"CA.exe offline map cards: {statuses['offline_map_thumbnails']}")
    print(f"CA.exe 2-Dropdown Lobby UI (0x0225D200): {statuses['two_dropdowns']}")
    print(f"CA.exe Shop tooltip dashes (0x01729BB8): {statuses['shop_tooltip_dashes']}")
    return statuses


def _render_vn_sparkle_row(
    im: Image.Image,
    y0: int,
    w: int,
    row_h: int,
    label: str,
    state: int,
    top_rgb: tuple[int, int, int],
    bot_rgb: tuple[int, int, int],
    sparkle_cols: tuple[tuple[int, int, int], tuple[int, int, int]],
    sparkle_phase: int = 0,
) -> None:
    """Render one crisp Mẫu 2 (VN Classic Sparkle) button frame matching `vn-116` GlobalUI sprites.

    - Exact Boom toolbar navy `(11, 59, 132)` background (1-bit colorkey `0xC0` safe: alpha 255 everywhere).
    - Razor-sharp 1px black outline + subtle 1px drop shadow + smooth vertical feature-theme gradient.
    - Matches `vn-116` 5-state convention: 0=Normal, 1=Pressed(warm darker, +1y), 2=Disabled(cool blue-steel),
      3+=Hover/Active/Ani(bright + crisp 4-point pixel sparkles in outer corners).
    """
    bg_rgb = (11, 59, 132)
    draw = ImageDraw.Draw(im)
    draw.rectangle((0, y0, w - 1, y0 + row_h - 1), fill=bg_rgb + (255,))

    avail_w = w - 6
    chosen_font = load_font(8, bold=True)
    for sz in (12, 11, 10, 9, 8):
        f = load_font(sz, bold=True)
        bb = f.getbbox(label)
        if (bb[2] - bb[0]) <= avail_w:
            chosen_font = f
            break

    bb = chosen_font.getbbox(label)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    tx = (w - tw) // 2 - bb[0]
    ty = (row_h - th) // 2 - bb[1] + (1 if state == 1 else 0)

    # Crisp binary pixel mask matching authentic `vn-116` GlobalUI pixel sharpness
    mask = Image.new("L", (w, row_h), 0)
    ImageDraw.Draw(mask).text((tx, ty), label, fill=255, font=chosen_font)
    mp = mask.load()
    for yy in range(row_h):
        for xx in range(w):
            mp[xx, yy] = 255 if mp[xx, yy] >= 115 else 0

    if state == 2:
        c_top, c_bot = (132, 186, 236), (68, 122, 182)
        out_col = (14, 44, 96, 255)
    elif state == 1:
        c_top = tuple(max(0, c - 36) for c in top_rgb)
        c_bot = tuple(max(0, c - 36) for c in bot_rgb)
        out_col = (8, 12, 26, 255)
    elif state >= 3:
        c_top = tuple(min(255, c + 24) for c in top_rgb)
        c_bot = tuple(min(255, c + 16) for c in bot_rgb)
        out_col = (8, 12, 26, 255)
    else:
        c_top, c_bot = top_rgb, bot_rgb
        out_col = (8, 12, 26, 255)

    ipx = im.load()
    # 1px crisp outline + subtle dark drop shadow
    for yy in range(row_h):
        for xx in range(w):
            if mp[xx, yy]:
                continue
            hit = False
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    nx, ny = xx + dx, yy + dy
                    if 0 <= nx < w and 0 <= ny < row_h and mp[nx, ny]:
                        hit = True
                        break
                if hit:
                    break
            if hit:
                ipx[xx, y0 + yy] = out_col
            elif yy >= 2 and xx >= 1 and mp[xx - 1, yy - 2]:
                ipx[xx, y0 + yy] = (6, 22, 58, 255)

    # Vertical gradient fill
    y_min = max(0, ty + bb[1])
    y_max = max(y_min + 1, ty + bb[3])
    for yy in range(row_h):
        t = max(0.0, min(1.0, (yy - y_min) / max(1, (y_max - y_min))))
        r = int(c_top[0] + (c_bot[0] - c_top[0]) * t)
        g = int(c_top[1] + (c_bot[1] - c_top[1]) * t)
        b = int(c_top[2] + (c_bot[2] - c_top[2]) * t)
        for xx in range(w):
            if mp[xx, yy]:
                ipx[xx, y0 + yy] = (r, g, b, 255)

    # Crisp 4-point pixel sparkles (matching `Hộp quà lớn` & `마법구슬` in Mẫu 2!)
    if state != 2:
        sc1, sc2 = sparkle_cols
        pts = (
            [(2, 3, sc1), (w - 3, row_h - 4, sc2)]
            if (sparkle_phase % 2 == 0)
            else [(2, row_h - 4, sc2), (w - 3, 3, sc1)]
        )
        for sx, sy, sc in pts:
            if 1 <= sx < w - 1 and 1 <= sy < row_h - 1:
                ipx[sx, y0 + sy] = (255, 255, 255, 255)
                ipx[sx - 1, y0 + sy] = sc + (255,)
                ipx[sx + 1, y0 + sy] = sc + (255,)
                ipx[sx, y0 + sy - 1] = sc + (255,)
                ipx[sx, y0 + sy + 1] = sc + (255,)


def _adapt_vn_strip_to_kr(vn_raw: bytes, kr_raw: bytes) -> bytes:
    """Adapt an original `vn-116` GlobalUI 22px-frame button strip to exact KR target `(w, h)` without scaling!"""
    vn_im = decode_first_frame(vn_raw)
    kr_im = decode_first_frame(kr_raw)
    kw, kh = kr_im.size
    vw, vh = vn_im.size
    fh = 22
    k_frames = kh // fh
    v_frames = vh // fh
    out = Image.new("RGBA", (kw, kh), (11, 59, 132, 255))
    # Horizontal crop if VN is 80px wide (`BtBigLuckBox`) vs KR 77px (keep 100% crisp unscaled pixels!)
    x_off = max(0, (vw - kw) // 2)
    dst_x = max(0, (kw - vw) // 2)
    cw = min(vw, kw)
    for fi in range(k_frames):
        src_fi = fi if fi < v_frames else (fi % v_frames)
        fr = vn_im.crop((x_off, src_fi * fh, x_off + cw, (src_fi + 1) * fh))
        out.paste(fr, (dst_x, fi * fh))
    return encode_single_frame(kr_raw, out)


def build_f6_gacha_dropdown_sprites(
    kr_dir: Path,
    lang: str = "vi",
) -> tuple[dict[str, bytes], dict[str, bytes], dict[str, bytes]]:
    """Build owner-approved Mẫu 2 (VN Classic Sparkle) Dropdown #1 & #2 sprites.

    - For `vi` Dropdown #1: preserves 100% original Boom VN (`vn-116/fx.idx`) sprites for all 5 buttons
      that exist in VN (`BtBasket`/`_Ani01`, `BtGachapon`->`BtBingBing`, `BtTLShop`/`_Ani`,
      `BtBigLuckBox`/`_Ani01`, `BtMarbleCoin`/`_Ani`), and renders the 2 remaining new buttons
      (`THẢ ITEM`, `BI MA THUẬT`) + all 6 Dropdown #2 buttons in unified Mẫu 2 VN Classic Sparkle style!
    - Also patches `CAMission/Bt_CaMission_Quest_NoticeAdd` & `Bt_CaMission_Quest2_NoticeAdd` so
      `N.VỤ CLAN` NEVER reverts to an old sprite when notifications are active!
    """
    desktop_out: dict[str, bytes] = {}
    fx_out: dict[str, bytes] = {}
    contents_out: dict[str, bytes] = {}

    vn116_idx = Path("/home/admin/boom/clients/vn-116/fx.idx")
    vn116_idd = Path("/home/admin/boom/clients/vn-116/fx.idd")
    tpl_dd1_110 = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", "GlobalUI/BtMMarble")

    # 1) Dropdown #1 original VN sprites (for VI: all 5 VN originals; for EN: keep original VN BINGBING!)
    vn_orig_map_vi = [
        ("GlobalUI/BtBasket", "GlobalUI/BtBasket"),
        ("GlobalUI/BtBasket_Ani01", "GlobalUI/BtBasket_Ani01"),
        ("GlobalUI/BtBingBing", "GlobalUI/BtGachapon"),
        ("GlobalUI/BtTLShop", "GlobalUI/BtTLShop"),
        ("GlobalUI/BtTLShop_Ani", "GlobalUI/BtTLShop_Ani"),
        ("GlobalUI/BtBigLuckBox", "GlobalUI/BtBigLuckBox"),
        ("GlobalUI/BtBigLuckBox_Ani01", "GlobalUI/BtBigLuckBox_Ani01"),
        ("GlobalUI/BtMarbleCoin", "GlobalUI/BtMarbleCoin"),
        ("GlobalUI/BtMarbleCoin_Ani", "GlobalUI/BtMarbleCoin_Ani"),
    ]
    vn_copied: set[str] = set()
    if vn116_idx.is_file() and vn116_idd.is_file():
        use_map = vn_orig_map_vi if lang == "vi" else [("GlobalUI/BtBingBing", "GlobalUI/BtGachapon")]
        for kr_name, vn_name in use_map:
            vn_raw = fba.extract_pack_entry(vn116_idx, vn116_idd, vn_name)
            try:
                kr_raw = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", kr_name)
            except KeyError:
                kr_raw = tpl_dd1_110
            if vn_raw:
                # If exact same dimensions as KR (or BtBingBing), copy original VN bytes 1:1; else adapt frame strip
                if kr_name == "GlobalUI/BtBingBing" or decode_first_frame(vn_raw).size == decode_first_frame(kr_raw).size:
                    desktop_out[kr_name] = vn_raw
                else:
                    desktop_out[kr_name] = _adapt_vn_strip_to_kr(vn_raw, kr_raw)
                vn_copied.add(kr_name)

    # 2) Dropdown #1 Mẫu 2 (VN Classic Sparkle) rendered buttons (for VI: only THẢ ITEM & BI MA THUẬT!)
    dd1_styled = {
        "vi": [
            ("GlobalUI/BtDropTheTem", "THẢ ITEM", (255, 206, 110), (242, 114, 34), ((255, 232, 92), (130, 235, 255))),
            ("GlobalUI/BtDropTheTem_ani", "THẢ ITEM", (255, 206, 110), (242, 114, 34), ((255, 232, 92), (130, 235, 255))),
            ("GlobalUI/BtMMarble", "BI MA THUẬT", (248, 168, 255), (192, 68, 240), ((255, 162, 255), (140, 235, 255))),
            ("GlobalUI/BtMMarble_Ani01", "BI MA THUẬT", (248, 168, 255), (192, 68, 240), ((255, 162, 255), (140, 235, 255))),
        ],
        "en": [
            ("GlobalUI/BtBasket", "EGG DRAW", (255, 232, 112), (244, 154, 24), ((255, 232, 92), (130, 235, 255))),
            ("GlobalUI/BtBasket_Ani01", "EGG DRAW", (255, 232, 112), (244, 154, 24), ((255, 232, 92), (130, 235, 255))),
            ("GlobalUI/BtMMarble", "M.MARBLE", (248, 168, 255), (192, 68, 240), ((255, 162, 255), (140, 235, 255))),
            ("GlobalUI/BtMMarble_Ani01", "M.MARBLE", (248, 168, 255), (192, 68, 240), ((255, 162, 255), (140, 235, 255))),
            ("GlobalUI/BtMarbleCoin", "BEAR DRAW", (255, 228, 120), (238, 156, 36), ((255, 232, 92), (165, 255, 175))),
            ("GlobalUI/BtMarbleCoin_Ani", "BEAR DRAW", (255, 228, 120), (238, 156, 36), ((255, 232, 92), (165, 255, 175))),
            ("GlobalUI/BtBigLuckBox", "GIFT BOX", (255, 168, 198), (235, 72, 122), ((255, 165, 225), (140, 235, 255))),
            ("GlobalUI/BtBigLuckBox_Ani01", "GIFT BOX", (255, 168, 198), (235, 72, 122), ((255, 165, 225), (140, 235, 255))),
            ("GlobalUI/BtTLShop", "TIME SHOP", (255, 214, 110), (242, 128, 30), ((255, 226, 98), (140, 235, 255))),
            ("GlobalUI/BtTLShop_Ani", "TIME SHOP", (255, 214, 110), (242, 128, 30), ((255, 226, 98), (140, 235, 255))),
            ("GlobalUI/BtDropTheTem", "DROP TEM", (255, 206, 110), (242, 114, 34), ((255, 232, 92), (130, 235, 255))),
            ("GlobalUI/BtDropTheTem_ani", "DROP TEM", (255, 206, 110), (242, 114, 34), ((255, 232, 92), (130, 235, 255))),
        ],
    }[lang]

    for entry, lbl, c_top, c_bot, sp_cols in dd1_styled:
        if entry in vn_copied:
            continue
        orig = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", entry)
        w, h = decode_first_frame(orig).size
        nfr = h // 22
        im = Image.new("RGBA", (w, h), (11, 59, 132, 255))
        for st in range(nfr):
            row_state = 3 if ("ani" in entry.lower() and st >= 1) else min(st, 3)
            # Keep sparkles static on BtDropTheTem so there is zero top-border flicker.
            sp = 0 if "btdropthetem" in entry.lower() else st
            _render_vn_sparkle_row(im, st * 22, w, 22, lbl, row_state, c_top, c_bot, sp_cols, sparkle_phase=sp)
        desktop_out[entry] = encode_single_frame(orig, im)

    # 3) Dropdown #2 (all 6 buttons in unified Mẫu 2 VN Classic Sparkle style!)
    dd2_f6_specs = {
        "vi": [
            ("F6Menu/MagicMarket", "CHỢ PHÉP", (152, 224, 255), (68, 154, 255), ((145, 235, 255), (205, 165, 255))),
            ("F6Menu/CAPass", "BOOM PASS", (255, 172, 224), (232, 74, 162), ((255, 165, 225), (255, 232, 96))),
            ("F6Menu/MagicBook", "CHỢ SÁCH", (255, 216, 120), (238, 142, 34), ((255, 224, 110), (145, 235, 255))),
            ("F6Menu/CAMarble", "CỜ TỶ PHÚ", (156, 252, 178), (44, 196, 98), ((165, 255, 175), (255, 232, 96))),
        ],
        "en": [
            ("F6Menu/MagicMarket", "M.MARKET", (152, 224, 255), (68, 154, 255), ((145, 235, 255), (205, 165, 255))),
            ("F6Menu/CAPass", "CA PASS", (255, 172, 224), (232, 74, 162), ((255, 165, 225), (255, 232, 96))),
            ("F6Menu/MagicBook", "BOOK SHOP", (255, 216, 120), (238, 142, 34), ((255, 224, 110), (145, 235, 255))),
            ("F6Menu/CAMarble", "MARBLE", (156, 252, 178), (44, 196, 98), ((165, 255, 175), (255, 232, 96))),
        ],
    }[lang]
    tpl_q2 = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CAMission/Bt_CaMission_Quest2")
    for entry, lbl, c_top, c_bot, sp_cols in dd2_f6_specs:
        w, h = decode_first_frame(tpl_q2).size  # 69x120 (5 x 24px)
        im = Image.new("RGBA", (w, h), (11, 59, 132, 255))
        for st in range(5):
            _render_vn_sparkle_row(im, st * 24, w, 24, lbl, min(st, 3), c_top, c_bot, sp_cols, sparkle_phase=st)
        blob = encode_single_frame(tpl_q2, im)
        desktop_out[entry] = blob
        fx_out[entry] = blob

    # Unify ALL 4 `CAMission/Bt_CaMission_Quest*` variants (`N.VỤ CLAN` including `_NoticeAdd`!)
    clan_lbl = "N.VỤ CLAN" if lang == "vi" else "CLAN Q."
    for entry in (
        "CAMission/Bt_CaMission_Quest",
        "CAMission/Bt_CaMission_Quest2",
        "CAMission/Bt_CaMission_Quest_NoticeAdd",
        "CAMission/Bt_CaMission_Quest2_NoticeAdd",
    ):
        orig = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", entry)
        w, h = decode_first_frame(orig).size
        nfr = 5
        row_h = h // nfr
        im = Image.new("RGBA", (w, h), (11, 59, 132, 255))
        for st in range(nfr):
            _render_vn_sparkle_row(
                im, st * row_h, w, row_h, clan_lbl, min(st, 3),
                (255, 228, 122), (242, 152, 30), ((255, 226, 98), (255, 165, 120)),
                sparkle_phase=st,
            )
            # Subtle red-gold dot indicator on top-right for `_NoticeAdd` variants
            if "noticeadd" in entry.lower() and st != 2:
                d = ImageDraw.Draw(im)
                d.ellipse((w - 8, st * row_h + 2, w - 3, st * row_h + 7), fill=(255, 56, 56, 255), outline=(255, 236, 128, 255))
        fx_out[entry] = encode_single_frame(orig, im)

    # Unify `DailyMission/BtDailyCa` & `_Global` (`BONG BÓNG`) in Mẫu 2 style!
    # Both KR sprites have EXACTLY 4 vertical frames (`69x76` = 4x19px, `69x96` = 4x24px);
    # frame[3] reuses frame[0] in the i16 metadata. Using static `sparkle_phase=0` avoids flicker.
    daily_lbl = "BONG BÓNG" if lang == "vi" else "DAILY"
    for entry in ("DailyMission/BtDailyCa", "DailyMission/BtDailyCa_Global"):
        orig = fba.extract_pack_entry(kr_dir / "FxContents.idx", kr_dir / "FxContents.idd", entry)
        w, h = decode_first_frame(orig).size
        nfr = 4
        row_h = h // nfr
        im = Image.new("RGBA", (w, h), (11, 59, 132, 255))
        for st in range(nfr):
            _render_vn_sparkle_row(
                im, st * row_h, w, row_h, daily_lbl, min(st, 2),
                (152, 234, 255), (62, 168, 255), ((255, 232, 110), (150, 240, 255)),
                sparkle_phase=0,
            )
        contents_out[entry] = encode_single_frame(orig, im)

    return desktop_out, fx_out, contents_out


def build_shop_bingbing_buttons(kr_dir: Path, lang: str = "vi") -> dict[str, bytes]:
    """Rebuild `Shop/S_BtLucky` (`110x140`, 5x `110x28`) & `Shop/S_BtLuckyAni` (`110x56`, 2x `110x28`).

    In NewShop (`CShopStage::0x107a0e0`), `Shop/S_BtLucky` sits at `x=549, y=525` right next to
    `Shop/BT_OffCoupon` (`113x28` at `x=664, y=525`). Original `S_BtLucky` was `190px` wide and
    overlapped `BT_OffCoupon` by 75px; narrowing to `110x28` leaves a clean 5px gap (`549..659` vs `664..777`).
    """
    lbl = "BINGBING"
    frames_5 = _draw_glossy_btn_frames(
        110,
        28,
        lbl,
        ((28, 174, 255), (0, 114, 224), (6, 42, 108)),
        font_size=13,
        states=5,
    )
    frames_2 = [frames_5[0], frames_5[1]]
    return {
        "Shop/S_BtLucky": encode_new_i16(frames_5),
        "Shop/S_BtLuckyAni": encode_new_i16(frames_2),
    }


def build_exchange_ui_assets(kr_dir: Path, lang: str = "vi") -> dict[str, bytes]:
    """Unify F6-10 Exchange (`Phòng Giao Dịch`) stage headers & buttons for BOTH `vi` and `en`.

    - `FxDesktop:Exchange/CAStage` (`800x600` JPEG): rebuilt cleanly from KR original with unified
      crisp Boom typography (`ĐỐI TÁC GIAO DỊCH`, `VẬT PHẨM CỦA ĐỐI TÁC`, `VẬT PHẨM CỦA TÔI`,
      `VÀNG` x2, `TÚI ĐỒ` for VI; `TRADE PARTNER`, `PARTNER'S ITEMS`, `MY ITEMS`, `LUCCI` x2,
      `MY BAG` for EN).
    - `FxDesktop:Exchange/Ex_BtCancel`, `Ex_BtEnter`, `Ex_BtExchange`, `Ex_BtConfirm`: rebuilt
      from clean KR blue button blank plates with identical `BTN_5ROW_STYLES` font/outline/size!
    """
    import io

    out: dict[str, bytes] = {}

    # 1. `Exchange/CAStage` (`800x600` JPEG)
    kr_stage_raw = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", "Exchange/CAStage")
    im = Image.open(io.BytesIO(kr_stage_raw)).convert("RGB")
    px = im.load()

    def wipe_horizontal_band(x0: int, y0: int, x1: int, y1: int, sample_x: int) -> None:
        for yy in range(y0, y1):
            c = px[sample_x, yy]
            for xx in range(x0, x1):
                px[xx, yy] = c

    # Erase all 6 original Korean headers cleanly using their exact vertical gradient strip
    wipe_horizontal_band(26, 82, 142, 106, 24)    # left partner header
    wipe_horizontal_band(155, 82, 438, 106, 152)  # left partner items header
    wipe_horizontal_band(495, 40, 775, 65, 490)   # right my items header
    wipe_horizontal_band(150, 211, 218, 232, 148) # left lucci badge
    wipe_horizontal_band(492, 294, 558, 315, 490) # right lucci badge
    wipe_horizontal_band(505, 370, 765, 396, 500) # right my bag header

    draw = ImageDraw.Draw(im)
    labels = {
        "vi": {
            "partner": ("ĐỐI TÁC GIAO DỊCH", (84, 94), 10, (255, 255, 255), (8, 42, 108)),
            "partner_items": ("VẬT PHẨM CỦA ĐỐI TÁC", (296, 94), 13, (255, 255, 255), (8, 42, 108)),
            "my_items": ("VẬT PHẨM CỦA TÔI", (630, 52), 14, (255, 255, 255), (8, 42, 108)),
            "lucci_l": ("VÀNG", (184, 221), 14, (255, 234, 88), (12, 54, 128)),
            "lucci_r": ("VÀNG", (525, 304), 14, (255, 234, 88), (12, 54, 128)),
            "bag": ("TÚI ĐỒ", (630, 383), 15, (255, 234, 88), (8, 42, 108)),
        },
        "en": {
            "partner": ("TRADE PARTNER", (84, 94), 10, (255, 255, 255), (8, 42, 108)),
            "partner_items": ("PARTNER'S ITEMS", (296, 94), 13, (255, 255, 255), (8, 42, 108)),
            "my_items": ("MY ITEMS", (630, 52), 14, (255, 255, 255), (8, 42, 108)),
            "lucci_l": ("LUCCI", (184, 221), 14, (255, 234, 88), (12, 54, 128)),
            "lucci_r": ("LUCCI", (525, 304), 14, (255, 234, 88), (12, 54, 128)),
            "bag": ("MY BAG", (630, 383), 15, (255, 234, 88), (8, 42, 108)),
        },
    }[lang]

    for _, (text, (cx, cy), fsz, fg, stroke) in labels.items():
        font = load_font(fsz, bold=False)
        bb = draw.textbbox((0, 0), text, font=font, stroke_width=2)
        tw, th = bb[2] - bb[0], bb[3] - bb[1]
        tx = round(cx - tw / 2 - bb[0])
        ty = round(cy - th / 2 - bb[1])
        draw.text((tx, ty), text, font=font, fill=fg, stroke_width=2, stroke_fill=stroke)

    buf = io.BytesIO()
    im.save(buf, format="JPEG", quality=95, subsampling=0)
    out["Exchange/CAStage"] = buf.getvalue()

    # 2. All 4 Exchange 5-state blue buttons rebuilt from spotless KR blank plates with IDENTICAL typography
    btn_specs = {
        "vi": [
            ("Exchange/Ex_BtCancel", "HỦY", 12),
            ("Exchange/Ex_BtEnter", "NHẬP", 11),
            ("Exchange/Ex_BtExchange", "TRAO ĐỔI", 12),
            ("Exchange/Ex_BtConfirm", "XÁC NHẬN", 12),
        ],
        "en": [
            ("Exchange/Ex_BtCancel", "CANCEL", 12),
            ("Exchange/Ex_BtEnter", "ENTER", 11),
            ("Exchange/Ex_BtExchange", "TRADE", 12),
            ("Exchange/Ex_BtConfirm", "CONFIRM", 12),
        ],
    }[lang]
    for entry, lbl, fsz in btn_specs:
        orig_raw = fba.extract_pack_entry(kr_dir / "FxDesktop.idx", kr_dir / "FxDesktop.idd", entry)
        im_b = decode_first_frame(orig_raw).copy()
        bw, bh = im_b.size
        row_h = bh // 5
        bpx = im_b.load()
        # Erase original Korean text cleanly using each row's exact vertical gradient sampled at x=8
        for r in range(5):
            ry0 = r * row_h
            for yy in range(ry0 + 5, ry0 + row_h - 5):
                c = bpx[8, yy]
                for xx in range(10, bw - 10):
                    bpx[xx, yy] = c
        bd = ImageDraw.Draw(im_b)
        font = load_font(fsz, bold=False)
        ref_bb = bd.textbbox((0, 0), "ĐỔI", font=font, stroke_width=2)
        ref_h = ref_bb[3] - ref_bb[1]
        bb = bd.textbbox((0, 0), lbl, font=font, stroke_width=2)
        tw = bb[2] - bb[0]
        tx = round((bw - tw) / 2 - bb[0])
        for r, (fg, st_col, st_w) in enumerate(BTN_5ROW_STYLES):
            ry0 = r * row_h
            ty = round(ry0 + (row_h - ref_h) / 2 - ref_bb[1]) + (1 if r == 3 else 0)
            bd.text((tx, ty), lbl, font=font, fill=fg, stroke_width=st_w, stroke_fill=st_col)
        out[entry] = encode_single_frame(orig_raw, im_b)

    return out


def patch_fxstock_names(game_dir: Path, lang: str) -> list[str]:
    """Patch specific `fxstock0..3.ini` item display names (949x) such as `VQMM_Glory` -> `Vé BingBing`."""
    renames = {
        "vi": {
            "VQMM_Glory": "Vé BingBing",
            "Thẻ xúc xắc": "Thẻ xí ngầu",
            # Rename Vút vút / Shashashak -> Bóng mờ
            "Vút vút": "Bóng mờ",
            "Vút vút cộng": "Bóng mờ Plus",
            "Bộ Vút vút cộng": "Bộ Bóng mờ Plus",
            "Vút qua vũ trụ": "Bóng mờ vũ trụ",
            "Tui yêu Shashashak": "Tui yêu Bóng mờ",
            "Shashashak thủy cu..": "Bóng mờ thủy cung",
            "Cony vút vút": "Cony bóng mờ",
            "Quýt vút vút": "Quýt bóng mờ",
            # Shorten clipped shop card titles
            "Nhân vật Ánh Sao": "Ánh Sao",
            "NV Ánh Sao": "Ánh Sao",
            "Nhân vật Thiên Sứ": "Thiên Sứ",
            "NV Thiên Sứ": "Thiên Sứ",
            "Nhân vật Tí Điệu": "Tí Điệu",
            "NV Tí Điệu": "Tí Điệu",
            "Hộp quà lớn thiếu nhi": "Hộp thiếu nhi",
            "Hộp quà thiếu nhi": "Hộp thiếu nhi",
            "Hộp quà lớn Trung t..": "Hộp Trung thu",
            "Hộp quà Trung thu": "Hộp Trung thu",
            # Keep "Túi vật phẩm" verbatim so MyPage [+] -> GoToShopToBuy(ItemBag) matches Shop search.
        },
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

    # Crisp 11-frame rounded digit sheets (`0123456789,` & `0123456789/`) replacing boxy `CustomMap/PageNum`
    f_num = load_font(12, bold=False)
    for key_name, chars, fg_col in (
        ("CAPass/Num", "0123456789,", (255, 244, 152, 255)),
        ("CAPass/PageNum", "0123456789/", (255, 255, 255, 255)),
    ):
        frames_n: list[Image.Image] = []
        for ch in chars:
            ni = Image.new("RGBA", (11, 16), (0, 0, 0, 0))
            nd = ImageDraw.Draw(ni)
            nb = nd.textbbox((0, 0), ch, font=f_num, stroke_width=2)
            tx = round((11 - (nb[2] - nb[0])) / 2 - nb[0])
            ty = round((16 - (nb[3] - nb[1])) / 2 - nb[1])
            nd.text((tx, ty), ch, font=f_num, fill=fg_col, stroke_width=2, stroke_fill=(38, 12, 68, 255))
            frames_n.append(ni)
        out[key_name] = encode_new_i16(frames_n)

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

    d.rounded_rectangle((112, 198, 698, 398), radius=22, fill=(12, 68, 146, 245), outline=(120, 214, 255, 255), width=3)
    f_sub = load_font(13, bold=True)
    d.text((135, 216), "PHẦN THƯỞNG MỐC" if lang == "vi" else "MILESTONE REWARDS", font=f_sub, fill=(255, 232, 118, 255), stroke_width=1, stroke_fill=(8, 32, 82, 255))
    d.text((135, 240), "Mốc 1 (1 lượt): +2.500 Vàng + Kim x5" if lang == "vi" else "Slot 1 (1 roll): +2,500 Lucci + Needle x5", font=load_font(11, bold=True), fill=(224, 245, 255, 255))
    d.text((135, 258), "Mốc 2 (3 lượt): +5.000 Vàng + Búa x2" if lang == "vi" else "Slot 2 (3 rolls): +5,000 Lucci + Hammer x2", font=load_font(11, bold=True), fill=(224, 245, 255, 255))
    d.text((238, 286), "LƯỢT ĐÃ TUNG" if lang == "vi" else "ROLLS", font=load_font(10, bold=True), fill=(170, 224, 255, 255))
    d.text((442, 216), "TUNG XÍ NGẦU NHẬN QUÀ!" if lang == "vi" else "ROLL DICE FOR REWARDS!", font=f_sub, fill=(255, 232, 118, 255), stroke_width=1, stroke_fill=(8, 32, 82, 255))
    d.text((442, 240), "Chơi trận nhận thêm +1 xí ngầu" if lang == "vi" else "Finish matches for +1 dice", font=load_font(11, bold=True), fill=(210, 242, 255, 255))
    d.text((612, 274), "XÍ NGẦU" if lang == "vi" else "DICE", font=load_font(10, bold=True), fill=(170, 224, 255, 255))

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

    hint = "Bấm TUNG XÍ NGẦU để đi quanh 22 ô thưởng  |  Đóng góc phải dưới" if lang == "vi" else "Click ROLL DICE to advance around 22 tiles  |  Close bottom-right"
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
                if lc_name == "LuckyCard/LuckyCard_Dlg_Back" and lang == "vi":
                    vo_path = REPO_ROOT / "tools/assets/f6_cleanplates/luckycard_vo.png"
                    if vo_path.is_file():
                        lc_im = decode_first_frame(raw).copy()
                        vo_im = Image.open(vo_path).convert("RGBA").resize(lc_im.size, Image.LANCZOS)
                        # Composite ONLY the Nano Banana `QUÀ TẶNG TRONG ĐÔI VỚ` title strip (`x=82..410, y=72..126`)
                        # onto the native VN frame so exterior alpha, gifts, and stockings stay 100% original!
                        title_crop = vo_im.crop((82, 72, 410, 126))
                        lc_im.paste(title_crop, (82, 72))
                        raw = encode_single_frame(raw, lc_im)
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

    bt1_lbl = "TUNG XÍ NGẦU" if lang == "vi" else "ROLL DICE"
    bt1_wait = "ĐANG TUNG..." if lang == "vi" else "ROLLING..."
    desktop_out["Quest/Marble_main_Bt_1"] = encode_new_i16(
        _draw_glossy_btn_frames(112, 38, bt1_lbl, ((255, 194, 46), (235, 118, 12), (128, 46, 0)), font_size=11, states=5)
    )
    desktop_out["Quest/Marble_main_Bt_1_1"] = encode_new_i16(
        _draw_glossy_btn_frames(112, 38, bt1_wait, ((140, 158, 182), (102, 118, 140), (54, 68, 86)), font_size=11, states=1)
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


def build_ccfesta_assets(kr_dir: Path, lang: str) -> tuple[dict[str, bytes], dict[str, bytes]]:
    """Build F6-12 CCFesta (`Lễ Hội Sáng Tạo` / `Creator Festa`) sprites for `fx` & `FxMap`.

    Uses Nano Banana high-res localized `btn_festa_{vi,en}.png` artwork for `CustomMap/Btn_Festa`
    (5 states, 161x190) and `CustomMap/Btn_Festa_anim` (8 animated gleam frames, 161x304), plus
    localized `CustomMap/Btn_FestaMap` (123x190), `CustomMap/Tab_Festa` (97x209), and
    `FxMap:Prepare/CAStage_CCFesta` (800x600 JPEG).
    """
    import io
    from PIL import ImageEnhance

    fx_out: dict[str, bytes] = {}
    fxmap_out: dict[str, bytes] = {}

    # 1. `fx:CustomMap/Btn_Festa` (161x190, 5 states of 38px) & `Btn_Festa_anim` (161x304, 8 frames of 38px)
    raw_btn = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CustomMap/Btn_Festa")
    raw_anim = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CustomMap/Btn_Festa_anim")
    assert raw_btn and raw_anim
    kr_btn = decode_first_frame(raw_btn)
    # Extract crisp outer binary rounded-corner mask from KR Row 0 (161x38)
    row_mask = kr_btn.crop((0, 0, 161, 38)).split()[3].point(lambda a: 255 if a > 128 else 0)

    art_path = REPO_ROOT / "tools/assets/f6_cleanplates" / f"btn_festa_{'vi' if lang == 'vi' else 'en'}.png"
    art = Image.open(art_path).convert("RGBA")
    base_tile = art.resize((161, 38), Image.Resampling.LANCZOS)
    base_tile.putalpha(row_mask)

    def adjust_tile(src: Image.Image, bright: float, sat: float, contrast: float = 1.0) -> Image.Image:
        rgb = src.convert("RGB")
        if sat != 1.0:
            rgb = ImageEnhance.Color(rgb).enhance(sat)
        if contrast != 1.0:
            rgb = ImageEnhance.Contrast(rgb).enhance(contrast)
        if bright != 1.0:
            rgb = ImageEnhance.Brightness(rgb).enhance(bright)
        out = rgb.convert("RGBA")
        out.putalpha(row_mask)
        return out

    # Assemble 5-state 161x190 `Btn_Festa`
    btn_sheet = Image.new("RGBA", (161, 190), (0, 0, 0, 0))
    row_params = [
        (1.00, 1.02, 1.03),  # Row 0: Normal
        (0.72, 0.92, 1.02),  # Row 1: Pressed / Dark
        (0.76, 0.50, 0.92),  # Row 2: Disabled (countdown box overlaid below)
        (1.12, 1.08, 1.05),  # Row 3: Hover
        (1.24, 1.12, 1.06),  # Row 4: Active / Glow
    ]
    for r_idx, (br, sa, co) in enumerate(row_params):
        tile = adjust_tile(base_tile, br, sa, co)
        if r_idx == 2:
            # Cleanly render the disabled countdown pill box (x=30..131, y=20..35) with zero seam
            pill_layer = Image.new("RGBA", (161, 38), (0, 0, 0, 0))
            pd = ImageDraw.Draw(pill_layer)
            pd.rounded_rectangle(
                (30, 20, 131, 35),
                radius=4,
                fill=(16, 36, 18, 235),
                outline=(148, 178, 148, 255),
                width=1,
            )
            tile = Image.alpha_composite(tile, pill_layer)
            tile.putalpha(row_mask)
        btn_sheet.paste(tile, (0, r_idx * 38))
    fx_out["CustomMap/Btn_Festa"] = encode_single_frame(raw_btn, btn_sheet)

    # Assemble 8-frame 161x304 `Btn_Festa_anim` with diagonal bright sheen sweep + bottom pulse
    anim_sheet = Image.new("RGBA", (161, 304), (0, 0, 0, 0))
    base_px = base_tile.load()
    mask_px = row_mask.load()
    for f_idx in range(8):
        frame = base_tile.copy()
        fpx = frame.load()
        if 1 <= f_idx <= 5:
            # Diagonal white-lime gleam sweeps across x=22..140 over frames 1..5
            center_x = 24.0 + (f_idx - 1) * 28.0
            for y in range(3, 35):
                for x in range(3, 158):
                    if mask_px[x, y] == 0:
                        continue
                    r, g, b, a = base_px[x, y]
                    # Slanted sweep band (slope matches KR diagonal highlight)
                    dist = abs((x - y * 0.48) - center_x)
                    if dist < 16.0:
                        k = (1.0 - dist / 16.0) ** 1.5
                        # Brighter gleam on bright text/stars, softer on dark green bg
                        lum = (r + g + b) / 3.0
                        boost = int((95 if lum > 95 else 42) * k)
                        fpx[x, y] = (min(255, r + boost), min(255, g + boost), min(255, b + int(boost * 0.85)), 255)
        elif f_idx in (6, 7):
            # Bottom CTA (`VÀO NGAY` / `ENTER`) bright lime letter pulse matching KR frames 6-7
            boost_k = 0.65 if f_idx == 6 else 1.0
            for y in range(22, 35):
                for x in range(44, 118):
                    if mask_px[x, y] == 0:
                        continue
                    r, g, b, a = base_px[x, y]
                    # Only highlight bright lime CTA glyph pixels, never the dark green sunburst rays
                    if g > 175 and r > 50:
                        fpx[x, y] = (
                            min(255, r + int(55 * boost_k)),
                            min(255, g + int(45 * boost_k)),
                            min(255, b + int(40 * boost_k)),
                            255,
                        )
        anim_sheet.paste(frame, (0, f_idx * 38))
    fx_out["CustomMap/Btn_Festa_anim"] = encode_single_frame(raw_anim, anim_sheet)

    # 2. `fx:CustomMap/Btn_FestaMap` (123x190, 5 states of 38px)
    raw_fmap = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CustomMap/Btn_FestaMap")
    assert raw_fmap
    kr_fmap = decode_first_frame(raw_fmap)
    fmap_img = kr_fmap.copy()
    fmap_px = fmap_img.load()
    for row in range(5):
        y0 = row * 38
        # Clean-fill Korean text interior (x=12..111, y=y0+5..y0+33) using clean column x=8
        for y in range(y0 + 5, y0 + 33):
            col = kr_fmap.getpixel((8, y))
            for x in range(12, 111):
                fmap_px[x, y] = col
    lbl_fmap = "MAP LỄ HỘI" if lang == "vi" else "FESTA MAPS"
    font_fm = load_font(14, bold=False)
    probe = ImageDraw.Draw(fmap_img)
    rb = probe.textbbox((0, 0), "ABCD", font=font_fm, stroke_width=2)
    rh = rb[3] - rb[1]
    for row in range(5):
        y0 = row * 38
        fg, st, sw = BTN_5ROW_STYLES[row]
        bb = probe.textbbox((0, 0), lbl_fmap, font=font_fm, stroke_width=sw)
        tx = round((123 - (bb[2] - bb[0])) / 2 - bb[0])
        ty = round(y0 + (38 - rh) / 2 - rb[1]) + (1 if row == 1 else 0)
        layer = Image.new("RGBA", fmap_img.size, (0, 0, 0, 0))
        ld = ImageDraw.Draw(layer)
        if row != 2:
            ld.text((tx, ty + 1), lbl_fmap, font=font_fm, fill=(6, 32, 92, 160), stroke_width=sw, stroke_fill=(6, 32, 92, 160))
        ld.text((tx, ty), lbl_fmap, font=font_fm, fill=fg, stroke_width=sw, stroke_fill=st)
        fmap_img = Image.alpha_composite(fmap_img, layer)
    fmap_img.putalpha(kr_fmap.split()[3].point(lambda a: 255 if a > 128 else 0))
    fx_out["CustomMap/Btn_FestaMap"] = encode_single_frame(raw_fmap, fmap_img)

    # 3. `fx:CustomMap/Tab_Festa` (97x209, 5 states at exact KR row boundaries)
    raw_tab = fba.extract_pack_entry(kr_dir / "fx.idx", kr_dir / "fx.idd", "CustomMap/Tab_Festa")
    assert raw_tab
    kr_tab = decode_first_frame(raw_tab)
    tab_img = kr_tab.copy()
    tab_px = tab_img.load()
    tab_rows = [(0, 42), (42, 83), (83, 125), (125, 167), (167, 209)]
    for y0, y1 in tab_rows:
        for y in range(y0 + 6, y1 - 5):
            col = kr_tab.getpixel((7, y))
            for x in range(10, 87):
                tab_px[x, y] = col
    lbl_tab = "LỄ HỘI" if lang == "vi" else "FESTA"
    font_tab = load_font(15, bold=False)
    tb_ref = ImageDraw.Draw(tab_img).textbbox((0, 0), "ABCD", font=font_tab, stroke_width=2)
    th_ref = tb_ref[3] - tb_ref[1]
    for r_idx, (y0, y1) in enumerate(tab_rows):
        fg, st, sw = BTN_5ROW_STYLES[r_idx]
        bb = ImageDraw.Draw(tab_img).textbbox((0, 0), lbl_tab, font=font_tab, stroke_width=sw)
        tx = round((97 - (bb[2] - bb[0])) / 2 - bb[0])
        ty = round(y0 + ((y1 - y0) - th_ref) / 2 - tb_ref[1]) + (1 if r_idx == 1 else 0)
        layer = Image.new("RGBA", tab_img.size, (0, 0, 0, 0))
        ld = ImageDraw.Draw(layer)
        if r_idx != 2:
            ld.text((tx, ty + 1), lbl_tab, font=font_tab, fill=(6, 32, 92, 160), stroke_width=sw, stroke_fill=(6, 32, 92, 160))
        ld.text((tx, ty), lbl_tab, font=font_tab, fill=fg, stroke_width=sw, stroke_fill=st)
        tab_img = Image.alpha_composite(tab_img, layer)
    tab_img.putalpha(kr_tab.split()[3].point(lambda a: 255 if a > 128 else 0))
    fx_out["CustomMap/Tab_Festa"] = encode_single_frame(raw_tab, tab_img)

    # 4. `FxMap:Prepare/CAStage_CCFesta` (800x600 JPEG)
    raw_stage = fba.extract_pack_entry(kr_dir / "FxMap.idx", kr_dir / "FxMap.idd", "Prepare/CAStage_CCFesta")
    assert raw_stage
    st_im = Image.open(io.BytesIO(raw_stage)).convert("RGB")
    sd = ImageDraw.Draw(st_im)
    bg_panel = st_im.getpixel((570, 265))
    bg_auto = st_im.getpixel((732, 540))
    # Erase `팀선택`, `맵`, `자동/준비`
    sd.rectangle((482, 256, 566, 273), fill=bg_panel)
    sd.rectangle((482, 324, 545, 341), fill=bg_panel)
    sd.rectangle((716, 499, 747, 533), fill=bg_auto)

    f_hdr = load_font(12, bold=True)
    lbl_team = "CHỌN ĐỘI" if lang == "vi" else "TEAM"
    lbl_map = "BẢN ĐỒ" if lang == "vi" else "MAP"
    sd.text((485, 258), lbl_team, font=f_hdr, fill=(10, 42, 96))
    sd.text((485, 326), lbl_map, font=f_hdr, fill=(10, 42, 96))
    # Leave `bg_auto` clean: CA.exe overlays its own crisp localized `TỰ ĐỘNG SẴN SÀNG` / `AUTO READY` text!
    buf = io.BytesIO()
    st_im.save(buf, format="JPEG", quality=93, subsampling=0)
    fxmap_out["Prepare/CAStage_CCFesta"] = buf.getvalue()

    return fx_out, fxmap_out


def apply_to_game_dir(game_dir: Path, kr_dir: Path, lang: str = "vi", *,
                      shared: Path | None = None, sprites=None) -> None:
    built = (sprites if sprites is not None else build_all_sprites(kr_dir))[lang]
    by_pack: dict[str, dict[str, bytes]] = {}
    for full, (orig_raw, im) in built.items():
        pack, entry = full.split(":", 1)
        by_pack.setdefault(pack, {})[entry] = encode_single_frame(orig_raw, im)

    # F6-09 CAPass labeled tabs + crisp Num/PageNum + pre-mounted Lua scripts (zero WDA first-click race!)
    capass_assets = build_capass_assets(kr_dir, lang)
    by_pack.setdefault("FxContents", {}).update(capass_assets)
    for k in ("CAPass/Num", "CAPass/PageNum"):
        by_pack.setdefault("fx", {})[k] = capass_assets[k]

    # F6-11 Minigames (LuckyCard + CAMarble + Bingo) sprites + unified vibrant gacha Dropdown #1 & #2 sprites
    f6_11_desktop, f6_11_contents, f6_11_fx = build_f6_11_minigame_assets(kr_dir, lang)
    dd_desktop, dd_fx, dd_contents = build_f6_gacha_dropdown_sprites(kr_dir, lang)
    f6_11_desktop.update(dd_desktop)
    f6_11_fx.update(dd_fx)
    f6_11_contents.update(dd_contents)
    # F6-10 Exchange unified VI/EN stage headers & 5-state blue buttons
    f6_11_desktop.update(build_exchange_ui_assets(kr_dir, lang))
    # F6-07 Shop BingBing button narrowed to 110x28 so it clears `Shop/BT_OffCoupon` (`EVENT COUPON`)
    by_pack.setdefault("FxStage", {}).update(build_shop_bingbing_buttons(kr_dir, lang))
    reset = fba.extract_pack_entry(kr_dir / "FxStage.idx", kr_dir / "FxStage.idd", "Shop/S_BtLotReset")
    by_pack["FxStage"]["Shop/S_BtLotGetFive"] = fba.build_sbtlotgetfive(reset, lang=lang)
    # F6-12 CCFesta (`Lễ Hội Sáng Tạo`) Nano Banana button, anim, FestaMap/Tab_Festa & Waiting Room stage
    ccfesta_fx, ccfesta_fxmap = build_ccfesta_assets(kr_dir, lang)
    f6_11_fx.update(ccfesta_fx)
    by_pack.setdefault("FxMap", {}).update(ccfesta_fxmap)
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
        idx_p = (shared / lang if shared else game_dir) / f"{pack}.idx"
        idd_p = (shared or game_dir) / f"{pack}.idd"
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
    if shared is None and ca_exe.is_file():
        patch_ca_exe_all_f6(ca_exe)


def main() -> None:
    ap = argparse.ArgumentParser(description="F6-03 L10n & MagicMarket/TLShop sprite polish")
    ap.add_argument("--kr-dir", type=Path, default=DEFAULT_KR_DIR)
    ap.add_argument("--preview", type=Path, help="Write KO|EN|VI comparison contact sheet PNG")
    ap.add_argument("--apply-game-dir", type=Path, help="Patch FxContents/fx packs + csysstr.ssd in target game dir")
    ap.add_argument("--lang", choices=("vi", "en"), default="vi")
    ap.add_argument("--update-overrides", action="store_true", help="Write string fixes into tools/l10n_v5_overrides.json")
    args = ap.parse_args()

    built = build_all_sprites(args.kr_dir) if args.preview else None
    if args.preview:
        save_preview_sheet(args.kr_dir, built, args.preview)
        print(f"Saved preview sheet: {args.preview}")
    if args.update_overrides:
        update_overrides_json(DEFAULT_OVERRIDES)
        print(f"Updated overrides: {DEFAULT_OVERRIDES}")
    if args.apply_game_dir:
        apply_to_game_dir(args.apply_game_dir, args.kr_dir, args.lang, sprites=built)


if __name__ == "__main__":
    main()
