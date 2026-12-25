#!/usr/bin/env python3
"""Generate all V6 clean UI/UX localized sprites (Group A P0 + Group B P1, VI & EN).

100% Clean KR 00967 Base Rule:
- NEVER reads v4 / l10n-polish-95 sprites as a base image.
- Always loads untouched KR 00967 packs (plus clean VN 116 LoginStage/CAStage base
  where explicitly verified), preserving exact I16 dimensions, rounded-corner
  binary alpha masks, and original alpha streams (including RGB-under-alpha-0
  sprites such as ShopMainBG and inverted-alpha NoticeDangerTile).
- Reconstructs backgrounds deterministically from KR pixels (flat fills, clean
  multi-column scanline medians, 2D linear gradients, 10px diagonal stripe
  tiling, 4px 2x2 dotted grid tiling, 18/19px cyan keyboard grid tiling, and
  the master 102x150 blank KR button synthesized from KR BtYes + KR BtOk).
"""
import argparse
import io
import math
import statistics
import struct
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
import player_package as player  # noqa: E402

FONT_BOLD = '/usr/share/fonts/noto/NotoSans-Bold.ttf'
FONT_BLACK = '/usr/share/fonts/noto/NotoSans-Black.ttf'
FONT_DEJAVU = '/usr/share/fonts/TTF/DejaVuSans-Bold.ttf'
FONT_CONDENSED = '/usr/share/fonts/TTF/DejaVuSansCondensed-Bold.ttf'
FONT_OPENSANS_COND_BOLD = '/usr/share/fonts/TTF/OpenSans-CondensedBold.ttf'

PET_LIMITLESS_UNSEAL_VI = 'GỠ ẤN\nVÔ HẠN'
PET_LIMITLESS_UNSEAL_EN = 'UNSEAL\nFOREVER'

_FONT_CACHE = {}


def get_font(path: str, size: int) -> ImageFont.FreeTypeFont:
    k = (path, size)
    if k not in _FONT_CACHE:
        p = path if Path(path).is_file() else FONT_BOLD
        _FONT_CACHE[k] = ImageFont.truetype(p, size)
    return _FONT_CACHE[k]


def fit_font(text: str, max_w: int, max_h: int, max_size: int, min_size: int = 7,
             font_path: str = FONT_BOLD, stroke_width: int = 1):
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    for sz in range(max_size, min_size - 1, -1):
        f = get_font(font_path, sz)
        if '\n' in text:
            bb = probe.multiline_textbbox((0, 0), text, font=f, stroke_width=stroke_width, align='center', spacing=1)
        else:
            bb = probe.textbbox((0, 0), text, font=f, stroke_width=stroke_width)
        if (bb[2] - bb[0]) <= max_w and (bb[3] - bb[1]) <= max_h:
            return f
    return get_font(font_path, min_size)


def draw_centered_rgb(img: Image.Image, box, text: str, fill, stroke_fill=None, stroke_width=1,
                      max_size=14, min_size=7, font_path=FONT_BOLD, shadow=None, dy=0, align='center'):
    """Draw anti-aliased single- or multi-line text inside box while keeping alpha untouched."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    sw_eff = stroke_width if stroke_fill else 0
    f = fit_font(text, max(4, w - 2), max(4, h - 1), max_size, min_size, font_path, stroke_width=sw_eff)
    rgb = img.convert('RGB')
    ov = Image.new('RGBA', img.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    is_ml = '\n' in text
    if is_ml:
        bb = dr.multiline_textbbox((0, 0), text, font=f, stroke_width=sw_eff, align='center', spacing=1)
    else:
        bb = dr.textbbox((0, 0), text, font=f, stroke_width=sw_eff)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    if align == 'left':
        tx = x0 - bb[0]
    elif align == 'right':
        tx = x1 - tw - bb[0]
    else:
        tx = x0 + (w - tw) // 2 - bb[0]
    ty = y0 + (h - th) // 2 - bb[1] + dy
    if shadow:
        if is_ml:
            dr.multiline_text((tx + shadow[0], ty + shadow[1]), text, font=f, fill=shadow[2], align='center', spacing=1)
        else:
            dr.text((tx + shadow[0], ty + shadow[1]), text, font=f, fill=shadow[2])
    if stroke_fill and stroke_width > 0:
        if is_ml:
            dr.multiline_text((tx, ty), text, font=f, fill=fill, stroke_width=stroke_width,
                              stroke_fill=stroke_fill, align='center', spacing=1)
        else:
            dr.text((tx, ty), text, font=f, fill=fill, stroke_width=stroke_width, stroke_fill=stroke_fill)
    else:
        if is_ml:
            dr.multiline_text((tx, ty), text, font=f, fill=fill, align='center', spacing=1)
        else:
            dr.text((tx, ty), text, font=f, fill=fill)
    merged = Image.alpha_composite(rgb.convert('RGBA'), ov)
    if img.mode == 'RGBA':
        r, g, b, _ = merged.split()
        a = img.split()[3]
        img.paste(Image.merge('RGBA', (r, g, b, a)))
    else:
        img.paste(merged.convert('RGB'))


def draw_grad_text_rgb(img: Image.Image, box, text: str, top_col, bot_col, stroke_col,
                       stroke_width=2, max_size=18, min_size=9, font_path=FONT_BLACK,
                       align='center', shadow=None):
    """Draw vertical-gradient filled text with crisp outline onto RGB while preserving alpha."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    f = fit_font(text, max(4, w - 2), max(4, h - 1), max_size, min_size, font_path, stroke_width=stroke_width)
    ov = Image.new('RGBA', img.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    is_ml = '\n' in text
    if is_ml:
        bb = dr.multiline_textbbox((0, 0), text, font=f, stroke_width=stroke_width, align=align, spacing=1)
    else:
        bb = dr.textbbox((0, 0), text, font=f, stroke_width=stroke_width)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    if align == 'left':
        tx = x0 - bb[0]
    elif align == 'right':
        tx = x1 - tw - bb[0]
    else:
        tx = x0 + (w - tw) // 2 - bb[0]
    ty = y0 + (h - th) // 2 - bb[1]
    if shadow:
        if is_ml:
            dr.multiline_text((tx + shadow[0], ty + shadow[1]), text, font=f,
                              fill=shadow[2], stroke_width=stroke_width, stroke_fill=shadow[2],
                              align=align, spacing=1)
        else:
            dr.text((tx + shadow[0], ty + shadow[1]), text, font=f,
                    fill=shadow[2], stroke_width=stroke_width, stroke_fill=shadow[2])
    if is_ml:
        dr.multiline_text((tx, ty), text, font=f, fill=top_col,
                          stroke_width=stroke_width, stroke_fill=stroke_col, align=align, spacing=1)
    else:
        dr.text((tx, ty), text, font=f, fill=top_col,
                stroke_width=stroke_width, stroke_fill=stroke_col)
    # Build interior mask for vertical color gradient
    mask = Image.new('L', img.size, 0)
    mdr = ImageDraw.Draw(mask)
    if is_ml:
        mdr.multiline_text((tx, ty), text, font=f, fill=255, align=align, spacing=1)
    else:
        mdr.text((tx, ty), text, font=f, fill=255)
    mbb = mask.getbbox()
    if mbb:
        grad = Image.new('RGBA', img.size, (0, 0, 0, 0))
        gdr = ImageDraw.Draw(grad)
        gh = max(1, mbb[3] - mbb[1] - 1)
        for yy in range(mbb[1], mbb[3]):
            t = (yy - mbb[1]) / gh
            c = tuple(int(top_col[i] * (1 - t) + bot_col[i] * t) for i in range(3)) + (255,)
            gdr.line([(mbb[0], yy), (mbb[2], yy)], fill=c)
        ov.paste(grad, (0, 0), mask)
    rgb = img.convert('RGB')
    merged = Image.alpha_composite(rgb.convert('RGBA'), ov)
    if img.mode == 'RGBA':
        r, g, b, _ = merged.split()
        a = img.split()[3]
        img.paste(Image.merge('RGBA', (r, g, b, a)))
    else:
        img.paste(merged.convert('RGB'))


def draw_left_rgb(img: Image.Image, x: int, y: int, text: str, fill, size=11, font_path=FONT_BOLD,
                  stroke_fill=None, stroke_width=0):
    rgb = img.convert('RGB')
    ov = Image.new('RGBA', img.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    f = get_font(font_path, size)
    if stroke_fill and stroke_width > 0:
        dr.text((x, y), text, font=f, fill=fill, stroke_width=stroke_width, stroke_fill=stroke_fill)
    else:
        dr.text((x, y), text, font=f, fill=fill)
    merged = Image.alpha_composite(rgb.convert('RGBA'), ov)
    if img.mode == 'RGBA':
        r, g, b, _ = merged.split()
        a = img.split()[3]
        img.paste(Image.merge('RGBA', (r, g, b, a)))
    else:
        img.paste(merged.convert('RGB'))


def fill_hgrad_from_col(img: Image.Image, box, sample_x):
    """Fill box horizontally using vertical gradient sampled at column(s) sample_x (preserves alpha)."""
    x0, y0, x1, y1 = box
    px = img.load()
    cols = [sample_x] if isinstance(sample_x, int) else list(sample_x)
    for y in range(y0, y1):
        if len(cols) == 1:
            c = px[cols[0], y][:3]
        else:
            c = tuple(int(statistics.median(px[sx, y][ch] for sx in cols)) for ch in range(3))
        for x in range(x0, x1):
            if img.mode == 'RGBA':
                px[x, y] = (c[0], c[1], c[2], px[x, y][3])
            else:
                px[x, y] = c


def fill_2d_linear(img: Image.Image, box, x_left: int, x_right: int):
    """Interpolate scanline RGB linearly between clean columns x_left and x_right (preserves alpha)."""
    x0, y0, x1, y1 = box
    px = img.load()
    span = max(1, x_right - x_left)
    for y in range(y0, y1):
        cl = px[x_left, y][:3]
        cr = px[x_right, y][:3]
        for x in range(x0, x1):
            t = max(0.0, min(1.0, (x - x_left) / span))
            c = tuple(int(round(cl[i] * (1.0 - t) + cr[i] * t)) for i in range(3))
            if img.mode == 'RGBA':
                px[x, y] = (*c, px[x, y][3])
            else:
                px[x, y] = c


def fill_solid_keep_alpha(img: Image.Image, box, rgb_color):
    x0, y0, x1, y1 = box
    px = img.load()
    r, g, b = rgb_color[:3]
    for y in range(y0, y1):
        for x in range(x0, x1):
            if img.mode == 'RGBA':
                px[x, y] = (r, g, b, px[x, y][3])
            else:
                px[x, y] = (r, g, b)


class PackReader:
    """Clean pack reader: strictly reads untouched KR 00967 (and clean VN 116 where requested)."""

    def __init__(self, kr_root: Path, idf_mod, i16_mod, image_dirs=None, vn_root: Path = None):
        self.kr_root = kr_root
        self.idf = idf_mod
        self.i16 = i16_mod
        self.vn_root = vn_root
        self._idx = {}
        self._vn_map = None
        self._master_102x150 = None
        self._stripe_donor = None

    def _get_kr_index(self, root: Path, pack: str):
        k = (root, pack)
        if k not in self._idx:
            idx_p = root / f'{pack}.idx'
            idd_p = root / f'{pack}.idd'
            raw = idx_p.read_bytes()
            _, ents, _ = self.idf.parse_idx(self.idf.decrypt_idx(raw, int.from_bytes(raw[:4], 'little')))
            self._idx[k] = ({e[0]: e for e in ents}, idd_p)
        return self._idx[k]

    def _get_vn_blob(self, entry: str):
        if self.vn_root is None:
            return None
        if self._vn_map is None:
            self._vn_map = {}
            for idx_p in sorted(self.vn_root.glob('*.idx')):
                idd_p = idx_p.with_suffix('.idd')
                if not idd_p.is_file():
                    continue
                raw = idx_p.read_bytes()
                _, ents, _ = self.idf.parse_idx(self.idf.decrypt_idx(raw, int.from_bytes(raw[:4], 'little')))
                for e in ents:
                    self._vn_map.setdefault(e[0], (idd_p, e))
        hit = self._vn_map.get(entry) or self._vn_map.get(entry.lower())
        if not hit:
            return None
        idd_p, e = hit
        with idd_p.open('rb') as f:
            f.seek(e[1])
            return self.idf.unpack_entry(e[0], f.read(e[2]), e[3], e[4])

    def read_blob(self, source: str, pack: str, entry: str) -> bytes:
        if source == 'vn':
            vn_b = self._get_vn_blob(entry)
            if vn_b is not None:
                return vn_b
            raise ValueError(f'Missing VN entry: {entry}')
        if source != 'kr':
            raise ValueError(f'V6 forbids non-KR sprite base source={source!r} for {pack}/{entry}')
        ents, idd_p = self._get_kr_index(self.kr_root, pack)
        e = ents[entry]
        with idd_p.open('rb') as f:
            f.seek(e[1])
            return self.idf.unpack_entry(e[0], f.read(e[2]), e[3], e[4])

    def load_i16(self, source: str, pack: str, entry: str):
        blob = self.read_blob(source, pack, entry)
        p = self.i16.parse(blob)
        imgs = []
        for (h, w), raw in zip(p['sizes'], p['images']):
            if w > 0 and h > 0 and raw:
                rgba, _, _ = self.i16.decode_image(raw, w, h)
                imgs.append(Image.frombytes('RGBA', (w, h), rgba))
            else:
                imgs.append(None)
        return imgs

    def frame_rects(self, pack: str, entry: str, sub_idx: int = 0):
        blob = self.read_blob('kr', pack, entry)
        p = self.i16.parse(blob)
        rects = []
        for fr in p['frames']:
            vals = struct.unpack('<12i', fr)
            if vals[3] == sub_idx:
                r = (vals[4], vals[5], vals[6], vals[7])
                if r not in rects:
                    rects.append(r)
        return rects

    def load_jpg(self, source: str, pack: str, entry: str) -> Image.Image:
        return Image.open(io.BytesIO(self.read_blob(source, pack, entry))).convert('RGB')

    def master_102x150_blank(self) -> Image.Image:
        """Synthesize 100% authentic KR 102x150 5-row blank cyan button from KR BtYes + KR BtOk."""
        if self._master_102x150 is None:
            yes = self.load_i16('kr', 'FxDesktop', 'Etc/BtYes')[0].copy()
            ok = self.load_i16('kr', 'FxDesktop', 'Etc/BtOk')[0]
            # BtYes ('예') has clean untouched background at x=0..42 and x=60..102;
            # BtOk ('확   인') has clean untouched center gap at x=42..60!
            yes.paste(ok.crop((42, 0, 60, 150)), (42, 0))
            self._master_102x150 = yes
        return self._master_102x150.copy()

    def lobby_stripe_donor(self) -> Image.Image:
        if self._stripe_donor is None:
            self._stripe_donor = self.load_i16('kr', 'FxStage', 'Lobby/LB_Bt_T_CreateRenew')[0]
        return self._stripe_donor


def save_i16_imgs(out_root: Path, lang: str, pack: str, entry: str, imgs):
    d = out_root / lang / pack / entry
    d.mkdir(parents=True, exist_ok=True)
    for idx, im in enumerate(imgs):
        if im is not None:
            im.save(d / f'{idx}.png')


def save_jpg(out_root: Path, lang: str, pack: str, entry: str, im: Image.Image):
    p = out_root / lang / pack / (entry + '.jpg')
    p.parent.mkdir(parents=True, exist_ok=True)
    im.convert('RGB').save(p, format='JPEG', quality=95, subsampling=0)


# --- 3x5 crisp pixel font for S_IcoInfo (11px tall atlas) ---
PIXEL_GLYPHS_5 = {
    'N': ['1001', '1101', '1011', '1001', '1001'],
    'G': ['0111', '1000', '1011', '1001', '0111'],
    'D': ['1110', '1001', '1001', '1001', '1110'],
    'O': ['0110', '1001', '1001', '1001', '0110'],
    'F': ['1111', '1000', '1110', '1000', '1000'],
    'E': ['111', '100', '110', '100', '111'],
    'A': ['010', '101', '111', '101', '101'],
    'C': ['011', '100', '100', '100', '011'],
    'I': ['1', '1', '1', '1', '1'],
    '%': ['101', '001', '010', '100', '101'],
}


def draw_pixel_tag(im: Image.Image, x0: int, x1: int, text: str, fg_top=(235, 250, 255), fg_bot=(160, 232, 255),
                   outline=(16, 48, 128)):
    px = im.load()
    for y in range(im.height):
        for x in range(x0, x1):
            px[x, y] = (0, 0, 0, 0)
    glyphs = [PIXEL_GLYPHS_5[ch] for ch in text]
    total_w = sum(len(g[0]) for g in glyphs) + max(0, len(glyphs) - 1)
    sx = x0 + max(1, (x1 - x0 - total_w) // 2)
    sy = 3
    fg_pts = set()
    cx = sx
    for g in glyphs:
        gw = len(g[0])
        for r, row in enumerate(g):
            for c, ch in enumerate(row):
                if ch == '1':
                    gx, gy = cx + c, sy + r
                    if x0 <= gx < x1 and 0 <= gy < im.height:
                        fg_pts.add((gx, gy))
        cx += gw + 1
    for gx, gy in fg_pts:
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                if dx == 0 and dy == 0:
                    continue
                nx, ny = gx + dx, gy + dy
                if x0 <= nx < x1 and 0 <= ny < im.height and (nx, ny) not in fg_pts:
                    px[nx, ny] = (*outline, 255)
    for gx, gy in fg_pts:
        t = (gy - sy) / 4.0
        col = tuple(int(fg_top[i] * (1 - t) + fg_bot[i] * t) for i in range(3))
        px[gx, gy] = (*col, 255)


def make_s_ico_info(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_IcoInfo')[0].copy()
    draw_pixel_tag(im, 166, 176, 'NG' if lang == 'vi' else 'D')
    draw_pixel_tag(im, 176, 197, '%OFF', fg_top=(255, 240, 248), fg_bot=(255, 175, 220), outline=(42, 32, 118))
    draw_pixel_tag(im, 197, 207, 'CAI' if lang == 'vi' else 'EA')
    return im


# ==============================================================================
# GROUP A01 — Create Room Mode Card ('fx', 'CustomMap/Normal_bt01_1') (VI & EN)
# ==============================================================================
def make_normal_bt01_1(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'CustomMap/Normal_bt01_1')[0].copy()
    uniq = sorted(reader.frame_rects('fx', 'CustomMap/Normal_bt01_1', 0), key=lambda r: r[0])
    px = im.load()

    # Measure exact slanted hexagonal ribbon interior offsets & clean vertical orange gradient
    # from Card 0 (blue card, where ribbon has R > 90 and B < 95 while blue surround has B = 255).
    c0_x0, c0_y0, c0_x1, _ = uniq[0]
    c0_w = c0_x1 - c0_x0
    hex_margins = {}
    hex_orange = {}
    for dy in range(3, 18):
        rib_xs = [dx for dx in range(16, c0_w - 16)
                  if px[c0_x0 + dx, c0_y0 + dy][2] < 95 and px[c0_x0 + dx, c0_y0 + dy][0] > 90]
        if not rib_xs:
            continue
        # Preserve the 2px dark-brown slanted hexagonal border on left & right!
        left_in = min(rib_xs) + 2
        right_margin = c0_w - 1 - (max(rib_xs) - 2)
        hex_margins[dy] = (left_in, right_margin)
        # Collect clean interior orange pixels (excluding white glyph ink & dark-brown outline)
        samples = [
            px[c0_x0 + dx, c0_y0 + dy][:3]
            for dx in range(left_in + 1, c0_w - right_margin - 1)
            if px[c0_x0 + dx, c0_y0 + dy][0] >= 215
            and 95 <= px[c0_x0 + dx, c0_y0 + dy][1] <= 195
            and px[c0_x0 + dx, c0_y0 + dy][2] <= 75
        ]
        if samples:
            hex_orange[dy] = tuple(int(statistics.median(s[c] for s in samples)) for c in range(3))
        elif dy == 3:
            hex_orange[dy] = (255, 162, 88)
        else:
            hex_orange[dy] = (232, 118, 46)

    tag_lbl = '+SÁNG TẠO' if lang == 'vi' else '+CREATOR'
    hdr_lbl = 'CHẾ ĐỘ THƯỜNG' if lang == 'vi' else 'NORMAL MODE'

    for idx, (x0, y0, x1, y1) in enumerate(uniq):
        # 1. Clean interior of slanted orange hexagonal ribbon (zero '+' or '터' remnants, border intact!)
        for dy, (lm, rm) in hex_margins.items():
            col = hex_orange[dy]
            yy = y0 + dy
            for xx in range(x0 + lm, x1 - rm):
                px[xx, yy] = (*col, px[xx, yy][3])
        draw_centered_rgb(im, (x0 + 23, y0 + 3, x1 - 23, y0 + 18), tag_lbl,
                          fill=(255, 255, 255), stroke_fill=(138, 34, 0), stroke_width=1,
                          max_size=10, min_size=8, font_path=FONT_BLACK)

        # 2. Clean card header down to y0+50 (portrait border starts at y0+51 -> zero '_ _' on green card 3!)
        fill_hgrad_from_col(im, (x0 + 9, y0 + 20, x1 - 9, y0 + 50), x0 + 10)
        is_disabled = (idx == 2)
        is_selected = (idx == 3)
        if is_disabled:
            fg, st = (145, 198, 236), (38, 110, 170)
        elif is_selected:
            fg, st = (255, 255, 255), (32, 115, 0)
        else:
            fg, st = (255, 255, 255), (12, 72, 148)
        draw_centered_rgb(im, (x0 + 6, y0 + 19, x1 - 6, y0 + 45), hdr_lbl,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                          max_size=11 if lang == 'vi' else 12, min_size=8, font_path=FONT_BLACK)
    return im


# ==============================================================================
# GROUP A02 — Room Settings Mode Cards ('FxMap', 'Prepare/Roominfo_*') (VI & EN)
# ==============================================================================
def make_roominfo_card(reader: PackReader, entry: str, label: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxMap', entry)]
    for im in imgs:
        w, h = im.size
        n = h // 182
        for i in range(n):
            y0 = i * 182
            sample = im.getpixel((14, y0 + 20))[:3]
            is_green = sample[1] > sample[2] + 30
            is_disabled = (i == 2 and n == 5)
            # Clear down to y0+46 using sample_x=14 so zero '_ _' bars remain on green card 3!
            fill_hgrad_from_col(im, (12, y0 + 10, w - 12, y0 + 46), 14)
            if is_disabled:
                fg, st = (140, 196, 236), (35, 108, 168)
            elif is_green:
                fg, st = (255, 255, 255), (32, 115, 0)
            else:
                fg, st = (255, 255, 255), (12, 72, 148)
            draw_centered_rgb(im, (10, y0 + 9, w - 10, y0 + 41), label,
                              fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                              max_size=13, min_size=9, font_path=FONT_BLACK)
    return imgs


# ==============================================================================
# GROUP A03 & Battle_bt01 — Create Room 'Gametype_bt01' & 'Battle_bt01'
# ==============================================================================
def make_gametype_bt01(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxStage', 'Lobby/Gametype_bt01')]
    label = 'LOẠI TRÒ CHƠI' if lang == 'vi' else 'GAME TYPE'
    # sub 0: 127x352 = 2 stacked 176px cards (0=normal, 1=disabled). Leave y >= y0+41 untouched!
    im0 = imgs[0]
    w0 = im0.width
    for i in range(2):
        y0 = i * 176
        fill_hgrad_from_col(im0, (10, y0 + 9, w0 - 10, y0 + 40), 11)
        is_dis = (i == 1)
        fg = (145, 200, 238) if is_dis else (255, 255, 255)
        st = (35, 110, 170) if is_dis else (12, 72, 148)
        draw_centered_rgb(im0, (7, y0 + 8, w0 - 7, y0 + 39), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_dis else 1,
                          max_size=11 if lang == 'vi' else 12, min_size=8, font_path=FONT_BLACK)
    # sub 1: 129x186 = 1 selected bright cyan card. Leave y >= 43 untouched!
    im1 = imgs[1]
    w1 = im1.width
    fill_hgrad_from_col(im1, (10, 9, w1 - 10, 42), 11)
    draw_centered_rgb(im1, (7, 9, w1 - 7, 41), label,
                      fill=(255, 255, 255), stroke_fill=(0, 98, 195), stroke_width=2,
                      max_size=11 if lang == 'vi' else 12, min_size=8, font_path=FONT_BLACK)
    return imgs


def make_battle_bt01(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxStage', 'Lobby/Battle_bt01')]
    label = 'HỢP SỨC' if lang == 'vi' else 'CO-OP BATTLE'
    im0 = imgs[0]
    cw = im0.width // 7
    for idx in range(7):
        x0, x1 = idx * cw, (idx + 1) * cw
        fill_hgrad_from_col(im0, (x0 + 12, 9, x1 - 12, 40), x0 + 11)
        is_dis = (idx == 2)
        fg = (145, 200, 238) if is_dis else (255, 255, 255)
        st = (35, 110, 170) if is_dis else (10, 68, 145)
        draw_centered_rgb(im0, (x0 + 8, 9, x1 - 8, 39), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_dis else 1,
                          max_size=13, min_size=9, font_path=FONT_BLACK)
    im1 = imgs[1]
    fill_hgrad_from_col(im1, (12, 10, im1.width - 12, 45), 11)
    draw_centered_rgb(im1, (8, 9, im1.width - 8, 43), label,
                      fill=(255, 255, 255), stroke_fill=(130, 0, 120), stroke_width=2,
                      max_size=14, min_size=9, font_path=FONT_BLACK)
    return imgs


# ==============================================================================
# GROUP A04 — Create Room 'Lobby/Monster2_bt01[0..3]' (VI & EN)
# GROUP A05 — Co-op Starburst Badges ('Lobby/new_bigAIBattleSeason2' & 'small')
# ==============================================================================
def _load_season2_asset(name: str) -> Image.Image:
    return Image.open(Path(__file__).resolve().parent / 'assets' / 'season2' / name).convert('RGBA')


def _fit_color_matrix(src_rgb, ref_rgb, mask):
    """Fit a 3x4 affine RGB color matrix mapping src_rgb -> ref_rgb over boolean mask."""
    import numpy as np
    X = src_rgb[mask].astype(np.float64)
    Y = ref_rgb[mask].astype(np.float64)
    X_aug = np.concatenate([X, np.ones((X.shape[0], 1), dtype=np.float64)], axis=1)
    M, _, _, _ = np.linalg.lstsq(X_aug, Y, rcond=None)
    return M


def _apply_color_matrix(rgb, M):
    import numpy as np
    h, w, _ = rgb.shape
    X = rgb.reshape(-1, 3).astype(np.float64)
    X_aug = np.concatenate([X, np.ones((X.shape[0], 1), dtype=np.float64)], axis=1)
    return np.clip(X_aug @ M, 0, 255).reshape(h, w, 3).astype(np.float32)


def _tint_logo_cyan(logo: Image.Image) -> Image.Image:
    """Apply KR disabled cyan-blue wash while preserving alpha and luminance contrast."""
    r, g, b, a = logo.split()
    gray = logo.convert('L')
    nr = gray.point(lambda v: int(18 + v * 0.42))
    ng = gray.point(lambda v: int(112 + v * 0.56))
    nb = gray.point(lambda v: int(188 + v * 0.26))
    return Image.merge('RGBA', (nr, ng, nb, a))


def make_monster2_bt01(reader: PackReader, lang: str):
    import numpy as np
    from PIL import ImageDraw, ImageFilter

    kr_imgs = [im.copy() for im in reader.load_i16('kr', 'FxStage', 'Lobby/Monster2_bt01')]
    hdr_lbl = 'CHẾ ĐỘ QUÁI VẬT' if lang == 'vi' else 'MONSTER MODE'
    base_logo = _load_season2_asset('monster2_logo_vi.png' if lang == 'vi' else 'monster2_logo_en.png')
    cp_arr = np.asarray(_load_season2_asset('monster2_cleanplate.png').convert('RGB'), dtype=np.float32)
    th, tw, _ = cp_arr.shape

    # Mask of untouched artwork (zero Korean text) used to fit each card's exact tint/LUT.
    untouched = np.zeros((th, tw), dtype=bool)
    untouched[:int(th * 0.52), :] = True
    untouched[:, :int(tw * 0.28)] = True

    # Crisp feathered mask covering ONLY the exact bottom-right '몬스터 SEASON 2' logo area
    # (keeps the top glossy bar, outer frame, blue monster, and green monster face 100% KR-native).
    mask_im = Image.new('L', (tw, th), 0)
    md = ImageDraw.Draw(mask_im)
    md.rounded_rectangle((42, 68, tw - 3, th - 3), radius=7, fill=255)
    mask_im = mask_im.filter(ImageFilter.GaussianBlur(1.0))
    cp_alpha = (np.asarray(mask_im, dtype=np.float32) / 255.0)[..., None]

    # Reference orange card inner window for clean tint matching across all 8 cards.
    ref_orange = np.asarray(kr_imgs[1].crop((12, 52, 165, 176)).convert('RGB'), dtype=np.float32)

    def paint_monster_card(im: Image.Image, y0: int, card_h: int, is_orange: bool, is_disabled: bool):
        w = im.width
        hdr_y1 = y0 + (45 if is_orange else 42)
        fill_hgrad_from_col(im, (12, y0 + 9, w - 12, hdr_y1), 11)
        if is_disabled:
            fg, st = (145, 200, 238), (35, 110, 170)
        elif is_orange:
            fg, st = (255, 255, 255), (155, 58, 0)
        else:
            fg, st = (255, 255, 255), (12, 72, 148)
        draw_centered_rgb(im, (8, y0 + 8, w - 8, hdr_y1 - 2), hdr_lbl,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                          max_size=12 if lang == 'vi' else 13, min_size=9, font_path=FONT_BLACK)

        # Exact inner maroon-box window (aligned ±0px via grid search against KR).
        wx0 = 12
        wy0 = y0 + (52 if is_orange else 42)
        wx1, wy1 = wx0 + tw, wy0 + th
        orig_rgba = np.asarray(im.crop((wx0, wy0, wx1, wy1)).convert('RGBA'), dtype=np.float32)
        orig_rgb = orig_rgba[..., :3]
        orig_a = orig_rgba[..., 3:4]

        # Fit 3x4 affine RGB color matrix from crisp orange cleanplate -> this exact card's palette.
        if is_orange:
            matched_cp = cp_arr
        else:
            # Chain cleanplate -> exact card palette using untouched upper/left pixels of this card.
            M = _fit_color_matrix(ref_orange, orig_rgb, untouched)
            matched_cp = _apply_color_matrix(cp_arr, M)

        blended_rgb = np.clip(orig_rgb * (1.0 - cp_alpha) + matched_cp * cp_alpha, 0, 255)
        restored_win = Image.fromarray(np.concatenate([blended_rgb, orig_a], axis=2).astype(np.uint8), 'RGBA')
        im.paste(restored_win, (wx0, wy0))

        # Fit curated Nano Banana sculpted logo cleanly over the crisp text-free artwork.
        bx1 = (w - 13) if is_orange else (w - 11)
        by0 = y0 + (126 if is_orange else 118)
        by1 = y0 + (174 if is_orange else 165)
        slot_w = (bx1 - (54 if lang == 'vi' else 48)) + 1
        slot_h = (by1 - by0) + 6
        scale = min(slot_w / base_logo.width, slot_h / base_logo.height)
        lw = max(1, round(base_logo.width * scale))
        lh = max(1, round(base_logo.height * scale))
        logo = base_logo.resize((lw, lh), Image.LANCZOS)
        if is_disabled:
            logo = _tint_logo_cyan(logo)
        lx = bx1 - lw + 1
        ly = by1 - lh + 1
        tile = im.crop((0, y0, w, y0 + card_h)).convert('RGBA')
        ov = Image.new('RGBA', tile.size, (0, 0, 0, 0))
        ov.paste(logo, (lx, ly - y0), logo)
        orig_tile_a = tile.split()[3]
        comp = Image.alpha_composite(tile, ov)
        r, g, b, _ = comp.split()
        im.paste(Image.merge('RGBA', (r, g, b, orig_tile_a)), (0, y0))

    # sub 0: 5 stacked 176px cards
    for i in range(5):
        paint_monster_card(kr_imgs[0], i * 176, 176, is_orange=False, is_disabled=(i == 2))
    # sub 1: 174x186 orange selected
    paint_monster_card(kr_imgs[1], 0, 186, is_orange=True, is_disabled=False)
    # sub 2 & 3: 171x176 blue cards
    paint_monster_card(kr_imgs[2], 0, 176, is_orange=False, is_disabled=False)
    paint_monster_card(kr_imgs[3], 0, 176, is_orange=False, is_disabled=False)
    return kr_imgs


def make_season2_badge(reader: PackReader, entry: str, lang: str) -> Image.Image:
    """Replace ONLY the '시즌2' sticker lettering with pixel-aligned Nano Banana art (zero blur!)."""
    import numpy as np
    from PIL import ImageDraw, ImageFilter

    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    w, h = im.size
    n = h // 92
    is_small = ('small' in entry)

    kr_big_ref = np.asarray(
        reader.load_i16('kr', 'FxStage', 'Lobby/new_bigAIBattleSeason2')[0].crop((0, 3 * 92, 107, 4 * 92)).convert('RGB'),
        dtype=np.float32,
    )
    loc_pil = _load_season2_asset('aibattle_s2_card_vi.png' if lang == 'vi' else 'aibattle_s2_card_en.png').convert('RGB')
    loc_card = np.asarray(loc_pil, dtype=np.float32)

    def build_pmask(size_wh: tuple[int, int]) -> np.ndarray:
        m = Image.new('L', size_wh, 0)
        d = ImageDraw.Draw(m)
        if lang == 'vi':
            pts = [(35, 68), (58, 63), (75, 56), (99, 55), (104, 71), (101, 86), (82, 91), (42, 91), (34, 83)]
        else:
            pts = [(27, 68), (52, 63), (74, 56), (99, 55), (104, 72), (101, 86), (82, 91), (34, 91), (25, 82)]
        d.polygon(pts, fill=255)
        m = m.filter(ImageFilter.GaussianBlur(0.8))
        return (np.asarray(m, dtype=np.float32) / 255.0)[..., None]

    # Full-size (107x92) mask for big f0..f8 and small f3 (selected magenta card).
    pmask_full = build_pmask((107, 92))
    # Unselected small cards (f0, f1, f2, f4..f7) have the sticker scaled to 89x76 at (14, 8),
    # and pressed state (f1) shifted (+1, +1) -> (15, 9).
    sm_nw, sm_nh = 89, 76
    kr_sm_ref_pil = Image.fromarray(kr_big_ref.astype(np.uint8), 'RGB').resize((sm_nw, sm_nh), Image.LANCZOS)
    kr_sm_ref = np.asarray(kr_sm_ref_pil, dtype=np.float32)
    loc_sm_card = np.asarray(loc_pil.resize((sm_nw, sm_nh), Image.LANCZOS), dtype=np.float32)
    pmask_sm_full = np.asarray(
        Image.fromarray((pmask_full[..., 0] * 255).astype(np.uint8), 'L').resize((sm_nw, sm_nh), Image.BILINEAR),
        dtype=np.float32,
    )[..., None] / 255.0

    # Full-sticker color-fit mask (stars + blue burst + white border + black outline, excluding '시즌2' letters!)
    # Fitting over the full sticker palette keeps black razor-sharp black and white razor-sharp white.
    sticker_fit_sm = np.zeros((sm_nh, sm_nw), dtype=bool)
    sticker_fit_sm[26:72, 12:86] = True
    sticker_fit_sm[48:75, 29:85] = False  # exclude '시즌2' text region

    for i in range(n):
        y0 = i * 92
        tile = im.crop((0, y0, w, y0 + 92)).convert('RGBA')
        tile_arr = np.asarray(tile, dtype=np.float32)
        orig_rgb = tile_arr[..., :3]
        orig_a = tile_arr[..., 3]

        is_small_unselected = is_small and (i != 3)
        if is_small_unselected:
            tx, ty = (15, 9) if i == 1 else (14, 8)
            view_rgb = orig_rgb[ty:ty + sm_nh, tx:tx + sm_nw]
            # Fit 3x4 affine color matrix on the full sticker palette (stars/burst/white/black).
            M = _fit_color_matrix(kr_sm_ref, view_rgb, sticker_fit_sm)
            patch_rgb = _apply_color_matrix(loc_sm_card, M)
            eff_a = pmask_sm_full.copy()
            out_view = np.clip(view_rgb * (1.0 - eff_a) + patch_rgb * eff_a, 0, 255)
            new_rgb = orig_rgb.copy()
            new_rgb[ty:ty + sm_nh, tx:tx + sm_nw] = out_view
            new_a = orig_a.copy()
            solid = (eff_a[..., 0] > 0.6) & (loc_sm_card.mean(axis=2) > 20)
            new_a[ty:ty + sm_nh, tx:tx + sm_nw] = np.where(solid, np.maximum(new_a[ty:ty + sm_nh, tx:tx + sm_nw], 255.0), new_a[ty:ty + sm_nh, tx:tx + sm_nw])
        else:
            dx = 1 if is_small else 0  # small f3 (108x92) is big f3 (107x92) shifted +1px right
            frame_view = orig_rgb[:, dx:dx + 107]
            is_dither_frame = (not is_small) and (i in (0, 1))
            if is_dither_frame:
                diff_to_ref = np.abs(frame_view - kr_big_ref).mean(axis=2, keepdims=True)
                sticker_weight = np.clip(1.0 - (diff_to_ref - 14.0) / 24.0, 0.0, 1.0)
                eff_a = pmask_full * sticker_weight * 0.85
                patch_rgb = loc_card
            else:
                patch_rgb = loc_card
                eff_a = pmask_full.copy()
                # Preserve pure-white KR twinkle sparkles on big f6..f8 (exclude color-cycling burst behind letters).
                if (not is_small) and i >= 6:
                    lum_f = frame_view.mean(axis=2, keepdims=True)
                    lum_r = kr_big_ref.mean(axis=2, keepdims=True)
                    is_white = frame_view.min(axis=2, keepdims=True) > 225.0
                    sparkle = (lum_f - lum_r > 45.0) & is_white
                    sparkle[83:, :, :] = False
                    eff_a = np.where(sparkle, 0.0, eff_a)

            out_view = np.clip(frame_view * (1.0 - eff_a) + patch_rgb * eff_a, 0, 255)
            new_rgb = orig_rgb.copy()
            new_rgb[:, dx:dx + 107] = out_view
            new_a = orig_a.copy()
            if not is_dither_frame:
                solid = (eff_a[..., 0] > 0.6) & (loc_card.mean(axis=2) > 20)
                new_a[:, dx:dx + 107] = np.where(solid, np.maximum(new_a[:, dx:dx + 107], 255.0), new_a[:, dx:dx + 107])

        out_tile = np.concatenate([new_rgb, new_a[..., None]], axis=2).astype(np.uint8)
        im.paste(Image.fromarray(out_tile, 'RGBA'), (0, y0))
    return im


# ==============================================================================
# GROUP A06 — Character Filter Tabs ('CharacterSelectAll/*BT01..04') (VI & EN)
# ==============================================================================
def make_char_tab(reader: PackReader, entry: str, label: str, small: bool) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', entry)[0].copy()
    w, h = im.size
    n = 5
    row_h = h // n
    # Preserve Row 1 top highlight bar (ry=3..5 on small, ry=4..6 on large) and KR rounded-corner binary alpha!
    for i in range(n):
        y0 = i * row_h
        if small:
            fill_hgrad_from_col(im, (4, y0 + 6, w - 4, y0 + row_h - 3), 5)
        else:
            fill_hgrad_from_col(im, (6, y0 + 7, w - 6, y0 + row_h - 4), 7)
        if i == 3:
            fg, st, sw = (8, 42, 108), (225, 248, 255), 1
        elif i == 2:
            fg, st, sw = (155, 200, 238), (24, 62, 126), 1
        else:
            fg, st, sw = (255, 255, 255), (10, 42, 112), 1
        draw_centered_rgb(im, (3, y0 + 3, w - 3, y0 + row_h - 2), label,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=10 if small else 12, min_size=7 if small else 9,
                          font_path=FONT_BOLD if small else FONT_BLACK)
    return im


# ==============================================================================
# GROUP A07 — Waiting Room Backgrounds & 'Prepare/PRE_Img[0]' (VI & EN)
# ==============================================================================
def make_prepare_castage(reader: PackReader, entry: str, lang: str, has_char_header: bool) -> Image.Image:
    im = reader.load_jpg('kr', 'FxMap', entry).copy()
    if has_char_header:
        fill_hgrad_from_col(im, (480, 40, 610, 57), [616, 618, 620])
        draw_left_rgb(im, 483, 41, 'NHÂN VẬT' if lang == 'vi' else 'CHARACTER',
                      fill=(8, 46, 112), size=11, font_path=FONT_BLACK)
    fill_hgrad_from_col(im, (480, 256, 595, 273), [600, 602, 604])
    draw_left_rgb(im, 483, 257, 'CHỌN ĐỘI' if lang == 'vi' else 'TEAM',
                  fill=(8, 46, 112), size=11, font_path=FONT_BLACK)
    fill_hgrad_from_col(im, (480, 326, 560, 343), [566, 568, 570])
    draw_left_rgb(im, 483, 327, 'BẢN ĐỒ' if lang == 'vi' else 'MAP',
                  fill=(8, 46, 112), size=11, font_path=FONT_BLACK)
    # AUTO READY / TỰ ĐỘNG box: sample dark interior (716, 503), never outer border (716, 496)!
    bg_auto = im.getpixel((716, 503))
    fill_solid_keep_alpha(im, (713, 498, 748, 526), bg_auto)
    l1, l2 = ('TỰ', 'ĐỘNG') if lang == 'vi' else ('AUTO', 'READY')
    draw_centered_rgb(im, (712, 498, 749, 512), l1,
                      fill=(180, 230, 255), stroke_fill=(4, 34, 82), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_BOLD)
    draw_centered_rgb(im, (712, 511, 749, 525), l2,
                      fill=(180, 230, 255), stroke_fill=(4, 34, 82), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_BOLD)
    return im


def make_pre_img(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxMap', 'Prepare/PRE_Img')[0].copy()
    px = im.load()
    # Tile KR's untouched 4px 2x2 dotted grid from x=4..7 across x=5..89 on all 4 16px rows!
    for r in range(4):
        y0 = r * 16
        for dy in range(1, 15):
            yy = y0 + dy
            tile = [px[4 + k, yy] for k in range(4)]
            for xx in range(5, 89):
                px[xx, yy] = (*tile[(xx - 4) % 4][:3], px[xx, yy][3])

    specs = (
        ('SẴN SÀNG', (110, 178, 232), (85, 148, 205), (0, 32, 64)),
        ('SẴN SÀNG', (255, 235, 35), (255, 175, 0), (155, 12, 0)),
        ('CHỦ PHÒNG', (120, 255, 245), (0, 220, 240), (0, 78, 168)),
        ('SIÊU THỊ', (145, 255, 85), (65, 235, 42), (0, 96, 12)),
    ) if lang == 'vi' else (
        ('READY', (110, 178, 232), (85, 148, 205), (0, 32, 64)),
        ('READY', (255, 235, 35), (255, 175, 0), (155, 12, 0)),
        ('HOST', (120, 255, 245), (0, 220, 240), (0, 78, 168)),
        ('SHOP', (145, 255, 85), (65, 235, 42), (0, 96, 12)),
    )
    for r, (lbl, top_c, bot_c, st_c) in enumerate(specs):
        y0 = r * 16
        draw_grad_text_rgb(im, (4, y0 + 1, 90, y0 + 15), lbl,
                           top_c, bot_c, st_c, stroke_width=1,
                           max_size=10 if lang == 'vi' else 11, min_size=8, font_path=FONT_BLACK)
    return im


# ==============================================================================
# GROUP A08 — In-Match Tutorial Popups, NoticeDangerTile & Game/BtMypage
# ==============================================================================
def _is_clean_cyan(p):
    return p[0] <= 86 and p[1] >= 152 and p[2] >= 220


def _tile_cyan_grid(im: Image.Image, box, donor_x0: int, pitch_x: int):
    """Tile untouched cyan keyboard-grid columns [donor_x0 .. donor_x0+pitch_x) across box."""
    x0, y0, x1, y1 = box
    px = im.load()
    src = {}
    for y in range(y0, y1):
        src[y] = [px[donor_x0 + k, y][:3] for k in range(pitch_x)]
    for y in range(y0, y1):
        row_t = src[y]
        for x in range(x0, x1):
            c = row_t[(x - donor_x0) % pitch_x]
            px[x, y] = (*c, px[x, y][3])


def _erase_noncyan_from_pitch(im: Image.Image, box, pitch_x: int):
    """Erase only non-cyan glyph+outline pixels (+1px fringe) by copying clean cyan at x +/- k*pitch_x."""
    x0, y0, x1, y1 = box
    px = im.load()
    w, h = im.size
    dirty = set()
    for y in range(y0, y1):
        for x in range(x0, x1):
            if not _is_clean_cyan(px[x, y]):
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        nx, ny = x + dx, y + dy
                        if x0 <= nx < x1 and y0 <= ny < y1:
                            dirty.add((nx, ny))
    for x, y in sorted(dirty):
        chosen = None
        for mul in (1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6):
            sx = x + mul * pitch_x
            if 132 <= sx < w - 14 and (sx, y) not in dirty and _is_clean_cyan(px[sx, y]):
                chosen = px[sx, y][:3]
                break
        if chosen is None:
            # Fallback to nearest clean cyan pixel on same scanline
            for sx in range(w - 16, 132, -1):
                if (sx, y) not in dirty and _is_clean_cyan(px[sx, y]):
                    chosen = px[sx, y][:3]
                    break
        if chosen is not None:
            px[x, y] = (*chosen, px[x, y][3])


def _clean_pill_mask(im: Image.Image, box, pill_rgb, is_glyph_fn):
    x0, y0, x1, y1 = box
    px = im.load()
    to_fill = set()
    for y in range(y0, y1):
        for x in range(x0, x1):
            if is_glyph_fn(px[x, y]):
                to_fill.add((x, y))
    for x, y in to_fill:
        px[x, y] = (*pill_rgb, px[x, y][3])


def make_user_ctrl(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    if entry == 'Game/UserCtrl':
        # Start strictly at x >= 132 so red hand + white outline at x <= 130 is 100% untouched,
        # and stop at y=86 so [Ctrl] keycap top border at y >= 88 is 100% untouched!
        _tile_cyan_grid(im, (132, 32, 299, 86), donor_x0=299, pitch_x=19)
        lines = ['Nhấn Ctrl để', 'dùng vật phẩm~'] if lang == 'vi' else ['Press Ctrl to', 'use an item~']
        for i, ln in enumerate(lines):
            draw_grad_text_rgb(im, (132, 34 + i * 24, 326, 59 + i * 24), ln,
                               (255, 242, 48), (255, 186, 12), (118, 22, 0),
                               stroke_width=2, max_size=15, min_size=11)
        yel_rgb = im.getpixel((270, 94))[:3]
        _clean_pill_mask(im, (265, 92, 336, 118), yel_rgb, lambda p: p[0] < 225 or p[1] < 195 or p[2] > 60)
        draw_centered_rgb(im, (265, 92, 334, 118),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(145, 38, 0), max_size=11, min_size=9, font_path=FONT_BLACK)
    else:
        # UserCtrl2P (438x161): tile untouched 18px grid cells from x=408..426 across x=140..408, y=24..56
        _tile_cyan_grid(im, (140, 24, 408, 56), donor_x0=408, pitch_x=18)
        headline = 'Nhấn Ctrl để dùng vật phẩm~' if lang == 'vi' else 'Press Ctrl to use an item~'
        draw_grad_text_rgb(im, (136, 26, 410, 56), headline,
                           (255, 242, 48), (255, 186, 12), (118, 22, 0),
                           stroke_width=2, max_size=15, min_size=11)
        # 1P Blue Pill (x=197..267, y=94..123): overwrite full interior (white fill + dark stroke + AA edges)
        # row-by-row using KR's untouched pill column x=197, stopping 2px inside the rounded right cap!
        px = im.load()
        for y in range(94, 124):
            pill_xs = [x for x in range(196, 269) if px[x, y][1] < 170 and px[x, y][2] < 230]
            if len(pill_xs) >= 6:
                c_pill = px[197, y][:3]
                x_end = min(263, max(pill_xs) - 1)
                for x in range(198, x_end + 1):
                    px[x, y] = (*c_pill, px[x, y][3])
        draw_centered_rgb(im, (197, 95, 264, 121),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(255, 255, 255), stroke_fill=(8, 48, 118), stroke_width=1,
                          max_size=10, min_size=8, font_path=FONT_BOLD)
        # 2P Yellow Pill (x=277..347, y=94..123): wipe interior all the way to x=347 (right before [Ctrl] border at 348)!
        yel_rgb = im.getpixel((310, 96))[:3]
        _clean_pill_mask(im, (277, 94, 348, 123), yel_rgb,
                         lambda p: p[2] < 130 and (p[0] < 235 or p[1] < 210 or p[2] > 45))
        draw_centered_rgb(im, (279, 95, 345, 121),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(145, 38, 0), max_size=10, min_size=8, font_path=FONT_BLACK)
    return im


def _is_yellow_korean_glyph_or_halo(p) -> bool:
    # Matches brown Korean ink + AA onto yellow (G < 206, B < 145) and the 1px pale-cream
    # Korean drop-highlight (R >= 235, G >= 232, 45 <= B < 215), while preserving both
    # yellow-cyan diagonal triangle AA edges and glossy cyan-white bubble highlights (B >= 220).
    return (p[1] < 206 and p[2] < 145) or (p[0] >= 235 and p[1] >= 232 and 45 <= p[2] < 215)


def make_user_guide(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/UserGuide')[0].copy()
    # 1. Erase headline + '이동키' on the 19px cyan keyboard grid (keycap [↑] starts at x=318, y=41)
    _erase_noncyan_from_pitch(im, (136, 24, 258, 86), 19)
    _erase_noncyan_from_pitch(im, (274, 48, 317, 64), 19)
    # 2. Clean ONLY inside keycap-safe yellow directional arrow polygons (wipes brown ink + pale cream halo)
    yel_arrow = im.getpixel((329, 25))[:3]
    for abox in (
        (315, 23, 342, 41),   # Top arrow (above [↑] border at y=41)
        (267, 65, 293, 90),   # Left arrow (left of [←] border at x=293)
        (365, 65, 396, 90),   # Right arrow (right of [→] border at x=364)
        (315, 89, 342, 112),  # Bottom arrow (below [↓] border at y=88)
    ):
        _clean_pill_mask(im, abox, yel_arrow, _is_yellow_korean_glyph_or_halo)
    # 3. Clean ONLY inside the true [space bar] yellow pill (x=260..314, y=108..127; never touch x>=315!)
    yel_pill = im.getpixel((287, 111))[:3]
    _clean_pill_mask(im, (260, 108, 314, 127), yel_pill, _is_yellow_korean_glyph_or_halo)

    lines = ['Di chuyển', 'như thế này~'] if lang == 'vi' else ["Here's how", 'to move!']
    for i, ln in enumerate(lines):
        draw_grad_text_rgb(im, (136, 36 + i * 23, 258, 59 + i * 23), ln,
                           (255, 242, 48), (255, 186, 12), (118, 22, 0),
                           stroke_width=2, max_size=14, min_size=10, align='left')

    u, mv, lf, rt, dn, sp = (
        ('Lên', 'Di chuyển', 'Trái', 'Phải', 'Xuống', 'Đặt bóng')
        if lang == 'vi' else ('Up', 'Move', 'Left', 'Right', 'Down', 'Drop')
    )
    arrow_fg = (138, 36, 0)
    draw_centered_rgb(im, (319, 25, 339, 40), u, fill=arrow_fg, max_size=8, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (256, 50, 315, 64), mv, fill=(255, 245, 90), stroke_fill=(115, 28, 0),
                      stroke_width=1, max_size=8, min_size=7, align='right')
    draw_centered_rgb(im, (271, 71, 292, 87), lf, fill=arrow_fg, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (365, 71, 391, 87), rt, fill=arrow_fg, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (318, 94, 339, 107), dn, fill=arrow_fg,
                      max_size=6 if lang == 'vi' else 7, min_size=5, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (261, 108, 313, 127), sp,
                      fill=(145, 38, 0), max_size=8, min_size=6, font_path=FONT_CONDENSED)
    return im


def make_user_guide_2p(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/UserGuide2P')[0].copy()
    px = im.load()

    # 1. Headline sits in center-top (x=224..368, y=18..66):
    #    - y=18..34 is the smooth horizontal glossy highlight -> copy from clean column x=366.
    #    - y=34..66 is the 18px cyan keyboard grid -> sample from clean column/grid above 2P left arrow (y>=70).
    fill_hgrad_from_col(im, (224, 18, 368, 35), 366)
    _erase_noncyan_from_pitch(im, (224, 34, 344, 68), 18)
    for y in range(35, 67):
        for x in range(344, 368):
            r, g, b, _ = px[x, y]
            if not (r <= 30 and g >= 175 and b >= 225):
                px[x, y] = px[x, y - 18] if (px[x, y - 18][0] <= 30 and px[x, y - 18][2] >= 225) else px[367, y]

    # 2. 1P blue arrows & blue [Shift] pill: erase ONLY white Korean glyph + AA pixels (R >= 16, B >= 185)
    #    inside tight glyph boxes so all 4 blue triangle arrow silhouettes & keycap borders remain 100% intact.
    blue_arrow = (8, 142, 224)
    for ax0, ay0, ax1, ay1 in ((194, 36, 206, 47), (144, 78, 163, 91), (236, 78, 262, 91), (191, 100, 209, 111)):
        for y in range(ay0, ay1):
            for x in range(ax0, ax1):
                r, g, b, a = px[x, y]
                if r >= 16 and b >= 185:
                    px[x, y] = (*blue_arrow, a)
    blue_pill = (8, 138, 222)
    for y in range(134, 148):
        for x in range(207, 253):
            r, g, b, a = px[x, y]
            if r >= 16 and b >= 185:
                px[x, y] = (*blue_pill, a)

    # 3. 2P yellow arrows & yellow [Shift] pill: sample true (237, 241, 17) body fill & preserve diagonal AA.
    yel_arrow = im.getpixel((400, 29))[:3]
    for abox in ((387, 26, 414, 48), (340, 70, 365, 96), (437, 70, 467, 96), (386, 96, 415, 119)):
        _clean_pill_mask(im, abox, yel_arrow, _is_yellow_korean_glyph_or_halo)
    yel_pill = im.getpixel((394, 134))[:3]
    _clean_pill_mask(im, (348, 131, 397, 150), yel_pill, _is_yellow_korean_glyph_or_halo)

    lines = ['Di chuyển', 'như thế này~'] if lang == 'vi' else ["HERE'S HOW", 'TO MOVE!']
    for i, ln in enumerate(lines):
        draw_grad_text_rgb(im, (222, 21 + i * 22, 372, 44 + i * 22), ln,
                           (255, 242, 48), (255, 186, 12), (118, 22, 0),
                           stroke_width=2, max_size=14, min_size=9)

    u, lf, rt, dn, sp = (
        ('Lên', 'Trái', 'Phải', 'Xuống', 'Đặt bóng')
        if lang == 'vi' else ('Up', 'Left', 'Right', 'Down', 'Drop')
    )
    c1, sh1 = (255, 255, 255), (1, 1, (6, 72, 156, 220))
    c2 = (138, 36, 0)
    draw_centered_rgb(im, (189, 32, 211, 48), u, fill=c1, shadow=sh1, max_size=8, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (143, 76, 163, 92), lf, fill=c1, shadow=sh1, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (237, 76, 261, 92), rt, fill=c1, shadow=sh1, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (189, 98, 210, 112), dn, fill=c1, shadow=sh1, max_size=6 if lang == 'vi' else 7, min_size=5, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (390, 32, 411, 47), u, fill=c2, max_size=8, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (343, 76, 364, 92), lf, fill=c2, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (438, 76, 463, 92), rt, fill=c2, max_size=7, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (390, 98, 411, 113), dn, fill=c2, max_size=6 if lang == 'vi' else 7, min_size=5, font_path=FONT_CONDENSED)

    draw_centered_rgb(im, (208, 132, 253, 150), sp, fill=c1, shadow=sh1, max_size=8, min_size=6, font_path=FONT_CONDENSED)
    draw_centered_rgb(im, (349, 131, 396, 150), sp, fill=(145, 38, 0), max_size=8, min_size=6, font_path=FONT_CONDENSED)
    return im


def make_user_bomb(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/UserBomb')[0].copy()
    px = im.load()
    # Erase ONLY non-cyan glyph+outline pixels (+1px fringe) in (128, 35, 240, 108), keeping decorative stars intact!
    dirty = set()
    for y in range(35, 108):
        for x in range(128, 240):
            r, g, b, _ = px[x, y]
            if not (r <= 86 and g >= 145 and b >= 218):
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        if 128 <= x + dx < 240 and 35 <= y + dy < 108:
                            dirty.add((x + dx, y + dy))
    for x, y in dirty:
        # Sample clean sky cyan on same scanline (avoiding stars which have G < 185)
        sky = [px[sx, y][:3] for sx in range(128, 244)
               if (sx, y) not in dirty and px[sx, y][0] <= 75 and px[sx, y][1] >= 190 and px[sx, y][2] >= 240]
        c = sky[0] if sky else (12, 212, 255)
        px[x, y] = (*c, px[x, y][3])

    lines = (['Bóng nước nổ', 'theo hình', 'chữ thập!']
             if lang == 'vi' else ['Water balloons', 'burst in a', 'cross shape!'])
    for i, ln in enumerate(lines):
        draw_grad_text_rgb(im, (130, 36 + i * 22, 242, 58 + i * 22), ln,
                           (255, 242, 48), (255, 186, 12), (118, 22, 0),
                           stroke_width=2, max_size=14, min_size=10, align='left')
    return im


def make_notice_danger_tile(reader: PackReader, lang: str) -> Image.Image:
    """Rebuild NoticeDangerTile (287x286 = Frame 0 y=0..143 + Frame 1 y=143..286).

    CRITICAL I16 ENCODING NOTE:
    NoticeDangerTile uses inverted raw alpha in Boom's renderer:
    - In decoded RGBA, (0, 0, 0, 255) encodes raw_alpha=0 (100% transparent in-game),
      which is why Frame 1 (y=143..286) is all (0, 0, 0, 255) (blink-off frame).
    - Opaque pixels in Frame 0 (y=0..143) have non-zero RGB and decoded_a = 255 - opacity!
    """
    kr = reader.load_i16('kr', 'FxStage', 'Game/NoticeDangerTile')[0]
    w, h = kr.size  # 287x286
    fh = h // 2     # 143

    # Render normal RGBA warning art on a 287x143 canvas first
    fg = Image.new('RGBA', (w, fh), (0, 0, 0, 0))
    dr = ImageDraw.Draw(fg)
    text = 'NGUY\nHIỂM!' if lang == 'vi' else 'DANGER!'
    max_sz = 52 if lang == 'vi' else 54
    f = fit_font(text, w - 18, fh - 16, max_size=max_sz, min_size=26, font_path=FONT_BLACK, stroke_width=6)
    is_ml = '\n' in text
    bb = (dr.multiline_textbbox((0, 0), text, font=f, stroke_width=6, align='center', spacing=0)
          if is_ml else dr.textbbox((0, 0), text, font=f, stroke_width=6))
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    tx = (w - tw) // 2 - bb[0]
    ty = (fh - th) // 2 - bb[1]

    # Outer dark-navy glow (width=6) + inner maroon border (width=4) matching KR 위험!
    if is_ml:
        dr.multiline_text((tx, ty), text, font=f, fill=(140, 12, 16, 255),
                          stroke_width=6, stroke_fill=(24, 10, 58, 235), align='center', spacing=0)
        dr.multiline_text((tx, ty), text, font=f, fill=(255, 180, 24, 255),
                          stroke_width=4, stroke_fill=(136, 10, 14, 255), align='center', spacing=0)
    else:
        dr.text((tx, ty), text, font=f, fill=(140, 12, 16, 255),
                stroke_width=6, stroke_fill=(24, 10, 58, 235))
        dr.text((tx, ty), text, font=f, fill=(255, 180, 24, 255),
                stroke_width=4, stroke_fill=(136, 10, 14, 255))

    # Vertical yellow -> orange-red gradient inside glyph fill
    mask = Image.new('L', (w, fh), 0)
    mdr = ImageDraw.Draw(mask)
    if is_ml:
        mdr.multiline_text((tx, ty), text, font=f, fill=255, align='center', spacing=0)
    else:
        mdr.text((tx, ty), text, font=f, fill=255)
    mbb = mask.getbbox()
    if mbb:
        grad = Image.new('RGBA', (w, fh), (0, 0, 0, 0))
        gdr = ImageDraw.Draw(grad)
        gh = max(1, mbb[3] - mbb[1] - 1)
        for yy in range(mbb[1], mbb[3]):
            t = (yy - mbb[1]) / gh
            col = (255, int(208 * (1 - t) + 46 * t), int(38 * (1 - t) + 12 * t), 255)
            gdr.line([(mbb[0], yy), (mbb[2], yy)], fill=col)
        fg.paste(grad, (0, 0), mask)

    # Convert Frame 0 to KR's inverted-alpha representation, and keep Frame 1 = (0, 0, 0, 255)
    out = Image.new('RGBA', (w, h), (0, 0, 0, 255))
    fpx = fg.load()
    opx = out.load()
    for y in range(fh):
        for x in range(w):
            r, g, b, op = fpx[x, y]
            if op == 0:
                opx[x, y] = (0, 0, 0, 255)
            else:
                if (r, g, b) == (0, 0, 0):
                    b = 1
                opx[x, y] = (r, g, b, 255 - op)
    return out


# ==============================================================================
# Generic Multi-Row Button Helpers (100% KR Base + Master 102x150 Template)
# ==============================================================================
BLUE_5ROW_STYLES = (
    ((255, 255, 255), (10, 46, 114), 2),
    ((255, 255, 255), (8, 36, 102), 2),
    ((150, 196, 236), (26, 66, 130), 1),
    ((255, 255, 255), (10, 46, 114), 2),
    ((255, 255, 255), (10, 46, 114), 2),
)


def make_from_master_102x150(reader: PackReader, text: str, max_size: int = 13) -> Image.Image:
    im = reader.master_102x150_blank()
    for i in range(5):
        y0 = i * 30
        fg, st, sw = BLUE_5ROW_STYLES[i]
        draw_centered_rgb(im, (10, y0 + 3, 92, y0 + 27), text,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=max_size, min_size=8, font_path=FONT_BLACK)
    return im


def make_nrow_hgrad_btn(reader: PackReader, pack: str, entry: str, text: str,
                        x_clear, sample_x, pad_y=(4, 4), max_size=12, min_size=8,
                        styles=None, font_path=FONT_BLACK) -> Image.Image:
    im = reader.load_i16('kr', pack, entry)[0].copy()
    rects = reader.frame_rects(pack, entry, 0)
    if not rects:
        rects = [(0, 0, im.width, im.height)]
    n = len(rects)
    for i, (rx0, y0, rx1, y1) in enumerate(rects):
        fill_hgrad_from_col(im, (x_clear[0], y0 + pad_y[0], x_clear[1], y1 - pad_y[1]), sample_x)
        if styles is not None:
            fg, st, sw = styles[min(i, len(styles) - 1)]
        elif i == 2 and n >= 4:
            fg, st, sw = (150, 196, 236), (26, 66, 130), 1
        else:
            fg, st, sw = (255, 255, 255), (10, 46, 114), 1
        draw_centered_rgb(im, (x_clear[0] - 2, y0 + 2, x_clear[1] + 2, y1 - 2), text,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=max_size, min_size=min_size, font_path=font_path)
    return im


def make_4row_blue_btn(reader: PackReader, pack: str, entry: str, text: str,
                       x_clear, sample_x: int, max_size=12, arrow_src_x=None, arrow_dst_x=None):
    im = reader.load_i16('kr', pack, entry)[0].copy()
    kr_orig = im.copy()
    w, h = im.size
    row_h = h // 4
    styles = [
        ((255, 255, 255), (12, 42, 110), 1),
        ((255, 255, 255), (10, 32, 96), 1),
        ((155, 195, 238), (28, 65, 132), 1),
        ((255, 255, 255), (12, 42, 110), 1),
    ]
    for i in range(4):
        y0 = i * row_h
        y1 = y0 + row_h
        # Extract KR's ▲ arrow icon before clearing if requested
        arrow_crop = None
        if arrow_src_x is not None and arrow_dst_x is not None:
            arrow_crop = kr_orig.crop((arrow_src_x[0], y0 + 5, arrow_src_x[1], y1 - 5))
        fill_hgrad_from_col(im, (x_clear[0], y0 + 3, x_clear[1], y1 - 3), sample_x)
        tx1 = x_clear[1]
        if arrow_crop is not None:
            im.paste(arrow_crop, (arrow_dst_x, y0 + 5))
            tx1 = arrow_dst_x - 4
        fill, stroke, sw = styles[i]
        draw_centered_rgb(im, (x_clear[0], y0 + 2, tx1, y1 - 2), text,
                          fill=fill, stroke_fill=stroke, stroke_width=sw,
                          max_size=max_size, min_size=8, font_path=FONT_BOLD)
    return im


# ==============================================================================
# GROUP A09 — Shop Sprites
# ==============================================================================
def make_shop_speech_bubble(reader: PackReader, entry: str, lang: str, bubble_x=(34, 158),
                            bubble_y=(150, 238), sample_x=32, center_x=95, y_vi=174, y_en=171) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    orig_alpha = im.split()[3]
    rgb = im.convert('RGB')
    px = rgb.load()
    # Fill speech-bubble interior with KR's exact flat scanline bubble color sampled at sample_x (ZERO oval ring!)
    for y in range(bubble_y[0], bubble_y[1]):
        bg = px[sample_x, y]
        for x in range(bubble_x[0], bubble_x[1]):
            r, g, b = px[x, y]
            if abs(r - bg[0]) > 3 or abs(g - bg[1]) > 3 or abs(b - bg[2]) > 3:
                px[x, y] = bg
    dr = ImageDraw.Draw(rgb)
    lines = ['Chơi vui hơn', 'với item!'] if lang == 'vi' else ['More fun', 'with items!']
    f = get_font(FONT_BLACK, 15 if lang == 'vi' else 17)
    y_start = y_vi if lang == 'vi' else y_en
    line_gap = 21 if lang == 'vi' else 23
    for idx, line in enumerate(lines):
        bb = dr.textbbox((0, 0), line, font=f)
        tw = bb[2] - bb[0]
        tx = center_x - tw // 2 - bb[0]
        ty = y_start + idx * line_gap - bb[1]
        dr.text((tx, ty + 1), line, font=f, fill=(232, 246, 255))
        dr.text((tx, ty), line, font=f, fill=(10, 48, 128))
    r, g, b = rgb.split()
    return Image.merge('RGBA', (r, g, b, orig_alpha))


def make_shop_main_bg(reader: PackReader, lang: str) -> Image.Image:
    return make_shop_speech_bubble(reader, 'Shop/ShopMainBG', lang,
                                   bubble_x=(34, 158), bubble_y=(150, 238),
                                   sample_x=32, center_x=95, y_vi=174, y_en=171)


def make_shop_s_main(reader: PackReader, lang: str) -> Image.Image:
    # S_Main (508x454): speech-bubble interior is flat (211, 240, 255) across Korean text bbox (48, 27, 142, 107)
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_Main')[0].copy()
    orig_alpha = im.split()[3]
    rgb = im.convert('RGB')
    px = rgb.load()
    bg = px[95, 26]
    for y in range(27, 107):
        for x in range(48, 142):
            px[x, y] = bg
    dr = ImageDraw.Draw(rgb)
    lines = ['Chơi vui hơn', 'với item!'] if lang == 'vi' else ['More fun', 'with items!']
    f = get_font(FONT_BLACK, 15 if lang == 'vi' else 17)
    y_start = 47 if lang == 'vi' else 45
    line_gap = 21 if lang == 'vi' else 23
    for idx, line in enumerate(lines):
        bb = dr.textbbox((0, 0), line, font=f)
        tw = bb[2] - bb[0]
        tx = 95 - tw // 2 - bb[0]
        ty = y_start + idx * line_gap - bb[1]
        dr.text((tx, ty + 1), line, font=f, fill=(232, 246, 255))
        dr.text((tx, ty), line, font=f, fill=(10, 48, 128))
    r, g, b = rgb.split()
    return Image.merge('RGBA', (r, g, b, orig_alpha))


def make_bt_charge_cash(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/BT_ChargeCash')[0].copy()
    lbl = 'NẠP XU' if lang == 'vi' else 'CHARGE NX'
    for i in range(5):
        y0 = i * 49
        fill_hgrad_from_col(im, (18, y0 + 6, 180, y0 + 43), 15)
        if i == 2:
            # Warm translucent gold disabled state matching KR!
            draw_centered_rgb(im, (16, y0 + 5, 180, y0 + 44), lbl,
                              fill=(242, 178, 48), stroke_fill=(188, 102, 12), stroke_width=2,
                              max_size=20, min_size=12, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (16, y0 + 5, 180, y0 + 44), lbl,
                               (255, 255, 255), (255, 240, 180), (168, 62, 0),
                               stroke_width=2, max_size=20, min_size=12)
    return im


def make_s_bt_recha_cash(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_BtRechaCash')[0].copy()
    lbl = 'NẠP XU' if lang == 'vi' else 'CHARGE NX'
    for i in range(5):
        y0 = i * 35
        # Smooth 2D horizontal + vertical orange gradient interpolation between x=12 and x=125!
        fill_2d_linear(im, (13, y0 + 5, 125, y0 + 30), 12, 125)
        if i == 2:
            draw_centered_rgb(im, (10, y0 + 4, 127, y0 + 31), lbl,
                              fill=(245, 195, 95), stroke_fill=(182, 96, 14), stroke_width=1,
                              max_size=15, min_size=10, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (10, y0 + 4, 127, y0 + 31), lbl,
                               (255, 255, 255), (255, 242, 190), (162, 54, 0),
                               stroke_width=2, max_size=15, min_size=10)
    return im


def make_cyan_header_dialog(reader: PackReader, pack: str, entry: str, title: str,
                            wipe_box, sample_x: int, title_pos=(24, 16), max_size=21) -> Image.Image:
    im = reader.load_i16('kr', pack, entry)[0].copy()
    fill_hgrad_from_col(im, wipe_box, sample_x)
    tx, ty = title_pos
    draw_grad_text_rgb(im, (tx, ty, wipe_box[2] + 40, wipe_box[3] - 2), title,
                       (255, 255, 255), (225, 248, 255), (0, 82, 168),
                       stroke_width=2, max_size=max_size, min_size=12, align='left',
                       shadow=(1, 2, (0, 62, 138, 180)))
    return im


def make_s_dlg_coupon_sc(reader: PackReader, lang: str) -> Image.Image:
    im = make_cyan_header_dialog(
        reader, 'FxStage', 'Shop/S_DlgCoupon_SC',
        'NHẬP PHIẾU SỰ KIỆN' if lang == 'vi' else 'ENTER EVENT COUPON',
        wipe_box=(18, 14, 295, 56), sample_x=305, title_pos=(24, 17), max_size=19,
    )
    # Clean bottom-right character-limit hint while preserving input box borders!
    fill_hgrad_from_col(im, (175, 139, 386, 157), 150)
    hint = '(Tối đa 15 chữ Hàn / 30 chữ Anh)' if lang == 'vi' else '(About 15 Korean / 30 English chars)'
    draw_centered_rgb(im, (140, 140, 384, 156), hint,
                      fill=(218, 244, 255), max_size=9, min_size=7, font_path=FONT_BOLD, align='right')
    return im


# ==============================================================================
# GROUP A10 — MyPage Sprites
# ==============================================================================
def make_mp_stage_pet(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'MyInfo/MP_Stage_Pet')[0].copy()
    # Restrict wipe strictly to y=156..172 so 9-heart box top border (y >= 173) stays 100% intact!
    sample = im.getpixel((135, 164))[:3]
    fill_solid_keep_alpha(im, (12, 156, 145, 172), sample)
    lbl = 'Độ thân mật' if lang == 'vi' else 'Affection'
    draw_left_rgb(im, 14, 157, lbl, fill=(8, 42, 102), size=11, font_path=FONT_BOLD)
    return im


def make_mp_pet_btn(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    # 66x195 = 5 rows x 39px. Wipe ONLY left text zone (7, y0+8, 39, y0+33) from sample_x=6
    # keeping right-side food-can / rainbow-key / gold-key icons (x >= 40) & rounded corner alpha 100% intact!
    for i in range(5):
        y0 = i * 39
        fill_hgrad_from_col(im, (7, y0 + 8, 39, y0 + 33), 6)
        if i == 2:
            fg, st, sw = (232, 205, 168), (118, 76, 36), 1
        else:
            fg, st, sw = (255, 252, 232), (128, 42, 0), 1
        draw_centered_rgb(im, (4, y0 + 6, 40, y0 + 35), text,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=9, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_mp_record_bg(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    bg_top = im.getpixel((120, 10))[:3]
    bg_bot = im.getpixel((120, 185))[:3]
    fill_solid_keep_alpha(im, (8, 2, 115, 18), bg_top)
    draw_left_rgb(im, 10, 3, 'Thành tích' if lang == 'vi' else 'Record', fill=(12, 46, 108), size=11)
    fill_solid_keep_alpha(im, (8, 177, 115, 193), bg_bot)
    draw_left_rgb(im, 10, 179, 'Quái vật' if lang == 'vi' else 'Monster', fill=(12, 46, 108), size=11)
    fill_solid_keep_alpha(im, (158, 177, 280, 193), bg_bot)
    draw_left_rgb(im, 162, 179, 'Hợp sức' if lang == 'vi' else 'Co-op Battle', fill=(12, 46, 108), size=11)
    return im


def make_mp_stage_main(reader: PackReader, entry: str, lang: str) -> Image.Image:
    # KR header geometry:
    # - MP_Stage: '마이페이지' spans y=25..67, search box starts at x=238, left panel starts at y=104
    # - MP_Stage_2: '마이페이지' spans y=25..67, search box starts at x=181, left panel starts at y=104
    # - UP_Stage: '유저페이지' spans y=19..67, no search box, left panel starts at y=72!
    # Clean header cyan (13, 223, 255) is untouched at sample_x=222 across y=14..78 on all 3 sprites!
    if entry == 'MyInfo/UP_Stage':
        title = 'TRANG NGƯỜI CHƠI' if lang == 'vi' else 'USER PAGE'
        wipe_box, title_pos, max_sz, title_x2 = (18, 14, 220, 71), (24, 18), 21, 240
    elif entry == 'MyInfo/MP_Stage_2':
        title = 'TRANG CÁ NHÂN' if lang == 'vi' else 'MY PAGE'
        wipe_box, title_pos, max_sz, title_x2 = (18, 14, 178, 78), (22, 19), 18 if lang == 'vi' else 21, 177
    else:
        title = 'TRANG CÁ NHÂN' if lang == 'vi' else 'MY PAGE'
        wipe_box, title_pos, max_sz, title_x2 = (18, 14, 234, 78), (26, 20), 22, 234
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    fill_hgrad_from_col(im, wipe_box, 222)
    tx, ty = title_pos
    draw_grad_text_rgb(im, (tx, ty, title_x2, min(63, wipe_box[3] - 4)), title,
                       (255, 255, 255), (225, 248, 255), (0, 82, 168),
                       stroke_width=2, max_size=max_sz, min_size=12, align='left',
                       shadow=(1, 2, (0, 62, 138, 180)))
    # Replace 루찌 label strictly above the Lucci counter border:
    # - UP_Stage: 루찌 is at y=346..355 on flat (10, 158, 246), counter top border is at y=358!
    # - MP_Stage & MP_Stage_2: 루찌 is at y=321..330 on flat (10, 158, 246), counter top border is at y=333!
    lucci_lbl = 'VÀNG' if lang == 'vi' else 'LUCCI'
    if entry == 'MyInfo/UP_Stage':
        bg_lucci = im.getpixel((110, 348))[:3]
        fill_solid_keep_alpha(im, (30, 339, 102, 357), bg_lucci)
        draw_left_rgb(im, 33, 341, lucci_lbl, fill=(8, 44, 108), size=11, font_path=FONT_BLACK)
    else:
        bg_lucci = im.getpixel((110, 323))[:3]
        fill_solid_keep_alpha(im, (30, 314, 102, 332), bg_lucci)
        draw_left_rgb(im, 33, 316, lucci_lbl, fill=(8, 44, 108), size=11, font_path=FONT_BLACK)
    return im


def make_mp_quest(reader: PackReader, lang: str) -> Image.Image:
    title = 'NHIỆM VỤ' if lang == 'vi' else 'QUESTS'
    im = make_cyan_header_dialog(reader, 'FxDesktop', 'MyInfo/MP_Quest', title,
                                 wipe_box=(18, 14, 220, 68), sample_x=265, title_pos=(24, 20), max_size=22)
    px = im.load()
    # Inside BnB 퀘스트 poster: keep 'BnB' (y=175..205) untouched and tile KR's repeating 'QUEST '
    # dotted blue watermark from y-60 (exact 3x20px vertical watermark period!) onto 퀘스트 (x=145..265, y=206..248)!
    for y in range(206, 248):
        for x in range(145, 265):
            # Only copy watermark from left/upper clean region x-80 (avoiding 'BnB' at x=165..245, y=175..205)
            sx = 70 + ((x - 70) % 68)
            sy = 132 + ((y - 132) % 40)
            px[x, y] = (*px[sx, sy][:3], px[x, y][3])
    poster_lbl = 'NHIỆM VỤ' if lang == 'vi' else 'QUEST'
    draw_grad_text_rgb(im, (105, 207, 305, 246), poster_lbl,
                       (255, 255, 255), (175, 230, 255), (6, 42, 112),
                       stroke_width=2, max_size=24, min_size=16)

    # Also localize the 10 faint '비어있음' empty-slot labels on the right panel (x=435..545) cleanly!
    slot_lbl = 'TRỐNG' if lang == 'vi' else 'EMPTY'
    # Detect the 10 dark-blue slot centers on x=490
    in_slot = False
    slot_ys = []
    y_s = 0
    for y in range(105, 505):
        r, g, b, _ = px[440, y]
        dark = (b > 110 and b < 185 and r < 20 and g < 90)
        if dark and not in_slot:
            in_slot = True
            y_s = y
        elif not dark and in_slot:
            in_slot = False
            if y - y_s >= 18:
                slot_ys.append((y_s, y))
    for sy0, sy1 in slot_ys:
        fill_hgrad_from_col(im, (455, sy0 + 4, 535, sy1 - 4), 445)
        draw_centered_rgb(im, (450, sy0 + 2, 540, sy1 - 2), slot_lbl,
                          fill=(58, 128, 205), max_size=11, min_size=8, font_path=FONT_BOLD)
    return im


def make_mp_tab_myitem_2(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxDesktop', 'MyInfo/MP_Tab_MyItem_2')]
    lbl = 'VẬT PHẨM' if lang == 'vi' else 'MY ITEMS'
    # sub 0: 84x148 = 4x37 blue vertical tab
    im0 = imgs[0]
    for i in range(4):
        y0 = i * 37
        fill_hgrad_from_col(im0, (7, y0 + 9, 77, y0 + 34), 6)
        fg = (150, 198, 238) if i == 2 else (255, 255, 255)
        st = (24, 65, 128) if i == 2 else (8, 48, 116)
        draw_centered_rgb(im0, (5, y0 + 9, 79, y0 + 34), lbl,
                          fill=fg, stroke_fill=st, stroke_width=1, max_size=11, min_size=8, font_path=FONT_BLACK)
    # sub 1: 98x49 orange active tab
    im1 = imgs[1]
    fill_hgrad_from_col(im1, (10, 12, 88, 41), 8)
    draw_centered_rgb(im1, (8, 11, 90, 41), lbl,
                      fill=(255, 255, 255), stroke_fill=(152, 52, 0), stroke_width=2,
                      max_size=13, min_size=9, font_path=FONT_BLACK)
    return imgs


# ==============================================================================
# GROUP A11 — Login & Lobby Sprites
# ==============================================================================
def make_login_server_btn(reader: PackReader, entry: str, label: str) -> Image.Image:
    # Load 100% clean KR for BOTH button and donor LO_SerDre*!
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    dre_entry = 'LoginStage/LO_SerDre2P' if entry.endswith('2P') else 'LoginStage/LO_SerDre'
    dre = reader.load_i16('kr', 'FxDesktop', dre_entry)[0]
    w, h = im.size
    row_h = 24
    n = h // row_h
    tx0, tx1 = 22, w - 2
    px = im.load()
    dpx = dre.load()
    for i in range(n):
        y0 = i * row_h
        dre_row = [0, 1, 3, 4][i] if n == 4 else i
        dy0 = dre_row * row_h
        for ry in range(2, row_h - 2):
            c = dpx[23, dy0 + ry]
            for x in range(tx0, tx1):
                px[x, y0 + ry] = (c[0], c[1], c[2], px[x, y0 + ry][3])
        is_disabled = (i == n - 1)
        is_selected = (i == n - 2)
        if is_selected:
            fg, st = (255, 232, 32), (8, 32, 92)
        elif is_disabled:
            fg, st = (178, 224, 255), (10, 42, 96)
        else:
            fg, st = (255, 255, 255), (8, 34, 92)
        draw_centered_rgb(im, (tx0 + 1, y0 + 2, tx1 - 1, y0 + row_h - 2), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                          max_size=12, min_size=10, font_path=FONT_BLACK)
    return im


def make_login_table(reader: PackReader, name: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', f'LoginStage/{name}')[0].copy()
    title = 'CHỌN MÁY CHỦ' if lang == 'vi' else 'SELECT SERVER'
    pw = 'MẬT KHẨU' if lang == 'vi' else 'PASSWORD'
    if name == 'LO_LogTable00':
        hdr_box, hdr_sx = (166, 3, 290, 23), [160, 294]
        id_box, pw_box, pill_sx = (137, 94, 222, 114), (137, 120, 222, 140), 136
    else:
        hdr_box, hdr_sx = (196, 3, 320, 23), [190, 324]
        id_box, pw_box, pill_sx = (122, 94, 200, 114), (122, 120, 200, 140), 121
    fill_hgrad_from_col(im, hdr_box, hdr_sx)
    fill_hgrad_from_col(im, id_box, pill_sx)
    fill_hgrad_from_col(im, pw_box, pill_sx)
    draw_centered_rgb(im, hdr_box, title, fill=(255, 255, 255), stroke_fill=(172, 82, 0),
                      stroke_width=1, max_size=12, min_size=9, font_path=FONT_BOLD)
    draw_centered_rgb(im, id_box, 'ID', fill=(255, 255, 255), stroke_fill=(0, 56, 118),
                      stroke_width=1, max_size=11, min_size=9, font_path=FONT_BOLD)
    draw_centered_rgb(im, pw_box, pw, fill=(255, 255, 255), stroke_fill=(0, 56, 118),
                      stroke_width=1, max_size=10, min_size=8, font_path=FONT_CONDENSED)
    return im


def make_login_castage_vi(reader: PackReader) -> Image.Image:
    # Load verified-clean VN LoginStage/CAStage base, erase the 4 middle blue button strips
    # (x=181..619, y=553..591), and seamlessly reconstruct bottom-right x=650..800, y=548..600!
    im = reader.load_jpg('vn', 'FxDesktop', 'LoginStage/CAStage').copy()
    orig = im.copy()
    px = im.load()
    opx = orig.load()
    y_top, y_bot = 553, 591
    for y in range(y_top + 1, y_bot):
        t = (y - y_top) / (y_bot - y_top)
        for x in range(181, 619):
            a = opx[x, y_top]
            b = opx[x, y_bot]
            px[x, y] = tuple(round(a[k] * (1.0 - t) + b[k] * t) for k in range(3))

    # Bottom-right corner (x=650..800, y=547..600):
    # - x=650..686 is smooth orange background (covers 'N' of 'Nexon' at x=658..668!)
    # - x=686..800 has slanted bamboo stalks below the BOOM logo (BOOM logo ends at y=542,
    #   so y=544..548 is 5 clean bamboo rows without the blue BOOM circle!):
    #   sample subpixel bilinear from y=544..548 with exact 0.122 px/row slant + feathering!
    def sample_bilinear(fx: float, fy: float):
        x0 = max(0, min(798, int(fx)))
        y0 = max(0, min(598, int(fy)))
        tx, ty = fx - x0, fy - y0
        p00, p10 = opx[x0, y0], opx[x0 + 1, y0]
        p01, p11 = opx[x0, y0 + 1], opx[x0 + 1, y0 + 1]
        return tuple(int(round(
            p00[c] * (1 - tx) * (1 - ty) + p10[c] * tx * (1 - ty) +
            p01[c] * (1 - tx) * ty + p11[c] * tx * ty
        )) for c in range(3))

    for y in range(547, 600):
        vy_blend = min(1.0, (y - 546) / 4.0)
        for x in range(650, 800):
            hx_blend = min(1.0, (x - 649) / 8.0)
            w_blend = vy_blend * hx_blend
            if x < 684:
                base_col = opx[646, y]
                top_delta = tuple(opx[x, 546][c] - opx[646, 546][c] for c in range(3))
                gen = tuple(max(0, min(255, base_col[c] + top_delta[c])) for c in range(3))
            else:
                # Average 3 clean bamboo rows (y=545..547) shifted along exact 0.122 stalk angle -> zero staircase!
                acc = [0.0, 0.0, 0.0]
                for sy in (545.0, 546.0, 547.0):
                    sx = max(680.0, min(798.5, x - (y - sy) * 0.122))
                    sc = sample_bilinear(sx, sy)
                    for c in range(3):
                        acc[c] += sc[c]
                gen = tuple(int(round(acc[c] / 3.0)) for c in range(3))
                if x < 692:
                    t_seam = (x - 684) / 8.0
                    org_col = opx[646, y]
                    gen = tuple(int(round(org_col[c] * (1 - t_seam) + gen[c] * t_seam)) for c in range(3))
            cur = px[x, y]
            px[x, y] = tuple(int(round(cur[c] * (1 - w_blend) + gen[c] * w_blend)) for c in range(3))
    return im


def make_lobby_castage_vi(reader: PackReader, entry: str) -> Image.Image:
    im = reader.load_jpg('kr', 'FxStage', entry).copy()
    # 1. CẤP ĐỘ: stop strictly at y=192 so y>=193 top border stays 100% intact!
    bg_lvl = im.getpixel((24, 184))
    fill_solid_keep_alpha(im, (28, 175, 96, 192), bg_lvl)
    draw_left_rgb(im, 31, 176, 'CẤP ĐỘ', fill=(8, 42, 104), size=11, font_path=FONT_BLACK)
    # 2. Top mode tabs on CAStage & CAStage_Ladder: sample EACH tab separately inside rounded shoulders!
    if entry != 'Lobby/CAStageRenew':
        bg_left = im.getpixel((274, 56))
        bg_right = im.getpixel((464, 56))
        fill_solid_keep_alpha(im, (272, 46, 356, 65), bg_left)
        draw_centered_rgb(im, (270, 45, 358, 65), 'CHẾ ĐỘ ĐẤU',
                          fill=(255, 235, 45), stroke_fill=(10, 52, 120), stroke_width=2,
                          max_size=12, min_size=9, font_path=FONT_BLACK)
        fill_solid_keep_alpha(im, (462, 46, 560, 65), bg_right)
        draw_centered_rgb(im, (460, 45, 562, 65), 'QUÁI VẬT',
                          fill=(255, 235, 45), stroke_fill=(10, 52, 120), stroke_width=2,
                          max_size=12, min_size=9, font_path=FONT_BLACK)
    return im


def make_lobby_striped_cta(reader: PackReader, pack: str, entry: str, label: str) -> Image.Image:
    """Rebuild 9-frame 61px orange diagonal-striped CTA button by tiling KR's exact P=10 stripe period."""
    im = reader.load_i16('kr', pack, entry)[0].copy()
    donor = reader.lobby_stripe_donor()
    px = im.load()
    dpx = donor.load()
    w, h = im.size
    n = h // 61
    # In donor LB_Bt_T_CreateRenew (134x549), x=13..20 (mods 3..9,0) and x=111..112? Wait:
    # Check clean donor columns: x=13..20 gives mods 3,4,5,6,7,8,9,0 and x=114..120 gives mods 4..0,
    # while at x=13..20 & y-shifted (x+1, y+1) gives mod 1 and (x+2, y+2) gives mod 2!
    # Even simpler: on donor row y, x in [13..20] covers 8 phases and x in [111, 112] is right of '기' (방만들기 ends at x=110)!
    for f in range(n):
        y0 = f * 61
        for ry in range(13, 47):
            yy = y0 + ry
            # Build exact 10-phase palette for scanline yy from untouched wings of donor
            phase_rgb = {}
            for sx in (13, 14, 15, 16, 17, 18, 19, 20, 119, 120, 118, 117, 116, 115, 114):
                m = sx % 10
                if m not in phase_rgb:
                    phase_rgb[m] = dpx[sx, yy][:3]
            # Fill remaining mods (1, 2) via exact 45° stripe relation (x, y) ~ (x-1, y-1) adjusted by 1px vertical step
            for m in (1, 2):
                if m not in phase_rgb:
                    prev_y = max(y0 + 13, yy - 1)
                    ref_cur = dpx[16, yy][:3]
                    ref_prev = dpx[16, prev_y][:3]
                    src_x = 20 if m == 1 else 21
                    if m == 2:
                        prev_y2 = max(y0 + 13, yy - 2)
                        ref_prev2 = dpx[16, prev_y2][:3]
                        base_c = dpx[20, prev_y2][:3]
                        phase_rgb[m] = tuple(max(0, min(255, base_c[c] + ref_cur[c] - ref_prev2[c])) for c in range(3))
                    else:
                        base_c = dpx[20, prev_y][:3]
                        phase_rgb[m] = tuple(max(0, min(255, base_c[c] + ref_cur[c] - ref_prev[c])) for c in range(3))
            for xx in range(13, w - 13):
                c = phase_rgb[xx % 10]
                px[xx, yy] = (*c, px[xx, yy][3])

        is_disabled = (f == 2)
        if is_disabled:
            draw_centered_rgb(im, (10, y0 + 13, w - 10, y0 + 47), label,
                              fill=(242, 212, 145), stroke_fill=(165, 95, 22), stroke_width=2,
                              max_size=16, min_size=11, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (10, y0 + 13, w - 10, y0 + 47), label,
                               (255, 255, 255), (255, 240, 175), (168, 52, 0),
                               stroke_width=2, max_size=16, min_size=11)
    return im


# ==============================================================================
# GROUP A12 — Pack Dialogs ('Dlg_TLShop_Bg*', 'DlgEmailIDBt_Make', 'BtMyPage', 'Quest_2009_12_17_BT')
# ==============================================================================
def make_tlshop_bg(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', entry)[0].copy()
    orig = im.copy()
    px = im.load()
    opx = orig.load()
    is_pc = entry.endswith('PCRoom')

    # 1. Cleanly erase giant '시간의 상점' (x=14..262, y=0..85) with ZERO rectangular step:
    # - Keep green gear at x >= 244 (where G > R + 5) & blue gear (B > R + 25) 100% intact!
    # - For y = 0..48: transparent sky -> (0, 0, 0, 0).
    # - For y = 49..84:
    #   * x = 14..24 is outer left vertical metal rim -> copy opx[x, 85] for y >= 55 (and opx[158, y] for top bevel y=49..54)
    #   * x = 25..29 at y = 74..84 is top-left rounded corner of inner orange frame -> mirror clean top-right orange corner x = 470 - (x - 25)!
    #   * x = 26..262 uses KR's untouched column x=158 row-for-row (grey metal bar y=49..74 + orange frame y=75..84)!
    for y in range(0, 49):
        for x in range(14, 263):
            r, g, b, a = opx[x, y]
            if not (a > 0 and ((x >= 246 and g >= 40 and g > r + 8) or b > r + 25)):
                px[x, y] = (0, 0, 0, 0)
    for y in range(49, 85):
        c_mid = opx[158, y]
        for x in range(14, 263):
            r, g, b, a = opx[x, y]
            if a > 0 and ((x >= 246 and y < 75 and g >= 40 and g > r + 8) or b > r + 25):
                continue
            if x <= 24:
                px[x, y] = c_mid if y <= 54 else opx[x, 85]
            elif x <= 29 and y >= 74:
                px[x, y] = opx[470 - (x - 25), y]
            else:
                px[x, y] = c_mid

    # Render comic orange-gold banner title spanning sky + metal bar + resting near orange frame (just like KR!)
    title = 'CỬA HÀNG THỜI GIAN' if lang == 'vi' else 'TIME SHOP'
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    odr = ImageDraw.Draw(ov)
    tf = fit_font(title, 232, 48, max_size=30 if lang == 'en' else 21, min_size=14,
                  font_path=FONT_BLACK, stroke_width=3)
    tbb = odr.textbbox((0, 0), title, font=tf, stroke_width=3)
    tx = 26 - tbb[0]
    ty = 26 + (48 - (tbb[3] - tbb[1])) // 2 - tbb[1]
    odr.text((tx + 1, ty + 2), title, font=tf, fill=(45, 18, 0, 255), stroke_width=3, stroke_fill=(45, 18, 0, 255))
    odr.text((tx, ty), title, font=tf, fill=(255, 228, 45, 255), stroke_width=3, stroke_fill=(92, 28, 0, 255))
    # Add vertical gold->orange fill gradient inside title glyphs
    tmask = Image.new('L', im.size, 0)
    ImageDraw.Draw(tmask).text((tx, ty), title, font=tf, fill=255)
    mbb = tmask.getbbox()
    if mbb:
        gh = max(1, mbb[3] - mbb[1] - 1)
        tgrad = Image.new('RGBA', im.size, (0, 0, 0, 0))
        tgdr = ImageDraw.Draw(tgrad)
        for yy in range(mbb[1], mbb[3]):
            t = (yy - mbb[1]) / gh
            col = (255, int(238 * (1 - t) + 145 * t), int(55 * (1 - t) + 8 * t), 255)
            tgdr.line([(mbb[0], yy), (mbb[2], yy)], fill=col)
        ov.paste(tgrad, (0, 0), tmask)
    # Quantize overlay alpha to strict binary {0, 255} so '24' I16 encodes cleanly!
    opx_ov = ov.load()
    for y in range(82):
        for x in range(14, 263):
            r, g, b, a = opx_ov[x, y]
            if a >= 110:
                px[x, y] = (r, g, b, 255)

    # 2. Dark charcoal timer text right of '888' (y=90..121):
    #    Sample KR's untouched charcoal column x=330 row-for-row so ZERO '분' or gray band ever appears!
    if is_pc:
        # Keep [PC ...] tan badge (starts at x=183) 100% untouched!
        fill_hgrad_from_col(im, (113, 90, 181, 121), 330)
        t_lbl = 'phút làm mới' if lang == 'vi' else 'min refresh'
        draw_centered_rgb(im, (114, 92, 181, 119), t_lbl,
                          fill=(235, 238, 242), max_size=9, min_size=7, font_path=FONT_CONDENSED, align='left')
    else:
        fill_hgrad_from_col(im, (113, 90, 325, 121), 330)
        t_lbl = 'phút nữa đổi đồ mới.' if lang == 'vi' else 'min until new items.'
        draw_centered_rgb(im, (116, 92, 325, 119), t_lbl,
                          fill=(235, 238, 242), max_size=11, min_size=8, font_path=FONT_BOLD, align='left')

    # 3. Yellow refresh button (button spans x=338..460, y=91..120; hourglass icon ends at x=369;
    #    sample clean interior yellow gradient at x=448 so borders stay 100% intact!)
    fill_hgrad_from_col(im, (372, 93, 453, 119), 448)
    draw_centered_rgb(im, (373, 92, 455, 119),
                      'LÀM MỚI' if lang == 'vi' else 'REFRESH',
                      fill=(255, 255, 255), stroke_fill=(165, 68, 0), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)

    # 4. Two small cyan preview buttons: (486..557) & (563..633), y=323..341
    fill_hgrad_from_col(im, (490, 325, 554, 340), 489)
    draw_centered_rgb(im, (488, 324, 556, 340),
                      'MẶC ĐỊNH' if lang == 'vi' else 'RESTORE',
                      fill=(255, 255, 255), stroke_fill=(8, 52, 122), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_BOLD)
    fill_hgrad_from_col(im, (567, 325, 630, 340), 566)
    draw_centered_rgb(im, (565, 324, 632, 340),
                      'ẨN HẾT' if lang == 'vi' else 'HIDE ALL',
                      fill=(255, 255, 255), stroke_fill=(8, 52, 122), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_BOLD)

    # 5. Orange buy button: x=542..630, y=362..406
    fill_hgrad_from_col(im, (548, 368, 625, 401), 546)
    draw_grad_text_rgb(im, (545, 366, 628, 402),
                       'MUA NGAY' if lang == 'vi' else 'BUY NOW',
                       (255, 255, 255), (255, 240, 185), (162, 55, 0),
                       stroke_width=2, max_size=13, min_size=9)

    # 6. Bottom gray footer bar: y=425..444
    fill_hgrad_from_col(im, (45, 425, 630, 444), 50)
    footer = ('Xem tỷ lệ tại Trang chủ > Từ điển > Vật phẩm > Vật phẩm xác suất.'
              if lang == 'vi' else
              'Check odds at Official Website > Encyclopedia > Items > Probability Items.')
    draw_centered_rgb(im, (45, 425, 630, 444), footer,
                      fill=(42, 48, 56), max_size=10, min_size=8, font_path=FONT_BOLD)
    return im


def make_quest_2009_bt(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxDesktop', 'Quest/Quest_2009_12_17_BT')]
    lbl = 'XONG\nNHIỆM VỤ!' if lang == 'vi' else 'MISSION\nCLEAR!'
    # sub 0: 118x224 = 4 rows x 56px curved green leaf button (keep leaf border & binary alpha 100% intact!)
    im0 = imgs[0]
    for i in range(4):
        y0 = i * 56
        fill_hgrad_from_col(im0, (16, y0 + 13, 102, y0 + 43), 15)
        if i == 1:
            fg, st = (205, 232, 165), (48, 82, 18)
        else:
            fg, st = (255, 252, 195), (42, 86, 8)
        draw_centered_rgb(im0, (14, y0 + 11, 104, y0 + 45), lbl,
                          fill=fg, stroke_fill=st, stroke_width=2 if i != 1 else 1,
                          max_size=11, min_size=8, font_path=FONT_BLACK)
    # sub 1: 98x49 disabled brown leaf button
    im1 = imgs[1]
    fill_hgrad_from_col(im1, (14, 11, 84, 38), 13)
    draw_centered_rgb(im1, (12, 9, 86, 40), lbl,
                      fill=(195, 178, 145), stroke_fill=(78, 58, 32), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_BOLD)
    return imgs


# ==============================================================================
# GROUP B — Headers, 9 Folder Tabs, CustomMap/GlobalUI Buttons & S_Cha* Banners
# ==============================================================================
def make_folder_tab_97x209(reader: PackReader, pack: str, entry: str, label: str) -> Image.Image:
    im = reader.load_i16('kr', pack, entry)[0].copy()
    rects = reader.frame_rects(pack, entry, 0)
    for i, (x0, y0, x1, y1) in enumerate(rects):
        # Wipe strictly inside flat/gradient tab body using exact I16 frame y0..y1!
        fill_hgrad_from_col(im, (6, y0 + 7, 91, y1 - 5), 5)
        if i == 1:
            # Inactive recessed dark-blue tab
            fg, st, sw = (155, 208, 248), (12, 52, 118), 1
        elif i == 2:
            fg, st, sw = (145, 195, 236), (22, 62, 126), 1
        else:
            fg, st, sw = (255, 255, 255), (8, 48, 118), 1
        draw_centered_rgb(im, (5, y0 + 6, 92, y1 - 4), label,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


def make_sandbox_bg(reader: PackReader, lang: str) -> Image.Image:
    im = make_cyan_header_dialog(
        reader, 'FxContents', 'SandBox/DlgSandBox_Bg',
        'CÀI ĐẶT MAP' if lang == 'vi' else 'MAP SETUP',
        wipe_box=(18, 12, 220, 55), sample_x=265, title_pos=(26, 17), max_size=21,
    )
    # Top-right custom wrench checkbox button (keep wrench icon at x=446..462 intact!)
    fill_hgrad_from_col(im, (463, 77, 557, 98), 558)
    draw_centered_rgb(im, (463, 77, 557, 98),
                      'ÁP DỤNG CUSTOM' if lang == 'vi' else 'APPLY CUSTOM',
                      fill=(225, 246, 255), stroke_fill=(8, 52, 122), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_CONDENSED)
    return im


S_CHA_SPECS = (
    ('S_Cha00', 'NHANH NHẨU', 'Chàng trai nghĩa hiệp!', 'DAO', 'A just and loyal hero!'),
    ('S_Cha01', 'MẬT NGỌT', 'Bé ngoan hay thẹn!', 'DIZ', 'A shy little cutie!'),
    ('S_Cha02', 'ĐẦU ĐINH', 'Trai phố sành điệu!', 'MOSS', 'A stylish city guy!'),
    ('S_Cha03', 'MỌT SÁCH', 'Cậu nhóc mê sách!', 'MELVIN', 'A clever bookworm!'),
    ('S_Cha04', 'MẮT XANH', 'Cô nàng nghĩa tình!', 'EVIE', 'A loyal friend!'),
    ('S_Cha05', 'KHÒ KHÒ', 'Bé cưng lạc quan!', 'BOZ', 'An upbeat cutie!'),
    ('S_Cha06', 'BÉ BỎNG', 'Em út đáng yêu!', 'IKE', 'The adorable youngest!'),
    ('S_Cha07', 'THỊT MỠ', 'Bé bự dũng cảm!', 'PLUNK', 'A big guy with big courage!'),
    ('S_Cha08', 'THIÊN SỨ', 'Nữ thần huyền bí!', 'SUE', 'A mysterious goddess!'),
    ('S_Cha09', 'TÍ ĐIỆU', 'Anh chàng cuốn hút!', 'HOOU', 'A clever charmer!'),
    ('S_Cha10', 'MẮT BIẾC', 'Tiểu thư sang chảnh!', 'POSH EVIE', 'A stylish, glamorous lady!'),
    ('S_Cha11', 'TÍ BẢNH', 'Cậu ấm cực ngầu!', 'POSH PLUNK', 'Cool kid with it all!'),
    ('S_Cha13', 'TIA CHỚP', 'Soái ca rực lửa!', 'POSH DAO', 'A quick, fiery hero!'),
    ('S_Cha14', 'TÍ TÁCH', 'Cô bé nhí nhảnh!', 'POSH MELVIN', 'An extra-cute firecracker!'),
    ('S_Cha15', 'ĐINH ỐC', 'Kỹ sư đáng yêu!', 'POSH MOSS', 'An adorable engineer!'),
    ('S_Cha16', 'TAI THÍNH', 'Nàng mèo lanh lợi!', 'POSH DIZ', 'A lively girl with perked-up ears!'),
    ('S_Cha17', 'SIÊU MẮT BIẾC', 'Nữ hoàng lộng lẫy!', 'SUPER POSH EVIE', 'An even flashier superwoman!'),
    ('S_Cha18', 'SIÊU THIÊN SỨ', 'Nữ thần pha lê!', 'SUPER SUE', 'Powered by Sue Crystal!'),
    ('S_Cha19', 'SIÊU BÉ BỎNG', 'Em út oai phong!', 'SUPER IKE', 'Noble Super rookie!'),
    ('S_Cha20', 'SIÊU KHÒ KHÒ', 'Bé cưng siêu tốc!', 'SUPER BOZ', 'Swift Super cutie!'),
    ('S_Cha23', 'ÁNH SAO', 'Mỹ nam huyền bí!', 'RAY', 'Mysterious pretty boy!'),
    ('S_Cha24', 'SIÊU TÍ ĐIỆU', 'Anh hùng bóng tối!', 'SUPER HOOU', 'Powered by a dark hero!'),
    ('S_Cha26', 'KIÊU SA', 'Cô nàng kiêu kỳ!', 'LUCY', 'Chic and charming!'),
    ('S_Cha27', 'SIÊU ÁNH SAO', 'Siêu sao hoàn mỹ!', 'SUPER RAY', 'A Super Star, perfect as a gem!'),
    ('S_Cha28', 'SIÊU KIÊU SA', 'Mỹ nữ bí ẩn!', 'SUPER LUCY', 'A fashionista full of mystery!'),
    ('S_Cha29', 'SIÊU TÍ TÁCH', 'Siêu cấp đáng yêu!', 'SUPER POSH MELVIN', 'So cute today!'),
    ('S_ChaRandom', 'NGẪU NHIÊN', 'Thử vận may nào!', 'RANDOM', 'Choose at random!'),
)


def make_btn_guide(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'CustomMap/Btn_Guide')[0].copy()
    px = im.load()
    lbl = 'XEM CHI TIẾT' if lang == 'vi' else 'MORE DETAILS'
    # Each 22px row is a flat torn-paper strip; sample exact flat paper color at (10, y0+11)
    # and overwrite only interior non-border pixels (keeping outer dark torn edge & alpha intact!)
    fg_cols = ((35, 22, 5), (250, 248, 232), (35, 35, 32), (35, 22, 5))
    for i in range(4):
        y0 = i * 22
        paper = px[10, y0 + 11][:3]
        for y in range(y0 + 3, y0 + 19):
            for x in range(12, 128):
                r, g, b, a = px[x, y]
                if a > 0 and not (r < 45 and g < 45 and b < 45 and (y <= y0 + 4 or y >= y0 + 17)):
                    px[x, y] = (*paper, a)
        draw_centered_rgb(im, (10, y0 + 3, 126, y0 + 19), lbl,
                          fill=fg_cols[i], max_size=10, min_size=8, font_path=FONT_BLACK)
    return im


# Per-character KOR-matched typography palettes for all 27 S_Cha* banners:
# (title_top_rgb, title_bot_rgb, title_stroke_rgb, sub_fill_rgb, sub_stroke_rgb)
S_CHA_PALETTE = {
    'S_Cha00': ((255, 248, 92),  (255, 206, 12), (0, 62, 138),   (255, 248, 150), (0, 52, 118)),
    'S_Cha01': ((255, 248, 92),  (255, 206, 12), (76, 14, 110),  (255, 244, 160), (62, 10, 92)),
    'S_Cha02': ((255, 248, 92),  (255, 206, 12), (42, 86, 0),    (255, 250, 170), (34, 72, 0)),
    'S_Cha03': ((255, 248, 92),  (255, 206, 12), (120, 34, 0),   (255, 244, 150), (102, 26, 0)),
    'S_Cha04': ((255, 248, 92),  (255, 206, 12), (132, 22, 86),  (255, 242, 248), (112, 16, 72)),
    'S_Cha05': ((255, 248, 92),  (255, 206, 12), (118, 18, 0),   (255, 238, 138), (98, 14, 0)),
    'S_Cha06': ((255, 248, 92),  (255, 206, 12), (122, 48, 0),   (255, 244, 155), (104, 38, 0)),
    'S_Cha07': ((255, 248, 92),  (255, 206, 12), (32, 88, 0),    (246, 255, 160), (24, 72, 0)),
    'S_Cha08': ((255, 248, 92),  (255, 206, 12), (0, 50, 118),   (222, 248, 255), (0, 42, 102)),
    'S_Cha09': ((255, 248, 92),  (255, 206, 12), (110, 4, 4),    (255, 238, 138), (92, 0, 0)),
    'S_Cha10': ((255, 246, 165), (255, 202, 46), (112, 16, 74),  (255, 242, 175), (96, 12, 62)),
    'S_Cha11': ((246, 255, 130), (210, 240, 28), (12, 66, 10),   (234, 255, 168), (8, 52, 8)),
    'S_Cha13': ((255, 250, 140), (255, 204, 28), (0, 32, 92),    (228, 248, 255), (0, 26, 78)),
    'S_Cha14': ((255, 246, 125), (255, 188, 22), (112, 36, 0),   (255, 244, 185), (94, 28, 0)),
    'S_Cha15': ((255, 248, 118), (255, 204, 18), (46, 76, 0),    (244, 255, 165), (36, 62, 0)),
    'S_Cha16': ((255, 248, 132), (255, 204, 30), (78, 8, 112),   (255, 234, 252), (62, 6, 92)),
    'S_Cha17': ((255, 218, 244), (255, 96, 204), (78, 8, 58),    (255, 222, 246), (62, 6, 46)),
    'S_Cha18': ((220, 255, 255), (56, 216, 255), (4, 38, 92),    (210, 246, 255), (4, 30, 74)),
    'S_Cha19': ((242, 255, 138), (156, 234, 34), (44, 62, 0),    (242, 255, 180), (34, 50, 0)),
    'S_Cha20': ((255, 234, 152), (255, 108, 48), (82, 10, 0),    (255, 228, 155), (68, 8, 0)),
    'S_Cha23': ((255, 248, 136), (255, 202, 30), (36, 16, 92),   (232, 240, 255), (28, 12, 74)),
    'S_Cha24': ((255, 226, 162), (255, 94, 42),  (72, 6, 0),     (255, 214, 174), (58, 4, 0)),
    'S_Cha26': ((255, 228, 255), (242, 128, 255),(64, 10, 98),   (250, 226, 255), (52, 6, 82)),
    'S_Cha27': ((220, 246, 255), (88, 186, 255), (20, 16, 78),   (232, 246, 255), (16, 12, 64)),
    'S_Cha28': ((246, 222, 255), (202, 114, 255),(50, 6, 82),    (244, 228, 255), (40, 4, 66)),
    'S_Cha29': ((255, 248, 172), (255, 174, 34), (104, 34, 0),   (255, 244, 188), (88, 28, 0)),
    'S_ChaRandom': ((255, 248, 92), (255, 206, 12), (0, 66, 138),(255, 246, 155), (0, 54, 116)),
}
S_CHA_CLEANPLATE_DIR = Path(__file__).resolve().parent.parent / 'assets' / 'l10n' / 's_cha_cleanplates'


def make_s_cha_banner(reader: PackReader, name: str, title: str, subtitle: str) -> Image.Image:
    """Rebuild 279x51 character banner from Nano Banana 3 clean plates + KOR-standardized typography."""
    clean_path = S_CHA_CLEANPLATE_DIR / f'{name}.png'
    if clean_path.is_file():
        im = Image.open(clean_path).convert('RGBA')
    else:
        im = reader.load_i16('kr', 'FxContents', f'CharacterSelect/{name}')[0].convert('RGBA').copy()

    t_top, t_bot, t_st, s_fill, s_st = S_CHA_PALETTE.get(
        name,
        ((255, 248, 92), (255, 206, 12), (24, 32, 64), (255, 255, 255), (18, 24, 48)),
    )

    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    x_right = 268

    # Standardized Title: target 16px NotoSans-Black (graceful step down to 13px only for long Super names)
    t_size = 13
    for sz in (16, 15, 14, 13):
        f_cand = get_font(FONT_BLACK, sz)
        bb = probe.textbbox((0, 0), title, font=f_cand, stroke_width=2)
        if (bb[2] - bb[0]) <= 160 and (bb[3] - bb[1]) <= 23:
            t_size = sz
            break

    f_t = get_font(FONT_BLACK, t_size)
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    bb_ref = dr.textbbox((0, 0), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', font=f_t, stroke_width=2)
    bb_t = dr.textbbox((0, 0), title, font=f_t, stroke_width=2)
    tw = bb_t[2] - bb_t[0]
    tx = x_right - tw - bb_t[0]
    ty = 24 - bb_ref[3]
    if ty + bb_t[1] < 2:
        ty += 2 - (ty + bb_t[1])

    dr.text((tx + 1, ty + 2), title, font=f_t, fill=(8, 10, 18, 170),
            stroke_width=2, stroke_fill=(8, 10, 18, 170))
    dr.text((tx, ty), title, font=f_t, fill=t_top, stroke_width=2, stroke_fill=t_st)

    mask = Image.new('L', im.size, 0)
    ImageDraw.Draw(mask).text((tx, ty), title, font=f_t, fill=255)
    mbb = mask.getbbox()
    if mbb:
        grad = Image.new('RGBA', im.size, (0, 0, 0, 0))
        gpx = grad.load()
        mpx = mask.load()
        y0g, y1g = mbb[1], mbb[3]
        span = max(1, y1g - y0g - 1)
        for y in range(y0g, y1g):
            frac = (y - y0g) / span
            r = int(round(t_top[0] * (1 - frac) + t_bot[0] * frac))
            g = int(round(t_top[1] * (1 - frac) + t_bot[1] * frac))
            b = int(round(t_top[2] * (1 - frac) + t_bot[2] * frac))
            for x in range(mbb[0], mbb[2]):
                a = mpx[x, y]
                if a:
                    gpx[x, y] = (r, g, b, a)
        ov = Image.alpha_composite(ov, grad)

    # Standardized Subtitle: target 10px NotoSans-Bold, step to 9px only if long (allow 182px on wide Super banners)
    s_max_w = 182 if name in ('S_Cha18', 'S_Cha24', 'S_Cha27', 'S_Cha28') else 168
    s_font_path, s_size = FONT_CONDENSED, 8
    for fp, sz in ((FONT_BOLD, 10), (FONT_BOLD, 9), (FONT_CONDENSED, 9), (FONT_CONDENSED, 8)):
        f_cand = get_font(fp, sz)
        bb = probe.textbbox((0, 0), subtitle, font=f_cand, stroke_width=1)
        if (bb[2] - bb[0]) <= s_max_w:
            s_font_path, s_size = fp, sz
            break

    f_s = get_font(s_font_path, s_size)
    dr_s = ImageDraw.Draw(ov)
    bb_sref = dr_s.textbbox((0, 0), 'Agjpqy', font=f_s, stroke_width=1)
    bb_s = dr_s.textbbox((0, 0), subtitle, font=f_s, stroke_width=1)
    sw = bb_s[2] - bb_s[0]
    sx = x_right - sw - bb_s[0]
    sy = 44 - bb_sref[3]
    if sy + bb_s[1] < 29:
        sy = 29 - bb_s[1]
    if sy + bb_s[3] > 47:
        sy = 47 - bb_s[3]

    dr_s.text((sx + 1, sy + 1), subtitle, font=f_s, fill=(6, 8, 16, 165),
              stroke_width=1, stroke_fill=(6, 8, 16, 165))
    dr_s.text((sx, sy), subtitle, font=f_s, fill=s_fill,
              stroke_width=1, stroke_fill=s_st)

    merged = Image.alpha_composite(im.convert('RGB').convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a = im.split()[3]
    return Image.merge('RGBA', (r, g, b, a))


def make_chainfo_banner(
    kr_im: Image.Image,
    name: str,
    title: str,
    subtitle: str,
) -> Image.Image:
    """Rebuild 279x84 `FxDesktop:Etc/ChaInfo_CharXX` from `S_CHA_SPECS` (single source of truth).

    Preserves the left-side unscaled KR character portrait while replacing the
    right-hand Korean text region with the matching `s_cha_cleanplates` ray
    background strip and standardized gradient title/subtitle typography.
    """
    clean_path = S_CHA_CLEANPLATE_DIR / f'{name}.png'
    clean = Image.open(clean_path).convert('RGBA') if clean_path.is_file() else None
    xc_top = 132 if name in ('S_Cha10', 'S_Cha16', 'S_Cha17', 'S_Cha18', 'S_Cha20', 'S_Cha24', 'S_Cha27', 'S_Cha28') else 140
    xc_bot_map = {
        'S_Cha07': 110,
        'S_Cha14': 112,
        'S_Cha16': 108,
        'S_Cha18': 76,
        'S_Cha24': 114,
        'S_Cha27': 98,
        'S_Cha28': 58,
    }
    xc_bot = xc_bot_map.get(name, xc_top)
    base = kr_im.convert('RGBA').copy()
    if clean is not None:
        bg_top = clean.crop((xc_top, 0, clean.width, clean.height)).resize(
            (base.width - xc_top, base.height), Image.BICUBIC
        )
        mt = Image.new('L', bg_top.size, 255)
        for x in range(12):
            a = int(round(255 * x / 11))
            for y in range(mt.height):
                mt.putpixel((x, y), a)
        base.paste(bg_top, (xc_top, 0), mt)
        if xc_bot < xc_top:
            y_bot = 52 if name == 'S_Cha16' else 56
            src_x = 145 if name in ('S_Cha07', 'S_Cha14', 'S_Cha16', 'S_Cha18', 'S_Cha27', 'S_Cha28') else xc_bot
            bg_bot = clean.crop((src_x, 22, clean.width if src_x == 145 else xc_top + 10, clean.height)).resize(
                (xc_top - xc_bot + 12, base.height - y_bot), Image.BICUBIC
            )
            mb = Image.new('L', bg_bot.size, 255)
            for x in range(12):
                a = int(round(255 * x / 11))
                for y in range(mb.height):
                    mb.putpixel((x, y), a)
            for y in range(14):
                ay = int(round(255 * y / 13))
                for x in range(mb.width):
                    mb.putpixel((x, y), min(mb.getpixel((x, y)), ay))
            base.paste(bg_bot, (xc_bot, y_bot), mb)

    t_top, t_bot, t_st, s_fill, s_st = S_CHA_PALETTE.get(
        name,
        ((255, 248, 92), (255, 206, 12), (24, 32, 64), (255, 255, 255), (18, 24, 48)),
    )
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    x_right = 268
    t_size = 13
    for sz in (20, 18, 17, 16, 15, 14, 13):
        f_cand = get_font(FONT_BLACK, sz)
        bb = probe.textbbox((0, 0), title, font=f_cand, stroke_width=2)
        if (bb[2] - bb[0]) <= 132:
            t_size = sz
            break
    f_t = get_font(FONT_BLACK, t_size)
    ov = Image.new('RGBA', base.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    bb_ref = dr.textbbox((0, 0), 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', font=f_t, stroke_width=2)
    bb_t = dr.textbbox((0, 0), title, font=f_t, stroke_width=2)
    tx = x_right - (bb_t[2] - bb_t[0]) - bb_t[0]
    ty = 48 - bb_ref[3]
    dr.text((tx + 1, ty + 2), title, font=f_t, fill=(8, 10, 18, 180), stroke_width=2, stroke_fill=(8, 10, 18, 180))
    dr.text((tx, ty), title, font=f_t, fill=t_top, stroke_width=2, stroke_fill=t_st)
    tmask = Image.new('L', base.size, 0)
    ImageDraw.Draw(tmask).text((tx, ty), title, font=f_t, fill=255)
    mbb = tmask.getbbox()
    if mbb:
        grad = Image.new('RGBA', base.size, (0, 0, 0, 0))
        gpx, tpx = grad.load(), tmask.load()
        span = max(1, mbb[3] - mbb[1] - 1)
        for y in range(mbb[1], mbb[3]):
            frac = (y - mbb[1]) / span
            rgb = tuple(int(round(t_top[i] * (1 - frac) + t_bot[i] * frac)) for i in range(3))
            for x in range(mbb[0], mbb[2]):
                if tpx[x, y]:
                    gpx[x, y] = (*rgb, tpx[x, y])
        ov = Image.alpha_composite(ov, grad)

    s_fp, s_sz = FONT_CONDENSED, 9
    for fp, sz in ((FONT_BOLD, 12), (FONT_BOLD, 11), (FONT_BOLD, 10), (FONT_CONDENSED, 10), (FONT_CONDENSED, 9)):
        f_cand = get_font(fp, sz)
        bb = probe.textbbox((0, 0), subtitle, font=f_cand, stroke_width=1)
        if (bb[2] - bb[0]) <= 136:
            s_fp, s_sz = fp, sz
            break
    f_s = get_font(s_fp, s_sz)
    drs = ImageDraw.Draw(ov)
    bb_s = drs.textbbox((0, 0), subtitle, font=f_s, stroke_width=1)
    sx = x_right - (bb_s[2] - bb_s[0]) - bb_s[0]
    sy = 57
    drs.text((sx + 1, sy + 1), subtitle, font=f_s, fill=(6, 8, 16, 175), stroke_width=1, stroke_fill=(6, 8, 16, 175))
    drs.text((sx, sy), subtitle, font=f_s, fill=s_fill, stroke_width=1, stroke_fill=s_st)
    merged = Image.alpha_composite(base, ov)
    r, g, b, _ = merged.split()
    return Image.merge('RGBA', (r, g, b, kr_im.convert('RGBA').split()[3]))


# ==============================================================================
# GROUP C — Wave 1B V7 Deep Sub-Tab, Locker, Empty-Slot & Stage 13 HUD Polish
# ==============================================================================
ORANGE_5ROW_STYLES = (
    ((255, 255, 255), (145, 52, 0), 1),
    ((255, 248, 195), (155, 42, 0), 1),
    ((228, 195, 165), (120, 72, 32), 1),
    ((255, 255, 255), (145, 52, 0), 1),
    ((255, 255, 255), (145, 52, 0), 1),
)


def make_mp_empty_grid(reader: PackReader, entry: str, lang: str) -> Image.Image:
    """Rebuild MyPage empty-slot grids ('MP_Back_CharDeco' 10 slots, 'MP_Back_Emotion' 8 slots) cleanly from KR."""
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    lbl = 'TRỐNG' if lang == 'vi' else 'EMPTY'
    slot_bg = (4, 148, 238)
    xs = ((18, 83), (93, 158), (168, 233), (243, 308))
    if entry == 'MyInfo/MP_Back_CharDeco':
        ys = ((8, 57), (86, 135), (164, 213))
        skip = {(0, 2), (1, 2)}  # Globe & card icons on bottom-left 2 slots
    else:
        ys = ((69, 123), (156, 210))
        skip = set()
    for r_idx, (sy0, sy1) in enumerate(ys):
        for c_idx, (sx0, sx1) in enumerate(xs):
            if (c_idx, r_idx) in skip:
                continue
            fill_solid_keep_alpha(im, (sx0 + 4, sy0 + 14, sx1 - 4, sy1 - 14), slot_bg)
            draw_centered_rgb(im, (sx0 + 3, sy0 + 12, sx1 - 3, sy1 - 12), lbl,
                              fill=(0, 118, 212), max_size=11, min_size=8, font_path=FONT_BOLD)
    return im


def make_custommap_listbg_empty(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'CustomMap/ListBG_Empty')[0].copy()
    lbl = 'TRỐNG' if lang == 'vi' else 'EMPTY'
    fill_solid_keep_alpha(im, (3, 41, 51, 59), (0, 122, 219))
    draw_centered_rgb(im, (2, 39, 52, 61), lbl,
                      fill=(0, 92, 180), max_size=10, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_shop_empty_item(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    stem = entry.split('/')[-1]
    asset = Path(__file__).resolve().parent / 'assets' / 'shop_empty' / f'{stem}_{lang}.png'
    if asset.is_file():
        curated = Image.open(asset).convert('RGBA')
        if curated.size != im.size:
            curated = curated.resize(im.size, Image.LANCZOS)
        curated.putalpha(im.getchannel('A'))
        return curated
    orig = im.copy()
    opx = orig.load()
    px = im.load()
    bg = opx[20, 20][:3]
    # Fallback only if curated asset is missing
    fill_solid_keep_alpha(im, (140, 100, 345, 152), bg)
    top_lbl = 'ĐANG CẬP NHẬT' if lang == 'vi' else 'COMING SOON'
    draw_centered_rgb(im, (120, 106, 360, 146), top_lbl,
                      fill=(108, 178, 252), max_size=16, min_size=11, font_path=FONT_BLACK)
    plaque_ys = [y for y in range(236, 268) if opx[245, y][:3] == (137, 179, 242) or (opx[245, y][2] >= 200 and opx[245, y][1] >= 110)]
    if plaque_ys:
        py0, py1 = min(plaque_ys) + 1, max(plaque_ys)
        plaque_xs = [x for x in range(165, 338) if opx[x, py0][:3] == (137, 179, 242)]
        if len(plaque_xs) >= 30:
            px0, px1 = min(plaque_xs) + 2, max(plaque_xs) - 2
            for y in range(py0, py1):
                for x in range(px0, px1 + 1):
                    px[x, y] = (137, 179, 242, opx[x, y][3])
            cart_lbl = 'KHÁM PHÁ BOOM!' if lang == 'vi' else 'BNB ADVENTURE!'
            draw_centered_rgb(im, (px0, py0 - 1, px1, py1 + 1), cart_lbl,
                              fill=(22, 82, 178), max_size=9, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_mp_pet_orange_icon_btn(reader: PackReader, entry: str, text: str, x_clear_end: int) -> Image.Image:
    """Rebuild 130x195 5-row orange Pet action buttons ('MP_Pet_Lockclear', 'MP_Pet_feed') preserving right icon."""
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    for i in range(5):
        y0 = i * 39
        fill_hgrad_from_col(im, (9, y0 + 5, x_clear_end, y0 + 34), (10, 11, 12))
        fg, st, sw = ORANGE_5ROW_STYLES[i]
        draw_centered_rgb(im, (8, y0 + 4, x_clear_end + 1, y0 + 35), text,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=12, min_size=8, font_path=FONT_BLACK)
    return im


def make_mp_back_casn(reader: PackReader, lang: str, is_2p: bool = False) -> Image.Image:
    """Rebuild 'MP_BackCASnKorea' & 'MP_BackCASnKorea_2P' cleanly from KR ('크아짱' -> 'CAO THỦ BOOM' / 'BNB CHAMP')."""
    ent = 'MyInfo/MP_BackCASnKorea_2P' if is_2p else 'MyInfo/MP_BackCASnKorea'
    im = reader.load_i16('kr', 'FxDesktop', ent)[0].copy()
    orig = im.copy()
    px, opx = im.load(), orig.load()

    erased = set()
    for y in range(54, 105):
        for x in range(110, 226):
            r, g, b, _ = opx[x, y]
            # Protect gold crown (y<=59, x>=186), Dao's ear/sparkle (x<=113, y<=68), Dao's glove (x<=115, y>=95), Bazzi's hood (x>=220)
            if y <= 59 and x >= 186 and r > b + 10:
                continue
            if x <= 113 and y <= 68:
                continue
            if x <= 115 and y >= 95 and r > 180 and g > 180:
                continue
            if x >= 220 and r > b + 25:
                continue
            is_purple = (r >= 58 and b >= 115 and (r - g) >= 30 and g < 115)
            if not is_purple:
                erased.add((x, y))

    dilated = set(erased)
    for x, y in erased:
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                nx, ny = x + dx, y + dy
                if 110 <= nx <= 225 and 54 <= ny <= 104:
                    r, g, b, _ = opx[nx, ny]
                    if ny <= 59 and nx >= 186 and r > b + 10:
                        continue
                    if nx <= 113 and ny <= 68:
                        continue
                    if nx <= 115 and ny >= 95 and r > 180 and g > 180:
                        continue
                    if nx >= 220 and r > b + 25:
                        continue
                    dilated.add((nx, ny))

    best_dy, best_err = 22, 1e9
    for dy_p in range(14, 40):
        vals = [abs(opx[x, y][c] - opx[x, y + dy_p][c]) for y in range(8, 52 - dy_p) for x in range(125, 178) for c in range(3)]
        if vals:
            av = sum(vals) / len(vals)
            if av < best_err:
                best_err, best_dy = av, dy_p

    purple_pts = [
        (x, y, opx[x, y][:3])
        for y in range(46, 106) for x in range(106, 228)
        if (x, y) not in dilated and opx[x, y][0] >= 56 and opx[x, y][2] >= 112 and (opx[x, y][0] - opx[x, y][1]) >= 28 and opx[x, y][1] < 115
    ]
    for x, y in sorted(dilated):
        w_sum = 0.0
        acc = [0.0, 0.0, 0.0]
        for px0, py0, col in purple_pts:
            dd = (px0 - x) ** 2 + (py0 - y) ** 2
            if dd <= 324:
                w = 1.0 / (dd + 16.0)
                w_sum += w
                acc[0] += col[0] * w
                acc[1] += col[1] * w
                acc[2] += col[2] * w
        env = tuple(acc[i] / w_sum for i in range(3)) if w_sum > 0 else (130.0, 44.0, 222.0)

        delta = (0.0, 0.0, 0.0)
        for mult in (-1, -2, -3):
            sy = y + mult * best_dy
            sx = 122 + ((x - 122) % (best_dy * 2 if best_dy < 20 else best_dy))
            if 10 <= sy <= 50 and 120 <= sx <= 182:
                sc = opx[sx, sy][:3]
                nb = [opx[sx + ux, sy + uy][:3] for uy in (-4, 0, 4) for ux in (-4, 0, 4)]
                avg_nb = tuple(sum(n[i] for n in nb) / len(nb) for i in range(3))
                delta = tuple(sc[i] - avg_nb[i] for i in range(3))
                break
        final_c = tuple(max(0, min(255, int(round(env[i] + delta[i])))) for i in range(3))
        px[x, y] = (*final_c, px[x, y][3])

    title = 'CAO THỦ BOOM' if lang == 'vi' else 'BNB CHAMP'
    draw_grad_text_rgb(
        im, (110, 61, 225, 96), title,
        top_col=(255, 255, 255), bot_col=(96, 204, 255), stroke_col=(10, 26, 98),
        stroke_width=2, max_size=19, min_size=11,
        font_path=FONT_CONDENSED if lang == 'vi' else FONT_BLACK,
        shadow=(0, 1, (8, 18, 72, 210)),
    )
    if is_2p:
        fill_hgrad_from_col(im, (40, 218, 198, 263), (32, 34, 36))
        msg = 'Chế độ 2P không\nxem được thông tin.' if lang == 'vi' else "Player info isn't\navailable in 2P."
        draw_centered_rgb(
            im, (36, 216, 202, 262), msg,
            fill=(235, 248, 255), stroke_fill=(6, 42, 108), stroke_width=1,
            max_size=12, min_size=9, font_path=FONT_BOLD,
        )
    return im


LADDER_CLEANPLATE_DIR = Path(__file__).resolve().parent.parent / 'assets' / 'l10n' / 'ladder_cleanplates'


def _row_rgb_ratios(kr_row0: Image.Image, kr_rowi: Image.Image, sample_boxes):
    """Compute per-channel RGB modulation ratio of state row i relative to row 0 from untouched side wings."""
    r0 = g0 = b0 = ri = gi = bi = n = 0
    p0, pi = kr_row0.load(), kr_rowi.load()
    for x0, y0, x1, y1 in sample_boxes:
        for y in range(y0, y1):
            for x in range(x0, x1):
                c0, ci = p0[x, y], pi[x, y]
                if c0[3] > 200 and ci[3] > 200:
                    r0 += c0[0]; g0 += c0[1]; b0 += c0[2]
                    ri += ci[0]; gi += ci[1]; bi += ci[2]
                    n += 1
    if n == 0:
        return (1.0, 1.0, 1.0)
    return (
        min(1.35, (ri / n) / max(1.0, r0 / n)),
        min(1.35, (gi / n) / max(1.0, g0 / n)),
        min(1.35, (bi / n) / max(1.0, b0 / n)),
    )


def _apply_nb3_button_row(im: Image.Image, y0: int, row_h: int, clean_f0: Image.Image,
                          kr_row0: Image.Image, inset: int, sample_boxes):
    """Paste NB3 clean button interior into row at y0 while preserving KR outer border, alpha mask, and row tint."""
    w = im.width
    kr_rowi = im.crop((0, y0, w, y0 + row_h))
    rr, rg, rb = _row_rgb_ratios(kr_row0, kr_rowi, sample_boxes)
    cpx = clean_f0.load()
    ipx = im.load()
    for ry in range(inset, row_h - inset):
        for rx in range(inset, w - inset):
            r, g, b, _ = cpx[rx, ry]
            a = ipx[rx, y0 + ry][3]
            ipx[rx, y0 + ry] = (
                max(0, min(255, int(round(r * rr)))),
                max(0, min(255, int(round(g * rg)))),
                max(0, min(255, int(round(b * rb)))),
                a,
            )
    return (rr, rg, rb)


def make_mp_back_ladder_sn(reader: PackReader, lang: str, no_season: bool = False) -> Image.Image:
    """Rebuild 'MP_BackLadderSnKorea' or 'MP_BackLadderSnKoreaNoSeason' from NB3 cleanplate + KOR-matched typography."""
    entry = 'MyInfo/MP_BackLadderSnKoreaNoSeason' if no_season else 'MyInfo/MP_BackLadderSnKorea'
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].convert('RGBA').copy()
    clean_path = LADDER_CLEANPLATE_DIR / 'MP_BackLadderSnKorea.png'
    if clean_path.is_file():
        plate = Image.open(clean_path).convert('RGBA')
        im.paste(plate, (9, 9))

    top_lbl = 'MÙA GIẢI' if lang == 'vi' else 'SEASON'
    main_lbl = 'VUA SIÊU CẤP' if lang == 'vi' else 'LADDER CHAMP'
    # Strict interior boxes inside the golden-orange plaque (plaque bevel: x=99..226, y=40..86; crown: x>=182, y<=46)
    # Match KR 'BNB 시즌' / '2016 겨울' vertical yellow-to-mint-green gradient & metallic silver-white title!
    draw_grad_text_rgb(im, (105, 42, 180, 56), top_lbl,
                       top_col=(255, 255, 64), bot_col=(36, 255, 168), stroke_col=(72, 20, 0),
                       stroke_width=2, max_size=11, min_size=8, font_path=FONT_BLACK,
                       shadow=(0, 1, (48, 12, 0, 210)))
    draw_grad_text_rgb(im, (106, 56, 220, 81), main_lbl,
                       top_col=(255, 255, 255), bot_col=(196, 204, 212), stroke_col=(78, 18, 0),
                       stroke_width=2, max_size=14, min_size=10, font_path=FONT_BLACK,
                       shadow=(0, 2, (48, 10, 0, 225)))
    if no_season:
        # Exact 2-line KOR style: Line 1 golden-yellow (255,210,0), Line 2 neon lime-green (152,255,58),
        # placed strictly inside the red gap between Dao and Bazzi (y=114..128: x=107..227, y=129..144: x=98..232).
        l1, l2 = (('Mùa Vua siêu cấp chưa mở', 'Hẹn mùa sau nhé!')
                  if lang == 'vi' else ('Ladder Champ season is off.', 'See you next season!'))
        draw_grad_text_rgb(im, (107, 113, 227, 127), l1,
                           top_col=(255, 238, 48), bot_col=(236, 174, 0), stroke_col=(44, 6, 4),
                           stroke_width=1, max_size=10, min_size=8, font_path=FONT_BOLD,
                           shadow=(0, 1, (32, 4, 4, 220)))
        draw_grad_text_rgb(im, (98, 129, 232, 144), l2,
                           top_col=(196, 255, 86), bot_col=(104, 236, 32), stroke_col=(22, 34, 4),
                           stroke_width=1, max_size=11, min_size=8, font_path=FONT_BOLD,
                           shadow=(0, 1, (20, 8, 4, 220)))
    else:
        sub_lbl = 'ĐANG MỞ' if lang == 'vi' else 'NOW OPEN'
        draw_grad_text_rgb(im, (112, 110, 222, 138), sub_lbl,
                           top_col=(255, 255, 255), bot_col=(72, 224, 255), stroke_col=(44, 6, 6),
                           stroke_width=2, max_size=14, min_size=10, font_path=FONT_BLACK,
                           shadow=(0, 1, (38, 4, 4, 215)))
    return im


def make_mp_back_winning_sn(reader: PackReader, lang: str) -> Image.Image:
    """Rebuild active-season 'MP_BackWinnigSeason' cleanly from KR."""
    im = reader.load_i16('kr', 'FxDesktop', 'MyInfo/MP_BackWinnigSeason')[0].copy()
    orig = im.copy()
    px, opx = im.load(), orig.load()

    # 1. Clean winged cyan shield interior across y=21..72 and extend cyan plaque smoothly down to y=70 across x=78..242
    # so the jagged per-glyph bottom shadow of '연승대회' is 100% replaced by a crisp flat shield bottom border!
    for y in range(21, 69):
        cyan_xs = [x for x in range(56, 264) if opx[x, y][2] >= 165 and opx[x, y][1] >= 105 and opx[x, y][0] < 70]
        if len(cyan_xs) < 16 and y < 58:
            continue
        lx = (min(cyan_xs) + 12) if len(cyan_xs) >= 24 else 80
        rx = (max(cyan_xs) - 12) if len(cyan_xs) >= 24 else 240
        lx, rx = min(lx, 82), max(rx, 238)
        wing_cols = [opx[sx, y][:3] for sx in cyan_xs if sx < lx + 6 or sx > rx - 6]
        fill_c = wing_cols[len(wing_cols) // 2] if wing_cols else (6, 152, 232)
        for x in range(lx, rx + 1):
            px[x, y] = (*fill_c, opx[x, y][3])
    for y in (69, 70):
        for x in range(80, 241):
            px[x, y] = (6, 28, 88, opx[x, y][3])

    # 2. Surgically erase remaining '연승대회' bottom outline + '시즌오픈' (x=100..214, y=71..97) via vertical interpolation!
    for x in range(100, 214):
        c_top = opx[x, 98][:3] if x < 118 else opx[min(115, x), 72][:3]
        # Use clean diagonal beam row y=96 below '시즌오픈' and y=18 above shield along diagonal
        c_u = opx[max(96, x - 6), 71][:3] if opx[max(96, x - 6), 71][2] > 90 else opx[x, 97][:3]
        c_d = opx[x, 97][:3]
        for y in range(71, 97):
            t = (y - 70) / 27.0
            c = tuple(int(round(c_u[i] * (1 - t) + c_d[i] * t)) for i in range(3))
            px[x, y] = (*c, opx[x, y][3])

    date_ink = set()
    for y in range(97, 122):
        for x in range(48, 236):
            r, g, b, _ = opx[x, y]
            if r > 205 and g > 180 and b > 95:
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        if 46 <= x + dx <= 237 and 96 <= y + dy <= 122:
                            date_ink.add((x + dx, y + dy))
    for x, y in sorted(date_ink):
        yu = y - 1
        while yu > 94 and (x, yu) in date_ink:
            yu -= 1
        yd = y + 1
        while yd < 124 and (x, yd) in date_ink:
            yd += 1
        t = (y - yu) / max(1, yd - yu)
        cu, cd = opx[x, yu][:3], opx[x, yd][:3]
        c = tuple(int(round(cu[i] * (1 - t) + cd[i] * t)) for i in range(3))
        px[x, y] = (*c, opx[x, y][3])

    main_lbl = 'ĐẤU CHUỖI THẮNG' if lang == 'vi' else 'WIN STREAK'
    sub_lbl = 'MÙA MỚI' if lang == 'vi' else 'SEASON OPEN'
    draw_grad_text_rgb(im, (80, 26, 240, 68), main_lbl,
                       top_col=(255, 255, 255), bot_col=(185, 208, 232), stroke_col=(6, 28, 88),
                       stroke_width=2, max_size=16, min_size=11, font_path=FONT_BLACK,
                       shadow=(0, 1, (4, 18, 62, 220)))
    draw_grad_text_rgb(im, (112, 74, 208, 95), sub_lbl,
                       top_col=(165, 240, 255), bot_col=(45, 175, 245), stroke_col=(6, 26, 82),
                       stroke_width=2, max_size=12, min_size=9, font_path=FONT_BLACK)
    # 3. Cleanly replace bottom schedule strip ('2015 1차 연승대회 : 03/19~04/23 점검 전', x=51..271, y=133..145)!
    rgb_ws = im.convert('RGB')
    ov_ws = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr_ws = ImageDraw.Draw(ov_ws)
    dr_ws.rounded_rectangle([42, 131, 286, 149], radius=4, fill=(8, 26, 68, 245), outline=(42, 168, 242, 235), width=1)
    merged_ws = Image.alpha_composite(rgb_ws.convert('RGBA'), ov_ws)
    r_w, g_w, b_w, _ = merged_ws.split()
    im.paste(Image.merge('RGBA', (r_w, g_w, b_w, im.split()[3])))
    sched_lbl = 'Giải Đấu Chuỗi Thắng: Đang mở!' if lang == 'vi' else 'Win Streak Tournament: Open!'
    draw_centered_rgb(im, (46, 132, 282, 148), sched_lbl,
                      fill=(228, 248, 255), stroke_fill=(4, 18, 52), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_BOLD)
    return im


def make_game_stage_item(reader: PackReader, entry: str, lang: str):
    """Rebuild Stage 13 bottom 6-slot item bar ('Game/GameStageItem' & 'Game/GameStageItem_LGU') cleanly from KR."""
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxStage', entry)]
    lbl = 'TÚI ĐỒ' if lang == 'vi' else 'MY ITEMS'
    target_subs = (0, 2) if entry == 'Game/GameStageItem' else (0,)
    for sub_i in target_subs:
        im = imgs[sub_i]
        fill_hgrad_from_col(im, (6, 4, 88, 31), (6, 7, 85, 86))
        draw_centered_rgb(im, (5, 4, 89, 31), lbl,
                          fill=(255, 255, 255), stroke_fill=(0, 58, 132), stroke_width=1,
                          max_size=12, min_size=9, font_path=FONT_BLACK)
    return imgs


def make_mp_back_guild_change(reader: PackReader, lang: str) -> Image.Image:
    im = make_cyan_header_dialog(
        reader, 'fx', 'Dialog/MP_Back_GuildChange',
        'ĐỔI TÊN HỘI' if lang == 'vi' else 'RENAME GUILD',
        wipe_box=(16, 14, 190, 54), sample_x=260, title_pos=(22, 17), max_size=20,
    )
    fill_solid_keep_alpha(im, (26, 105, 101, 128), (0, 105, 222))
    draw_centered_rgb(im, (26, 105, 101, 128), 'Tên hội' if lang == 'vi' else 'Guild',
                      fill=(225, 245, 255), stroke_fill=(0, 52, 125), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BOLD)
    return im


def make_transparent_badge_txt(size, text: str) -> Image.Image:
    """Synthesize crisp white text with (0, 62, 133) outer stroke on transparent RGBA canvas ('Txt_Upload', 'Txt_confirm')."""
    w, h = size
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    f = fit_font(text, max(8, w - 6), max(8, h - 6), max_size=13, min_size=8, font_path=FONT_BLACK, stroke_width=2)
    bb = dr.textbbox((0, 0), text, font=f, stroke_width=2)
    tx = (w - (bb[2] - bb[0])) // 2 - bb[0]
    ty = (h - (bb[3] - bb[1])) // 2 - bb[1]
    dr.text((tx, ty), text, font=f, fill=(255, 255, 255, 255), stroke_width=2, stroke_fill=(0, 62, 133, 245))
    return im


# ==============================================================================
# GROUP D & E — V8 Zero-Defect Sprites (All 21 Partial Fixes + All 95 Unlocalized)
# ==============================================================================
def load_i16_true_rgba(reader: PackReader, pack: str, entry: str, sub_idx: int = 0) -> Image.Image:
    """Decode an I16 subimage into TRUE visual RGBA (fixing 0xC1 raw_alpha = opacity)."""
    blob = reader.read_blob('kr', pack, entry)
    p = reader.i16.parse(blob)
    (h, w), raw_sub = p['sizes'][sub_idx], p['images'][sub_idx]
    if (raw_sub[0] & 0xC1) != 0xC1:
        rgba, _, _ = reader.i16.decode_image(raw_sub, w, h)
        return Image.frombytes('RGBA', (w, h), rgba)
    aoff = struct.unpack_from('<I', raw_sub, 1)[0]
    al = reader.i16._Alpha(raw_sub, aoff)
    pos, n, ctrl, col = 5, 0, 0, None
    out = bytearray(w * h * 4)
    for idx in range(w * h):
        if n == 0:
            ctrl = raw_sub[pos]
            pos += 1
            n = ctrl & 0x3F
            if ctrl & 0x80:
                col = None
            else:
                col = raw_sub[pos:pos + 3]
                pos += 3
        elif (ctrl & 0xC0) == 0:
            col = raw_sub[pos:pos + 3]
            pos += 3
        n -= 1
        ra = al.next()
        if col is not None:
            out[4 * idx:4 * idx + 4] = bytes((col[2], col[1], col[0], ra))
    return Image.frombytes('RGBA', (w, h), bytes(out))


def encode_c1_from_true_rgba(vis_im: Image.Image) -> Image.Image:
    """Convert true visual RGBA back to i16.py's inverted-alpha 0xC1 PNG representation."""
    w, h = vis_im.size
    out = bytearray(w * h * 4)
    raw = vis_im.tobytes()
    for p in range(0, len(raw), 4):
        r, g, b, op = raw[p:p + 4]
        if op == 0:
            out[p:p + 4] = b'\x00\x00\x00\xff'
        else:
            if op == 255 and (r, g, b) == (0, 0, 0):
                b = 1
            out[p:p + 4] = bytes((r, g, b, 255 - op))
    return Image.frombytes('RGBA', (w, h), bytes(out))


def sanitize_i16_for_kr(reader: PackReader, pack: str, entry: str, imgs):
    """Ensure every subimage satisfies KR's exact I16 stream constraints (alpha vs binary vs RGB565)."""
    blob = reader.read_blob('kr', pack, entry)
    p = reader.i16.parse(blob)
    out = []
    for idx, (im, ((h, w), raw_sub)) in enumerate(zip(imgs, zip(p['sizes'], p['images']))):
        if im is None or not raw_sub:
            out.append(im)
            continue
        im = im.convert('RGBA')
        first = raw_sub[0]
        has_alpha_stream = (first & 0xC1) == 0xC1
        bpp = 3 if (first & 0xC1) in (0xC0, 0xC1) else 2
        if not has_alpha_stream:
            data = bytearray(im.tobytes())
            for off in range(0, len(data), 4):
                r, g, b, a = data[off:off + 4]
                if a < 128:
                    data[off:off + 4] = b'\x00\x00\x00\x00'
                else:
                    if bpp == 2:
                        v = (((r * 31 + 127) // 255) << 11) | (((g * 63 + 127) // 255) << 5) | ((b * 31 + 127) // 255)
                        if v == 0xF81F:
                            g = min(255, g + 8)
                    data[off:off + 4] = bytes((r, g, b, 255))
            im = Image.frombytes('RGBA', (w, h), bytes(data))
        out.append(im)
    return out


def save_v8_i16(reader: PackReader, out_root: Path, lang: str, pack: str, entry: str, imgs):
    clean_imgs = sanitize_i16_for_kr(reader, pack, entry, imgs)
    save_i16_imgs(out_root, lang, pack, entry, clean_imgs)


def draw_true_rgba_text(vis_im: Image.Image, box, text: str, fill=(255, 255, 255, 255),
                        stroke_fill=None, stroke_width=0, max_size=14, min_size=7,
                        font_path=FONT_BOLD, align='center', spacing=1):
    """Draw anti-aliased text with true alpha compositing onto a true-RGBA canvas."""
    x0, y0, x1, y1 = box
    w, h = max(4, x1 - x0), max(4, y1 - y0)
    sw = stroke_width if stroke_fill else 0
    f = fit_font(text, max(4, w - 2), max(4, h - 1), max_size, min_size, font_path, stroke_width=sw)
    ov = Image.new('RGBA', vis_im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    is_ml = '\n' in text
    bb = (dr.multiline_textbbox((0, 0), text, font=f, stroke_width=sw, align=align, spacing=spacing)
          if is_ml else dr.textbbox((0, 0), text, font=f, stroke_width=sw))
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    if align == 'left':
        tx = x0 - bb[0]
    elif align == 'right':
        tx = x1 - tw - bb[0]
    else:
        tx = x0 + (w - tw) // 2 - bb[0]
    ty = y0 + (h - th) // 2 - bb[1]
    if is_ml:
        dr.multiline_text((tx, ty), text, font=f, fill=fill, stroke_width=sw,
                          stroke_fill=stroke_fill, align=align, spacing=spacing)
    else:
        dr.text((tx, ty), text, font=f, fill=fill, stroke_width=sw, stroke_fill=stroke_fill)
    vis_im.alpha_composite(ov)


def wipe_yellow_brush_box(vis_im: Image.Image, box, pad_text=2):
    """Draw a clean, solid highlighter-yellow callout plaque covering the entire Korean brush-stroke callout box."""
    x0, y0, x1, y1 = box
    dr = ImageDraw.Draw(vis_im)
    dr.rounded_rectangle([max(0, x0 - 2), max(0, y0 - 2), min(vis_im.width - 1, x1 + 2), min(vis_im.height - 1, y1 + 2)],
                         radius=5, fill=(255, 229, 24, 252), outline=(228, 178, 0, 255), width=1)


def draw_tilted_stamp(size, text: str, angle: float, fg_col, border_col, bg_col=None,
                      max_size=22, stroke_width=2, double_box=True) -> Image.Image:
    """Render a crisp rotated rectangular stamp onto a larger RGBA canvas then crop/center."""
    w, h = size
    pad = max(w, h)
    big = Image.new('RGBA', (w + pad, h + pad), (0, 0, 0, 0))
    cx, cy = (w + pad) // 2, (h + pad) // 2
    bw, bh = int(w * 0.86), int(h * 0.62)
    bx0, by0, bx1, by1 = cx - bw // 2, cy - bh // 2, cx + bw // 2, cy + bh // 2
    dr = ImageDraw.Draw(big)
    if bg_col:
        dr.rounded_rectangle([bx0, by0, bx1, by1], radius=4, fill=bg_col, outline=border_col, width=3)
    else:
        dr.rounded_rectangle([bx0, by0, bx1, by1], radius=4, outline=border_col, width=3)
    if double_box and bh >= 26:
        dr.rounded_rectangle([bx0 + 4, by0 + 4, bx1 - 4, by1 - 4], radius=2, outline=border_col, width=1)
    draw_true_rgba_text(big, (bx0 + 5, by0 + 3, bx1 - 5, by1 - 3), text,
                        fill=fg_col, stroke_fill=stroke_width and (20, 10, 10, 230) or None,
                        stroke_width=stroke_width, max_size=max_size, min_size=7, font_path=FONT_BLACK)
    rot = big.rotate(angle, resample=Image.BICUBIC)
    rx0 = (rot.width - w) // 2
    ry0 = (rot.height - h) // 2
    return rot.crop((rx0, ry0, rx0 + w, ry0 + h))


# --- D01: SandBox/DlgSandBox_Recommend_BTThumbnail11 (ALL 5 frames 0..4!) ---
def make_bt_thumbnail11(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'SandBox/DlgSandBox_Recommend_BTThumbnail11')[0].copy()
    lbl = 'CẤM MAP\nTHƯỞNG' if lang == 'vi' else 'NO BONUS\nMAP'
    for i in range(5):
        y0 = i * 68
        # Detect dimmed/disabled state (frames 1 & 2 are darkened in KR!)
        s = im.getpixel((10, y0 + 8))[:3]
        is_dim = (sum(s) < 350)
        rgb = im.convert('RGB')
        ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
        dr = ImageDraw.Draw(ov)
        bg_pill = (18, 36, 62, 228) if is_dim else (12, 48, 98, 232)
        bd_pill = (120, 165, 205, 235) if is_dim else (255, 228, 72, 245)
        dr.rounded_rectangle([4, y0 + 17, 111, y0 + 51], radius=6, fill=bg_pill, outline=bd_pill, width=2)
        im = Image.alpha_composite(rgb.convert('RGBA'), ov)
        if is_dim:
            draw_centered_rgb(im, (6, y0 + 18, 109, y0 + 50), lbl,
                              fill=(185, 208, 228), stroke_fill=(18, 32, 54), stroke_width=1,
                              max_size=11, min_size=8, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (6, y0 + 18, 109, y0 + 50), lbl,
                               (255, 252, 135), (255, 192, 28), (78, 24, 0),
                               stroke_width=2, max_size=11, min_size=8)
    return im


# --- D02: Game/CP_Result_2p (Clean wipe before drawing VI & EN!) ---
def make_cp_result_2p(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/CP_Result_2p')[0].copy()
    orig_a = im.split()[3]
    # 1. Cleanly cover '보너스맵 이벤트!' (126..308, 22..56) with warm gold-rimmed plaque keeping coin/medal on left intact!
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([128, 23, 307, 56], radius=8, fill=(254, 176, 22, 255), outline=(112, 48, 0, 255), width=2)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
    new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
    im = Image.merge('RGBA', (r, g, b, new_a))
    # 2. Clean '오늘 획득한 CP' (x=154..294, y=64..86) from clean orange column x=150
    fill_hgrad_from_col(im, (152, 64, 296, 86), 150)

    hdr = 'SỰ KIỆN MAP THƯỞNG!' if lang == 'vi' else 'BONUS MAP EVENT!'
    sub = 'CP NHẬN HÔM NAY' if lang == 'vi' else 'CP EARNED TODAY'
    draw_grad_text_rgb(im, (132, 25, 303, 54), hdr,
                       (255, 252, 115), (255, 208, 42), (92, 24, 0),
                       stroke_width=2, max_size=13, min_size=9)
    draw_centered_rgb(im, (152, 65, 294, 85), sub,
                      fill=(92, 26, 0), stroke_fill=(255, 224, 120), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


# --- D03: Quest/KBNB_Novice_2008_12_10_bt03 (ALL 5 rows including green row 2!) ---
def make_kbnb_novice_bt03(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'Quest/KBNB_Novice_2008_12_10_bt03')[0].copy()
    right_lbl = 'NHẬN QUÀ' if lang == 'vi' else 'GET GIFT'
    for i in range(5):
        y0 = i * 68
        # Left badge ('경험치\n1000'): x=31..60, y0+20..y0+49 (sample clean interior at x=32)
        fill_hgrad_from_col(im, (31, y0 + 20, 61, y0 + 49), 30)
        # Right label ('선물받기'): x=66..137, y0+19..y0+50 (sample clean interior at x=136)
        fill_hgrad_from_col(im, (65, y0 + 19, 137, y0 + 50), 137)
        if i == 2:
            # Green disabled/special row
            draw_centered_rgb(im, (29, y0 + 19, 63, y0 + 50), 'EXP\n1000',
                              fill=(228, 255, 190), stroke_fill=(38, 78, 8), stroke_width=1,
                              max_size=9, min_size=7, font_path=FONT_CONDENSED)
            draw_centered_rgb(im, (64, y0 + 19, 139, y0 + 50), right_lbl,
                              fill=(52, 92, 12), max_size=11, min_size=8, font_path=FONT_BLACK)
        else:
            draw_centered_rgb(im, (29, y0 + 19, 63, y0 + 50), 'EXP\n1000',
                              fill=(255, 255, 255), stroke_fill=(12, 62, 128), stroke_width=1,
                              max_size=9, min_size=7, font_path=FONT_CONDENSED)
            draw_centered_rgb(im, (64, y0 + 19, 139, y0 + 50), right_lbl,
                              fill=(148, 42, 0), stroke_fill=(255, 248, 210), stroke_width=1,
                              max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


# --- D04: CAPass/CAPassHome_Back (800x600 JPG, VI + EN, banner + checkbox + bottom-right button!) ---
def make_capass_home_back(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_jpg('kr', 'FxContents', 'CAPass/CAPassHome_Back').copy()
    orig = im.copy()
    px, opx = im.load(), orig.load()
    # 1. Top-right '다음 로그인때까지 보지 않기' (x=612..737, y=12..30, checkbox sits at x>=739):
    #    Copy clean pink gingham from 32px lower (exact gingham period = 32px!)
    for y in range(12, 31):
        for x in range(610, 738):
            px[x, y] = opx[x, y + 32]
    chk_lbl = 'Không hiện lại lần sau' if lang == 'vi' else "Don't show again today"
    draw_centered_rgb(im, (585, 13, 736, 29), chk_lbl,
                      fill=(128, 48, 86), max_size=10, min_size=8, font_path=FONT_BOLD, align='right')

    # 2. Main birthday arch banner ('모두의 생일선물이 도착했어요' + date, x=106..696, y=62..172):
    for y in range(62, 172):
        for x in range(106, 696):
            if 312 <= x <= 406 and y <= 94:
                continue
            if y >= 150 and 245 <= x <= 535:
                continue
            sx = 48 + ((x - 48) % 192)
            sy = 16 + ((y - 16) % 48)
            px[x, y] = opx[sx, sy]

    # Draw festive birthday banner ribbon + comic outlined title
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([122, 92, 666, 150], radius=24, fill=(255, 245, 250, 238), outline=(238, 108, 168, 255), width=3)
    im = Image.alpha_composite(im.convert('RGBA'), ov).convert('RGB')
    b_title = 'QUÀ SINH NHẬT CHO MỌI NGƯỜI!' if lang == 'vi' else 'BIRTHDAY GIFTS FOR EVERYONE!'
    draw_grad_text_rgb(im, (132, 95, 656, 147), b_title,
                       (255, 112, 178), (158, 72, 235), (255, 255, 255),
                       stroke_width=3, max_size=26, min_size=16,
                       shadow=(0, 2, (115, 38, 92, 220)))

    # 3. Bottom-right dark purple reward panel header '주요보상' (x=688..774, y=300..332):
    bg_rew = opx[692, 315]
    fill_solid_keep_alpha(im, (688, 302, 774, 330), bg_rew)
    rew_lbl = 'QUÀ CHÍNH' if lang == 'vi' else 'TOP\nREWARDS'
    draw_centered_rgb(im, (688, 301, 774, 331), rew_lbl,
                      fill=(255, 236, 175), stroke_fill=(68, 24, 62), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


# --- D05: SandBox/DlgSandBox_RecommendPrepare (120x72 non-alpha RGB565!) ---
def make_recommend_prepare(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'SandBox/DlgSandBox_RecommendPrepare')[0].copy()
    bg = im.getpixel((10, 10))[:3]
    fill_solid_keep_alpha(im, (3, 3, 117, 69), bg)
    lbl = 'ĐANG\nCHUẨN BỊ' if lang == 'vi' else 'COMING\nSOON'
    draw_centered_rgb(im, (6, 8, 114, 64), lbl,
                      fill=(58, 142, 212), stroke_fill=(0, 32, 72), stroke_width=1,
                      max_size=13, min_size=9, font_path=FONT_BLACK)
    return im


# --- D06: Quest/CoupleDays_Friend_PopUp (450x530 opaque, 100% clean VI & EN!) ---
def make_couple_days_friend_popup(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'Quest/CoupleDays_Friend_PopUp')[0].copy()
    # 1. Top title banner covering '넥슨 플레이에서 / 크아공식 친구추가' (64..386, 36..102)
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([66, 36, 384, 102], radius=14, fill=(116, 48, 196, 252), outline=(255, 212, 248, 255), width=2)
    im = Image.alpha_composite(im.convert('RGBA'), ov)
    hdr = ('THÊM BẠN CHÍNH THỨC\nTRÊN NEXON PLAY' if lang == 'vi'
           else 'ADD OFFICIAL FRIEND\nON NEXON PLAY')
    draw_grad_text_rgb(im, (72, 39, 378, 99), hdr,
                       (255, 252, 130), (255, 168, 212), (68, 12, 98),
                       stroke_width=2, max_size=17, min_size=10)

    # 2. Step 1 phone screen ('넥슨플레이' at 94..165, 136..162 + '받기' at 95..135, 178..194) & right text (182..414, 145..196)
    fill_solid_keep_alpha(im, (94, 136, 168, 156), (52, 52, 56))
    draw_left_rgb(im, 95, 139, 'NEXON PLAY', fill=(242, 245, 250), size=9, font_path=FONT_BOLD)
    fill_solid_keep_alpha(im, (95, 178, 135, 193), (18, 118, 232))
    draw_centered_rgb(im, (95, 178, 135, 193), 'TẢI' if lang == 'vi' else 'GET',
                      fill=(255, 255, 255), max_size=8, min_size=7, font_path=FONT_BOLD)
    fill_solid_keep_alpha(im, (182, 142, 416, 196), (116, 56, 198))
    s1 = ('Cài đặt ứng dụng Nexon Play\ntừ Play Store hoặc App Store.'
          if lang == 'vi' else 'Install Nexon Play from\nGoogle Play or App Store.')
    draw_centered_rgb(im, (186, 144, 412, 194), s1,
                      fill=(255, 255, 255), stroke_fill=(52, 8, 86), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BOLD, align='left')

    # 3. Step 2 left description (28..226, 218..286) & tilted phone button ('넥슨 ID 로그인' at 255..368, 258..288)
    fill_solid_keep_alpha(im, (28, 218, 226, 286), (116, 56, 198))
    s2 = ('Đăng nhập đúng tài khoản\ntham gia sự kiện. Sai tài khoản\nsẽ không tính hoàn thành!'
          if lang == 'vi' else 'Log in with your event\naccount. Mismatched accounts\ncannot clear the mission!')
    draw_centered_rgb(im, (32, 220, 222, 284), s2,
                      fill=(255, 255, 255), stroke_fill=(52, 8, 86), stroke_width=1,
                      max_size=10, min_size=8, font_path=FONT_CONDENSED, align='left')
    fill_solid_keep_alpha(im, (256, 260, 368, 286), (26, 28, 36))
    draw_centered_rgb(im, (258, 262, 366, 284), 'NEXON ID',
                      fill=(245, 248, 255), max_size=9, min_size=7, font_path=FONT_BOLD)

    # 4. Step 3 phone '아케이드' (36..72, 354..372) & right description (196..418, 322..388)
    fill_solid_keep_alpha(im, (36, 354, 72, 372), (175, 222, 248))
    draw_centered_rgb(im, (36, 354, 72, 372), 'BnB', fill=(22, 58, 112), max_size=8, min_size=7, font_path=FONT_BOLD)
    fill_solid_keep_alpha(im, (196, 322, 418, 388), (118, 56, 198))
    s3 = ('Tìm Crazy Arcade và nhấn\nnút Thêm bạn để đăng ký\nbạn chính thức nhé.'
          if lang == 'vi' else 'Search Crazy Arcade and\ntap Add Friend to register\nas an official friend.')
    draw_centered_rgb(im, (200, 324, 414, 386), s3,
                      fill=(255, 255, 255), stroke_fill=(52, 8, 86), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BOLD, align='left')

    # 5. Step 4 left description (30..204, 418..496) & bottom-right TIP heart stamp ('미션완료' + '집에중')
    fill_solid_keep_alpha(im, (30, 418, 204, 496), (138, 72, 212))
    s4 = ('Sau khi thêm bạn chính thức,\nvui lòng đợi khoảng 1~2 phút~\nHiện Hoàn thành là xong!'
          if lang == 'vi' else 'After adding Official Friend,\nplease wait 1~2 minutes~\nMission Clear means success!')
    draw_centered_rgb(im, (34, 420, 202, 494), s4,
                      fill=(255, 255, 255), stroke_fill=(68, 14, 98), stroke_width=1,
                      max_size=10, min_size=8, font_path=FONT_CONDENSED, align='left')

    ov2 = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr2 = ImageDraw.Draw(ov2)
    dr2.rounded_rectangle([232, 434, 356, 488], radius=12, fill=(255, 192, 226, 255), outline=(186, 42, 112, 255), width=2)
    dr2.rounded_rectangle([360, 432, 412, 486], radius=10, fill=(168, 216, 255, 255), outline=(48, 96, 178, 255), width=2)
    im = Image.alpha_composite(im.convert('RGBA'), ov2)
    stamp_lbl = 'HOÀN THÀNH' if lang == 'vi' else 'MISSION\nCOMPLETE'
    draw_centered_rgb(im, (235, 436, 353, 486), stamp_lbl,
                      fill=(152, 18, 88), stroke_fill=(255, 255, 255), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    draw_centered_rgb(im, (362, 436, 410, 482), 'OK',
                      fill=(22, 64, 138), stroke_fill=(255, 255, 255), stroke_width=1,
                      max_size=10, min_size=8, font_path=FONT_BLACK)
    return im


# --- D07: All 5 Full-Screen 0xC1 Guide Overlays (CAJJang, UXMatching, UX, LobbySquare, CustomMap) ---
def make_uxmatching_guide(reader: PackReader, pack: str, entry: str, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, pack, entry, 0)
    # 1. Top bar mock buttons
    top_btns = (
        ((6, 11, 78, 34), (48, 178, 252, 255), 'Tự do' if lang == 'vi' else 'Free'),
        ((86, 11, 144, 34), (18, 122, 224, 255), 'Q.Trường' if lang == 'vi' else 'Plaza'),
        ((236, 14, 356, 56), (252, 138, 24, 255), 'CHƠI NHANH' if lang == 'vi' else 'QUICK PLAY'),
        ((378, 14, 498, 56), (118, 36, 232, 255), 'CAO THỦ' if lang == 'vi' else 'BNB CHAMP'),
        ((520, 14, 640, 56), (16, 138, 245, 255), 'DS PHÒNG' if lang == 'vi' else 'ROOM LIST'),
        ((662, 14, 782, 56), (48, 168, 18, 255), 'SÁNG TẠO' if lang == 'vi' else 'CREATOR'),
    )
    dr = ImageDraw.Draw(vis)
    for (bx0, by0, bx1, by1), bcol, blbl in top_btns:
        dr.rounded_rectangle([bx0, by0, bx1, by1], radius=6, fill=bcol)
        draw_true_rgba_text(vis, (bx0 + 3, by0 + 2, bx1 - 3, by1 - 2), blbl,
                            fill=(255, 255, 255, 255), stroke_fill=(12, 32, 78, 240),
                            stroke_width=2 if (by1 - by0) > 30 else 1, max_size=14, min_size=8, font_path=FONT_BLACK)

    # 2. All 8 yellow brush-stroke callouts!
    callouts = (
        ((83, 79, 252, 168),
         'Hiện kênh hiện tại!!\nĐổi sang kênh khác\ntrong cùng cụm tại đây~!'
         if lang == 'vi' else 'Current channel info!!\nClick here to switch\nchannels in this group~!'),
        ((276, 79, 478, 124),
         'Muốn vào trận thật nhanh?\nNhấn vào đây!'
         if lang == 'vi' else 'Want to jump right into\na match? Click here!'),
        ((552, 79, 687, 146),
         'Muốn tự tạo phòng\nhoặc chọn phòng chơi?\nNhấn vào đây!!!'
         if lang == 'vi' else 'Want to create or join\na game room?\nClick here!!!'),
        ((380, 155, 541, 201),
         'Muốn đấu Siêu cấp?\nNhấn vào đây!!'
         if lang == 'vi' else 'Want to play Ranked?\nClick here!!'),
        ((18, 188, 327, 254),
         'Hiện cụm kênh hiện tại!!!\nĐổi sang Giải trí, Giao dịch, Siêu cấp...\nthì nhấn vào đây!!!'
         if lang == 'vi' else 'Current channel group!!!\nSwitch to Arcade, Trade, Ranked\nand other modes right here!!!'),
        ((574, 189, 798, 257),
         'Muốn tự thiết kế bản đồ hoặc\nchơi map do người chơi tạo?\nNhấn vào đây!!'
         if lang == 'vi' else 'Want to build your own map\nor play user-created maps?\nClick here!!'),
        ((116, 509, 301, 531),
         'Nhấn vào đây để đăng xuất~~' if lang == 'vi' else 'Click here to log out~~'),
        ((615, 536, 735, 560),
         'Không xem hôm nay' if lang == 'vi' else 'Hide for today'),
    )
    for box, txt in callouts:
        wipe_yellow_brush_box(vis, box)
        draw_true_rgba_text(vis, (box[0] + 4, box[1] + 2, box[2] - 4, box[3] - 2), txt,
                            fill=(18, 20, 26, 255), max_size=11, min_size=8, font_path=FONT_BOLD)
    return encode_c1_from_true_rgba(vis)


def make_ux_lobby_guide(reader: PackReader, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'FxDesktop', 'UX/GuideDlg_Img_BG', 0)
    callouts = (
        ((612, 18, 733, 42), 'Không xem hôm nay' if lang == 'vi' else 'Hide for today'),
        ((200, 66, 491, 133),
         'Hiện kênh hiện tại!!\nMuốn chuyển sang kênh khác trong cùng cụm\nthì nhấn vào đây~!'
         if lang == 'vi' else 'Shows your current channel!!\nClick here to switch to another channel\nin the same group~!'),
        ((88, 167, 395, 233),
         'Hiện cụm kênh hiện tại!!!\nMuốn sang Giải trí, Giao dịch, Siêu cấp...\nthì nhấn vào đây!!!'
         if lang == 'vi' else 'Shows your channel group!!!\nClick here to visit Arcade, Trade,\nRanked, and other channel groups!!!'),
        ((116, 508, 300, 530), 'Nhấn vào đây để đăng xuất~~' if lang == 'vi' else 'Click here to log out~~'),
    )
    for box, txt in callouts:
        wipe_yellow_brush_box(vis, box)
        draw_true_rgba_text(vis, (box[0] + 4, box[1] + 2, box[2] - 4, box[3] - 2), txt,
                            fill=(18, 20, 26, 255), max_size=11, min_size=8, font_path=FONT_BOLD)
    return encode_c1_from_true_rgba(vis)


def make_lobbysquare_guide(reader: PackReader, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'FxDesktop', 'LobbySquare/GuideDlg_Img_BG', 0)
    callouts = (
        ((612, 18, 733, 42), 'Không xem hôm nay' if lang == 'vi' else 'Hide for today'),
        ((0, 42, 151, 66), 'Xem vị trí của bạn' if lang == 'vi' else 'Check your location'),
        ((25, 112, 231, 153),
         'Chế độ 2P có thể đổi nhân vật\nhiển thị ở Quảng trường!'
         if lang == 'vi' else 'In 2P mode, switch which\ncharacter appears in Plaza!'),
        ((8, 521, 167, 545), 'Đóng / mở nhanh tại đây' if lang == 'vi' else 'Toggle UI open / closed'),
    )
    for box, txt in callouts:
        wipe_yellow_brush_box(vis, box)
        draw_true_rgba_text(vis, (box[0] + 4, box[1] + 2, box[2] - 4, box[3] - 2), txt,
                            fill=(18, 20, 26, 255), max_size=11, min_size=8, font_path=FONT_BOLD)
    # 3 beige '클릭!' callouts
    px = vis.load()
    click_lbl = 'Nhấn!' if lang == 'vi' else 'Click!'
    for bx0, by0, bx1, by1 in ((182, 66, 240, 88), (272, 388, 332, 412), (722, 366, 778, 390)):
        for y in range(by0, by1):
            for x in range(bx0, bx1):
                if px[x, y][3] >= 160:
                    px[x, y] = (255, 251, 210, 255)
        draw_true_rgba_text(vis, (bx0 + 2, by0 + 1, bx1 - 2, by1 - 1), click_lbl,
                            fill=(168, 42, 12, 255), max_size=10, min_size=8, font_path=FONT_BLACK)
    return encode_c1_from_true_rgba(vis)


def make_custommap_guide_back(reader: PackReader, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'fx', 'CustomMap/Guide_Back', 0)
    dr = ImageDraw.Draw(vis)
    # 1. Yellow brush-stroke callouts on Stage 23 Map Editor guide
    callouts = (
        ((5, 66, 68, 90), 'Thoát' if lang == 'vi' else 'Exit'),
        ((106, 66, 226, 92), 'Đặt lại' if lang == 'vi' else 'Reset'),
        ((160, 44, 232, 72), 'Hoàn tác' if lang == 'vi' else 'Undo'),
        ((236, 44, 370, 72), 'Làm lại' if lang == 'vi' else 'Redo'),
        ((112, 101, 334, 168),
         'Chơi thử!\nTest bản đồ một mình trước khi\ntải bản đồ lên máy chủ~'
         if lang == 'vi' else 'Test Play!\nTry out your map solo before\nuploading it~'),
        ((430, 87, 618, 154),
         'Chọn vị trí xuất phát\ncủa người chơi khi\nbắt đầu ván đấu!'
         if lang == 'vi' else 'Set player spawn\npositions when the\nmatch begins!'),
        ((62, 180, 293, 246),
         'Chọn mẫu bản đồ!\nDễ dàng tạo map từ mẫu có sẵn~\n+ Nhấn khi muốn đổi cỡ map!'
         if lang == 'vi' else 'Map Templates!\nBuild easily from presets~\n+ Click to resize map!'),
        ((402, 221, 617, 315),
         'Chọn chủ đề!\nThêm nhiều loại khối địa hình\nvào danh sách khối\ncủa bản đồ~'
         if lang == 'vi' else 'Select Themes!\nAdd block sets from\nmultiple map themes\nto your palette~'),
        ((21, 283, 184, 330),
         '<Sao chép vật thể>\nGiữ Ctrl + Chuột trái'
         if lang == 'vi' else '<Copy Object>\nHold Ctrl + Left Click'),
        ((21, 332, 184, 376),
         '<Sao chép toàn bộ sàn>\nGiữ Alt + Chuột trái'
         if lang == 'vi' else '<Copy Floor Tile>\nHold Alt + Left Click'),
        ((214, 305, 284, 331), '+ Chuột trái' if lang == 'vi' else '+ L-Click'),
        ((210, 351, 278, 375), '+ Chuột trái' if lang == 'vi' else '+ L-Click'),
        ((636, 301, 790, 324), 'Chuột trái: Chọn khối' if lang == 'vi' else 'L-Click: Select Block'),
        ((192, 450, 313, 473), 'Di chuyển trên map lớn' if lang == 'vi' else 'Pan Large Map'),
        ((333, 448, 488, 495),
         'Chuột trái: Đặt khối\nChuột phải: Xóa khối'
         if lang == 'vi' else 'L-Click: Place Block\nR-Click: Erase Block'),
        ((460, 503, 601, 546),
         'Đánh dấu sao các khối\nthường dùng nhé~'
         if lang == 'vi' else 'Bookmark your favorite\nblocks for quick access~'),
        ((40, 568, 218, 592), 'Không hiện lại lần sau' if lang == 'vi' else "Don't show again"),
    )
    for box, txt in callouts:
        wipe_yellow_brush_box(vis, box)
        draw_true_rgba_text(vis, (box[0] + 3, box[1] + 1, box[2] - 3, box[3] - 1), txt,
                            fill=(18, 20, 26, 255), max_size=10, min_size=7, font_path=FONT_BOLD)

    # 2. Top-right blue settings mock box & bottom mock buttons
    ui_boxes = (
        ((640, 76, 714, 94), (16, 118, 218, 255), 'Số đội' if lang == 'vi' else 'Teams'),
        ((718, 76, 792, 94), (16, 118, 218, 255), 'Số người' if lang == 'vi' else 'Players'),
        ((640, 95, 696, 114), (8, 72, 148, 255), '8 đội' if lang == 'vi' else '8 Teams'),
        ((718, 95, 774, 114), (8, 72, 148, 255), '1 người' if lang == 'vi' else '1P'),
        ((640, 120, 792, 142), (22, 132, 236, 255), 'Vị trí xuất phát' if lang == 'vi' else 'Spawn Positions'),
        ((640, 160, 792, 184), (22, 132, 236, 255), 'Tùy chỉnh map' if lang == 'vi' else 'Custom Options'),
        ((384, 576, 444, 595), (18, 128, 232, 255), 'Xem khối' if lang == 'vi' else 'Bricks'),
        ((468, 576, 530, 595), (18, 128, 232, 255), 'Tọa độ' if lang == 'vi' else 'Coords'),
        ((554, 576, 618, 595), (18, 128, 232, 255), 'Xem lưới' if lang == 'vi' else 'Grid'),
        ((636, 558, 794, 595), (252, 162, 18, 255), 'LƯU BẢN ĐỒ' if lang == 'vi' else 'SAVE MAP'),
    )
    for (bx0, by0, bx1, by1), bcol, blbl in ui_boxes:
        dr.rounded_rectangle([bx0, by0, bx1, by1], radius=4, fill=bcol)
        fg = (18, 48, 98, 255) if bcol[0] > 220 and bcol[2] > 220 else (255, 255, 255, 255)
        st = None if fg[0] < 50 else (12, 42, 92, 230)
        draw_true_rgba_text(vis, (bx0 + 2, by0 + 1, bx1 - 2, by1 - 1), blbl,
                            fill=fg, stroke_fill=st, stroke_width=1 if st else 0,
                            max_size=14 if (by1 - by0) >= 32 else 9, min_size=7, font_path=FONT_BLACK)
    return encode_c1_from_true_rgba(vis)


# --- D08: TakeCareOf_ExitPopup_*_Cat & TakeCareOf_Widget_*_Cat ---
def make_takecareof_exit_cat(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    orig = im.copy()
    px, opx = im.load(), orig.load()
    # Clean entire inner speech-bubble interior (60..286, 18..182) stopping ONLY at the outer dark-brown border ring!
    for y in range(18, 182):
        # Find leftmost & rightmost opaque speech-bubble border on scanline y
        opaque_xs = [x for x in range(45, im.width) if opx[x, y][3] > 0]
        if len(opaque_xs) < 20:
            continue
        bx_min, bx_max = min(opaque_xs), max(opaque_xs)
        for x in range(max(60, bx_min + 7), bx_max - 6):
            if y >= 72 and x < 145:
                continue
            sx = 120 + ((x - 120) % 12)
            sy = 76 + ((y - 76) % 12)
            sc = opx[sx, sy][:3]
            if sc[0] < 205:
                sc = (242, 242, 242)
            px[x, y] = (*sc, 255)
    date_lbl = '04/04 ~ 04/21'
    hdr_lbl = 'Nuôi mèo!' if lang == 'vi' else 'Foster a Kitten!'
    body_lbl = ('Chơi thêm chút nữa!\nCậu thật sự định\nrời đi sao?'
                if lang == 'vi' else 'Play with me!\nAre you really\nleaving me?')
    draw_centered_rgb(im, (148, 26, 244, 42), date_lbl,
                      fill=(255, 138, 24), stroke_fill=(92, 32, 0), stroke_width=1,
                      max_size=10, min_size=8, font_path=FONT_BLACK)
    draw_grad_text_rgb(im, (72, 42, 256, 76), hdr_lbl,
                       (255, 224, 52), (255, 138, 18), (96, 32, 0),
                       stroke_width=2, max_size=22, min_size=13)
    draw_centered_rgb(im, (148, 88, 268, 162), body_lbl,
                      fill=(72, 28, 16), max_size=12, min_size=9, font_path=FONT_BLACK)
    return im


def make_takecareof_widget_cat(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    is_lobby = 'Lobby' in entry
    bx0, by0, bx1, by1 = (20, 104, 88, 128) if is_lobby else (14, 84, 76, 104)
    # Sample clean pink bowl interior
    px = im.load()
    for y in range(by0, by1):
        p_cols = [px[sx, y][:3] for sx in range(bx0, bx1) if px[sx, y][0] > 210 and px[sx, y][1] < 125 and px[sx, y][2] > 135]
        c = p_cols[len(p_cols) // 2] if p_cols else (238, 68, 152)
        for x in range(bx0 + 4, bx1 - 4):
            if px[x, y][3] > 0:
                px[x, y] = (*c, px[x, y][3])
    lbl = 'NHẬN QUÀ' if lang == 'vi' else 'GIFT'
    draw_centered_rgb(im, (bx0 + 2, by0, bx1 - 2, by1), lbl,
                      fill=(255, 255, 255), stroke_fill=(132, 12, 72), stroke_width=1,
                      max_size=10 if is_lobby else 9, min_size=7, font_path=FONT_BLACK)
    return im


# --- D09: Shop Lucky Basket Family (9 sprites: S_BtLuckyBasket, S_DlgBasketBg00..03, Alsong00..03) ---
def make_s_bt_lucky_basket(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_BtLuckyBasket')[0].copy()
    lbl = 'QUẢ TRỨNG MAY MẮN' if lang == 'vi' else 'WHACK-AN-EGG'
    for i in range(5):
        y0 = i * 32
        fill_hgrad_from_col(im, (8, y0 + 4, 182, y0 + 28), 6)
        fg, st, sw = BLUE_5ROW_STYLES[i]
        draw_centered_rgb(im, (6, y0 + 3, 184, y0 + 29), lbl,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=12, min_size=8, font_path=FONT_BLACK)
    return im


def make_basket_bg(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    is_alsong = entry.startswith('Shop/Alsong_')
    # 1. Main title banner ('알쏭달쏭 쾅쾅' -> 'QUẢ TRỨNG MAY MẮN' / 'WHACK-AN-EGG')
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    if not is_alsong:
        # S_DlgBasketBg00..03 (504x362): banner covers x=86..418, y=26..86
        dr.rounded_rectangle([86, 28, 418, 84], radius=16, fill=(24, 118, 18, 250), outline=(255, 226, 68, 255), width=2)
        im = Image.alpha_composite(im.convert('RGBA'), ov)
        title = 'QUẢ TRỨNG MAY MẮN' if lang == 'vi' else 'WHACK-AN-EGG'
        draw_grad_text_rgb(im, (92, 32, 412, 80), title,
                           (255, 252, 95), (255, 168, 16), (78, 28, 0),
                           stroke_width=2, max_size=22, min_size=12)
        # Wooden '새알꺼내기' button (32..128, 256..284)
        fill_hgrad_from_col(im, (34, 257, 126, 283), 35)
        draw_centered_rgb(im, (34, 256, 126, 284), 'TRỨNG MỚI' if lang == 'vi' else 'NEW EGG',
                          fill=(255, 250, 220), stroke_fill=(98, 42, 0), stroke_width=1,
                          max_size=10, min_size=8, font_path=FONT_BLACK)
        # Bottom probability line (52..452, 290..316)
        ov_f = Image.new('RGBA', im.size, (0, 0, 0, 0))
        ImageDraw.Draw(ov_f).rounded_rectangle([52, 290, 452, 316], radius=5, fill=(18, 72, 12, 245))
        im = Image.alpha_composite(im.convert('RGBA'), ov_f)
        foot = ('Xem tỷ lệ vật phẩm tại Trang chủ > Từ điển > Vật phẩm xác suất.'
                if lang == 'vi' else 'Check item odds on Website > Guide > Probability Items.')
        draw_centered_rgb(im, (56, 291, 448, 315), foot,
                          fill=(235, 255, 215), max_size=9, min_size=7, font_path=FONT_BOLD)
    else:
        # Alsong_S_DlgBasketBgEvent00..03 (504x432): banner x=62..334, y=88..148; starburst x=336..478, y=42..148
        dr.rounded_rectangle([62, 90, 334, 148], radius=14, fill=(32, 98, 22, 250), outline=(255, 226, 68, 255), width=2)
        dr.rounded_rectangle([344, 44, 474, 98], radius=8, fill=(22, 138, 18, 248), outline=(255, 242, 90, 255), width=2)
        dr.rounded_rectangle([350, 100, 476, 144], radius=6, fill=(255, 248, 185, 250), outline=(92, 58, 0, 255), width=1)
        orig_a = im.split()[3]
        merged = Image.alpha_composite(im.convert('RGBA'), ov)
        r, g, b, _ = merged.split()
        a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
        new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
        im = Image.merge('RGBA', (r, g, b, new_a))
        title = 'QUẢ TRỨNG MAY MẮN' if lang == 'vi' else 'WHACK-AN-EGG'
        draw_grad_text_rgb(im, (66, 94, 330, 144), title,
                           (255, 252, 95), (255, 168, 16), (78, 28, 0),
                           stroke_width=2, max_size=18, min_size=10)
        ev_hdr = 'SỰ KIỆN\nĐẶC BIỆT' if lang == 'vi' else 'SPECIAL\nEVENT'
        draw_grad_text_rgb(im, (348, 46, 470, 96), ev_hdr,
                           (255, 252, 110), (255, 178, 24), (24, 68, 0),
                           stroke_width=2, max_size=13, min_size=8)
        ev_sub = 'Đập 2 trứng\nchỉ với 1 búa!' if lang == 'vi' else 'Crack 2 eggs\nwith 1 hammer!'
        draw_centered_rgb(im, (354, 102, 472, 142), ev_sub,
                          fill=(48, 28, 0), max_size=9, min_size=7, font_path=FONT_BLACK)
        # Wooden '새알꺼내기' button (34..126, 330..356)
        fill_hgrad_from_col(im, (34, 331, 126, 355), 35)
        draw_centered_rgb(im, (34, 330, 126, 356), 'TRỨNG MỚI' if lang == 'vi' else 'NEW EGG',
                          fill=(255, 250, 220), stroke_fill=(98, 42, 0), stroke_width=1,
                          max_size=10, min_size=8, font_path=FONT_BLACK)
    return im


# --- D10: Shop/S_DlgMaridNotice & Couple/CC_DlgProposeDay ---
def make_s_dlg_marid_notice(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_DlgMaridNotice')[0].copy()
    # 1. Pink header card (20..136, 24..76) left of 'Shop' tag
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([20, 25, 136, 75], radius=6, fill=(255, 198, 226, 255), outline=(218, 68, 138, 255), width=2)
    orig_a = im.split()[3]
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    hdr = 'MẮT BIẾC\nCAO CẤP' if lang == 'vi' else 'POSH\nEVIE'
    draw_grad_text_rgb(im, (23, 27, 133, 73), hdr,
                       (255, 92, 162), (208, 28, 108), (255, 255, 255),
                       stroke_width=2, max_size=15, min_size=10)
    # 2. Wipe full KR text span x=20..268 (under Marid's chin/collar), while rendering text strictly x <= 208!
    fill_hgrad_from_col(im, (20, 96, 212, 170), 21)
    fill_hgrad_from_col(im, (212, 116, 256, 170), 21)
    fill_hgrad_from_col(im, (256, 152, 268, 170), 21)
    body = ('Vật phẩm riêng của Mắt Biếc.\nCần nâng cấp nhân vật lên\nMắt Biếc Cao Cấp để dùng.\nNâng cấp nhân vật ngay?'
            if lang == 'vi' else
            'Exclusive Posh Evie item.\nUpgrade your character to\nPosh Evie to use this item.\nUpgrade character now?')
    draw_centered_rgb(im, (23, 98, 208, 166), body,
                      fill=(232, 246, 255), stroke_fill=(4, 36, 92), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_CONDENSED, align='left')
    return im


def make_cc_dlg_propose_day(reader: PackReader, lang: str) -> Image.Image:
    # Keep header strictly x <= 240 so Bazzi's gift box & helmet at x >= 246 are 100% untouched!
    title = 'KẾT ĐÔI 1 NGÀY' if lang == 'vi' else 'COUPLE DAY'
    im = reader.load_i16('kr', 'fx', 'Couple/CC_DlgProposeDay')[0].copy()
    fill_hgrad_from_col(im, (16, 14, 240, 54), 235)
    draw_grad_text_rgb(im, (22, 16, 238, 52), title,
                       (255, 255, 255), (225, 248, 255), (0, 82, 168),
                       stroke_width=2, max_size=19, min_size=12, align='left',
                       shadow=(1, 2, (0, 62, 138, 180)))
    return im


# --- D11: FxStage:Game/ResultInfoBar[0..5] (Clean halftone alpha + crisp VÀNG+/TỎI/ĐỒ/NHẠC) ---
def _fill_halftone_alpha(im: Image.Image, box, rgb, phase: int):
    """Restore exact KR 1-px checkerboard halftone alpha without divider/slot smear."""
    x0, y0, x1, y1 = box
    px = im.load()
    on = (rgb[0], rgb[1], rgb[2], 255)
    off = (0, 0, 0, 0)
    for y in range(y0, y1):
        for x in range(x0, x1):
            px[x, y] = on if ((x + y) & 1) == phase else off


def _draw_label_alpha(im: Image.Image, box, text: str, fill, stroke_fill=(8, 28, 48),
                      stroke_width=1, max_size=9, min_size=6, font_path=FONT_CONDENSED, dy=0):
    """Composite crisp opaque text+stroke directly onto RGBA so halftone holes never clip glyphs."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    sw = stroke_width if stroke_fill else 0
    f = fit_font(text, max(4, w - 2), max(4, h - 1), max_size, min_size, font_path, stroke_width=sw)
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    bb = dr.textbbox((0, 0), text, font=f, stroke_width=sw)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    tx = x0 + (w - tw) // 2 - bb[0]
    ty = y0 + (h - th) // 2 - bb[1] + dy
    if stroke_fill and stroke_width > 0:
        dr.text((tx, ty), text, font=f, fill=(*fill[:3], 255),
                stroke_width=stroke_width, stroke_fill=(*stroke_fill[:3], 255))
    else:
        dr.text((tx, ty), text, font=f, fill=(*fill[:3], 255))
    # KR ResultInfoBar has 1-bit alpha (no alpha stream): snap soft edge pixels to 0 or 255
    # and composite RGB against the stroke/base color so glyphs stay crisp.
    ov_px = ov.load()
    base = im.convert('RGBA')
    b_px = base.load()
    sc = (stroke_fill[:3] if stroke_fill else (0, 0, 0))
    for y in range(max(0, y0), min(im.height, y1)):
        for x in range(max(0, x0), min(im.width, x1)):
            r, g, b, a = ov_px[x, y]
            if a >= 96:
                if a < 255:
                    t = a / 255.0
                    r = int(round(r * t + sc[0] * (1.0 - t)))
                    g = int(round(g * t + sc[1] * (1.0 - t)))
                    b = int(round(b * t + sc[2] * (1.0 - t)))
                b_px[x, y] = (r, g, b, 255)
    im.paste(base)


def make_result_info_bar(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxStage', 'Game/ResultInfoBar')]
    cur_lbl = 'VÀNG+' if lang == 'vi' else 'LUCCI+'
    # Sub 0: 356x288 = 16 rows x 18px; halftone (24,24,24) at parity 1.
    # Row 7 is the clover icon row; row 8 is 물개 (Seal).
    im0 = imgs[0]
    row_ko_cols = {
        6: ((82, 122, 'NGƯỜI', 'HUMAN'), (132, 172, 'ZOMBIE', 'ZOMBIE'), (182, 224, 'TỔNG', 'TOTAL')),
        8: ((82, 122, 'NGƯỜI', 'HUMAN'), (132, 172, 'HẢI CẨU', 'SEAL'), (182, 224, 'TỔNG', 'TOTAL')),
        12: ((82, 122, 'NGƯỜI', 'HUMAN'), (128, 176, 'SÂU NHỎ', 'WRIGGLE'), (182, 224, 'TỔNG', 'TOTAL')),
        14: ((82, 122, 'NGƯỜI', 'HUMAN'), (128, 176, 'HỒ LY', 'GUMIHO'), (182, 224, 'TỔNG', 'TOTAL')),
    }
    for r in range(16):
        y0 = r * 18
        if r != 13:  # Row 13 ends with POWER instead of LUCCI+
            _fill_halftone_alpha(im0, (306, y0 + 2, 353, y0 + 16), (24, 24, 24), phase=1)
            _draw_label_alpha(im0, (306, y0 + 2, 353, y0 + 16), cur_lbl,
                              fill=(235, 248, 255), stroke_fill=(8, 28, 48), stroke_width=1,
                              max_size=9, min_size=7, font_path=FONT_CONDENSED)
        if r in row_ko_cols:
            for cx0, cx1, vi_c, en_c in row_ko_cols[r]:
                _fill_halftone_alpha(im0, (cx0, y0 + 2, cx1, y0 + 16), (24, 24, 24), phase=1)
                _draw_label_alpha(im0, (cx0 - 2, y0 + 2, cx1 + 2, y0 + 16), vi_c if lang == 'vi' else en_c,
                                  fill=(195, 255, 120), stroke_fill=(12, 36, 18), stroke_width=1,
                                  max_size=8, min_size=6, font_path=FONT_CONDENSED)
    # Sub 1: 327x23 ('EXP+' | 'VÀNG+'); blue halftone (47,150,228) parity 1; divider at x=163.
    im1 = imgs[1]
    _fill_halftone_alpha(im1, (166, 2, 260, 21), (47, 150, 228), phase=1)
    _draw_label_alpha(im1, (168, 2, 246, 21), cur_lbl,
                      fill=(255, 255, 255), stroke_fill=(8, 34, 68), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_CONDENSED)
    # Sub 2: 165x70 = 2 bars x 35px ('EXP+' | 'VÀNG+'); divider at x=82.
    im2 = imgs[2]
    for f_i, (rgb, phase, stroke_c) in enumerate((
        ((47, 150, 228), 0, (8, 34, 68)),
        ((64, 183, 1), 1, (8, 42, 18)),
    )):
        y0 = f_i * 35
        _fill_halftone_alpha(im2, (86, y0 + 2, 160, y0 + 19), rgb, phase=phase)
        _draw_label_alpha(im2, (86, y0 + 2, 160, y0 + 19), cur_lbl,
                          fill=(255, 255, 255), stroke_fill=stroke_c, stroke_width=1,
                          max_size=10, min_size=7, font_path=FONT_CONDENSED)
    # Sub 3: 155x63 = 3 bars x 21px ('마늘', '아이템', '음표'); blue halftone (41,150,231) parity 0.
    # Black value boxes start at x=33 on rows 0 and 2 (keep intact!).
    im3 = imgs[3]
    s3_specs = (
        (2, 32, 'TỎI', 'GARLIC'),
        (16, 80, 'ĐỒ', 'ITEMS'),
        (2, 32, 'NHẠC', 'NOTES'),
    )
    for r, (lx0, lx1, vi_l, en_l) in enumerate(s3_specs):
        y0 = r * 21
        _fill_halftone_alpha(im3, (lx0, y0 + 1, lx1, y0 + 20), (41, 150, 231), phase=0)
        _draw_label_alpha(im3, (lx0, y0 + 1, lx1, y0 + 20), vi_l if lang == 'vi' else en_l,
                          fill=(255, 255, 255), stroke_fill=(8, 32, 68), stroke_width=1,
                          max_size=10, min_size=6, font_path=FONT_BLACK)
    # Sub 4: 199x84 = 4 bars x 21px ('마늘', '마늘', '음표', '음표'); blue parity 0, green parity 1.
    # Black value boxes start at x=56 on all 4 rows (keep intact!).
    im4 = imgs[4]
    for r in range(4):
        y0 = r * 21
        is_blue = (r % 2 == 0)
        rgb = (47, 150, 228) if is_blue else (64, 183, 1)
        phase = 0 if is_blue else 1
        stroke_c = (8, 32, 68) if is_blue else (8, 42, 18)
        lbl4 = ('TỎI' if r < 2 else 'NHẠC') if lang == 'vi' else ('GARLIC' if r < 2 else 'NOTES')
        _fill_halftone_alpha(im4, (14, y0 + 1, 55, y0 + 20), rgb, phase=phase)
        _draw_label_alpha(im4, (14, y0 + 1, 55, y0 + 20), lbl4,
                          fill=(255, 255, 255), stroke_fill=stroke_c, stroke_width=1,
                          max_size=10, min_size=6, font_path=FONT_BLACK)
    # Sub 5: 355x18; halftone (24,24,24) parity 1.
    im5 = imgs[5]
    _fill_halftone_alpha(im5, (302, 2, 352, 16), (24, 24, 24), phase=1)
    _draw_label_alpha(im5, (302, 2, 352, 16), cur_lbl,
                      fill=(235, 248, 255), stroke_fill=(18, 22, 28), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_CONDENSED)
    return imgs


# --- D12: MagicMarket Help Screens (Dlg_MMHelp_Production, Resolution, Synthesis) ---
def _paint_mm_box(im: Image.Image, box, fill_col, text: str, fg_col=(18, 24, 32),
                  stroke_col=None, max_size=10, align='left', radius=4, bd_col=None):
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle(list(box), radius=radius, fill=fill_col, outline=bd_col, width=1 if bd_col else 0)
    orig_a = im.split()[3]
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im.paste(Image.merge('RGBA', (r, g, b, orig_a)))
    draw_centered_rgb(im, (box[0] + 3, box[1] + 1, box[2] - 3, box[3] - 1), text,
                      fill=fg_col, stroke_fill=stroke_col, stroke_width=1 if stroke_col else 0,
                      max_size=max_size, min_size=6, font_path=FONT_CONDENSED, align=align)


def make_mm_help(reader: PackReader, kind: str, lang: str) -> Image.Image:
    entry = f'MagicMarket/Dlg_MMHelp_{kind}'
    im = reader.load_i16('kr', 'FxContents', entry)[0].copy()
    yel = (232, 245, 58, 248)
    navy = (8, 56, 128, 245)
    mm_title = 'CHỢ MA THUẬT' if lang == 'vi' else 'MAGIC MARKET'
    if kind == 'Production':
        # Embedded miniature headers & micro-labels!
        _paint_mm_box(im, (62, 52, 185, 76), (12, 72, 158, 245), mm_title, (185, 225, 255), max_size=12, align='center')
        _paint_mm_box(im, (176, 212, 232, 224), (14, 78, 162, 245), 'H.Dẫn' if lang == 'vi' else 'Guide', (215, 238, 255), max_size=7, align='center')
        _paint_mm_box(im, (88, 198, 126, 212), (242, 152, 22, 250), 'GHÉP' if lang == 'vi' else 'CRAFT', (255, 255, 255), (92, 32, 0), max_size=7, align='center')
        _paint_mm_box(im, (272, 190, 342, 214), (242, 152, 22, 255), 'CHẾ TẠO' if lang == 'vi' else 'CRAFT', (255, 255, 255), (112, 38, 0), max_size=10, align='center', bd_col=(255, 232, 120, 255))
        _paint_mm_box(im, (356, 190, 412, 214), (16, 68, 148, 255), 'ĐÃ CÓ' if lang == 'vi' else 'OWNED', (145, 205, 255), max_size=9, align='center')
        _paint_mm_box(im, (422, 190, 478, 214), (16, 68, 148, 255), 'THIẾU BỘT' if lang == 'vi' else 'NO POWDER', (165, 195, 235), max_size=8, align='center')
        # Callout 1, 2, 3
        _paint_mm_box(im, (14, 138, 188, 174), yel,
                      '1. Kiểm tra số bột hiện có.\nBột nhận được khi Phân tách đồ.'
                      if lang == 'vi' else '1. Check your powder count.\nObtain powder via Disassemble.', max_size=9)
        _paint_mm_box(im, (208, 28, 488, 82), yel,
                      '2. Chế tạo vật phẩm tại Chợ Ma Thuật!\nChỉ chế tạo được khi nút [Chế tạo] sáng.\nKhông thể chế tạo đồ đã có hoặc thiếu bột.'
                      if lang == 'vi' else '2. Craft items in the Magic Market!\nItems with an active [Craft] button can be made.\nOwned items or low powder cannot be crafted.', max_size=9)
        _paint_mm_box(im, (218, 240, 444, 282), yel,
                      'Rê chuột lên vật phẩm muốn chế tạo\nđể xem lượng bột cần dùng.'
                      if lang == 'vi' else 'Hover over an item you want to craft\nto check the required powder.', max_size=9)
    elif kind == 'Resolution':
        # Embedded miniature headers & buttons (exact measured lime/button coords!)
        _paint_mm_box(im, (186, 114, 276, 138), (12, 68, 148, 250), mm_title, (165, 215, 255), max_size=10, align='center')
        _paint_mm_box(im, (286, 298, 372, 326), (242, 152, 22, 255), 'PHÂN TÁCH' if lang == 'vi' else 'DISMANTLE', (255, 255, 255), (112, 38, 0), max_size=9, align='center')
        _paint_mm_box(im, (400, 304, 460, 324), (245, 172, 24, 255), 'MUA VÉ' if lang == 'vi' else 'BUY', (255, 255, 255), (112, 38, 0), max_size=7, align='center')
        _paint_mm_box(im, (110, 344, 260, 395), (248, 162, 18, 255), 'PHÂN TÁCH' if lang == 'vi' else 'DISASSEMBLE', (255, 255, 255), (118, 42, 0), max_size=15, align='center', bd_col=(255, 238, 140, 255))
        _paint_mm_box(im, (398, 362, 488, 396), (248, 176, 22, 255), 'MUA NGAY' if lang == 'vi' else 'BUY NOW', (255, 255, 255), (118, 42, 0), max_size=11, align='center')
        _paint_mm_box(im, (38, 84, 276, 108), yel,
                      '1. Đồ trong kho được tự động sắp xếp.' if lang == 'vi' else '1. Inventory items are auto-sorted.', max_size=9)
        _paint_mm_box(im, (280, 100, 522, 146), yel,
                      'Dễ dàng tìm đồ muốn phân tách.\nMẹo: Có thể lọc tìm theo từng tab!'
                      if lang == 'vi' else 'Quickly find items to disassemble.\nTip: Filter items by category tab!', max_size=9)
        _paint_mm_box(im, (32, 156, 192, 206), navy,
                      '1 Sao: Vật phẩm Game\n2 Sao: Vật phẩm Trang trí\n3 Sao: Vật phẩm Hiếm'
                      if lang == 'vi' else '1 Star: Game Items\n2 Stars: Decor Items\n3 Stars: Rare Items', (225, 245, 255), max_size=8)
        _paint_mm_box(im, (32, 222, 244, 268), yel,
                      '2. Tích chọn vật phẩm muốn phân tách\nđể đưa vào ô bên phải.'
                      if lang == 'vi' else '2. Select items to disassemble and\nplace them into the slots.', max_size=9)
        _paint_mm_box(im, (22, 398, 262, 456), navy,
                      '3. Nhấn [PHÂN TÁCH] để thực hiện.\n※ Vật phẩm dùng phân tách sẽ biến mất!'
                      if lang == 'vi' else '3. Click [DISASSEMBLE] to proceed.\n※ Disassembled items are consumed!', (255, 235, 215), max_size=9)
        _paint_mm_box(im, (268, 404, 522, 456), yel,
                      'Cần có Vé Phân Tách để thực hiện.\nNhấn [MUA NGAY] để mua vé.'
                      if lang == 'vi' else 'Requires a Disassemble Ticket.\nClick [BUY NOW] to purchase tickets.', max_size=9)
    else:  # Synthesis
        _paint_mm_box(im, (148, 52, 236, 80), (12, 68, 148, 250), mm_title, (165, 215, 255), max_size=10, align='center')
        _paint_mm_box(im, (238, 76, 360, 94), (14, 78, 165, 250), 'Bỏ chọn / Ẩn hết' if lang == 'vi' else 'Clear / Hide All', (215, 238, 255), max_size=7, align='center')
        _paint_mm_box(im, (82, 238, 232, 286), (248, 162, 18, 255), 'TỔNG HỢP' if lang == 'vi' else 'SYNTHESIZE', (255, 255, 255), (118, 42, 0), max_size=15, align='center', bd_col=(255, 238, 140, 255))
        _paint_mm_box(im, (366, 266, 444, 298), (248, 176, 22, 255), 'MUA NGAY' if lang == 'vi' else 'BUY NOW', (255, 255, 255), (118, 42, 0), max_size=10, align='center')
        _paint_mm_box(im, (16, 6, 266, 32), yel,
                      '1. Đồ có hạn & bột được tự động xếp.' if lang == 'vi' else '1. Timed items & powder auto-sort.', max_size=9)
        _paint_mm_box(im, (268, 6, 492, 52), yel,
                      'Dễ dàng tìm vật phẩm muốn tổng hợp.\nMẹo: Có thể lọc tìm theo tab!'
                      if lang == 'vi' else 'Easily find items to synthesize.\nTip: Filter items by category tab!', max_size=8)
        _paint_mm_box(im, (4, 90, 216, 152), yel,
                      '2. Tích chọn vật phẩm chính và\nnguyên liệu (đồ có hạn/bột) theo thứ tự.'
                      if lang == 'vi' else '2. Check target item & materials\n(timed items / powder) in order.', max_size=8)
        _paint_mm_box(im, (220, 90, 456, 152), yel,
                      '3. Thuốc Bảo Vệ: Giữ vật phẩm không\nbị mất nếu tổng hợp thất bại!'
                      if lang == 'vi' else '3. Protection Potion: Keeps your item\nsafe even if synthesis fails!', max_size=8)
        _paint_mm_box(im, (176, 172, 498, 222), yel,
                      '4. Thuốc Tăng Tỷ Lệ: Tăng cơ hội thành công!\n(Thất bại có thể mất 1 nguyên liệu theo tỷ lệ.)'
                      if lang == 'vi' else '4. Boost Potion: Raises success rate!\n(Failure may consume 1 material item.)', max_size=8)
        _paint_mm_box(im, (6, 288, 224, 316), yel,
                      '5. Nhấn [TỔNG HỢP] để bắt đầu.' if lang == 'vi' else '5. Click [SYNTHESIZE] to combine.', max_size=8)
        _paint_mm_box(im, (234, 300, 486, 356), yel,
                      'Cần có Vé Tổng Hợp để thực hiện.\nNhấn [MUA NGAY] để mua vé.'
                      if lang == 'vi' else 'Requires a Synthesis Ticket.\nClick [BUY NOW] to purchase tickets.', max_size=8)
        _paint_mm_box(im, (12, 356, 488, 392), navy,
                      '※ Lưu ý: 1. Kết quả trên 1000 ngày sẽ thành Vĩnh viễn.\n2. Các nguyên liệu còn lại ngoài vật phẩm nhận được sẽ biến mất.'
                      if lang == 'vi' else
                      '※ Note: 1. Result durations over 1000 days become Permanent.\n2. Remaining material items are consumed upon synthesis.',
                      (225, 240, 255), max_size=8)
    return im


# --- D13: EmoTE:IDDeco/Shop_IDDeco_C0228..C0442 (12 sprites in BOTH VI & EN!) ---
IDDECO_BADGE_MAP = {
    'C0228': ('XUÂN', 'SPR', (232, 92, 24), (112, 28, 0)),
    'C0229': ('XUÂN', 'SPR', (48, 128, 232), (12, 42, 108)),
    'C0230': ('XUÂN', 'SPR', (188, 68, 224), (72, 14, 108)),
    'C0232': ('XUÂN', 'SPR', (232, 92, 24), (112, 28, 0)),
    'C0234': ('HẠ', 'SUM', (168, 72, 228), (62, 16, 98)),
    'C0236': ('THU', 'AUT', (228, 86, 24), (108, 24, 0)),
    'C0238': ('THU', 'AUT', (178, 68, 224), (68, 14, 102)),
    'C0240': ('ĐÔNG', 'WIN', (228, 86, 24), (108, 24, 0)),
    'C0241': ('ĐÔNG', 'WIN', (36, 128, 228), (10, 42, 108)),
    'C0242': ('ĐÔNG', 'WIN', (178, 68, 224), (68, 14, 102)),
    'C0400': ('SAO', 'STAR', (196, 62, 228), (76, 12, 108)),
    'C0442': ('XUÂN', 'SPR', (196, 62, 228), (76, 12, 108)),
}


def make_shop_iddeco(reader: PackReader, code: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'EmoTE', f'IDDeco/Shop_IDDeco_{code}')[0].copy()
    vi_t, en_t, bg_c, bd_c = IDDECO_BADGE_MAP[code]
    lbl = vi_t if lang == 'vi' else en_t
    n_cards = im.height // 101
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    for i in range(n_cards):
        y0 = i * 101
        dr.rounded_rectangle([80, y0 + 42, 97, y0 + 58], radius=4, fill=(*bg_c, 255), outline=(255, 242, 195, 255), width=1)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    for i in range(n_cards):
        y0 = i * 101
        draw_centered_rgb(im, (80, y0 + 42, 97, y0 + 58), lbl,
                          fill=(255, 255, 255), stroke_fill=bd_c, stroke_width=1,
                          max_size=7, min_size=6, font_path=FONT_CONDENSED)
    return im


# ==============================================================================
# GROUP E — All 95 Unlocalized Korean/Chinese Sprite Groups (100% Clean KR Base)
# ==============================================================================
def make_global_event_bar(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    rects = reader.frame_rects('FxDesktop', entry, 0) or [(0, 0, im.width, im.height)]
    is_bingo = 'BingGo' in entry
    for i, (x0, y0, x1, y1) in enumerate(rects):
        # Sample clean background column at right/left edge (x=4)
        fill_hgrad_from_col(im, (4, y0 + 3, x1 - 4, y1 - 3), 3)
        s = im.getpixel((5, y0 + 8))[:3]
        is_dis = (i == 2 and len(rects) >= 5 and sum(s) < 320)
        if is_dis:
            draw_centered_rgb(im, (4, y0 + 2, x1 - 4, y1 - 2), text,
                              fill=(135, 178, 218), stroke_fill=(18, 48, 92), stroke_width=1,
                              max_size=11, min_size=7, font_path=FONT_CONDENSED)
        elif is_bingo:
            draw_grad_text_rgb(im, (4, y0 + 2, x1 - 4, y1 - 2), text,
                               (255, 248, 120), (255, 152, 198), (38, 16, 88),
                               stroke_width=2, max_size=11, min_size=8, font_path=FONT_CONDENSED)
        else:
            draw_grad_text_rgb(im, (4, y0 + 2, x1 - 4, y1 - 2), text,
                               (255, 255, 255), (155, 238, 255), (8, 48, 112),
                               stroke_width=2, max_size=11, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_glob_100won_tip(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    # Keep rounded yellow border & bottom pointer (y >= 22) untouched!
    fill_hgrad_from_col(im, (6, 4, im.width - 6, 21), 5)
    draw_centered_rgb(im, (4, 3, im.width - 4, 21), text,
                      fill=(152, 24, 0), stroke_fill=(255, 252, 190), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_BLACK)
    return im


def make_oneclick_recommend_tip(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'OneClick/OneClick_ToolTop_Recommend_GameMode')[0].copy()
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([22, 41, 58, 56], radius=5, fill=(108, 32, 148, 255), outline=(255, 238, 95, 255), width=1)
    orig_a = im.split()[3]
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    draw_centered_rgb(im, (23, 41, 57, 56), 'GỢI Ý' if lang == 'vi' else 'HOT',
                      fill=(255, 246, 85), stroke_fill=(52, 8, 72), stroke_width=1,
                      max_size=8, min_size=6, font_path=FONT_CONDENSED)
    return im


def make_fullmoon_popup(reader: PackReader, entry: str, text: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'FxDesktop', entry, 0)
    is_p1 = entry.endswith('popup1')
    box = (12, 6, 113, 25) if is_p1 else (16, 6, 181, 24)
    # Sample clean warm brown-red header at (14, 12)
    c = vis.getpixel((14, 12))
    dr = ImageDraw.Draw(vis)
    dr.rectangle(list(box), fill=c)
    draw_true_rgba_text(vis, box, text,
                        fill=(255, 238, 128, 255), stroke_fill=(78, 18, 0, 255),
                        stroke_width=2 if is_p1 else 1, max_size=12 if is_p1 else 10,
                        min_size=8, font_path=FONT_BLACK)
    return encode_c1_from_true_rgba(vis)


def make_small_pill_tag(size, text: str, bg_col, bd_col, fg_col=(255, 255, 255), max_size=9) -> Image.Image:
    w, h = size
    im = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    dr.rounded_rectangle([0, 0, w - 1, h - 1], radius=3, fill=(*bg_col, 255), outline=(*bd_col, 255), width=1)
    draw_centered_rgb(im, (1, 0, w - 1, h), text,
                      fill=fg_col, stroke_fill=(12, 24, 48), stroke_width=1 if h >= 14 else 0,
                      max_size=max_size, min_size=6, font_path=FONT_CONDENSED)
    return im


def make_partnership_tooltip(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    arrow = '▼' if entry.endswith('01') else '▲'
    lbl = f'Xem hoạt động {arrow}' if lang == 'vi' else f'Activity Log {arrow}'
    rects = reader.frame_rects('FxDesktop', entry, 0) or [(0, i * 28, im.width, (i + 1) * 28) for i in range(4)]
    for i, (x0, y0, x1, y1) in enumerate(rects):
        fill_hgrad_from_col(im, (40, y0 + 3, x1 - 40, y1 - 3), 25)
        fg = (195, 232, 255) if i == 2 else (255, 255, 255)
        draw_centered_rgb(im, (40, y0 + 2, x1 - 40, y1 - 2), lbl,
                          fill=fg, stroke_fill=(6, 52, 118), stroke_width=1,
                          max_size=11, min_size=8, font_path=FONT_DEJAVU)
    return im


def make_money_type_lucci(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'MyInfo/MoneyType_Lucci')[0]
    w, h = im.size  # 38x12
    out = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    lbl = 'VÀNG' if lang == 'vi' else 'LUCCI'
    dr = ImageDraw.Draw(out)
    f = fit_font(lbl, w - 2, h, max_size=10, min_size=7, font_path=FONT_BLACK, stroke_width=1)
    bb = dr.textbbox((0, 0), lbl, font=f, stroke_width=1)
    tx = (w - (bb[2] - bb[0])) // 2 - bb[0]
    ty = (h - (bb[3] - bb[1])) // 2 - bb[1]
    dr.text((tx, ty), lbl, font=f, fill=(255, 255, 255, 255), stroke_width=1, stroke_fill=(24, 118, 28, 255))
    return out


def make_mm_status_pill(reader: PackReader, entry: str, text: str, fg_col) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', entry)[0].copy()
    fill_hgrad_from_col(im, (6, 4, im.width - 6, im.height - 4), 5)
    draw_centered_rgb(im, (4, 2, im.width - 4, im.height - 2), text,
                      fill=fg_col, stroke_fill=(6, 22, 68), stroke_width=1,
                      max_size=10, min_size=7, font_path=FONT_BOLD)
    return im


def make_item_collection_bt02(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'ItemCollection/BT02')[0].copy()
    # Preserve gem facets: draw clean translucent blue plaque over center '완료' (11, 25, 50, 47)
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([10, 26, 51, 47], radius=5, fill=(28, 118, 228, 232), outline=(175, 232, 255, 240), width=1)
    orig_a = im.split()[3]
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    draw_centered_rgb(im, (10, 26, 51, 47), 'XONG' if lang == 'vi' else 'DONE',
                      fill=(255, 255, 255), stroke_fill=(8, 46, 112), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


def make_item_collection_popup01(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'ItemCollection/popup01')[0].copy()
    fill_hgrad_from_col(im, (16, 14, 230, 52), 260)
    title = 'THƯỞNG SƯU TẬP' if lang == 'vi' else 'COLLECTION REWARD'
    draw_grad_text_rgb(im, (22, 16, 285, 50), title,
                       (255, 255, 255), (255, 242, 195), (142, 58, 0),
                       stroke_width=2, max_size=18, min_size=12, align='left')
    return im


def make_uxmatching_game_ing(reader: PackReader, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'FxContents', 'UXMatching/Game_Ing', 0)
    w, h = vis.size  # 133x63 = 3x21 rows
    vis = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    base = 'Đang đấu Siêu cấp' if lang == 'vi' else 'Match in progress'
    for i, dots in enumerate(('.', '..', '...')):
        y0 = i * 21
        draw_true_rgba_text(vis, (2, y0 + 1, w - 2, y0 + 20), f'{base}{dots}',
                            fill=(235, 250, 255, 255), stroke_fill=(8, 38, 86, 245),
                            stroke_width=2, max_size=11, min_size=8, font_path=FONT_BLACK, align='left')
    return encode_c1_from_true_rgba(vis)


def make_uxmatching_matching(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'UXMatching/Maching_Matching')[0]
    w, h = im.size  # 540x24 = 4x135 cols
    cw = w // 4
    out = Image.new('RGBA', (w, h), (0, 0, 0, 0))
    dr = ImageDraw.Draw(out)
    base = 'Đang ghép trận' if lang == 'vi' else 'Matchmaking'
    for i, dots in enumerate(('.', '..', '...', '....')):
        x0 = i * cw
        txt = f'{base}{dots}'
        f = fit_font(txt, cw - 6, h - 4, max_size=12, min_size=8, font_path=FONT_BLACK, stroke_width=2)
        bb = dr.textbbox((0, 0), txt, font=f, stroke_width=2)
        tx = x0 + (cw - (bb[2] - bb[0])) // 2 - bb[0]
        ty = (h - (bb[3] - bb[1])) // 2 - bb[1]
        dr.text((tx, ty), txt, font=f, fill=(225, 252, 255, 255), stroke_width=2, stroke_fill=(6, 52, 98, 255))
    return out


def make_horiz_mode_card(reader: PackReader, pack: str, entry: str, label: str, n_cols0: int,
                         sel_stroke=(132, 24, 118)):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', pack, entry)]
    im0 = imgs[0]
    cw = im0.width // n_cols0
    for idx in range(n_cols0):
        x0, x1 = idx * cw, (idx + 1) * cw
        fill_hgrad_from_col(im0, (x0 + 10, 9, x1 - 10, 41), x0 + 9)
        is_dis = (idx == 2)
        fg = (145, 200, 238) if is_dis else (255, 255, 255)
        st = (35, 110, 170) if is_dis else (10, 68, 145)
        draw_centered_rgb(im0, (x0 + 7, 9, x1 - 7, 40), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_dis else 1,
                          max_size=12, min_size=7, font_path=FONT_CONDENSED)
    for si in range(1, len(imgs)):
        ims = imgs[si]
        if ims is None:
            continue
        if entry == 'Lobby/SuperF2_bt' and si == 1:
            # SuperF2_bt[1] has comic logo across top of portrait -> draw sleek orange header plaque
            ov = Image.new('RGBA', ims.size, (0, 0, 0, 0))
            ImageDraw.Draw(ov).rounded_rectangle([10, 10, ims.width - 10, 43], radius=5, fill=(238, 108, 12, 248), outline=(255, 232, 95, 255), width=1)
            orig_a = ims.split()[3]
            m = Image.alpha_composite(ims.convert('RGBA'), ov)
            r, g, b, _ = m.split()
            ims = Image.merge('RGBA', (r, g, b, orig_a))
            imgs[si] = ims
        else:
            fill_hgrad_from_col(ims, (10, 9, ims.width - 10, 44), 9)
        draw_centered_rgb(ims, (7, 9, ims.width - 7, 43), label,
                          fill=(255, 255, 255), stroke_fill=sel_stroke, stroke_width=2,
                          max_size=13, min_size=8, font_path=FONT_CONDENSED)
    return imgs


def make_weekly_ladder_btn(reader: PackReader, entry: str, lang: str, is_weekly_label: bool = False) -> Image.Image:
    """Rebuild red chevron WeeklyLadder buttons from NB3 cleanplate + KOR-matched typography (VI & EN)."""
    im = reader.load_i16('kr', 'FxContents', entry)[0].convert('RGBA').copy()
    clean_path = LADDER_CLEANPLATE_DIR / 'WeeklyLadder_red_f0.png'
    clean_f0 = Image.open(clean_path).convert('RGBA') if clean_path.is_file() else None
    kr_row0 = im.crop((0, 0, im.width, 48))
    n = im.height // 48
    if is_weekly_label:
        lbl = 'SIÊU CẤP\nTUẦN' if lang == 'vi' else 'WEEKLY\nLADDER'
        max_sz = 9
    else:
        lbl = 'SIÊU\nCẤP' if lang == 'vi' else 'LADDER\nMATCH'
        max_sz = 10
    is_5row = (n == 5)
    for i in range(n):
        y0 = i * 48
        if clean_f0 is not None:
            rr, rg, rb = _apply_nb3_button_row(im, y0, 48, clean_f0, kr_row0, 5, [(7, 12, 13, 36), (53, 12, 59, 36)])
            is_dim = (rr < 0.88) or (is_5row and i in (1, 2))
        else:
            fill_hgrad_from_col(im, (14, y0 + 6, 52, y0 + 42), 13)
            s = im.getpixel((15, y0 + 20))[:3]
            is_dim = (s[0] < 150) or (is_5row and i in (1, 2))
        if is_dim:
            draw_centered_rgb(im, (6, y0 + 6, 60, y0 + 42), lbl,
                              fill=(188, 122, 122) if i == 2 else (178, 96, 86),
                              stroke_fill=(72, 12, 12), stroke_width=1,
                              max_size=max_sz, min_size=7, font_path=FONT_BLACK)
        else:
            draw_centered_rgb(im, (6, y0 + 6, 60, y0 + 42), lbl,
                              fill=(255, 250, 248), stroke_fill=(116, 8, 8), stroke_width=1,
                              max_size=max_sz, min_size=7, font_path=FONT_BLACK,
                              shadow=(0, 1, (76, 4, 4, 210)))
    return im


def make_weekly_ladder_bg(reader: PackReader, entry: str, lang: str) -> Image.Image:
    """Rebuild 'MP_BackLadderSn2' / 'MP_BackCASnKorea_2P' from NB3 cleanplate + KOR-matched typography (VI & EN)."""
    im = reader.load_i16('kr', 'FxContents', entry)[0].convert('RGBA').copy()
    is_2p = entry.endswith('2P')
    clean_name = 'MP_BackCASnKorea_2P.png' if is_2p else 'MP_BackLadderSn2.png'
    clean_path = LADDER_CLEANPLATE_DIR / clean_name
    if clean_path.is_file():
        plate = Image.open(clean_path).convert('RGBA')
        im.paste(plate, (2, 1) if is_2p else (2, 2))
    # Draw crisp 2-line KOR-style title strictly clear of Bazzi (Sn2 Bazzi_left=181, 2P Bazzi_left=200)
    # Render each line in its own box so Vietnamese diacritics on line 2 never touch line 1.
    line1, line2 = ('MÙA GIẢI', 'SIÊU CẤP') if lang == 'vi' else ('LADDER', 'SEASON')
    rx = 174 if is_2p else 166
    y_top = 15 if is_2p else 18
    draw_grad_text_rgb(im, (12, y_top, rx, y_top + 24), line1,
                       top_col=(255, 255, 255), bot_col=(176, 236, 255), stroke_col=(36, 8, 108),
                       stroke_width=2, max_size=18, min_size=12, font_path=FONT_BLACK,
                       shadow=(1, 2, (18, 4, 62, 230)))
    draw_grad_text_rgb(im, (12, y_top + 27, rx, y_top + 53), line2,
                       top_col=(255, 255, 255), bot_col=(176, 236, 255), stroke_col=(36, 8, 108),
                       stroke_width=2, max_size=18, min_size=12, font_path=FONT_BLACK,
                       shadow=(1, 2, (18, 4, 62, 230)))
    if is_2p:
        # Erase KR '2P不可查询信息。' with the exact uniform dark-blue oval bubble interior (0, 76, 156),
        # keeping the oval edge & purple cat ears at x>=203, y>=260 100% untouched!
        bub_col = im.getpixel((120, 215))[:3]
        fill_solid_keep_alpha(im, (42, 230, 202, 260), bub_col)
        msg = 'Chế độ 2P không\nxem được thông tin.' if lang == 'vi' else "Player info isn't\navailable in 2P."
        draw_centered_rgb(im, (36, 216, 198, 264), msg,
                          fill=(238, 250, 255), stroke_fill=(6, 42, 108), stroke_width=1,
                          max_size=12, min_size=9, font_path=FONT_BOLD)
    return im


def make_channel_popup_btn(reader: PackReader, entry: str, label: str):
    """Rebuild 2-frame channel group popup button (e.g. Bt_PopUp02/06) cleanly from KR (VI & EN synced)."""
    frames = [im.convert('RGBA').copy() for im in reader.load_i16('kr', 'FxDesktop', entry)]
    # Frame 0: 119x129 (3 rows x 43px: active cyan, normal blue, pressed blue)
    f0 = frames[0]
    for i in range(3):
        y0 = i * 43
        fill_hgrad_from_col(f0, (12, y0 + 8, 107, y0 + 35), 10)
        if i == 0:
            draw_grad_text_rgb(f0, (8, y0 + 7, 111, y0 + 36), label,
                               top_col=(255, 255, 255), bot_col=(220, 248, 255), stroke_col=(10, 52, 142),
                               stroke_width=2, max_size=14, min_size=10, font_path=FONT_BLACK)
        else:
            draw_centered_rgb(f0, (8, y0 + 7, 111, y0 + 36), label,
                              fill=(14, 58, 148), stroke_fill=(102, 182, 255), stroke_width=1,
                              max_size=14, min_size=10, font_path=FONT_BLACK)
    # Frame 1: 125x49 (yellow-framed highlight state)
    f1 = frames[1]
    fill_hgrad_from_col(f1, (14, 10, 111, 39), 12)
    draw_grad_text_rgb(f1, (10, 9, 115, 40), label,
                       top_col=(255, 255, 255), bot_col=(220, 248, 255), stroke_col=(10, 52, 142),
                       stroke_width=2, max_size=14, min_size=10, font_path=FONT_BLACK)
    return frames


def make_move_ladder_btn(reader: PackReader, lang: str) -> Image.Image:
    """Rebuild 6-row orange chevron 'UXMatching/RoomUI_Bt_MoveLadder' from NB3 cleanplate (VI & EN synced)."""
    im = reader.load_i16('kr', 'FxContents', 'UXMatching/RoomUI_Bt_MoveLadder')[0].convert('RGBA').copy()
    clean_path = LADDER_CLEANPLATE_DIR / 'RoomUI_Bt_MoveLadder_f0.png'
    clean_f0 = Image.open(clean_path).convert('RGBA') if clean_path.is_file() else None
    kr_row0 = im.crop((0, 0, im.width, 48))
    lbl = 'SIÊU CẤP' if lang == 'vi' else 'LADDER'
    n = im.height // 48
    for i in range(n):
        y0 = i * 48
        if clean_f0 is not None:
            rr, _, _ = _apply_nb3_button_row(im, y0, 48, clean_f0, kr_row0, 5, [(10, 12, 24, 36), (116, 12, 130, 36)])
            is_dim = (rr < 0.85)
        else:
            fill_hgrad_from_col(im, (36, y0 + 8, 104, y0 + 39), 34)
            is_dim = (im.getpixel((35, y0 + 22))[0] < 190)
        if is_dim:
            draw_centered_rgb(im, (22, y0 + 8, 118, y0 + 39), lbl,
                              fill=(232, 206, 178), stroke_fill=(112, 48, 10), stroke_width=2,
                              max_size=15, min_size=10, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (22, y0 + 8, 118, y0 + 39), lbl,
                               top_col=(255, 255, 255), bot_col=(255, 236, 148), stroke_col=(136, 42, 0),
                               stroke_width=2, max_size=15, min_size=10, font_path=FONT_BLACK,
                               shadow=(0, 1, (108, 30, 0, 210)))
    return im


def make_custommap_ladder_btn(reader: PackReader, lang: str) -> Image.Image:
    """Rebuild 6-row purple chevron 'fx/CustomMap/Btn_ladder' from NB3 cleanplate (VI & EN synced)."""
    im = reader.load_i16('kr', 'fx', 'CustomMap/Btn_ladder')[0].convert('RGBA').copy()
    clean_path = LADDER_CLEANPLATE_DIR / 'Btn_ladder_f0.png'
    clean_f0 = Image.open(clean_path).convert('RGBA') if clean_path.is_file() else None
    kr_row0 = im.crop((0, 0, im.width, 50))
    lbl = 'VUA SIÊU CẤP' if lang == 'vi' else 'LADDER CHAMP'
    n = im.height // 50
    for i in range(n):
        y0 = i * 50
        if clean_f0 is not None:
            _apply_nb3_button_row(im, y0, 50, clean_f0, kr_row0, 5, [(10, 14, 18, 36), (108, 14, 116, 36)])
        else:
            fill_hgrad_from_col(im, (14, y0 + 8, 112, y0 + 42), 12)
        if i == 1:
            # Row 1 in KR: darker royal blue-violet hover/unselected label
            draw_centered_rgb(im, (12, y0 + 8, 114, y0 + 42), lbl,
                              fill=(166, 178, 255), stroke_fill=(32, 16, 128), stroke_width=2,
                              max_size=14, min_size=9, font_path=FONT_BLACK)
        elif i == 2:
            # Row 2 in KR: muted disabled gray-violet
            draw_centered_rgb(im, (12, y0 + 8, 114, y0 + 42), lbl,
                              fill=(176, 168, 206), stroke_fill=(68, 52, 108), stroke_width=2,
                              max_size=14, min_size=9, font_path=FONT_BLACK)
        else:
            draw_grad_text_rgb(im, (12, y0 + 8, 114, y0 + 42), lbl,
                               top_col=(255, 255, 255), bot_col=(236, 214, 255), stroke_col=(58, 12, 138),
                               stroke_width=2, max_size=14, min_size=9, font_path=FONT_BLACK,
                               shadow=(0, 1, (42, 6, 102, 210)))
    return im


def make_ladder_result_bg(reader: PackReader, lang: str) -> Image.Image:
    """Rebuild 2-row brown reward header 'FxStage/Game/LadderResultBg01' cleanly from KR (VI & EN synced)."""
    orig = reader.load_i16('kr', 'FxStage', 'Game/LadderResultBg01')[0].convert('RGBA').copy()
    star = orig.crop((198, 4, 211, 17))
    im = orig.copy()
    lbl = 'VUA SIÊU CẤP! QUÀ THƯỞNG' if lang == 'vi' else 'LADDER CHAMP! BONUS GIFT'
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    f = fit_font(lbl, 220, 16, max_size=11, min_size=9, font_path=FONT_BLACK, stroke_width=1)
    bb = probe.textbbox((0, 0), lbl, font=f, stroke_width=1)
    tw = bb[2] - bb[0]
    cx = im.width // 2
    for y0 in (0, 148):
        fill_hgrad_from_col(im, (130, y0 + 2, 402, y0 + 21), 120)
        draw_centered_rgb(im, (cx - tw // 2 - 4, y0 + 2, cx + tw // 2 + 4, y0 + 20), lbl,
                          fill=(255, 232, 104), stroke_fill=(72, 34, 6), stroke_width=1,
                          max_size=11, min_size=9, font_path=FONT_BLACK)
        im.paste(star, (cx - tw // 2 - 19, y0 + 4), star)
        im.paste(star, (cx + tw // 2 + 6, y0 + 4), star)
    return im


def make_hc_complete(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxHiddenCatch', 'HiddenCatch/HC_Complete')[0].copy()
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.ellipse([198, 142, 354, 288], fill=(12, 88, 196, 252), outline=(95, 215, 255, 255), width=3)
    im = Image.alpha_composite(im.convert('RGBA'), ov)
    lbl = 'HOÀN THÀNH\n100 MÀN!\nCHÚC MỪNG!!' if lang == 'vi' else '100 STAGES\nCLEARED!\nCONGRATS!!'
    draw_grad_text_rgb(im, (208, 162, 344, 268), lbl,
                       (255, 252, 95), (255, 178, 18), (68, 18, 0),
                       stroke_width=2, max_size=16, min_size=10)
    return im


def make_hc_mode_icon01(reader: PackReader, lang: str):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxHiddenCatch', 'HiddenCatch/HC_mode_Icon_01')]
    im0 = imgs[0]
    fill_hgrad_from_col(im0, (10, 44, 55, 63), 9)
    draw_centered_rgb(im0, (10, 45, 55, 62), 'GIẢI TRÍ' if lang == 'vi' else 'ARCADE',
                      fill=(255, 255, 255), stroke_fill=(8, 32, 88), stroke_width=1,
                      max_size=9, min_size=6, font_path=FONT_CONDENSED)
    return imgs


def make_hc_mode_plate(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxHiddenCatch', entry)[0].copy()
    fill_hgrad_from_col(im, (4, 3, im.width - 4, im.height - 3), 3)
    draw_grad_text_rgb(im, (3, 2, im.width - 3, im.height - 2), text,
                       (255, 255, 255), (185, 232, 255), (6, 36, 96),
                       stroke_width=2, max_size=13, min_size=8, font_path=FONT_CONDENSED)
    return im


def make_bonus_enemy(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxMap', 'Bonus/Enemy')[0].copy()
    fill_hgrad_from_col(im, (6, 5, 92, 29), 5)
    draw_centered_rgb(im, (5, 4, 93, 30), 'ĐỘI BẠN' if lang == 'vi' else 'ENEMY',
                      fill=(255, 255, 255), stroke_fill=(8, 52, 118), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


def make_bonus_prepare(reader: PackReader, lang: str):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxMap', 'Bonus/Prepare')]
    im0 = imgs[0]
    fill_hgrad_from_col(im0, (4, 2, 130, 18), 135)
    draw_left_rgb(im0, 6, 3, 'MÀN THƯỞNG' if lang == 'vi' else 'BONUS STAGE',
                  fill=(185, 238, 255), size=10, font_path=FONT_BLACK, stroke_fill=(6, 38, 92), stroke_width=1)
    return imgs


def make_sf_full_power(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxMap', 'Prepare/SF_CharacterFullPower')[0].copy()
    # Keep flame icon on right (x >= 122) intact; wipe blue banner (14..120, 26..70) from sample_x=16
    fill_hgrad_from_col(im, (14, 26, 120, 70), 13)
    lbl = 'TỐI ĐA\nCHỈ SỐ!!' if lang == 'vi' else 'ALL MAX\nSTATS!!'
    draw_grad_text_rgb(im, (14, 27, 120, 69), lbl,
                       (255, 248, 95), (255, 148, 16), (78, 18, 0),
                       stroke_width=2, max_size=14, min_size=9)
    return im


def make_sfl_tooltip(reader: PackReader, entry: str, text: str):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxMap', entry)]
    for si, im in enumerate(imgs):
        if im is None or si >= 2:
            continue
        orig_a = im.split()[3]
        n = 2 if (entry.endswith('SFL_tooltip') and si == 0) else (3 if si == 1 else 1)
        fh = im.height // n
        for i in range(n):
            y0 = i * fh
            is_fade = (si == 1 or i == 1)
            ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
            ImageDraw.Draw(ov).rounded_rectangle([18, y0 + 18, im.width - 18, y0 + fh - 20],
                                                 radius=8, fill=(142, 42, 8, 235 if not is_fade else 185))
            merged = Image.alpha_composite(im.convert('RGBA'), ov)
            r, g, b, _ = merged.split()
            im.paste(Image.merge('RGBA', (r, g, b, orig_a)))
            draw_grad_text_rgb(im, (18, y0 + 18, im.width - 18, y0 + fh - 20), text,
                               (255, 250, 110), (255, 178, 24), (68, 14, 0),
                               stroke_width=2 if not is_fade else 1, max_size=11, min_size=7, font_path=FONT_CONDENSED)
    return imgs


def make_ebs_logo(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxMap', 'Prepare/CAStageMonster_EBSLogo')[0].copy()
    # Replace TV show logo '톡!톡! 보니하니' cleanly over the circular blue backdrop
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([22, 68, 186, 142], radius=16, fill=(12, 98, 212, 248), outline=(145, 228, 255, 255), width=2)
    im = Image.alpha_composite(im.convert('RGBA'), ov)
    lbl = 'ĐẤU\nQUÁI VẬT' if lang == 'vi' else 'MONSTER\nSTAGE'
    draw_grad_text_rgb(im, (26, 72, 182, 138), lbl,
                       (255, 252, 110), (255, 182, 22), (12, 42, 108),
                       stroke_width=2, max_size=20, min_size=12)
    return im


def make_bt_rew(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    is_green = entry.endswith('_2P')
    for i in range(5):
        y0 = i * 35
        fill_hgrad_from_col(im, (10, y0 + 5, im.width - 10, y0 + 30), 8)
        if i == 1:
            fg = (165, 215, 155) if is_green else (145, 198, 238)
            st = (38, 88, 18) if is_green else (24, 68, 132)
            sw = 1
        else:
            fg = (255, 255, 255)
            st = (28, 98, 8) if is_green else (8, 56, 128)
            sw = 1
        draw_centered_rgb(im, (8, y0 + 4, im.width - 8, y0 + 31), text,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=11, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_player_op(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/player_op')[0].copy()
    fill_hgrad_from_col(im, (24, 146, 122, 160), 20)
    lbl = 'ĐỒNG ĐỘI ▲' if lang == 'vi' else 'PARTY ▲'
    draw_centered_rgb(im, (20, 145, 124, 161), lbl,
                      fill=(255, 255, 255), stroke_fill=(8, 42, 108), stroke_width=1,
                      max_size=9, min_size=7, font_path=FONT_DEJAVU)
    return im


def make_snow_hit02(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/SnowImgHit02')[0].copy()
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).ellipse([38, 34, 104, 82], fill=(235, 248, 255, 255))
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    draw_grad_text_rgb(im, (32, 32, 110, 84), 'BỐP!' if lang == 'vi' else 'POW!',
                       (255, 232, 42), (255, 118, 12), (12, 72, 158),
                       stroke_width=3, max_size=24, min_size=14)
    return im


STALKER_SPECS = {
    'Game/StokerImg': ((54, 48, 224, 228), (218, 36, 18), 'BÍP!!\nKẺ BÁM ĐUÔI!\nBẮT LẤY!', 'BEEP!!\nSTALKER!\nCATCH IT!'),
    'Game/Stalker_GamaMon': ((52, 46, 226, 226), (198, 42, 14), 'BÍP!!\nQUÁI CAM!\nBẮT LẤY!!', 'BEEP!!\nGAMAMON!\nCATCH IT!!'),
    'Game/Stalker_MoonRabbit': ((62, 46, 232, 222), (28, 78, 168), 'BÍP!!\nTHỎ NGỌC!\nBẮT LẤY!', 'BEEP!!\nMOON RABBIT!\nCATCH IT!'),
    'Game/Stalker_PipeMan': ((36, 46, 226, 222), (198, 42, 18), 'BÍP!!\nTHỢ THỔI SÁO!\nBẮT LẤY!', 'BEEP!!\nPIPER!\nCATCH HIM!'),
    'Game/Stalker_SchoolGir': ((58, 48, 228, 224), (208, 32, 92), 'BÍP!!\nNỮ SINH!\nBẮT LẤY!', 'BEEP!!\nSCHOOLGIRL!\nCATCH HER!'),
}


def make_stalker_burst(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    orig_a = im.split()[3]
    box, badge_col, vi_t, en_t = STALKER_SPECS[entry]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle(list(box), radius=16, fill=(*badge_col, 252), outline=(255, 238, 92, 255), width=3)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
    new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
    im = Image.merge('RGBA', (r, g, b, new_a))
    draw_grad_text_rgb(im, (box[0] + 6, box[1] + 6, box[2] - 6, box[3] - 6),
                       vi_t if lang == 'vi' else en_t,
                       (255, 252, 110), (255, 182, 22), (48, 8, 8),
                       stroke_width=2, max_size=20, min_size=11)
    return im


def make_s_attack(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/S_Attack')[0].copy()
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([14, 68, 266, 166], radius=14, fill=(14, 96, 192, 252), outline=(185, 242, 255, 255), width=3)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
    new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
    im = Image.merge('RGBA', (r, g, b, new_a))
    lbl = 'CƠ HỘI TẤN CÔNG!\nNÉM LIÊN TỤC!!' if lang == 'vi' else 'ATTACK CHANCE!\nTHROW AWAY!!'
    draw_grad_text_rgb(im, (20, 74, 260, 160), lbl,
                       (255, 255, 255), (135, 228, 255), (6, 38, 98),
                       stroke_width=2, max_size=19, min_size=11)
    return im


def make_s_warning(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/S_Warning')[0].copy()
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([24, 98, 368, 162], radius=12, fill=(14, 92, 188, 252), outline=(185, 242, 255, 255), width=3)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
    new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
    im = Image.merge('RGBA', (r, g, b, new_a))
    lbl = 'CẢNH BÁO! TUYẾT LỞ!!' if lang == 'vi' else 'WARNING! AVALANCHE!!'
    draw_grad_text_rgb(im, (32, 104, 360, 156), lbl,
                       (255, 255, 255), (145, 232, 255), (8, 38, 102),
                       stroke_width=2, max_size=20, min_size=12)
    return im


def make_big_battle_hint(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/BigBattleHint')[0].copy()
    px = im.load()
    # Wipe KR floating '힌트' above the bar (y=0..17, x=298..334) to transparent sky
    for y in range(0, 18):
        for x in range(298, 335):
            px[x, y] = (0, 0, 0, 0)
    # Ensure the 2px black top border of the hint bar at y=18..19 stays intact
    for x in range(298, 333):
        px[x, 18] = (0, 0, 0, 255)
    for x in range(298, 334):
        px[x, 19] = (0, 0, 0, 255)
    lbl = 'GỢI Ý' if lang == 'vi' else 'HINT'
    fpath = FONT_BOLD if lang == 'vi' else FONT_BLACK
    thresh = 105 if lang == 'vi' else 110
    font = fit_font(lbl, 72, 15, max_size=12, min_size=8, font_path=fpath, stroke_width=0)
    probe = ImageDraw.Draw(Image.new('L', (1, 1)))
    bb = probe.textbbox((0, 0), lbl, font=font)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    pad = 2
    ink = Image.new('L', (tw + pad * 2 + 2, th + pad * 2 + 2), 0)
    ImageDraw.Draw(ink).text((pad - bb[0], pad - bb[1]), lbl, font=font, fill=255)
    ink_bin = ink.point(lambda v: 255 if v >= thresh else 0)
    outline = ink_bin.filter(ImageFilter.MaxFilter(5))
    glyph = Image.new('RGBA', ink.size, (0, 0, 0, 0))
    glyph.paste((0, 0, 0, 255), (0, 0), outline)
    ibb = ink_bin.getbbox()
    if ibb:
        gy0, gy1 = ibb[1], max(ibb[1] + 1, ibb[3] - 1)
        for y in range(ibb[1], ibb[3]):
            t = (y - gy0) / max(1, gy1 - gy0)
            col = (
                int(round(255 * (1 - t) + 235 * t)),
                int(round(252 * (1 - t) + 112 * t)),
                int(round(170 * (1 - t) + 24 * t)),
                255,
            )
            row_mask = ink_bin.crop((0, y, ink.width, y + 1))
            glyph.paste(col, (0, y, ink.width, y + 1), row_mask)
    gbb = glyph.getchannel('A').getbbox()
    if gbb:
        glyph = glyph.crop(gbb)
        gx = max(240, 332 - glyph.width)
        gy = max(0, 18 - glyph.height)
        im.alpha_composite(glyph, (gx, gy))
    return im


def make_zzang_mark(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Game/ZzangMark')[0].copy()
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([13, 15, 39, 36], radius=4, fill=(16, 78, 168, 255), outline=(255, 232, 72, 255), width=1)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    a_ov = ov.split()[3].point(lambda v: 255 if v >= 128 else 0)
    new_a = Image.composite(Image.new('L', im.size, 255), orig_a, a_ov)
    im = Image.merge('RGBA', (r, g, b, new_a))
    draw_centered_rgb(im, (14, 15, 38, 36), 'TOP' if lang == 'vi' else 'ACE',
                      fill=(255, 242, 65), stroke_fill=(12, 32, 78), stroke_width=1,
                      max_size=9, min_size=6, font_path=FONT_BLACK)
    return im


def make_stage_change_monsnow(reader: PackReader, idx_num: int, lang: str) -> Image.Image:
    entry = f'StageClear/StageChangeMonSnow_0{idx_num}'
    vis = load_i16_true_rgba(reader, 'FxStage', entry, 0)
    # Wipe full Korean 2-line tip (126..402, 16..65) using clean dark-blue scanline sample at x=403!
    px = vis.load()
    for y in range(16, 66):
        c = px[403, y]
        for x in range(126, 402):
            px[x, y] = c
    tips = {
        1: ('Ném bóng tuyết để lăn\ncầu tuyết hạ quái vật nhé~!', 'Throw snowballs to roll\nsnow boulders at monsters~!'),
        2: ('Muốn lăn cầu tuyết hiệu quả?\nHãy tận dụng các ô đặc biệt bên dưới~', 'Want stronger snow boulders?\nUse the special tiles below~'),
        3: ('Muốn ném bóng tuyết mạnh hơn?\nHãy nhặt các vật phẩm bên dưới~!', 'Want stronger snowball attacks?\nPick up the items below~!'),
    }
    vi_t, en_t = tips[idx_num]
    draw_true_rgba_text(vis, (132, 19, 398, 63), vi_t if lang == 'vi' else en_t,
                        fill=(255, 242, 72, 255), stroke_fill=(8, 22, 58, 245),
                        stroke_width=2, max_size=13, min_size=9, font_path=FONT_BOLD)
    return encode_c1_from_true_rgba(vis)


def make_couple_match_back02(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Lobby/CoupleMatch_Back_02')[0].copy()
    for y in range(138, 205):
        s_px = im.getpixel((102, y))[:3]
        c = s_px if (s_px[0] > 215 and s_px[2] > 140) else (242, 92, 188)
        fill_solid_keep_alpha(im, (94, y, 314, y + 1), c)
    txt = ('Ra mắt vé Shop Cặp Đôi\ndành riêng cho các cặp đôi!'
           if lang == 'vi' else 'Special Couple Shop Ticket\njust for couples is here!')
    draw_centered_rgb(im, (98, 142, 310, 198), txt,
                      fill=(112, 12, 68), stroke_fill=(255, 225, 242), stroke_width=1,
                      max_size=12, min_size=9, font_path=FONT_BLACK)
    return im


def make_couple_match_heart_btn(reader: PackReader, entry: str, text: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    for i in range(4):
        y0 = i * 48
        c = im.getpixel((16, y0 + 14))[:3]
        y_end = (y0 + 29) if (entry.endswith('yes') and i == 3) else (y0 + 38)
        fill_solid_keep_alpha(im, (9, y0 + 8, 49, y_end), c)
        fg = (95, 95, 95) if i == 2 else (138, 18, 78)
        draw_centered_rgb(im, (10, y0 + 9, 48, y_end), text,
                          fill=fg, max_size=10, min_size=7, font_path=FONT_CONDENSED)
    return im


def make_cashback_tooltip(reader: PackReader, lang: str):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxStage', 'Lobby/Cashback_Event_ToolTip')]
    lbl = 'SỰ KIỆN\nHOÀN XU\nĐANG MỞ' if lang == 'vi' else 'CASHBACK\nEVENT\nLIVE!'
    im0 = imgs[0]
    orig_a0 = im0.split()[3]
    for i in range(7):  # Frame 7 is empty dither fade
        y0 = i * 88 if (im0.height // 8) >= 87 else i * (im0.height // 8)
        fh = im0.height // 8
        y0 = i * fh
        is_dim = (i >= 5)
        ov = Image.new('RGBA', im0.size, (0, 0, 0, 0))
        ImageDraw.Draw(ov).ellipse([12, y0 + 12, im0.width - 12, y0 + fh - 14],
                                   fill=(188, 28, 18, 245 if not is_dim else 155),
                                   outline=(255, 232, 85, 245 if not is_dim else 155), width=2)
        m = Image.alpha_composite(im0.convert('RGBA'), ov)
        r, g, b, _ = m.split()
        im0 = Image.merge('RGBA', (r, g, b, orig_a0))
        draw_centered_rgb(im0, (14, y0 + 14, im0.width - 14, y0 + fh - 16), lbl,
                          fill=(255, 248, 120) if not is_dim else (205, 195, 155),
                          stroke_fill=(68, 12, 0), stroke_width=1,
                          max_size=10, min_size=7, font_path=FONT_CONDENSED)
    imgs[0] = im0
    return imgs


def make_warrior_tooltip(reader: PackReader, lang: str):
    imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxStage', 'Lobby/WarriorGlobalBar_Tip')]
    lbl = 'CHIẾN BINH' if lang == 'vi' else 'WARRIOR'
    for si in (0, 1):
        im = imgs[si]
        orig_a = im.split()[3]
        n = 3 if si == 0 else 2
        fh = im.height // n
        for i in range(n):
            if si == 0 and i == 2:
                continue
            y0 = i * fh
            is_dim = (si == 1 or i == 1)
            ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
            ImageDraw.Draw(ov).rounded_rectangle([24, y0 + 74, im.width - 24, y0 + 102],
                                                 radius=6, fill=(14, 92, 182, 245 if not is_dim else 165),
                                                 outline=(195, 242, 255, 245 if not is_dim else 165), width=1)
            m = Image.alpha_composite(im.convert('RGBA'), ov)
            r, g, b, _ = m.split()
            im = Image.merge('RGBA', (r, g, b, orig_a))
            draw_centered_rgb(im, (26, y0 + 75, im.width - 26, y0 + 101), lbl,
                              fill=(255, 255, 255) if not is_dim else (195, 215, 235),
                              stroke_fill=(8, 42, 98), stroke_width=1,
                              max_size=11, min_size=8, font_path=FONT_CONDENSED)
        imgs[si] = im
    return imgs


def make_shop_soldout_stamp(size, text: str, border_col, fg_col) -> Image.Image:
    im = draw_tilted_stamp(size, text, angle=10, fg_col=(*fg_col, 255), border_col=(*border_col, 255),
                           bg_col=(24, 16, 16, 195), max_size=11, stroke_width=1, double_box=False)
    return im


def make_camission_back(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'CAMission/Back')[0].copy()
    px = im.load()
    for y in range(30, 72):
        for x in range(73, 236):
            c = px[500 + ((x - 73) % 110), y][:3]
            px[x, y] = (*c, px[x, y][3])
    title = 'NHIỆM VỤ BOOM' if lang == 'vi' else 'BNB MISSION'
    draw_centered_rgb(im, (78, 34, 258, 68), title,
                      fill=(78, 38, 12), stroke_fill=(235, 195, 145), stroke_width=1,
                      max_size=18, min_size=12, font_path=FONT_BLACK, align='left')
    return im


def make_camission_img_popup(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'CAMission/Img_PopUp')[0].copy()
    fill_hgrad_from_col(im, (485, 74, 562, 91), 486)
    draw_centered_rgb(im, (484, 73, 563, 92), 'Nhận quà' if lang == 'vi' else 'Claim',
                      fill=(255, 255, 255), stroke_fill=(72, 68, 62), stroke_width=1,
                      max_size=10, min_size=8, font_path=FONT_BOLD)
    return im


def make_camission_stamp(reader: PackReader, entry: str, lang: str):
    lbl = 'HOÀN THÀNH' if lang == 'vi' else 'COMPLETE'
    if entry == 'CAMission/Stamp_Completion':
        return [draw_tilted_stamp((122, 73), lbl, 14, (235, 32, 24, 255), (218, 24, 18, 255), max_size=15)]
    # Stamp_Completion_Effect has sub 0 (171x101 gold) and sub 1 (122x365 = 5x73 red)
    s0 = draw_tilted_stamp((171, 101), lbl, 14, (255, 242, 95, 255), (255, 172, 18, 255), max_size=20)
    s1 = Image.new('RGBA', (122, 365), (0, 0, 0, 0))
    unit = draw_tilted_stamp((122, 73), lbl, 14, (235, 32, 24, 255), (218, 24, 18, 255), max_size=15)
    for i in range(5):
        s1.paste(unit, (0, i * 73))
    return [s0, s1]


_CAMISSION_BTN_STYLES = (
    # (top_rgb, mid_rgb, bot_rgb, stroke_rgb) — matched to EN GlobalBar CA MISSION palette
    ((255, 228, 72), (252, 176, 34), (248, 138, 12), (20, 32, 62)),
    ((253, 188, 56), (246, 132, 26), (228, 94, 12),  (20, 32, 62)),
    ((58, 156, 224), (36, 118, 182), (26, 90, 148),  (10, 32, 74)),
    ((255, 228, 72), (252, 176, 34), (248, 138, 12), (20, 32, 62)),
    ((253, 188, 56), (246, 132, 26), (228, 94, 12),  (20, 32, 62)),
)


def make_camission_quest_btn(reader: PackReader, entry: str, lang: str) -> Image.Image:
    """Render fx/CAMission/Bt_CaMission_Quest* (Quest, Quest2, and _NoticeAdd variants)
    so VI ('N.VỤ CLAN') and EN ('CA MISSION') share identical font, cap-height, color
    gradient, outline style, and clean red notification dot across all 5 button states."""
    is_notice = entry.endswith('_NoticeAdd')
    base_entry = entry[:-len('_NoticeAdd')] if is_notice else entry
    kr_base = reader.load_i16('kr', 'fx', base_entry)[0]
    w, h = kr_base.size
    rh = h // 5
    bg = kr_base.getpixel((0, 0))
    bg_rgba = (bg[0], bg[1], bg[2], 255)

    # Extract exact red notification dot pixels from KR row 0 only (avoids row-3 Korean glyph diffs)
    dot_pixels = []
    if is_notice:
        kr_notice = reader.load_i16('kr', 'fx', entry)[0]
        bpx, npx = kr_base.load(), kr_notice.load()
        for yy in range(rh):
            for xx in range(w):
                if bpx[xx, yy] != npx[xx, yy]:
                    dot_pixels.append((xx, yy, npx[xx, yy]))

    text = 'N.VỤ CLAN' if lang == 'vi' else 'CA MISSION'
    font_path = FONT_OPENSANS_COND_BOLD if Path(FONT_OPENSANS_COND_BOLD).is_file() else FONT_CONDENSED
    cap_h = 11.5 if rh <= 19 else 12.5
    x_left, x_right = (2, 58) if is_notice else (3, w - 4)
    max_w = x_right - x_left
    cx_target = (x_left + x_right) / 2.0

    scale = 4
    probe = ImageDraw.Draw(Image.new('RGBA', (10, 10)))
    best_sz = int(cap_h * scale * 1.4)
    for sz in range(int(cap_h * scale * 1.6), 16, -1):
        f_cand = get_font(font_path, sz)
        cap_bb = probe.textbbox((0, 0), 'A', font=f_cand)
        if (cap_bb[3] - cap_bb[1]) <= cap_h * scale:
            best_sz = sz
            break
    font = get_font(font_path, best_sz)
    bb_cap = probe.textbbox((0, 0), 'NVUCLAN', font=font)
    bb_txt = probe.textbbox((0, 0), text, font=font)
    tw = bb_txt[2] - bb_txt[0]
    th = bb_txt[3] - bb_txt[1]
    cap_top, cap_bot = bb_cap[1], bb_cap[3]

    pad = 16
    cw, ch = tw + pad * 2, th + pad * 2
    ox, oy = pad - bb_txt[0], pad - bb_txt[1]
    sw = max(1, int(round(0.85 * scale)))

    m_stroke = Image.new('L', (cw, ch), 0)
    ImageDraw.Draw(m_stroke).text((ox, oy), text, font=font, fill=255, stroke_width=sw, stroke_fill=255)
    m_fill = Image.new('L', (cw, ch), 0)
    ImageDraw.Draw(m_fill).text((ox, oy), text, font=font, fill=255)

    eff_w = tw / scale
    scale_x = min(1.0, max_w / max(1.0, eff_w))
    new_w = max(1, int(round((cw / scale) * scale_x)))
    new_h = max(1, int(round(ch / scale)))

    cap_mid_1x = ((oy + cap_top) + (oy + cap_bot)) / (2.0 * scale)
    txt_mid_x_1x = ((ox + bb_txt[0] + ox + bb_txt[2]) / 2.0) / scale * scale_x
    under_extra = (bb_txt[3] - cap_bot) / scale
    target_cy = (rh - 1) / 2.0 - (0.7 if under_extra > 1.0 and rh <= 19 else 0.3 if under_extra > 1.0 else 0.0)
    dx = int(round(cx_target - txt_mid_x_1x))
    dy = int(round(target_cy - cap_mid_1x))

    g_y0, g_y1 = oy + cap_top, oy + cap_bot
    out = Image.new('RGBA', (w, h), bg_rgba)

    for r in range(5):
        top_c, mid_c, bot_c, st_c = _CAMISSION_BTN_STYLES[r]
        grad = Image.new('RGBA', (cw, ch), (0, 0, 0, 0))
        gpx = grad.load()
        for yy in range(ch):
            t = max(0.0, min(1.0, (yy - g_y0) / max(1, (g_y1 - g_y0))))
            if t < 0.5:
                u = t * 2.0
                c = tuple(int(round(top_c[i] + (mid_c[i] - top_c[i]) * u)) for i in range(3))
            else:
                u = (t - 0.5) * 2.0
                c = tuple(int(round(mid_c[i] + (bot_c[i] - mid_c[i]) * u)) for i in range(3))
            for xx in range(cw):
                gpx[xx, yy] = (*c, 255)
        layer = Image.new('RGBA', (cw, ch), (0, 0, 0, 0))
        layer.paste(Image.new('RGBA', (cw, ch), (*st_c, 255)), (0, 0), m_stroke)
        layer.paste(grad, (0, 0), m_fill)
        small = layer.resize((new_w, new_h), Image.Resampling.LANCZOS)
        row = Image.new('RGBA', (w, rh), bg_rgba)
        row.alpha_composite(small, (dx, dy))
        if dot_pixels:
            rpx = row.load()
            for x, y, col in dot_pixels:
                rpx[x, y] = col
        out.paste(row, (0, r * rh))
    return out


def make_dtt_in_possession(reader: PackReader, lang: str) -> Image.Image:
    lbl = 'ĐÃ SỞ HỮU' if lang == 'vi' else 'OWNED'
    vis = draw_tilted_stamp((178, 75), lbl, 10, (215, 252, 255, 255), (52, 218, 255, 245),
                            bg_col=(8, 72, 138, 195), max_size=15, stroke_width=2, double_box=False)
    return encode_c1_from_true_rgba(vis)


def make_escape_maze_escaped(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'Dialog/EscapeMazeEscaped')[0].copy()
    orig_a = im.split()[3]
    ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
    ImageDraw.Draw(ov).rounded_rectangle([24, 92, 151, 128], radius=8, fill=(8, 86, 158, 238), outline=(145, 238, 255, 255), width=2)
    merged = Image.alpha_composite(im.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im = Image.merge('RGBA', (r, g, b, orig_a))
    lbl = 'THOÁT RỒI!!' if lang == 'vi' else 'ESCAPED!!'
    draw_grad_text_rgb(im, (26, 94, 149, 126), lbl,
                       (255, 252, 95), (255, 162, 16), (58, 16, 0),
                       stroke_width=2, max_size=15, min_size=10)
    return im


def make_user_title_icon(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'Item/UserTitle')[0].copy()
    fill_solid_keep_alpha(im, (5, 21, 24, 30), (248, 246, 228))
    draw_centered_rgb(im, (3, 20, 26, 31), 'DH' if lang == 'vi' else 'TTL',
                      fill=(92, 48, 8), max_size=7, min_size=6, font_path=FONT_CONDENSED)
    return im


def make_partners_trophy(reader: PackReader, entry: str, lang: str) -> Image.Image:
    vis = load_i16_true_rgba(reader, 'fx', entry, 0)
    is_vert = entry.endswith('02')
    cells = [(0, i * 180) for i in range(2)] if is_vert else [(i * 103, 0) for i in range(4)]
    top_t = 'BOOM' if lang == 'vi' else 'BNB'
    bot_t = 'ĐỐI TÁC' if lang == 'vi' else 'PARTNER'
    dr = ImageDraw.Draw(vis)
    for cx0, cy0 in cells:
        # Clean inner blue hologram globe over '크아 / 파트너스' (cx0+22..cx0+81, cy0+34..cy0+92)
        dr.ellipse([cx0 + 21, cy0 + 32, cx0 + 82, cy0 + 93], fill=(48, 146, 245, 232), outline=(175, 232, 255, 245), width=2)
        draw_true_rgba_text(vis, (cx0 + 23, cy0 + 38, cx0 + 80, cy0 + 68), top_t,
                            fill=(255, 255, 255, 255), stroke_fill=(12, 58, 142, 245),
                            stroke_width=2, max_size=16, min_size=10, font_path=FONT_BLACK)
        draw_true_rgba_text(vis, (cx0 + 22, cy0 + 66, cx0 + 81, cy0 + 88), bot_t,
                            fill=(225, 248, 255, 255), stroke_fill=(12, 58, 142, 245),
                            stroke_width=1, max_size=9, min_size=7, font_path=FONT_CONDENSED)
    return encode_c1_from_true_rgba(vis)


def make_gachapon_mileage_tooltip(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'Dialog/GachaponMileage_ToolTip')[0].copy()
    fill_hgrad_from_col(im, (18, 11, 99, 50), 17)
    txt = 'NHIỆM VỤ\nTHƯỞNG TÍCH LŨY\nXEM NGAY!' if lang == 'vi' else 'MILEAGE\nREWARD QUEST\nCHECK NOW!'
    draw_centered_rgb(im, (13, 10, 103, 50), txt,
                      fill=(116, 44, 0), max_size=9, min_size=7, font_path=FONT_BLACK)
    return im


def make_pcroom_square_tooltip(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'LobbySquare/LeftSideUI_Img_PCRoomToolTip')[0].copy()
    orig = im.copy()
    px = im.load()
    opx = orig.load()
    # Clean 2D purple speech-bubble interior (x=24..145, y=28..82), preserving stars & streamers!
    for y in range(28, 83):
        ty = (y - 28) / 54.0
        c_left = (int(220 - 42 * ty), int(156 - 56 * ty), 255)
        c_right = (int(196 - 34 * ty), int(118 - 28 * ty), 254)
        for x in range(24, 146):
            r0, g0, b0, a0 = opx[x, y]
            if a0 != 0:
                continue
            # Preserve top-left yellow star, top streamers, top-right yellow star & right pink ribbon
            if x <= 33 and y <= 44 and r0 > 110 and g0 > 65 and b0 < 90:
                continue
            if x >= 122 and y <= 46 and r0 > 110 and g0 > 65 and b0 < 90:
                continue
            if y <= 31 and not (165 <= r0 <= 228 and 100 <= g0 <= 165 and b0 >= 245):
                continue
            if x >= 134 and 46 <= y <= 58 and r0 >= 210 and g0 <= 125:
                continue
            tx = (x - 24) / 121.0
            px[x, y] = (
                int(c_left[0] * (1 - tx) + c_right[0] * tx),
                int(c_left[1] * (1 - tx) + c_right[1] * tx),
                int(c_left[2] * (1 - tx) + c_right[2] * tx),
                a0,
            )
    top_t = 'ƯU ĐÃI NET' if lang == 'vi' else 'PC PERKS'
    bot_t = 'Có quà thưởng!' if lang == 'vi' else 'Rewards ready!'
    draw_grad_text_rgb(im, (34, 33, 128, 57), top_t,
                       (255, 240, 185), (255, 195, 110), (92, 0, 122),
                       stroke_width=2, max_size=14, min_size=10, font_path=FONT_BLACK)
    draw_grad_text_rgb(im, (26, 58, 142, 79), bot_t,
                       (220, 240, 255), (245, 175, 250), (54, 28, 108),
                       stroke_width=2, max_size=11, min_size=8, font_path=FONT_BOLD)
    return im


def make_dtt_inv_btn(reader: PackReader, entry: str, label: str, x0: int, x1: int, donor_x: int,
                     rows: int, active_fill, disabled_fill, max_size: int = 11) -> Image.Image:
    im = reader.load_i16('kr', 'fx', entry)[0].copy()
    _, h = im.size
    rh = h // rows
    for r in range(rows):
        ry = r * rh
        fill_hgrad_from_col(im, (x0, ry + 3, x1, ry + rh - 3), donor_x)
        col = disabled_fill if r == 2 else active_fill
        draw_centered_rgb(im, (x0, ry + 2, x1, ry + rh - 2), label,
                          fill=col, max_size=max_size, min_size=7, font_path=FONT_BOLD)
    return im


def make_dtt_btn_season_shop(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'fx', 'DTT_seasonShop/Btn_SeasonShop')[0].copy()
    top_lbl = 'ĐIỂM MÙA' if lang == 'vi' else 'SEASON PT'
    bot_lbl = 'CỬA HÀNG MÙA' if lang == 'vi' else 'SEASON SHOP'
    for r in range(5):
        ry = r * 61
        fill_hgrad_from_col(im, (18, ry + 6, 87, ry + 22), 18)
        draw_centered_rgb(im, (18, ry + 7, 86, ry + 21), top_lbl,
                          fill=(255, 208, 152), max_size=9, min_size=7, font_path=FONT_BOLD)
        fill_hgrad_from_col(im, (13, ry + 26, 150, ry + 55), 12)
        b_col = (152, 96, 58) if r == 2 else (172, 72, 24)
        draw_centered_rgb(im, (13, ry + 26, 150, ry + 55), bot_lbl,
                          fill=b_col, stroke_fill=(255, 232, 185), stroke_width=1,
                          max_size=13, min_size=9, font_path=FONT_BLACK)
    return im


def _draw_cap_centered_rgb(img: Image.Image, x0: int, x1: int, mid_y: float, text: str,
                           font: ImageFont.FreeTypeFont, fill, stroke_fill=None, stroke_width: int = 0,
                           glow_color=None, glow_radius: float = 0.0):
    """Draw text horizontally centered in [x0, x1] and vertically aligned by uppercase cap-height
    midpoint ('H') to `mid_y`, preventing tall Vietnamese diacritics from pulling baseline down."""
    rgb = img.convert('RGB')
    ov = Image.new('RGBA', img.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    sw = stroke_width if stroke_fill else 0
    bb = dr.textbbox((0, 0), text, font=font, stroke_width=sw)
    cap_bb = dr.textbbox((0, 0), 'H', font=font, stroke_width=sw)
    tw = bb[2] - bb[0]
    tx = round(x0 + ((x1 - x0) - tw) / 2.0 - bb[0])
    ty = round(mid_y - (cap_bb[1] + cap_bb[3]) / 2.0)
    if glow_color and glow_radius > 0:
        glow = Image.new('RGBA', img.size, (0, 0, 0, 0))
        gdr = ImageDraw.Draw(glow)
        gdr.text((tx, ty), text, font=font, fill=glow_color, stroke_width=1, stroke_fill=glow_color)
        glow = glow.filter(ImageFilter.GaussianBlur(glow_radius))
        rgb = Image.alpha_composite(rgb.convert('RGBA'), glow).convert('RGB')
    dr.text((tx, ty), text, font=font, fill=fill,
            stroke_width=sw, stroke_fill=stroke_fill if sw else None)
    comp = Image.alpha_composite(rgb.convert('RGBA'), ov)
    r, g, b, _ = comp.split()
    _, _, _, orig_a = img.split()
    img.paste(Image.merge('RGBA', (r, g, b, orig_a)))


def make_relogin_gameout_pair(reader: PackReader, lang: str) -> tuple[Image.Image, Image.Image]:
    """Rebuild FxDesktop/UX/Dlg_LB-Relogin_Bt and Dlg_LB-GameOut_Bt as a matched pair with
    identical condensed bold font, unified font size, stroke thickness, and cap-height baseline."""
    relogin = reader.load_i16('kr', 'FxDesktop', 'UX/Dlg_LB-Relogin_Bt')[0].copy()
    gameout = reader.load_i16('kr', 'FxDesktop', 'UX/Dlg_LB-GameOut_Bt')[0].copy()
    lbl_relogin = 'ĐĂNG NHẬP LẠI' if lang == 'vi' else 'RE-LOGIN'
    lbl_gameout = 'THOÁT GAME' if lang == 'vi' else 'QUIT GAME'

    # Find the largest single font size that fits BOTH labels comfortably inside x=28..97 (w=69px).
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    chosen_sz = 9
    for sz in range(13, 8, -1):
        f = get_font(FONT_CONDENSED, sz)
        w1 = probe.textbbox((0, 0), lbl_relogin, font=f, stroke_width=1)
        w2 = probe.textbbox((0, 0), lbl_gameout, font=f, stroke_width=1)
        if (w1[2] - w1[0]) <= 68 and (w2[2] - w2[0]) <= 68:
            chosen_sz = sz
            break
    font = get_font(FONT_CONDENSED, chosen_sz)

    # Per-row (fill, stroke) sampled directly from KR 5-row button states (Normal, Down, Disabled, Hover, Focus).
    relogin_styles = [
        ((232, 255, 210), (4, 88, 56)),
        ((46, 215, 148), (4, 72, 48)),
        ((28, 168, 102), (10, 118, 70)),
        ((238, 255, 215), (4, 88, 56)),
        ((238, 255, 215), (4, 88, 56)),
    ]
    gameout_styles = [
        ((255, 245, 198), (156, 36, 0)),
        ((246, 134, 18), (132, 24, 0)),
        ((222, 104, 12), (144, 34, 0)),
        ((255, 248, 206), (156, 36, 0)),
        ((255, 248, 206), (156, 36, 0)),
    ]

    for im, lbl, styles in (
        (relogin, lbl_relogin, relogin_styles),
        (gameout, lbl_gameout, gameout_styles),
    ):
        w, h = im.size
        rh = h // 5
        for row in range(5):
            y0 = row * rh
            # Wipe Korean text box (x=28..96) cleanly using untouched gradient column x=97.
            fill_hgrad_from_col(im, (28, y0 + 5, 96, y0 + rh - 4), 97)
            fill_c, stroke_c = styles[row]
            dy = 1 if row == 1 else 0
            _draw_cap_centered_rgb(
                im, 27, 98, y0 + rh / 2.0 + dy, lbl, font,
                fill=fill_c, stroke_fill=stroke_c, stroke_width=1,
            )
    return relogin, gameout


def make_serteam_led_btn(reader: PackReader, entry: str, label: str) -> Image.Image:
    """Rebuild FxContents/UXMatching/Bt_SerTeam* cleanly from KR originals, keeping the right-side
    OFF/ON LED intact and aligning the label's cap-height dead-level with OFF/ON."""
    im = reader.load_i16('kr', 'FxContents', entry)[0].copy()
    w, h = im.size
    nrows = 3 if entry.endswith('_Active_Ani') else (5 if (entry.endswith('_Active') or entry.endswith('_Inactive')) else 4)
    rh = h // nrows
    px = im.load()

    # Fit condensed bold font cleanly in the left charcoal LED zone (x=13..82, w=69px).
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    chosen_sz = 11
    for sz in range(14, 9, -1):
        f = get_font(FONT_CONDENSED, sz)
        bb = probe.textbbox((0, 0), label, font=f)
        if (bb[2] - bb[0]) <= 67:
            chosen_sz = sz
            break
    font = get_font(FONT_CONDENSED, chosen_sz)

    for row in range(nrows):
        y0 = row * rh
        bg = px[13, y0 + 11][:3]
        # Measure right-side OFF/ON LED vertical midpoint & sample left KR text peak color.
        rys = [
            y - y0
            for y in range(y0 + 9, y0 + rh - 9)
            for x in range(86, w - 12)
            if max(abs(px[x, y][c] - bg[c]) for c in range(3)) > 20
        ]
        mid_y = (min(rys) + max(rys)) / 2.0 if rys else (rh / 2.0 - 0.5)
        peak_rgb = max(
            ((sum(px[x, y][:3]), px[x, y][:3]) for y in range(y0 + 9, y0 + rh - 9) for x in range(14, 84)),
            default=(0, (120, 112, 48)),
        )[1]
        # Wipe Korean left LED zone cleanly preserving the subtle 2x2 dot-matrix LED grid texture.
        tile = [
            [px[12 + (tx % 2), y0 + 10 + (ty % 2)][:3] for tx in range(2)]
            for ty in range(2)
        ]
        for y in range(y0 + 10, y0 + rh - 10):
            for x in range(12, 85):
                px[x, y] = (*tile[y % 2][x % 2], px[x, y][3])
        is_lit = peak_rgb[0] >= 220 and peak_rgb[1] >= 190
        glow_c = (255, 200, 0, 130) if (is_lit and ('Active' in entry)) else None
        glow_r = 2.0 if glow_c else 0.0
        _draw_cap_centered_rgb(
            im, 13, 84, y0 + mid_y, label, font,
            fill=peak_rgb, glow_color=glow_c, glow_radius=glow_r,
        )
    return im


def build_v8_additions(reader: PackReader, out_root: Path, lang: str):
    """Generate all V8 zero-defect sprite additions (21 partial fixes + 95 unlocalized groups)."""
    # --- PARTIAL FIXES (SPR-PART-004..021; 001..003 & 006 already run in Group A10/C) ---
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'Speaker/DlgSpeaker_main',
                [make_cyan_header_dialog(reader, 'FxDesktop', 'Speaker/DlgSpeaker_main',
                                         'LOA PHÁT THANH' if lang == 'vi' else 'MEGAPHONE',
                                         wipe_box=(16, 12, 195, 62), sample_x=[145, 150, 155], title_pos=(22, 18), max_size=20)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'SandBox/DlgSandBox_Recommend_BTThumbnail11',
                [make_bt_thumbnail11(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/CP_Result_2p',
                [make_cp_result_2p(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'Quest/KBNB_Novice_2008_12_10_bt03',
                [make_kbnb_novice_bt03(reader, lang)])
    save_jpg(out_root, lang, 'FxContents', 'CAPass/CAPassHome_Back',
             make_capass_home_back(reader, lang))
    save_v8_i16(reader, out_root, lang, 'FxContents', 'SandBox/DlgSandBox_RecommendPrepare',
                [make_recommend_prepare(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'Quest/CoupleDays_Friend_PopUp',
                [make_couple_days_friend_popup(reader, lang)])

    # All 5 full-screen 0xC1 Guide overlays
    save_v8_i16(reader, out_root, lang, 'FxContents', 'UXMatching/CAJJang_GuideDlg_Img_BG',
                [make_uxmatching_guide(reader, 'FxContents', 'UXMatching/CAJJang_GuideDlg_Img_BG', lang)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'UXMatching/GuideDlg_Img_BG',
                [make_uxmatching_guide(reader, 'FxContents', 'UXMatching/GuideDlg_Img_BG', lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'UX/GuideDlg_Img_BG',
                [make_ux_lobby_guide(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'LobbySquare/GuideDlg_Img_BG',
                [make_lobbysquare_guide(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'CustomMap/Guide_Back',
                [make_custommap_guide_back(reader, lang)])

    # TakeCareOf Cat ExitPopups & Widgets
    for tc_exit in ('TakeCareOfEvent/TakeCareOf_ExitPopup_LobbyBg_Cat',
                    'TakeCareOfEvent/TakeCareOf_ExitPopup_ServerBg_Cat'):
        save_v8_i16(reader, out_root, lang, 'FxDesktop', tc_exit,
                    [make_takecareof_exit_cat(reader, tc_exit, lang)])
    for tc_wid in ('TakeCareOfEvent/TakeCareOf_Widget_LobbyBg_Cat',
                   'TakeCareOfEvent/TakeCareOf_Widget_PrepareBg_Cat'):
        save_v8_i16(reader, out_root, lang, 'FxDesktop', tc_wid,
                    [make_takecareof_widget_cat(reader, tc_wid, lang)])

    # Shop Lucky Basket family (9 sprites) + MaridNotice + ProposeDay + ResultInfoBar + MMHelp + 12 IDDeco
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Shop/S_BtLuckyBasket',
                [make_s_bt_lucky_basket(reader, lang)])
    for idx_b in range(4):
        save_v8_i16(reader, out_root, lang, 'FxStage', f'Shop/S_DlgBasketBg0{idx_b}',
                    [make_basket_bg(reader, f'Shop/S_DlgBasketBg0{idx_b}', lang)])
        save_v8_i16(reader, out_root, lang, 'FxStage', f'Shop/Alsong_S_DlgBasketBgEvent0{idx_b}',
                    [make_basket_bg(reader, f'Shop/Alsong_S_DlgBasketBgEvent0{idx_b}', lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Shop/S_DlgMaridNotice',
                [make_s_dlg_marid_notice(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Couple/CC_DlgProposeDay',
                [make_cc_dlg_propose_day(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/ResultInfoBar',
                make_result_info_bar(reader, lang))
    for mm_k in ('Production', 'Resolution', 'Synthesis'):
        save_v8_i16(reader, out_root, lang, 'FxContents', f'MagicMarket/Dlg_MMHelp_{mm_k}',
                    [make_mm_help(reader, mm_k, lang)])
    for id_code in IDDECO_BADGE_MAP:
        save_v8_i16(reader, out_root, lang, 'EmoTE', f'IDDeco/Shop_IDDeco_{id_code}',
                    [make_shop_iddeco(reader, id_code, lang)])

    # --- ALL 95 UNLOCALIZED SPRITE GROUPS ---
    # 1. GlobalUI bars & tips
    for g_ent, vi_l, en_l in (
        ('GlobalUI/BingGoGlobalBar', 'BINGO VUI', 'FUN BINGO'),
        ('GlobalUI/BingGoGlobalBar_ani', 'BINGO VUI', 'FUN BINGO'),
        ('GlobalUI/CAPointGlobalBar', 'THƯỞNG XU', 'BONUS CASH'),
        ('GlobalUI/CAPointGlobalBarAni', 'THƯỞNG XU', 'BONUS CASH'),
        ('GlobalUI/LevelGlobalBar', 'TĂNG CẤP!', 'LEVEL UP!'),
        ('GlobalUI/LevelGlobalBarAni', 'TĂNG CẤP!', 'LEVEL UP!'),
    ):
        save_v8_i16(reader, out_root, lang, 'FxDesktop', g_ent,
                    [make_global_event_bar(reader, g_ent, vi_l if lang == 'vi' else en_l)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'GlobalUI/Glob_100WonShopTip',
                [make_glob_100won_tip(reader, 'GlobalUI/Glob_100WonShopTip',
                                      'MỞ TIỆM 100!' if lang == 'vi' else '100 SHOP OPEN!')])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'GlobalUI/Glob_100WonShopTipNew',
                [make_glob_100won_tip(reader, 'GlobalUI/Glob_100WonShopTipNew',
                                      'RA GÓI 100!' if lang == 'vi' else 'NEW 100 SET!')])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'OneClick/OneClick_ToolTop_Recommend_GameMode',
                [make_oneclick_recommend_tip(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'FullMoon/FullMoonWishes_popup1',
                [make_fullmoon_popup(reader, 'FullMoon/FullMoonWishes_popup1',
                                     'HOÀN THÀNH!' if lang == 'vi' else 'FINAL CLEAR!')])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'FullMoon/FullMoonWishes_popup2',
                [make_fullmoon_popup(reader, 'FullMoon/FullMoonWishes_popup2',
                                     'NGƯỜI GIÚP ĐỠ' if lang == 'vi' else 'HELPERS')])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'MyInfo/MP_CachInvenCouponMark',
                [make_small_pill_tag((24, 13), 'PHIẾU' if lang == 'vi' else 'CPN', (22, 98, 198), (145, 215, 255), max_size=7)])
    for pt_ent in ('MyInfo/MP_Partnership_BTTooltip01', 'MyInfo/MP_Partnership_BTTooltip02'):
        save_v8_i16(reader, out_root, lang, 'FxDesktop', pt_ent,
                    [make_partnership_tooltip(reader, pt_ent, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'MyInfo/MoneyType_Lucci',
                [make_money_type_lucci(reader, lang)])

    # 2. MagicMarket / ItemCollection / UXMatching / IamWriggle / WeeklyLadder
    save_v8_i16(reader, out_root, lang, 'FxContents', 'MagicMarket/Img_Enterbg',
                [make_cyan_header_dialog(reader, 'FxContents', 'MagicMarket/Img_Enterbg',
                                         'NHẬP SỐ LƯỢNG' if lang == 'vi' else 'ENTER QUANTITY',
                                         wipe_box=(16, 12, 210, 52), sample_x=250, title_pos=(22, 16), max_size=18)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'MagicMarket/Img_lack',
                [make_mm_status_pill(reader, 'MagicMarket/Img_lack',
                                     'Thiếu bột' if lang == 'vi' else 'Low Powder', (195, 218, 255))])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'MagicMarket/Img_possess',
                [make_mm_status_pill(reader, 'MagicMarket/Img_possess',
                                     'Đã có' if lang == 'vi' else 'Owned', (145, 228, 255))])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'ItemCollection/BT02',
                [make_item_collection_bt02(reader, lang)])
    for ic_bt in ('ItemCollection/BT_okay', 'ItemCollection/popup_BT'):
        save_v8_i16(reader, out_root, lang, 'FxContents', ic_bt,
                    [make_nrow_hgrad_btn(reader, 'FxContents', ic_bt,
                                         'XÁC NHẬN' if lang == 'vi' else 'OK',
                                         (10, 92), 8, pad_y=(4, 4), max_size=12, min_size=8,
                                         styles=ORANGE_5ROW_STYLES, font_path=FONT_BLACK)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'ItemCollection/popup01',
                [make_item_collection_popup01(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'UXMatching/Game_Ing',
                [make_uxmatching_game_ing(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'UXMatching/Maching_Matching',
                [make_uxmatching_matching(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxContents', 'IamWriggle/Giant_bt',
                make_horiz_mode_card(reader, 'FxContents', 'IamWriggle/Giant_bt',
                                     'SÂU NHỎ PHẢN KÍCH' if lang == 'vi' else 'WRIGGLE STRIKES', 7, (148, 22, 118)))
    for wl_bt in ('WeeklyLadder/BT_WeeklyLadder01_Ani', 'WeeklyLadder/BT_WeeklyLadder02', 'WeeklyLadder/BT_WeeklyLadder02_Ani'):
        save_v8_i16(reader, out_root, lang, 'FxContents', wl_bt,
                    [make_weekly_ladder_btn(reader, wl_bt, lang)])
    for wl_bg in ('WeeklyLadder/MP_BackCASnKorea_2P', 'WeeklyLadder/MP_BackLadderSn2'):
        save_v8_i16(reader, out_root, lang, 'FxContents', wl_bg,
                    [make_weekly_ladder_bg(reader, wl_bg, lang)])

    # 3. HiddenCatch
    save_v8_i16(reader, out_root, lang, 'FxHiddenCatch', 'HiddenCatch/HC_Complete',
                [make_hc_complete(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxHiddenCatch', 'HiddenCatch/HC_mode_Icon_01',
                make_hc_mode_icon01(reader, lang))
    save_v8_i16(reader, out_root, lang, 'FxHiddenCatch', 'HiddenCatch/HC_GameStage_Type_icon',
                [make_small_pill_tag((47, 16), 'GIẢI TRÍ' if lang == 'vi' else 'ARCADE', (14, 92, 152), (125, 225, 255), max_size=9)])
    for hc_dir in ('HiddenCatch', 'Prepare_HC'):
        for hc_idx, vi_m, en_m in (('00', 'CHẾ ĐỘ THƯỜNG', 'NORMAL MODE'),
                                   ('01', 'CHẾ ĐỘ THI ĐẤU', 'VERSUS MODE'),
                                   ('02', 'CHẾ ĐỘ CAO THỦ', 'EXPERT MODE')):
            save_v8_i16(reader, out_root, lang, 'FxHiddenCatch', f'{hc_dir}/HC_mode_{hc_idx}',
                        [make_hc_mode_plate(reader, f'{hc_dir}/HC_mode_{hc_idx}', vi_m if lang == 'vi' else en_m)])

    # 4. FxMap Bonus & Prepare
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Bonus/Enemy', [make_bonus_enemy(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Bonus/Prepare', make_bonus_prepare(reader, lang))
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Prepare/SF_CharacterFullPower', [make_sf_full_power(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Prepare/SFL_tooltip',
                make_sfl_tooltip(reader, 'Prepare/SFL_tooltip',
                                 'THỬ THÁCH\nSIÊU ĐẶC BIỆT!' if lang == 'vi' else 'SUPER SPECIAL\nCHALLENGE!'))
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Prepare/SFL_tooltip_CharSel',
                make_sfl_tooltip(reader, 'Prepare/SFL_tooltip_CharSel',
                                 'TRỞ THÀNH\nHUYỀN THOẠI!' if lang == 'vi' else 'BECOME A\nLEGEND!'))
    save_v8_i16(reader, out_root, lang, 'FxMap', 'Prepare/CAStageMonster_EBSLogo', [make_ebs_logo(reader, lang)])

    # 5. FxStage Game & StageClear
    for sfx, pfx in (('', ''), ('_1P', '1P '), ('_2P', '2P ')):
        save_v8_i16(reader, out_root, lang, 'FxStage', f'Game/BT_RewChallenge{sfx}',
                    [make_bt_rew(reader, f'Game/BT_RewChallenge{sfx}',
                                 f'{pfx}THỬ HẠNG CAO' if lang == 'vi' else f'{pfx}RETRY HIGHER')])
        save_v8_i16(reader, out_root, lang, 'FxStage', f'Game/BT_RewUpgrade{sfx}',
                    [make_bt_rew(reader, f'Game/BT_RewUpgrade{sfx}',
                                 f'{pfx}NÂNG CẤP CHÌA' if lang == 'vi' else f'{pfx}UPGRADE KEY')])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/player_op', [make_player_op(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/SnowImgHit02', [make_snow_hit02(reader, lang)])
    for st_ent in STALKER_SPECS:
        save_v8_i16(reader, out_root, lang, 'FxStage', st_ent, [make_stalker_burst(reader, st_ent, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/S_Attack', [make_s_attack(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/S_Warning', [make_s_warning(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/BigBattleHint', [make_big_battle_hint(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/EscapeMark',
                [make_small_pill_tag((26, 13), 'THOÁT' if lang == 'vi' else 'EXIT', (12, 92, 178), (155, 232, 255), (255, 248, 120), max_size=7)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Game/ZzangMark', [make_zzang_mark(reader, lang)])
    for ms_i in (1, 2, 3):
        save_v8_i16(reader, out_root, lang, 'FxStage', f'StageClear/StageChangeMonSnow_0{ms_i}',
                    [make_stage_change_monsnow(reader, ms_i, lang)])

    # 6. FxStage Lobby & Shop stamps/icons
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/CoupleMatch_Back_02', [make_couple_match_back02(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/CoupleMatch_bt_no',
                [make_couple_match_heart_btn(reader, 'Lobby/CoupleMatch_bt_no', 'Không' if lang == 'vi' else 'No')])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/CoupleMatch_bt_yes',
                [make_couple_match_heart_btn(reader, 'Lobby/CoupleMatch_bt_yes', 'Có' if lang == 'vi' else 'Yes')])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/HC_MakeRoom_Bg',
                [make_cyan_header_dialog(reader, 'FxStage', 'Lobby/HC_MakeRoom_Bg',
                                         'TẠO PHÒNG' if lang == 'vi' else 'CREATE ROOM',
                                         wipe_box=(16, 12, 190, 54), sample_x=240, title_pos=(24, 16), max_size=20)])
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/HC_Mode_bt02',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/HC_Mode_bt02',
                                     'CHẾ ĐỘ GIẢI TRÍ' if lang == 'vi' else 'ARCADE MODE', 6, (108, 12, 152)))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/Monster_bt01',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/Monster_bt01',
                                     'ĐẤU QUÁI VẬT' if lang == 'vi' else 'MONSTER MODE', 7, (152, 56, 0)))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/Normal_bt01',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/Normal_bt01',
                                     'CHẾ ĐỘ THƯỜNG' if lang == 'vi' else 'NORMAL MODE', 7, (32, 115, 0)))
    for vcard_ent, vi_vc, en_vc in (
        ('Lobby/Normal_bt02', 'CHẾ ĐỘ THƯỜNG', 'NORMAL MODE'),
        ('Lobby/Battle_bt02', 'ĐỐI KHÁNG', 'BATTLE MODE'),
    ):
        vc_imgs = [im.copy() if im is not None else None for im in reader.load_i16('kr', 'FxStage', vcard_ent)]
        for vc_im in vc_imgs:
            if vc_im is None:
                continue
            w_vc, h_vc = vc_im.size
            n_vc = h_vc // 182
            for idx_vc in range(n_vc):
                yv0 = idx_vc * 182
                s_vc = vc_im.getpixel((14, yv0 + 20))[:3]
                is_grn = s_vc[1] > s_vc[2] + 30
                is_mag = s_vc[0] > 180 and s_vc[2] > 180
                is_dis = (idx_vc == 2 and n_vc == 5)
                fill_hgrad_from_col(vc_im, (12, yv0 + 10, w_vc - 12, yv0 + 46), 14)
                fg = (140, 196, 236) if is_dis else (255, 255, 255)
                st = (35, 108, 168) if is_dis else ((32, 115, 0) if is_grn else ((128, 12, 118) if is_mag else (12, 72, 148)))
                draw_centered_rgb(vc_im, (10, yv0 + 9, w_vc - 10, yv0 + 41), vi_vc if lang == 'vi' else en_vc,
                                  fill=fg, stroke_fill=st, stroke_width=2 if not is_dis else 1,
                                  max_size=13, min_size=9, font_path=FONT_BLACK)
        save_v8_i16(reader, out_root, lang, 'FxStage', vcard_ent, vc_imgs)
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/SuperF2_bt',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/SuperF2_bt',
                                     'SIÊU VÕ SĨ 2' if lang == 'vi' else 'SUPER FIGHTER 2', 7, (152, 52, 0)))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/Zzolman_bt',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/Zzolman_bt',
                                     'LÍNH NHỎ ĐI CHƠI' if lang == 'vi' else "ZZOLMAN'S OUT", 7, (148, 82, 0)))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/Popcade_bt',
                make_horiz_mode_card(reader, 'FxStage', 'Lobby/Popcade_bt',
                                     'POPCADE', 7, (148, 82, 0)))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/Cashback_Event_ToolTip', make_cashback_tooltip(reader, lang))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Lobby/WarriorGlobalBar_Tip', make_warrior_tooltip(reader, lang))

    save_v8_i16(reader, out_root, lang, 'FxStage', 'Shop/S_ItemSoldOut',
                [make_shop_soldout_stamp((57, 30), 'HẾT HÀNG' if lang == 'vi' else 'SOLD OUT', (232, 68, 18), (255, 196, 48))])
    hurry_im = Image.new('RGBA', (59, 60), (0, 0, 0, 0))
    hurry_lbl = 'SẮP HẾT' if lang == 'vi' else 'LOW STOCK'
    hurry_im.paste(make_shop_soldout_stamp((59, 30), hurry_lbl, (72, 224, 92), (255, 152, 28)), (0, 0))
    hurry_im.paste(make_shop_soldout_stamp((59, 30), hurry_lbl, (238, 48, 42), (255, 242, 68)), (0, 30))
    save_v8_i16(reader, out_root, lang, 'FxStage', 'Shop/S_ItemHurrySoldOut', [hurry_im])
    for s_ico, vi_i, en_i, bg_i in (
        ('Shop/S_IcoImpend', 'SẮP HẾT', 'LOW', (198, 52, 28)),
        ('Shop/S_IcoLimit', 'GIỚI HẠN', 'LIMIT', (24, 108, 198)),
        ('Shop/S_IcoLimit2', 'MUA GH', 'MAX BUY', (128, 52, 188)),
        ('Shop/S_IcoLottery', 'QUAY SỐ', 'LOTTO', (188, 112, 18)),
    ):
        w_i, h_i = reader.load_i16('kr', 'FxStage', s_ico)[0].size
        save_v8_i16(reader, out_root, lang, 'FxStage', s_ico,
                    [make_small_pill_tag((w_i, h_i), vi_i if lang == 'vi' else en_i, bg_i, (225, 242, 255), max_size=8)])

    # 7. fx Pack: CAMission, DTT, Fishing, Dialog, GreenPC, Item, Partners
    save_v8_i16(reader, out_root, lang, 'fx', 'CAMission/Back', [make_camission_back(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'CAMission/Img_PopUp', [make_camission_img_popup(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'CAMission/Stamp_Completion',
                make_camission_stamp(reader, 'CAMission/Stamp_Completion', lang))
    save_v8_i16(reader, out_root, lang, 'fx', 'CAMission/Stamp_Completion_Effect',
                make_camission_stamp(reader, 'CAMission/Stamp_Completion_Effect', lang))
    for cam_bt in (
        'CAMission/Bt_CaMission_Quest',
        'CAMission/Bt_CaMission_Quest2',
        'CAMission/Bt_CaMission_Quest_NoticeAdd',
        'CAMission/Bt_CaMission_Quest2_NoticeAdd',
    ):
        save_v8_i16(reader, out_root, lang, 'fx', cam_bt, [make_camission_quest_btn(reader, cam_bt, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_ImgLimited',
                [make_small_pill_tag((45, 13), 'GIỚI HẠN' if lang == 'vi' else 'LIMITED', (24, 98, 188), (165, 228, 255), max_size=8)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_ImgPointRewardComplet',
                [make_small_pill_tag((63, 19), 'ĐÃ NHẬN' if lang == 'vi' else 'CLAIMED', (88, 18, 18), (228, 52, 42), (255, 185, 95), max_size=9)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT_seasonShop/List_InPossession', [make_dtt_in_possession(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'FishingObjects/FishingToolBoxBuy',
                [make_nrow_hgrad_btn(reader, 'fx', 'FishingObjects/FishingToolBoxBuy',
                                     'MUA' if lang == 'vi' else 'BUY',
                                     (8, 102), 6, pad_y=(5, 5), max_size=13, min_size=9)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Dialog/2PW_Bgimg02',
                [make_cyan_header_dialog(reader, 'fx', 'Dialog/2PW_Bgimg02',
                                         'ĐỔI MẬT KHẨU CẤP 2' if lang == 'vi' else 'CHANGE 2ND PIN',
                                         wipe_box=(16, 14, 250, 56), sample_x=310, title_pos=(24, 17), max_size=19)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Dialog/2PW_Bgimg05',
                [make_cyan_header_dialog(reader, 'fx', 'Dialog/2PW_Bgimg05',
                                         'ĐỒNG Ý DÙNG THÔNG TIN' if lang == 'vi' else 'PRIVACY CONSENT',
                                         wipe_box=(16, 14, 415, 56), sample_x=430, title_pos=(24, 17), max_size=19)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Dialog/2PW_TapQna',
                [make_nrow_hgrad_btn(reader, 'fx', 'Dialog/2PW_TapQna',
                                     'HỎI/ĐÁP' if lang == 'vi' else 'Q&A',
                                     (6, 76), 5, pad_y=(3, 2), max_size=11, min_size=8)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Dialog/EscapeMazeEscaped', [make_escape_maze_escaped(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'GreenPC/GreenPC_BT01',
                [make_nrow_hgrad_btn(reader, 'fx', 'GreenPC/GreenPC_BT01',
                                     'TẠO ID EMAIL' if lang == 'vi' else 'CREATE EMAIL ID',
                                     (8, 141), 6, pad_y=(5, 5), max_size=12, min_size=8)])
    save_v8_i16(reader, out_root, lang, 'fx', 'GreenPC/GreenPC_BT03',
                [make_nrow_hgrad_btn(reader, 'fx', 'GreenPC/GreenPC_BT03',
                                     'ĐÓNG' if lang == 'vi' else 'CLOSE',
                                     (8, 141), 6, pad_y=(5, 5), max_size=13, min_size=9)])
    save_v8_i16(reader, out_root, lang, 'fx', 'Item/UserTitle', [make_user_title_icon(reader, lang)])
    for pt_tr in ('Partners/PartnersTrophy_Object', 'Partners/PartnersTrophy_Object02'):
        save_v8_i16(reader, out_root, lang, 'fx', pt_tr, [make_partners_trophy(reader, pt_tr, lang)])

    # 8. Inverted-Alpha UI Tooltips & DTT Buttons (preserve original inverted alpha stream byte-for-byte!)
    save_v8_i16(reader, out_root, lang, 'fx', 'Dialog/GachaponMileage_ToolTip',
                [make_gachapon_mileage_tooltip(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'FxDesktop', 'LobbySquare/LeftSideUI_Img_PCRoomToolTip',
                [make_pcroom_square_tooltip(reader, lang)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_BtBuyShop',
                [make_dtt_inv_btn(reader, 'DTT/DTT_BtBuyShop',
                                  'MUA NGAY' if lang == 'vi' else 'BUY NOW',
                                  8, 82, 7, 5, (158, 56, 24), (112, 72, 46), max_size=11)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_BtNoticeOk',
                [make_dtt_inv_btn(reader, 'DTT/DTT_BtNoticeOk',
                                  'ĐỒNG Ý' if lang == 'vi' else 'OK',
                                  8, 82, 10, 5, (22, 59, 165), (62, 74, 115), max_size=11)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_BtPointReward',
                [make_dtt_inv_btn(reader, 'DTT/DTT_BtPointReward',
                                  'NHẬN QUÀ' if lang == 'vi' else 'CLAIM',
                                  6, 63, 6, 5, (7, 92, 122), (18, 72, 82), max_size=10)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_BtRefreshHigh',
                [make_dtt_inv_btn(reader, 'DTT/DTT_BtRefreshHigh',
                                  'LÀM MỚI' if lang == 'vi' else 'REFRESH',
                                  33, 96, 32, 5, (72, 24, 145), (76, 66, 104), max_size=10)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_BtRefreshLower',
                [make_dtt_inv_btn(reader, 'DTT/DTT_BtRefreshLower',
                                  'LÀM MỚI' if lang == 'vi' else 'REFRESH',
                                  33, 96, 32, 5, (22, 55, 158), (62, 74, 115), max_size=10)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT/DTT_LockHelpBtn',
                [make_dtt_inv_btn(reader, 'DTT/DTT_LockHelpBtn',
                                  'Khóa là gì?' if lang == 'vi' else 'What is Lock?',
                                  26, 112, 26, 5, (145, 226, 255), (85, 130, 175), max_size=10)])
    save_v8_i16(reader, out_root, lang, 'fx', 'DTT_seasonShop/Btn_SeasonShop',
                [make_dtt_btn_season_shop(reader, lang)])


def build_all(kr_root: Path, out_root: Path, idf_mod, i16_mod, image_dirs=None, vn_root: Path = None,
              preview_dir: Path = None):
    reader = PackReader(kr_root, idf_mod, i16_mod, vn_root=vn_root)
    generated = {'vi': [], 'en': []}

    for lang in ('vi', 'en'):
        # --- A01: CustomMap/Normal_bt01_1 ---
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Normal_bt01_1', [make_normal_bt01_1(reader, lang)])

        # --- A02: Prepare/Roominfo_Normal_bt01 & Roominfo_Gametype_bt01 ---
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Roominfo_Normal_bt01',
                      make_roominfo_card(reader, 'Prepare/Roominfo_Normal_bt01',
                                         'CHẾ ĐỘ THƯỜNG' if lang == 'vi' else 'NORMAL MODE'))
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Roominfo_Gametype_bt01',
                      make_roominfo_card(reader, 'Prepare/Roominfo_Gametype_bt01',
                                         'LOẠI TRÒ CHƠI' if lang == 'vi' else 'GAME TYPE'))

        # --- A03 & Battle_bt01: Lobby/Gametype_bt01 & Battle_bt01 ---
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/Gametype_bt01', make_gametype_bt01(reader, lang))
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/Battle_bt01', make_battle_bt01(reader, lang))

        # --- A04: Lobby/Monster2_bt01[0..3] ---
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/Monster2_bt01', make_monster2_bt01(reader, lang))

        # --- A05: Lobby/new_bigAIBattleSeason2 & new_smallAIBattleSeason2 ---
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/new_bigAIBattleSeason2',
                      [make_season2_badge(reader, 'Lobby/new_bigAIBattleSeason2', lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/new_smallAIBattleSeason2',
                      [make_season2_badge(reader, 'Lobby/new_smallAIBattleSeason2', lang)])

        # --- A06: All 8 Character Filter Tabs ---
        tab_labels = (
            (('01', 'TẤT CẢ'), ('02', 'THƯỜNG'), ('03', 'CAO CẤP'), ('04', 'SIÊU CẤP'))
            if lang == 'vi' else
            (('01', 'ALL'), ('02', 'NORMAL'), ('03', 'LUXURY'), ('04', 'SUPER'))
        )
        for num, lbl in tab_labels:
            save_i16_imgs(out_root, lang, 'FxContents', f'CharacterSelectAll/CAStage_CharSetUpDlg_BT{num}',
                          [make_char_tab(reader, f'CharacterSelectAll/CAStage_CharSetUpDlg_BT{num}', lbl, small=True)])
            save_i16_imgs(out_root, lang, 'FxContents', f'CharacterSelectAll/CharSetUpDlg_BT{num}',
                          [make_char_tab(reader, f'CharacterSelectAll/CharSetUpDlg_BT{num}', lbl, small=False)])

        # --- A07: Prepare/CAStageMonster*, CAStage_Custom & Prepare/PRE_Img ---
        save_jpg(out_root, lang, 'FxMap', 'Prepare/CAStageMonster',
                 make_prepare_castage(reader, 'Prepare/CAStageMonster', lang, has_char_header=True))
        for m_ent in ('Prepare/CAStageMonster_1', 'Prepare/CAStageMonster_2', 'Prepare/CAStageMonster_3',
                      'Prepare/CAStage_Custom'):
            save_jpg(out_root, lang, 'FxMap', m_ent,
                     make_prepare_castage(reader, m_ent, lang, has_char_header=False))
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/PRE_Img', [make_pre_img(reader, lang)])

        # --- A08: In-Match Tutorials, NoticeDangerTile & Game/BtMypage ---
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserCtrl', [make_user_ctrl(reader, 'Game/UserCtrl', lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserCtrl2P', [make_user_ctrl(reader, 'Game/UserCtrl2P', lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserGuide', [make_user_guide(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserGuide2P', [make_user_guide_2p(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserBomb', [make_user_bomb(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/NoticeDangerTile', [make_notice_danger_tile(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/BtMypage',
                      [make_nrow_hgrad_btn(reader, 'FxStage', 'Game/BtMypage',
                                           'CÁ NHÂN' if lang == 'vi' else 'MY PAGE',
                                           (4, 67), 3, pad_y=(3, 3), max_size=10, min_size=7, font_path=FONT_CONDENSED)])

        # --- A09: Shop Sprites ---
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/ShopMainBG', [make_shop_main_bg(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_Main', [make_shop_s_main(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_IcoInfo', [make_s_ico_info(reader, lang)])
        char_lbl = 'CHỌN NHÂN VẬT' if lang == 'vi' else 'SELECT CHAR'
        # Preserve KR's white ▲ / ▼ arrow icons cleanly!
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_CharSelUp',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_CharSelUp', char_lbl,
                                          (14, 180), 12, max_size=11, arrow_src_x=(125, 136), arrow_dst_x=165)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_CharSelDown',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_CharSelDown', char_lbl, (18, 184), 14, max_size=11)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_BtSelecCharUp',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/S_BtSelecCharUp', char_lbl,
                                          (14, 176), 12, max_size=11, arrow_src_x=(121, 133), arrow_dst_x=162)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_BtSelecCharDown',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/S_BtSelecCharDown', char_lbl,
                                          (14, 176), 12, max_size=11, arrow_src_x=(121, 133), arrow_dst_x=162)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_Undo',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_Undo',
                                          'MẶC ĐỊNH' if lang == 'vi' else 'RESET', (12, 115), 8, max_size=11)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_Hide',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_Hide',
                                          'ẨN HẾT' if lang == 'vi' else 'HIDE ALL', (12, 115), 8, max_size=11)])
        # Wipe inner button all the way to w - 4 = 109 (sampling untouched x=109) so zero '력' bar remains!
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_OffCoupon_SC',
                      [make_nrow_hgrad_btn(reader, 'FxStage', 'Shop/BT_OffCoupon_SC',
                                           'NHẬP EVENT COUPON' if lang == 'vi' else 'ENTER EVENT COUPON',
                                           (5, 109), 109, pad_y=(5, 4), max_size=10, min_size=7, font_path=FONT_CONDENSED)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_OffCoupon',
                      [make_nrow_hgrad_btn(reader, 'FxStage', 'Shop/BT_OffCoupon',
                                           'NHẬP COUPON' if lang == 'vi' else 'ENTER COUPON',
                                           (5, 109), 109, pad_y=(5, 4), max_size=11, min_size=8, font_path=FONT_CONDENSED)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_ChargeCash', [make_bt_charge_cash(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_BtRechaCash', [make_s_bt_recha_cash(reader, lang)])
        marble_styles = (
            ((255, 255, 255), (145, 42, 0), 1),
            ((255, 255, 255), (155, 28, 0), 1),
            ((228, 195, 165), (120, 72, 32), 1),
            ((255, 255, 255), (145, 42, 0), 1),
        )
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/MarbleCoin_Bt_Bonus',
                      [make_nrow_hgrad_btn(reader, 'FxStage', 'Shop/MarbleCoin_Bt_Bonus',
                                           'CÓ' if lang == 'vi' else 'YES',
                                           (8, 50), 6, pad_y=(3, 3), max_size=10, min_size=8, styles=marble_styles)])
        for buy_ent in ('Shop/S_DlgBuy_CP_NewLine', 'Shop/S_DlgBuy_NewLine'):
            save_i16_imgs(out_root, lang, 'FxStage', buy_ent,
                          [make_cyan_header_dialog(reader, 'FxStage', buy_ent,
                                                   'MUA' if lang == 'vi' else 'BUY',
                                                   wipe_box=(16, 14, 185, 56), sample_x=240, title_pos=(24, 17), max_size=21)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_DlgRechargeCash',
                      [make_cyan_header_dialog(reader, 'FxStage', 'Shop/S_DlgRechargeCash',
                                               'NẠP XU' if lang == 'vi' else 'CHARGE NX',
                                               wipe_box=(18, 14, 220, 56), sample_x=280, title_pos=(24, 17), max_size=21)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_DlgCoupon_SC', [make_s_dlg_coupon_sc(reader, lang)])

        # --- A10: MyPage Sprites ---
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Stage_Pet', [make_mp_stage_pet(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Pet_Feed_Short',
                      [make_mp_pet_btn(reader, 'MyInfo/MP_Pet_Feed_Short', 'CHO\nĂN' if lang == 'vi' else 'FEED')])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Pet_LimitlessUnseal',
                      [make_mp_pet_btn(reader, 'MyInfo/MP_Pet_LimitlessUnseal',
                                       PET_LIMITLESS_UNSEAL_VI if lang == 'vi' else PET_LIMITLESS_UNSEAL_EN)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Pet_Unseal',
                      [make_mp_pet_btn(reader, 'MyInfo/MP_Pet_Unseal', 'GỠ ẤN' if lang == 'vi' else 'UNSEAL')])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtRank',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'MyInfo/MP_BtRank',
                                           'XEM HẠNG' if lang == 'vi' else 'RANKING',
                                           (6, 68), 5, pad_y=(3, 3), max_size=10, min_size=7, font_path=FONT_CONDENSED)])
        yel_btn_styles = (
            ((255, 238, 65), (10, 48, 118), 1),
            ((255, 248, 115), (8, 38, 106), 1),
            ((155, 198, 236), (26, 66, 130), 1),
            ((255, 238, 65), (10, 48, 118), 1),
            ((255, 238, 65), (10, 48, 118), 1),
        )
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtEmailID',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'MyInfo/MP_BtEmailID',
                                           'ĐĂNG KÝ ID EMAIL' if lang == 'vi' else 'REGISTER EMAIL ID',
                                           (24, 162), 20, pad_y=(5, 5), max_size=11, min_size=8, styles=yel_btn_styles)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtChangePW',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'MyInfo/MP_BtChangePW',
                                           'ĐỔI MẬT KHẨU' if lang == 'vi' else 'CHANGE PASSWORD',
                                           (16, 157), 14, pad_y=(5, 5), max_size=11, min_size=8, styles=yel_btn_styles)])
        mp_char_lbl = 'CHỌN NHÂN VẬT' if lang == 'vi' else 'SELECT CHARACTER'
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtSelChaDown',
                      [make_4row_blue_btn(reader, 'FxDesktop', 'MyInfo/MP_BtSelChaDown', mp_char_lbl, (18, 184), 14, max_size=11)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtSelChaUp',
                      [make_4row_blue_btn(reader, 'FxDesktop', 'MyInfo/MP_BtSelChaUp', mp_char_lbl,
                                          (16, 186), 14, max_size=11, arrow_src_x=(142, 152), arrow_dst_x=172)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtSelChaUp2',
                      [make_4row_blue_btn(reader, 'FxDesktop', 'MyInfo/MP_BtSelChaUp2', mp_char_lbl,
                                          (16, 186), 14, max_size=11, arrow_src_x=(142, 152), arrow_dst_x=172)])
        for st_ent in ('MyInfo/MP_Stage', 'MyInfo/MP_Stage_2', 'MyInfo/UP_Stage'):
            save_i16_imgs(out_root, lang, 'FxDesktop', st_ent, [make_mp_stage_main(reader, st_ent, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Quest', [make_mp_quest(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Tab_MyItem_2', make_mp_tab_myitem_2(reader, lang))
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackLadderRecord',
                      [make_mp_record_bg(reader, 'MyInfo/MP_BackLadderRecord', lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackWinningRecord',
                      [make_mp_record_bg(reader, 'MyInfo/MP_BackWinningRecord', lang)])

        # --- A11: Login & Lobby Sprites ---
        for entry, lbl in (
            ('LoginStage/LO_SerDre', 'DREAM'),
            ('LoginStage/LO_SerHa', 'HAPPY'),
            ('LoginStage/LO_SerDre2P', 'DREAM'),
            ('LoginStage/LO_SerHa2P', 'HAPPY'),
        ):
            save_i16_imgs(out_root, lang, 'FxDesktop', entry, [make_login_server_btn(reader, entry, lbl)])
        for lt in ('LO_LogTable00', 'LO_LogTable01'):
            save_i16_imgs(out_root, lang, 'FxDesktop', f'LoginStage/{lt}', [make_login_table(reader, lt, lang)])
        create_lbl = 'TẠO PHÒNG' if lang == 'vi' else 'CREATE ROOM'
        quick_lbl = 'CHƠI NHANH' if lang == 'vi' else 'QUICK PLAY'
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/LB_Bt_T_CreateRenew',
                      [make_lobby_striped_cta(reader, 'FxStage', 'Lobby/LB_Bt_T_CreateRenew', create_lbl)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/LB_Bt_T_QuickJoinRenew',
                      [make_lobby_striped_cta(reader, 'FxStage', 'Lobby/LB_Bt_T_QuickJoinRenew', quick_lbl)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'LobbySquare/RoomUI_Bt_CreateRoom',
                      [make_lobby_striped_cta(reader, 'FxDesktop', 'LobbySquare/RoomUI_Bt_CreateRoom', create_lbl)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'LobbySquare/RoomUI_Bt_QuickJoin',
                      [make_lobby_striped_cta(reader, 'FxDesktop', 'LobbySquare/RoomUI_Bt_QuickJoin', quick_lbl)])

        # --- A12: Pack Dialogs ---
        for tl_ent in ('Dialog/Dlg_TLShop_Bg', 'Dialog/Dlg_TLShop_Bg_PCRoom'):
            save_i16_imgs(out_root, lang, 'fx', tl_ent, [make_tlshop_bg(reader, tl_ent, lang)])
        save_i16_imgs(out_root, lang, 'fx', 'Dialog/DlgEmailIDBt_Make',
                      [make_nrow_hgrad_btn(reader, 'fx', 'Dialog/DlgEmailIDBt_Make',
                                           'TẠO ID EMAIL' if lang == 'vi' else 'CREATE EMAIL ID',
                                           (8, 123), 7, pad_y=(5, 5), max_size=12, min_size=8)])
        save_i16_imgs(out_root, lang, 'fx', 'Dialog/DlgEmailIDBt_IDMapping',
                      [make_nrow_hgrad_btn(reader, 'fx', 'Dialog/DlgEmailIDBt_IDMapping',
                                           'GỘP ID GAME' if lang == 'vi' else 'LINK GAME ID',
                                           (8, 123), 7, pad_y=(4, 4), max_size=12, min_size=8)])
        save_i16_imgs(out_root, lang, 'fx', 'Dialog/BtMyPage',
                      [make_nrow_hgrad_btn(reader, 'fx', 'Dialog/BtMyPage',
                                           'TRANG CÁ NHÂN' if lang == 'vi' else 'GO TO MY PAGE',
                                           (10, 152), 8, pad_y=(5, 5), max_size=13, min_size=9)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'Quest/Quest_2009_12_17_BT', make_quest_2009_bt(reader, lang))

        # --- GROUP B1: Solid-Cyan Headers & All 9 Folder Tabs ---
        for cr_ent in ('Lobby/Dlg_Creat_MS2', 'Lobby/Dlg_Creat_MS2_Extension', 'Lobby/Dlg_Creat',
                       'Lobby/Dlg_Creat-SF', 'Lobby/Dlg_Creat_MS2_LGU', 'Lobby/Dlg_LB-MMCreate'):
            save_i16_imgs(out_root, lang, 'FxStage', cr_ent,
                          [make_cyan_header_dialog(reader, 'FxStage', cr_ent, create_lbl,
                                                   wipe_box=(16, 12, 175, 54), sample_x=220, title_pos=(24, 16), max_size=21)])
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Dlg_PRE-MMRoominfo',
                      [make_cyan_header_dialog(reader, 'FxMap', 'Prepare/Dlg_PRE-MMRoominfo',
                                               'ĐỔI THÔNG TIN PHÒNG' if lang == 'vi' else 'EDIT ROOM INFO',
                                               wipe_box=(16, 12, 210, 54), sample_x=260, title_pos=(22, 17), max_size=19)])
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Dlg_PRE-SelMap_Renew',
                      [make_cyan_header_dialog(reader, 'FxMap', 'Prepare/Dlg_PRE-SelMap_Renew',
                                               'CHỌN BẢN ĐỒ' if lang == 'vi' else 'SELECT MAP',
                                               wipe_box=(16, 12, 210, 54), sample_x=260, title_pos=(22, 16), max_size=20)])
        save_i16_imgs(out_root, lang, 'FxContents', 'SandBox/DlgSandBox_Bg', [make_sandbox_bg(reader, lang)])
        sandbox_tabs = (
            ('SandBox/DlgSandBox_TabRecommend', 'GỢI Ý' if lang == 'vi' else 'RECOMMEND'),
            ('SandBox/DlgSandBox_TabMapOption', 'THUỘC TÍNH' if lang == 'vi' else 'OPTIONS'),
            ('SandBox/DlgSandBox_TapChooseMap', 'CHỌN MAP' if lang == 'vi' else 'SELECT MAP'),
        )
        for t_ent, t_lbl in sandbox_tabs:
            save_i16_imgs(out_root, lang, 'FxContents', t_ent,
                          [make_folder_tab_97x209(reader, 'FxContents', t_ent, t_lbl)])
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Dlg_PRE-SelMapBt_ListAll',
                      [make_nrow_hgrad_btn(reader, 'FxMap', 'Prepare/Dlg_PRE-SelMapBt_ListAll',
                                           'XEM TẤT CẢ' if lang == 'vi' else 'VIEW ALL',
                                           (8, 116), 6, pad_y=(4, 4), max_size=11, min_size=8)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Popup_BG',
                      [make_cyan_header_dialog(reader, 'fx', 'CustomMap/Popup_BG',
                                               'DANH SÁCH MAP SÁNG TẠO' if lang == 'vi' else 'CREATOR MAP LIST',
                                               wipe_box=(16, 12, 330, 55), sample_x=420, title_pos=(24, 17), max_size=20)])
        cmap_tabs = (
            ('CustomMap/Tab_Newmap', 'MAP MỚI' if lang == 'vi' else 'NEW MAPS'),
            ('CustomMap/Tab_Festa', 'FESTA'),
            ('CustomMap/Tab_Best', 'HAY NHẤT' if lang == 'vi' else 'BEST'),
            ('CustomMap/Tab_Good', 'YÊU THÍCH' if lang == 'vi' else 'LIKED'),
            ('CustomMap/Tab_MyPC', 'MÁY TÍNH' if lang == 'vi' else 'MY PC'),
            ('CustomMap/Tab_Search', 'TÌM KIẾM' if lang == 'vi' else 'SEARCH'),
        )
        for t_ent, t_lbl in cmap_tabs:
            save_i16_imgs(out_root, lang, 'fx', t_ent,
                          [make_folder_tab_97x209(reader, 'fx', t_ent, t_lbl)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Popup_Save_cut',
                      [make_cyan_header_dialog(reader, 'fx', 'CustomMap/Popup_Save_cut',
                                               'Lưu Map' if lang == 'vi' else 'Save Map',
                                               wipe_box=(16, 13, 195, 53), sample_x=250, title_pos=(24, 16), max_size=21)])

        # --- GROUP B2: Master Clean 102x150 Blank KR Button Family (11 buttons!) ---
        master_btns = (
            ('FxContents', 'SandBox/DlgSandBox_Btok', 'OK', 'OK'),
            ('FxContents', 'SandBox/DlgSandBox_BtCancel', 'HỦY', 'CANCEL'),
            ('FxContents', 'SandBox/BTReset', 'MỞ MAP', 'LOAD'),
            ('fx', 'CustomMap/Btn_Close', 'ĐÓNG', 'CLOSE'),
            ('fx', 'CustomMap/Btn_Cancle', 'HỦY', 'CANCEL'),
            ('fx', 'CustomMap/DropSetting_Btn_Ok', 'ÁP DỤNG', 'APPLY'),
            ('fx', 'CustomMap/DropSetting_Btn_Cancle', 'ĐÓNG', 'CLOSE'),
            ('fx', 'CustomMap/Btn_confirm', 'ÁP DỤNG', 'APPLY'),
            ('fx', 'CustomMap/Btn_popup_save', 'LƯU', 'SAVE'),
            ('FxDesktop', 'Etc/BtCancel', 'HỦY', 'CANCEL'),
            ('FxDesktop', 'Etc/BtClose', 'ĐÓNG LẠI', 'CLOSE'),
        )
        for b_pack, b_ent, vi_lbl, en_lbl in master_btns:
            save_i16_imgs(out_root, lang, b_pack, b_ent,
                          [make_from_master_102x150(reader, vi_lbl if lang == 'vi' else en_lbl)])

        # --- GROUP B3: Room / CustomMap / GlobalUI Buttons & 27 Character Banners ---
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_CustomMap',
                      [make_nrow_hgrad_btn(reader, 'fx', 'CustomMap/Btn_CustomMap',
                                           'MAP SÁNG TẠO' if lang == 'vi' else 'CREATOR MAP',
                                           (6, 118), 5, pad_y=(5, 5), max_size=12, min_size=8)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_OriginalMap',
                      [make_nrow_hgrad_btn(reader, 'fx', 'CustomMap/Btn_OriginalMap',
                                           'MAP GỐC' if lang == 'vi' else 'ORIGINAL MAP',
                                           (8, 116), 6, pad_y=(5, 5), max_size=12, min_size=8)])
        chk_styles = [((255, 255, 255), (10, 62, 138), 1)] * 4
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_ViewBrick_on',
                      [make_nrow_hgrad_btn(reader, 'fx', 'CustomMap/Btn_ViewBrick_on',
                                           'XEM KHỐI' if lang == 'vi' else 'BRICKS',
                                           (22, 78), 78, pad_y=(3, 3), max_size=9, min_size=7,
                                           styles=chk_styles, font_path=FONT_CONDENSED)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_ViewPoint_On',
                      [make_nrow_hgrad_btn(reader, 'fx', 'CustomMap/Btn_ViewPoint_On',
                                           'TỌA ĐỘ' if lang == 'vi' else 'COORDS',
                                           (22, 78), 78, pad_y=(3, 3), max_size=9, min_size=7,
                                           styles=chk_styles, font_path=FONT_CONDENSED)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_Guide', [make_btn_guide(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxContents', 'SandBox/PRE_Bt_Setupmap',
                      [make_nrow_hgrad_btn(reader, 'FxContents', 'SandBox/PRE_Bt_Setupmap',
                                           'CÀI ĐẶT MAP' if lang == 'vi' else 'MAP SETUP',
                                           (8, 115), 6, pad_y=(6, 6), max_size=13, min_size=9)])
        menu_styles = (
            ((255, 255, 255), (18, 82, 0), 1),
            ((255, 255, 255), (12, 68, 0), 1),
            ((185, 225, 165), (42, 96, 22), 1),
            ((255, 255, 255), (18, 82, 0), 1),
            ((255, 255, 255), (18, 82, 0), 1),
        )
        save_i16_imgs(out_root, lang, 'FxDesktop', 'GlobalUI/BtMenu',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'GlobalUI/BtMenu',
                                           'TÙY CHỌN' if lang == 'vi' else 'MENU',
                                           (5, 64), 4, pad_y=(5, 3), max_size=10, min_size=7,
                                           styles=menu_styles, font_path=FONT_CONDENSED)])
        for g_ent, vi_lbl, en_lbl in (
            ('GlobalUI/BtShop', 'SIÊU THỊ', 'SHOP'),
            ('GlobalUI/BtLobby', 'ĐẠI SẢNH', 'LOBBY'),
            ('GlobalUI/BtSquare', 'Q.TRƯỜNG', 'TOWN'),
        ):
            save_i16_imgs(out_root, lang, 'FxDesktop', g_ent,
                          [make_nrow_hgrad_btn(reader, 'FxDesktop', g_ent,
                                               vi_lbl if lang == 'vi' else en_lbl,
                                               (5, 58), 4, pad_y=(5, 3), max_size=10, min_size=7,
                                               font_path=FONT_CONDENSED)])

        for ch_name, vi_t, vi_s, en_t, en_s in S_CHA_SPECS:
            save_i16_imgs(out_root, lang, 'FxContents', f'CharacterSelect/{ch_name}',
                          [make_s_cha_banner(reader, ch_name,
                                             vi_t if lang == 'vi' else en_t,
                                             vi_s if lang == 'vi' else en_s)])
            if ch_name != 'S_ChaRandom':
                ci_entry = 'Etc/ChaInfo_Char' + ch_name[len('S_Cha'):]
                kr_ci = reader.load_i16('kr', 'FxDesktop', ci_entry)[0]
                save_i16_imgs(out_root, lang, 'FxDesktop', ci_entry,
                              [make_chainfo_banner(kr_ci, ch_name,
                                                   vi_t if lang == 'vi' else en_t,
                                                   vi_s if lang == 'vi' else en_s)])

        # --- GROUP C: Wave 1B V7 Deep Sub-Tab, Locker, Empty-Slot & Stage 13 HUD Polish ---
        for empty_ent in ('MyInfo/MP_Back_CharDeco', 'MyInfo/MP_Back_Emotion'):
            save_i16_imgs(out_root, lang, 'FxDesktop', empty_ent,
                          [make_mp_empty_grid(reader, empty_ent, lang)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/ListBG_Empty',
                      [make_custommap_listbg_empty(reader, lang)])
        for se_ent in ('Shop/S_EmptyItem', 'Shop/S_EmptyItemNew'):
            save_i16_imgs(out_root, lang, 'FxStage', se_ent,
                          [make_shop_empty_item(reader, se_ent, lang)])

        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_DigOutbox',
                      [make_cyan_header_dialog(reader, 'FxDesktop', 'MyInfo/MP_DigOutbox',
                                               'KHO TẠM' if lang == 'vi' else 'LOCKER',
                                               wipe_box=(16, 14, 175, 54), sample_x=240, title_pos=(22, 17), max_size=20)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_TabBar-MyItemOutbox',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'MyInfo/MP_TabBar-MyItemOutbox',
                                           'KHO TẠM' if lang == 'vi' else 'LOCKER',
                                           (5, 67), 4, pad_y=(3, 3), max_size=11, min_size=8,
                                           styles=ORANGE_5ROW_STYLES, font_path=FONT_BLACK)])
        for notice_ent in ('MyInfo/MP_DigItemMove', 'MyInfo/MP_DigSubscription-cancel'):
            save_i16_imgs(out_root, lang, 'FxDesktop', notice_ent,
                          [make_cyan_header_dialog(reader, 'FxDesktop', notice_ent,
                                                   'THÔNG BÁO' if lang == 'vi' else 'NOTICE',
                                                   wipe_box=(16, 14, 150, 55), sample_x=240, title_pos=(22, 17), max_size=20)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BtItemMove',
                      [make_from_master_102x150(reader, 'CHUYỂN ĐỒ' if lang == 'vi' else 'MOVE ITEM')])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Pet_Lockclear',
                      [make_mp_pet_orange_icon_btn(reader, 'MyInfo/MP_Pet_Lockclear',
                                                   'GỠ ẤN' if lang == 'vi' else 'UNSEAL', 82)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Pet_feed',
                      [make_mp_pet_orange_icon_btn(reader, 'MyInfo/MP_Pet_feed',
                                                   'CHO ĂN' if lang == 'vi' else 'FEED', 78)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Partnership_BT01',
                      [make_nrow_hgrad_btn(reader, 'FxDesktop', 'MyInfo/MP_Partnership_BT01',
                                           'ĐỐI TÁC?' if lang == 'vi' else 'PARTNER?',
                                           (6, 96), 5, pad_y=(3, 3), max_size=11, min_size=8, font_path=FONT_BLACK)])

        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackCASnKorea',
                      [make_mp_back_casn(reader, lang, is_2p=False)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackCASnKorea_2P',
                      [make_mp_back_casn(reader, lang, is_2p=True)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackLadderSnKorea',
                      [make_mp_back_ladder_sn(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackLadderSnKoreaNoSeason',
                      [make_mp_back_ladder_sn(reader, lang, no_season=True)])
        for pop_ent, vi_lbl, en_lbl in (
            ('UX/Bt_PopUp02', 'Siêu cấp', 'Ladder'),
            ('UX/Bt_PopUp06', 'Vua siêu cấp', 'Ladder Champ'),
        ):
            save_i16_imgs(out_root, lang, 'FxDesktop', pop_ent,
                          make_channel_popup_btn(reader, pop_ent, vi_lbl if lang == 'vi' else en_lbl))
        save_i16_imgs(out_root, lang, 'FxContents', 'UXMatching/RoomUI_Bt_MoveLadder',
                      [make_move_ladder_btn(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxContents', 'WeeklyLadder/RoomUI_Bt_WeeklyLadder',
                      [make_weekly_ladder_btn(reader, 'WeeklyLadder/RoomUI_Bt_WeeklyLadder', lang, is_weekly_label=True)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Btn_ladder',
                      [make_custommap_ladder_btn(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/LadderResultBg01',
                      [make_ladder_result_bg(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackWinnigSeason',
                      [make_mp_back_winning_sn(reader, lang)])

        for g_ent in ('Game/GameStageItem', 'Game/GameStageItem_LGU'):
            save_i16_imgs(out_root, lang, 'FxStage', g_ent, make_game_stage_item(reader, g_ent, lang))

        for hc_ent, vi_lbl, en_lbl in (
            ('HiddenCatch/HC_Challenge_bt', 'THỬ THÁCH', 'CHALLENGE'),
            ('HiddenCatch/HC_Coin_bt', 'DÙNG XU', 'USE COIN'),
        ):
            save_i16_imgs(out_root, lang, 'FxHiddenCatch', hc_ent,
                          [make_nrow_hgrad_btn(reader, 'FxHiddenCatch', hc_ent,
                                               vi_lbl if lang == 'vi' else en_lbl,
                                               (8, 94), 6, pad_y=(4, 4), max_size=12, min_size=8,
                                               styles=ORANGE_5ROW_STYLES, font_path=FONT_BLACK)])
        save_i16_imgs(out_root, lang, 'fx', 'Dialog/MP_Back_GuildChange',
                      [make_mp_back_guild_change(reader, lang)])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Txt_Upload',
                      [make_transparent_badge_txt((83, 27), 'ĐANG TẢI' if lang == 'vi' else 'UPLOADING')])
        save_i16_imgs(out_root, lang, 'fx', 'CustomMap/Txt_confirm',
                      [make_transparent_badge_txt((64, 28), 'ĐANG XÉT' if lang == 'vi' else 'CHECKING')])

        # --- GROUP D & E: V8 Zero-Defect Additions ---
        build_v8_additions(reader, out_root, lang)

        # --- GROUP F: P533 Matched Exit Dialog Buttons & Aligned UXMatching LED Team Buttons ---
        relogin_im, gameout_im = make_relogin_gameout_pair(reader, lang)
        save_i16_imgs(out_root, lang, 'FxDesktop', 'UX/Dlg_LB-Relogin_Bt', [relogin_im])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'UX/Dlg_LB-GameOut_Bt', [gameout_im])
        for base_ent, vi_lbl, en_lbl in (
            ('UXMatching/Bt_SerTeam', 'TRỘN ĐỘI', 'MIX TEAM'),
            ('UXMatching/Bt_SerTeam2', 'ĐỘI 2P', '2P TEAM'),
            ('UXMatching/Bt_SerTeam3', 'ĐỘI 3P', '3P TEAM'),
            ('UXMatching/Bt_SerTeam4', 'ĐỘI 4P', '4P TEAM'),
        ):
            lbl = vi_lbl if lang == 'vi' else en_lbl
            for suffix in ('', '_Active', '_Active_Ani', '_Inactive'):
                ent = f'{base_ent}{suffix}'
                save_i16_imgs(out_root, lang, 'FxContents', ent, [make_serteam_led_btn(reader, ent, lbl)])

    # --- Language-specific backgrounds ---
    # VI: Lobby/CAStage*, LoginStage/CAStage (Prepare/CAStage VI uses verified-clean vn-116!)
    for entry in ('Lobby/CAStage', 'Lobby/CAStageRenew', 'Lobby/CAStage_Ladder'):
        save_jpg(out_root, 'vi', 'FxStage', entry, make_lobby_castage_vi(reader, entry))
    save_jpg(out_root, 'vi', 'FxDesktop', 'LoginStage/CAStage', make_login_castage_vi(reader))

    # EN: Prepare/CAStage
    save_jpg(out_root, 'en', 'FxMap', 'Prepare/CAStage',
             make_prepare_castage(reader, 'Prepare/CAStage', 'en', has_char_header=True))

    for lang in ('vi', 'en'):
        files = sorted(f for f in (out_root / lang).rglob('*') if f.is_file())
        print(f'Generated {lang}: {len(files)} sprite files')
        generated[lang] = files

    if preview_dir:
        preview_dir.mkdir(parents=True, exist_ok=True)
        for lang in ('vi', 'en'):
            im = Image.open(out_root / lang / 'FxStage/Shop/ShopMainBG/0.png')
            im.convert('RGB').crop((10, 120, 420, 270)).save(preview_dir / f'preview_{lang}_ShopMainBG_crop.png')
        print(f'Saved visual previews in {preview_dir}')
    return generated


def main():
    import importlib
    boom = player.common_checkout().parent.parent
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--polish', type=Path, default=boom / 'work/l10n-polish-95')
    ap.add_argument('--kr', type=Path, default=boom / 'clients/kr-00967')
    ap.add_argument('--vn', type=Path, default=boom / 'clients/vn-116')
    ap.add_argument('--out', type=Path, required=True)
    ap.add_argument('--preview', type=Path)
    args = ap.parse_args()
    sys.path.insert(0, str(args.polish / 'tools'))
    idf_mod = importlib.import_module('idf')
    i16_mod = importlib.import_module('i16')
    sys.path.pop(0)
    build_all(args.kr, args.out, idf_mod, i16_mod, vn_root=args.vn, preview_dir=args.preview)


if __name__ == '__main__':
    main()
