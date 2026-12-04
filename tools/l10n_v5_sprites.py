#!/usr/bin/env python3
"""Generate all V5 UI/UX polish and remaining P0 localized sprites (VI & EN).

Reads base sprites from KR 00967 packs (and v4 packs where existing VI/EN base
artwork is kept and refined), renders crisp Vietnamese/English text matching
Boom Online's button/banner palettes, preserves exact I16 dimensions and alpha
channel constraints (binary alpha for '24' I16, original alpha preserved for
RGB-under-alpha-0 sprites like ShopMainBG), and writes PNG/JPG replacements in
l10n_build.py's image-dir layout:
  <out>/<lang>/<pack>/<entry>/<subidx>.png   (for I16 sprites)
  <out>/<lang>/<pack>/<entry>.jpg            (for JPEG backgrounds)
"""
import argparse
import io
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
import player_package as player  # noqa: E402

FONT_BOLD = '/usr/share/fonts/noto/NotoSans-Bold.ttf'
FONT_BLACK = '/usr/share/fonts/noto/NotoSans-Black.ttf'
FONT_DEJAVU = '/usr/share/fonts/TTF/DejaVuSans-Bold.ttf'

_FONT_CACHE = {}


def get_font(path: str, size: int) -> ImageFont.FreeTypeFont:
    k = (path, size)
    if k not in _FONT_CACHE:
        _FONT_CACHE[k] = ImageFont.truetype(path, size)
    return _FONT_CACHE[k]


def fit_font(text: str, max_w: int, max_h: int, max_size: int, min_size: int = 8, font_path: str = FONT_BOLD):
    probe = ImageDraw.Draw(Image.new('RGBA', (1, 1)))
    for sz in range(max_size, min_size - 1, -1):
        f = get_font(font_path, sz)
        bb = probe.textbbox((0, 0), text, font=f, stroke_width=1)
        if (bb[2] - bb[0]) <= max_w and (bb[3] - bb[1]) <= max_h:
            return f
    return get_font(font_path, min_size)


def draw_centered_rgb(img: Image.Image, box, text: str, fill, stroke_fill=None, stroke_width=1,
                      max_size=14, min_size=8, font_path=FONT_BOLD, shadow=None, dy=0):
    """Draw anti-aliased text centered inside box onto RGB/RGBA image while keeping alpha untouched."""
    x0, y0, x1, y1 = box
    w, h = x1 - x0, y1 - y0
    f = fit_font(text, w - 2, h - 1, max_size, min_size, font_path)
    # Render on RGBA overlay and alpha_composite onto RGB base so binary alpha is never polluted
    rgb = img.convert('RGB')
    ov = Image.new('RGBA', img.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    bb = dr.textbbox((0, 0), text, font=f, stroke_width=stroke_width if stroke_fill else 0)
    tw, th = bb[2] - bb[0], bb[3] - bb[1]
    tx = x0 + (w - tw) // 2 - bb[0]
    ty = y0 + (h - th) // 2 - bb[1] + dy
    if shadow:
        dr.text((tx + shadow[0], ty + shadow[1]), text, font=f, fill=shadow[2])
    if stroke_fill and stroke_width > 0:
        dr.text((tx, ty), text, font=f, fill=fill, stroke_width=stroke_width, stroke_fill=stroke_fill)
    else:
        dr.text((tx, ty), text, font=f, fill=fill)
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


def fill_hgrad_from_col(img: Image.Image, box, sample_x: int):
    """Fill box horizontally using vertical gradient sampled at column sample_x (preserves alpha)."""
    x0, y0, x1, y1 = box
    px = img.load()
    for y in range(y0, y1):
        c = px[sample_x, y]
        for x in range(x0, x1):
            if img.mode == 'RGBA':
                px[x, y] = (c[0], c[1], c[2], px[x, y][3])
            else:
                px[x, y] = c[:3]


def fill_solid_keep_alpha(img: Image.Image, box, rgb_color):
    x0, y0, x1, y1 = box
    px = img.load()
    r, g, b = rgb_color
    for y in range(y0, y1):
        for x in range(x0, x1):
            if img.mode == 'RGBA':
                px[x, y] = (r, g, b, px[x, y][3])
            else:
                px[x, y] = (r, g, b)


class PackReader:
    def __init__(self, kr_root: Path, idf_mod, i16_mod, image_dirs=None, vn_root: Path = None):
        self.kr_root = kr_root
        self.idf = idf_mod
        self.i16 = i16_mod
        self.image_dirs = image_dirs or {}
        self.vn_root = vn_root
        self._idx = {}
        self._vn_map = None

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
        hit = self._vn_map.get(entry)
        if not hit:
            return None
        idd_p, e = hit
        with idd_p.open('rb') as f:
            f.seek(e[1])
            return self.idf.unpack_entry(e[0], f.read(e[2]), e[3], e[4])

    def read_blob(self, source: str, pack: str, entry: str) -> bytes:
        if source == 'vi':
            vn_b = self._get_vn_blob(entry)
            if vn_b is not None:
                return vn_b
        ents, idd_p = self._get_kr_index(self.kr_root, pack)
        e = ents[entry]
        with idd_p.open('rb') as f:
            f.seek(e[1])
            return self.idf.unpack_entry(e[0], f.read(e[2]), e[3], e[4])

    def load_i16(self, source: str, pack: str, entry: str):
        if source in self.image_dirs:
            d = self.image_dirs[source] / pack / entry
            if d.is_dir() and any(d.glob('*.png')):
                pngs = sorted(d.glob('*.png'), key=lambda p: int(p.stem))
                return [Image.open(p).convert('RGBA') for p in pngs]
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

    def load_jpg(self, source: str, pack: str, entry: str) -> Image.Image:
        if source in self.image_dirs:
            jpg = self.image_dirs[source] / pack / (entry + '.jpg')
            if jpg.is_file():
                return Image.open(jpg).convert('RGB')
        return Image.open(io.BytesIO(self.read_blob(source, pack, entry))).convert('RGB')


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


# --- 3x5 / 4x7 crisp pixel font for S_IcoInfo (11px tall atlas!) ---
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
    """Draw razor-sharp pixel-art text with 1px dark blue outline inside [x0..x1, 0..11]."""
    # Clear slot first
    px = im.load()
    for y in range(im.height):
        for x in range(x0, x1):
            px[x, y] = (0, 0, 0, 0)
    # Build 1-bit glyph bitmap
    glyphs = [PIXEL_GLYPHS_5[ch] for ch in text]
    total_w = sum(len(g[0]) for g in glyphs) + max(0, len(glyphs) - 1)
    # Center inside [x0+1 .. x1-1] leaving room for 1px outline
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
    # Draw outline first
    for gx, gy in fg_pts:
        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                if dx == 0 and dy == 0:
                    continue
                nx, ny = gx + dx, gy + dy
                if x0 <= nx < x1 and 0 <= ny < im.height and (nx, ny) not in fg_pts:
                    px[nx, ny] = (*outline, 255)
    # Draw gradient foreground
    for gx, gy in fg_pts:
        t = (gy - sy) / 4.0
        col = tuple(int(fg_top[i] * (1 - t) + fg_bot[i] * t) for i in range(3))
        px[gx, gy] = (*col, 255)


def make_s_ico_info(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/S_IcoInfo')[0].copy()
    # Keep x=0..166 (ALL 20 original digits: cyan 0..9 AND pink 0..9!) untouched!
    # Frame 20 (x=166..176): days unit
    draw_pixel_tag(im, 166, 176, 'NG' if lang == 'vi' else 'D')
    # Frame 21 (x=176..197): % OFF discount tag (pink-tinted gradient matching pink digits!)
    draw_pixel_tag(im, 176, 197, '%OFF', fg_top=(255, 240, 248), fg_bot=(255, 175, 220), outline=(42, 32, 118))
    # Frame 22 (x=197..207): pieces unit
    draw_pixel_tag(im, 197, 207, 'CAI' if lang == 'vi' else 'EA')
    return im


def make_shop_main_bg(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', 'Shop/ShopMainBG')[0].copy()
    orig_alpha = im.split()[3]
    rgb = im.convert('RGB')
    dr = ImageDraw.Draw(rgb)
    # Cleanly repaint the inner speech-bubble oval (preserving its crisp outer border & tail!)
    # Bubble interior is approximately x=28..162, y=156..234, smooth pale-blue vertical gradient.
    px = rgb.load()
    for y in range(155, 236):
        # Sample clean pale-blue pixel near left/right edge of bubble where no dark text exists
        # At x=35 (or x=158), check if it's light blue
        t = max(0.0, min(1.0, (y - 155) / 80.0))
        bg = (int(176 * (1 - t) + 156 * t), int(210 * (1 - t) + 193 * t), int(236 * (1 - t) + 225 * t))
        for x in range(30, 160):
            # Inside ellipse centered at (95, 194), rx=63, ry=40
            dx = (x - 95) / 62.0
            dy = (y - 194) / 39.0
            if dx * dx + dy * dy <= 1.0:
                px[x, y] = bg
    lines = ['Chơi vui hơn', 'với vật phẩm!'] if lang == 'vi' else ['More fun', 'with items!']
    f = get_font(FONT_BLACK, 16 if lang == 'vi' else 18)
    y_start = 173 if lang == 'vi' else 170
    line_gap = 22 if lang == 'vi' else 24
    for idx, line in enumerate(lines):
        bb = dr.textbbox((0, 0), line, font=f)
        tw = bb[2] - bb[0]
        tx = 95 - tw // 2 - bb[0]
        ty = y_start + idx * line_gap - bb[1]
        # Crisp white glow + deep navy fill matching Boom style
        dr.text((tx, ty + 1), line, font=f, fill=(230, 245, 255))
        dr.text((tx, ty), line, font=f, fill=(10, 48, 128))
    r, g, b = rgb.split()
    return Image.merge('RGBA', (r, g, b, orig_alpha))


def make_4row_blue_btn(reader: PackReader, pack: str, entry: str, text: str,
                       x_clear, sample_x: int, max_size=12, keep_arrow=False):
    im = reader.load_i16('kr', pack, entry)[0].copy()
    w, h = im.size
    row_h = h // 4
    # Styles per row: 0=normal, 1=hover/active, 2=disabled, 3=pressed/alt
    styles = [
        ((255, 255, 255), (12, 42, 110), 1),
        ((255, 255, 255), (10, 32, 96), 1),
        ((155, 195, 238), (28, 65, 132), 1),
        ((255, 255, 255), (12, 42, 110), 1),
    ]
    for i in range(4):
        y0 = i * row_h
        y1 = y0 + row_h
        fill_hgrad_from_col(im, (x_clear[0], y0 + 3, x_clear[1], y1 - 3), sample_x)
        fill, stroke, sw = styles[i]
        draw_centered_rgb(im, (x_clear[0], y0 + 2, x_clear[1], y1 - 2), text,
                          fill=fill, stroke_fill=stroke, stroke_width=sw,
                          max_size=max_size, min_size=9, font_path=FONT_BOLD)
    return im


def make_sandbox_btreset(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxContents', 'SandBox/BTReset')[0].copy()
    text = 'MỞ MAP' if lang == 'vi' else 'LOAD'
    row_h = 30
    styles = [
        ((255, 255, 255), (10, 48, 116), 2),
        ((255, 255, 255), (10, 48, 116), 2),
        ((140, 185, 230), (25, 65, 128), 1),
        ((255, 255, 255), (10, 48, 116), 2),
        ((255, 255, 255), (10, 48, 116), 2),
    ]
    for i in range(5):
        y0 = i * row_h
        fill_hgrad_from_col(im, (14, y0 + 5, 88, y0 + row_h - 5), 11)
        fill, stroke, sw = styles[i]
        draw_centered_rgb(im, (10, y0 + 3, 92, y0 + row_h - 3), text,
                          fill=fill, stroke_fill=stroke, stroke_width=sw,
                          max_size=13, min_size=9, font_path=FONT_BLACK)
    return im


def make_mp_stage_pet(reader: PackReader, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', 'MyInfo/MP_Stage_Pet')[0].copy()
    # Header text 애정도 sits at x=12..100, y=158..178 on solid blue (0, 124, 214)
    sample = im.getpixel((135, 168))[:3]
    fill_solid_keep_alpha(im, (12, 158, 145, 178), sample)
    lbl = 'Độ thân mật' if lang == 'vi' else 'Affection'
    draw_left_rgb(im, 14, 161, lbl, fill=(8, 42, 102), size=11, font_path=FONT_BOLD)
    return im


def make_mp_record_bg(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxDesktop', entry)[0].copy()
    bg_top = im.getpixel((120, 10))[:3]
    bg_bot = im.getpixel((120, 185))[:3]
    # Top-left: 전 적 (x=8..90, y=2..18)
    fill_solid_keep_alpha(im, (8, 2, 115, 18), bg_top)
    draw_left_rgb(im, 10, 3, 'Thành tích' if lang == 'vi' else 'Record', fill=(12, 46, 108), size=11)
    # Bottom-left: 몬스터 (x=8..105, y=177..193)
    fill_solid_keep_alpha(im, (8, 177, 115, 193), bg_bot)
    draw_left_rgb(im, 10, 179, 'Quái vật' if lang == 'vi' else 'Monster', fill=(12, 46, 108), size=11)
    # Bottom-mid: 협공배틀 (x=158..270, y=177..193)
    fill_solid_keep_alpha(im, (158, 177, 280, 193), bg_bot)
    draw_left_rgb(im, 162, 179, 'Hợp sức' if lang == 'vi' else 'Co-op Battle', fill=(12, 46, 108), size=11)
    return im


def make_user_ctrl(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    w, h = im.size
    if entry == 'Game/UserCtrl':
        # Top bubble headline (x=122..325, y=38..88): paint clean cyan-sky gradient matching grid
        # Sample clean cyan from right edge of grid
        for y in range(36, 92):
            c = im.getpixel((332, y))[:3]
            for x in range(118, 326):
                im.putpixel((x, y), (*c, im.getpixel((x, y))[3]))
        lines = ['Nhấn Ctrl để', 'dùng vật phẩm~'] if lang == 'vi' else ['Press Ctrl to', 'use an item~']
        for i, ln in enumerate(lines):
            draw_centered_rgb(im, (118, 38 + i * 24, 326, 62 + i * 24), ln,
                              fill=(255, 224, 32), stroke_fill=(130, 32, 0), stroke_width=2,
                              max_size=16, min_size=11, font_path=FONT_BLACK)
        # Yellow pill right of [Ctrl] button: x=265..334, y=91..119
        fill_solid_keep_alpha(im, (265, 93, 333, 117), (255, 226, 20))
        draw_centered_rgb(im, (265, 92, 334, 118),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(155, 42, 0), max_size=12, min_size=9, font_path=FONT_BLACK)
    else:
        # UserCtrl2P (438x161): headline x=125..400, y=32..64
        for y in range(30, 66):
            c = im.getpixel((412, y))[:3]
            for x in range(122, 405):
                im.putpixel((x, y), (*c, im.getpixel((x, y))[3]))
        headline = 'Nhấn Ctrl để dùng vật phẩm~' if lang == 'vi' else 'Press Ctrl to use an item~'
        draw_centered_rgb(im, (122, 32, 405, 64), headline,
                          fill=(255, 224, 32), stroke_fill=(130, 32, 0), stroke_width=2,
                          max_size=16, min_size=11, font_path=FONT_BLACK)
        # Left blue pill (1P): x=196..261, y=95..121
        blue_c = im.getpixel((259, 108))[:3]
        fill_solid_keep_alpha(im, (197, 96, 260, 120), blue_c)
        draw_centered_rgb(im, (195, 95, 261, 121),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(255, 255, 255), stroke_fill=(10, 50, 120), stroke_width=1,
                          max_size=11, min_size=8, font_path=FONT_BOLD)
        # Right yellow pill (2P): x=278..350, y=95..121
        fill_solid_keep_alpha(im, (279, 96, 350, 120), (255, 226, 20))
        draw_centered_rgb(im, (278, 95, 350, 121),
                          'Dùng đồ' if lang == 'vi' else 'Use Item',
                          fill=(155, 42, 0), max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


def make_normal_bt01_1_vi(reader: PackReader) -> Image.Image:
    # Base off KR (1019x186 = 8 cards: 7*127 + 130, wait let's check card widths dynamically!)
    im = reader.load_i16('kr', 'fx', 'CustomMap/Normal_bt01_1')[0].copy()
    # Let's read exact card frame rects from I16 header!
    blob = reader.read_blob('kr', 'fx', 'CustomMap/Normal_bt01_1')
    p = reader.i16.parse(blob)
    import struct
    rects = []
    for fr in p['frames']:
        vals = struct.unpack('<12i', fr)
        rects.append((vals[4], vals[5], vals[6], vals[7]))
    # Deduplicate rects in x order
    uniq = sorted(set(rects), key=lambda r: r[0])
    for idx, (x0, y0, x1, y1) in enumerate(uniq):
        cw = x1 - x0
        # Red/orange top pill (+CREATOR): y=y0+3..y0+18, x=x0+20..x1-20
        pill_x0, pill_x1 = x0 + 20, x1 - 20
        fill_hgrad_from_col(im, (pill_x0 + 6, y0 + 5, pill_x1 - 6, y0 + 16), pill_x0 + 4)
        draw_centered_rgb(im, (pill_x0 + 2, y0 + 3, pill_x1 - 2, y0 + 18), '+SÁNG TẠO',
                          fill=(255, 255, 255), stroke_fill=(150, 35, 0), stroke_width=1,
                          max_size=10, min_size=8, font_path=FONT_BLACK)
        # Main header bar (일반모드): y=y0+20..y0+46, x=x0+8..x1-8
        fill_hgrad_from_col(im, (x0 + 10, y0 + 20, x1 - 10, y0 + 46), x0 + 8)
        is_disabled = (idx == 2)
        is_selected = (idx == 3)
        if is_disabled:
            fg, st = (145, 198, 236), (38, 110, 170)
        elif is_selected:
            fg, st = (255, 255, 255), (35, 118, 0)
        else:
            fg, st = (255, 255, 255), (12, 72, 148)
        draw_centered_rgb(im, (x0 + 6, y0 + 19, x1 - 6, y0 + 43), 'CHẾ ĐỘ THƯỜNG',
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                          max_size=11, min_size=8, font_path=FONT_BLACK)
    return im


def make_battle_bt01(reader: PackReader, lang: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxStage', 'Lobby/Battle_bt01')]
    label = 'HỢP SỨC' if lang == 'vi' else 'CO-OP BATTLE'
    # img[0]: 889x176 = 7 cards * 127px
    im0 = imgs[0]
    cw = im0.width // 7
    for idx in range(7):
        x0, x1 = idx * cw, (idx + 1) * cw
        fill_hgrad_from_col(im0, (x0 + 12, 8, x1 - 12, 38), x0 + 9)
        is_dis = (idx == 2)
        fg = (145, 200, 238) if is_dis else (255, 255, 255)
        st = (35, 110, 170) if is_dis else (10, 68, 145)
        draw_centered_rgb(im0, (x0 + 8, 8, x1 - 8, 37), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_dis else 1,
                          max_size=13, min_size=9, font_path=FONT_BLACK)
    # img[1]: 130x186 (pink selected card)
    im1 = imgs[1]
    fill_hgrad_from_col(im1, (12, 8, im1.width - 12, 43), 9)
    draw_centered_rgb(im1, (8, 8, im1.width - 8, 42), label,
                      fill=(255, 255, 255), stroke_fill=(130, 0, 120), stroke_width=2,
                      max_size=14, min_size=9, font_path=FONT_BLACK)
    return imgs


def make_season2_badge(reader: PackReader, entry: str, lang: str) -> Image.Image:
    im = reader.load_i16('kr', 'FxStage', entry)[0].copy()
    w, h = im.size
    n = h // 92
    label = 'MÙA 2' if lang == 'vi' else 'SEASON 2'
    for i in range(n):
        y0 = i * 92
        # Starburst 시즌2 sits near bottom y=y0+58..y0+84, x=14..w-14
        # Draw a crisp comic ribbon badge over the Korean text area
        rgb = im.convert('RGB')
        ov = Image.new('RGBA', im.size, (0, 0, 0, 0))
        dr = ImageDraw.Draw(ov)
        # Check if disabled frame (frame 2 in small badge is cyan-tinted)
        is_cyan = (im.getpixel((w // 2, y0 + 20))[2] > 210 and im.getpixel((w // 2, y0 + 20))[0] < 90)
        bg_pill = (28, 110, 185, 255) if is_cyan else (68, 22, 128, 255)
        bd_pill = (150, 225, 255, 255) if is_cyan else (255, 215, 45, 255)
        dr.rounded_rectangle([12, y0 + 60, w - 12, y0 + 83], radius=6, fill=bg_pill, outline=bd_pill, width=2)
        merged = Image.alpha_composite(rgb.convert('RGBA'), ov)
        r, g, b, _ = merged.split()
        im = Image.merge('RGBA', (r, g, b, im.split()[3]))
        fg = (195, 238, 255) if is_cyan else (255, 235, 65)
        st = (15, 68, 128) if is_cyan else (55, 10, 105)
        draw_centered_rgb(im, (14, y0 + 61, w - 14, y0 + 82), label,
                          fill=fg, stroke_fill=st, stroke_width=2,
                          max_size=13, min_size=9, font_path=FONT_BLACK)
    return im


def make_monster2_bt01_vi(reader: PackReader):
    # Only img[1] (174x186, orange selected) says "QUÁI VẬT SEASON 2" instead of "QUÁI VẬT MÙA 2"!
    imgs = [im.copy() for im in reader.load_i16('vi', 'FxStage', 'Lobby/Monster2_bt01')]
    im1 = imgs[1]
    # Repaint the "SEASON 2" text strip at bottom-mid (x=52..162, y=138..172) to match orange-brown banner
    rgb = im1.convert('RGB')
    ov = Image.new('RGBA', im1.size, (0, 0, 0, 0))
    dr = ImageDraw.Draw(ov)
    dr.rounded_rectangle([40, 129, 164, 174], radius=8, fill=(172, 68, 6, 255), outline=(255, 210, 70, 255), width=2)
    merged = Image.alpha_composite(rgb.convert('RGBA'), ov)
    r, g, b, _ = merged.split()
    im1 = Image.merge('RGBA', (r, g, b, im1.split()[3]))
    draw_centered_rgb(im1, (42, 132, 162, 151), 'QUÁI VẬT',
                      fill=(255, 240, 195), stroke_fill=(90, 25, 0), stroke_width=1,
                      max_size=11, min_size=8, font_path=FONT_BLACK)
    draw_centered_rgb(im1, (42, 150, 162, 172), 'MÙA 2',
                      fill=(255, 238, 60), stroke_fill=(110, 28, 0), stroke_width=2,
                      max_size=15, min_size=10, font_path=FONT_BLACK)
    imgs[1] = im1
    return imgs


def make_roominfo_card(reader: PackReader, entry: str, label: str):
    imgs = [im.copy() for im in reader.load_i16('kr', 'FxMap', entry)]
    for im in imgs:
        w, h = im.size
        n = h // 182
        for i in range(n):
            y0 = i * 182
            # Detect selected green card vs disabled cyan vs normal blue
            sample = im.getpixel((12, y0 + 20))[:3]
            is_green = sample[1] > sample[2] + 30
            is_disabled = (i == 2 and n == 5)
            fill_hgrad_from_col(im, (14, y0 + 8, w - 14, y0 + 42), 10)
            if is_disabled:
                fg, st = (140, 196, 236), (35, 108, 168)
            elif is_green:
                fg, st = (255, 255, 255), (32, 115, 0)
            else:
                fg, st = (255, 255, 255), (12, 72, 148)
            draw_centered_rgb(im, (10, y0 + 8, w - 10, y0 + 37), label,
                              fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                              max_size=14, min_size=9, font_path=FONT_BLACK)
    return imgs


def make_login_server_btn(reader: PackReader, lang: str, entry: str, label: str) -> Image.Image:
    # Start from existing VI/EN button (keeps checkbox icon & exact border!),
    # and sample clean background column from LO_SerDre (never polluted by long HAPPY text!).
    im = reader.load_i16(lang, 'FxDesktop', entry)[0].copy()
    dre_entry = 'LoginStage/LO_SerDre2P' if entry.endswith('2P') else 'LoginStage/LO_SerDre'
    dre = reader.load_i16(lang, 'FxDesktop', dre_entry)[0]
    w, h = im.size
    row_h = 24
    n = h // row_h
    tx0, tx1 = 23, w - 3
    px = im.load()
    dpx = dre.load()
    for i in range(n):
        y0 = i * row_h
        # Map 4-row LO_SerHa states (0=normal,1=hover,2=sel,3=dis) to 5-row LO_SerDre states (0,1,3,4)
        dre_row = [0, 1, 3, 4][i] if n == 4 else i
        dy0 = dre_row * row_h
        for ry in range(3, row_h - 3):
            c = dpx[25, dy0 + ry]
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
        draw_centered_rgb(im, (tx0, y0 + 2, tx1, y0 + row_h - 2), label,
                          fill=fg, stroke_fill=st, stroke_width=2 if not is_disabled else 1,
                          max_size=12, min_size=10, font_path=FONT_BLACK)
    return im


def make_char_tab(reader: PackReader, entry: str, label: str, small: bool) -> Image.Image:
    im = reader.load_i16('vi', 'FxContents', entry)[0].copy()
    w, h = im.size
    n = 5
    row_h = h // n
    # States: 0=normal, 1=hover, 2=disabled, 3=selected (bright cyan), 4=pressed/alt
    for i in range(n):
        y0 = i * row_h
        pad_x = 4 if small else 7
        pad_y = 4 if small else 5
        fill_hgrad_from_col(im, (pad_x, y0 + pad_y, w - pad_x, y0 + row_h - pad_y), pad_x - 1)
        if i == 3:
            # Bright cyan selected tab -> crisp dark navy text with light glow
            fg, st, sw = (8, 42, 108), (220, 248, 255), 1
        elif i == 2:
            fg, st, sw = (155, 200, 238), (24, 62, 126), 1
        else:
            fg, st, sw = (255, 255, 255), (10, 42, 112), 1
        draw_centered_rgb(im, (2, y0 + 2, w - 2, y0 + row_h - 2), label,
                          fill=fg, stroke_fill=st, stroke_width=sw,
                          max_size=10 if small else 13, min_size=7 if small else 9,
                          font_path=FONT_BLACK if not small else FONT_BOLD)
    return im


def make_lobby_castage_vi(reader: PackReader, entry: str) -> Image.Image:
    im = reader.load_jpg('kr', 'FxStage', entry).copy()
    # 1. Replace 레벨 at bottom-left (x=28..92, y=174..195) on solid blue ~(4, 107, 200)
    bg_lvl = im.getpixel((24, 184))
    fill_solid_keep_alpha(im, (28, 175, 96, 195), bg_lvl)
    draw_left_rgb(im, 32, 178, 'CẤP ĐỘ', fill=(8, 42, 104), size=11, font_path=FONT_BLACK)
    # 2. For CAStage & CAStage_Ladder, also replace 대전 모드 and 몬스터 모드 top tabs!
    if entry != 'Lobby/CAStageRenew':
        bg_tab = im.getpixel((265, 58))
        # Left tab: 대전 모드 (x=275..375, y=44..66)
        fill_solid_keep_alpha(im, (268, 44, 386, 66), bg_tab)
        draw_centered_rgb(im, (268, 44, 386, 66), 'CHẾ ĐỘ ĐẤU',
                          fill=(255, 235, 45), stroke_fill=(10, 52, 120), stroke_width=2,
                          max_size=12, min_size=9, font_path=FONT_BLACK)
        # Right tab: 몬스터 모드 (x=460..570, y=44..66)
        fill_solid_keep_alpha(im, (455, 44, 578, 66), bg_tab)
        draw_centered_rgb(im, (455, 44, 578, 66), 'QUÁI VẬT',
                          fill=(255, 235, 45), stroke_fill=(10, 52, 120), stroke_width=2,
                          max_size=12, min_size=9, font_path=FONT_BLACK)
    return im


def make_login_castage_vi(reader: PackReader) -> Image.Image:
    im = reader.load_jpg('vi', 'FxDesktop', 'LoginStage/CAStage').copy()
    # Smoothly extend the vertical/slightly-slanted bamboo stalks from clean scanline y=549 downward
    px = im.load()
    src_row = [px[x, 549] for x in range(800)]
    for y in range(550, 600):
        shift = int((y - 549) * 0.12)
        for x in range(668, 800):
            sx = max(660, min(799, x - shift))
            px[x, y] = src_row[sx]
    return im


def make_prepare_castage_en(reader: PackReader) -> Image.Image:
    im = reader.load_jpg('kr', 'FxMap', 'Prepare/CAStage').copy()
    # Sample exact background blue at right panel
    bg = im.getpixel((650, 52))
    # 캐릭터선택 (x=490..595, y=46..64)
    fill_solid_keep_alpha(im, (490, 46, 610, 64), bg)
    draw_left_rgb(im, 494, 48, 'CHARACTER', fill=(8, 42, 108), size=11, font_path=FONT_BLACK)
    # 팀선택 (x=490..570, y=268..286)
    fill_solid_keep_alpha(im, (490, 268, 595, 286), bg)
    draw_left_rgb(im, 494, 270, 'TEAM', fill=(8, 42, 108), size=11, font_path=FONT_BLACK)
    # 맵 (x=490..540, y=336..354)
    fill_solid_keep_alpha(im, (490, 336, 560, 354), bg)
    draw_left_rgb(im, 494, 338, 'MAP', fill=(8, 42, 108), size=11, font_path=FONT_BLACK)
    # 자동 준비 (bottom-right box x=712..748, y=496..526)
    bg_auto = im.getpixel((716, 496))
    fill_solid_keep_alpha(im, (713, 497, 747, 525), bg_auto)
    draw_centered_rgb(im, (712, 497, 748, 511), 'AUTO', fill=(165, 225, 255), max_size=9, min_size=7, font_path=FONT_BOLD)
    draw_centered_rgb(im, (712, 510, 748, 524), 'READY', fill=(165, 225, 255), max_size=9, min_size=7, font_path=FONT_BOLD)
    return im


def make_en_custommap_sprites(reader: PackReader, out_root: Path):
    # 1. Btn_confirm (102x150 = 5x30)
    for entry, lbl in (('CustomMap/Btn_confirm', 'APPLY'), ('CustomMap/Btn_popup_save', 'SAVE')):
        im = reader.load_i16('kr', 'fx', entry)[0].copy()
        for i in range(5):
            y0 = i * 30
            fill_hgrad_from_col(im, (12, y0 + 5, 90, y0 + 25), 9)
            fg = (150, 196, 235) if i == 2 else (255, 255, 255)
            st = (24, 66, 130) if i == 2 else (10, 48, 118)
            draw_centered_rgb(im, (10, y0 + 3, 92, y0 + 27), lbl,
                              fill=fg, stroke_fill=st, stroke_width=2 if i != 2 else 1,
                              max_size=13, min_size=9, font_path=FONT_BLACK)
        save_i16_imgs(out_root, 'en', 'fx', entry, [im])

    # 2. Btn_ViewBrick_on (82x88 = 4x22)
    im = reader.load_i16('kr', 'fx', 'CustomMap/Btn_ViewBrick_on')[0].copy()
    for i in range(4):
        y0 = i * 22
        fill_hgrad_from_col(im, (22, y0 + 3, 78, y0 + 19), 79)
        draw_centered_rgb(im, (21, y0 + 2, 79, y0 + 20), 'BRICKS',
                          fill=(14, 46, 112), max_size=10, min_size=8, font_path=FONT_BLACK)
    save_i16_imgs(out_root, 'en', 'fx', 'CustomMap/Btn_ViewBrick_on', [im])

    # 3. Popup_Save_cut (315x495)
    im = reader.load_i16('kr', 'fx', 'CustomMap/Popup_Save_cut')[0].copy()
    bg = im.getpixel((250, 28))[:3]
    fill_solid_keep_alpha(im, (16, 10, 180, 48), bg)
    draw_left_rgb(im, 28, 14, 'Save Map', fill=(255, 255, 255), size=22, font_path=FONT_BLACK,
                  stroke_fill=(0, 88, 175), stroke_width=2)
    save_i16_imgs(out_root, 'en', 'fx', 'CustomMap/Popup_Save_cut', [im])


def build_all(kr_root: Path, out_root: Path, idf_mod, i16_mod, image_dirs=None, vn_root: Path = None,
              preview_dir: Path = None):
    reader = PackReader(kr_root, idf_mod, i16_mod, image_dirs=image_dirs, vn_root=vn_root)
    generated = {'vi': [], 'en': []}

    for lang in ('vi', 'en'):
        # 1. ShopMainBG & S_IcoInfo
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/ShopMainBG', [make_shop_main_bg(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/S_IcoInfo', [make_s_ico_info(reader, lang)])
        # 2. Shop buttons
        char_lbl = 'CHỌN NHÂN VẬT' if lang == 'vi' else 'SELECT CHAR'
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_CharSelUp',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_CharSelUp', char_lbl, (18, 166), 14, max_size=11)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_CharSelDown',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_CharSelDown', char_lbl, (18, 184), 14, max_size=11)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Shop/BT_Undo',
                      [make_4row_blue_btn(reader, 'FxStage', 'Shop/BT_Undo',
                                          'MẶC ĐỊNH' if lang == 'vi' else 'RESET', (12, 115), 8, max_size=11)])
        # 3. MyPage Pet & Record headers
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_Stage_Pet', [make_mp_stage_pet(reader, lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackLadderRecord',
                      [make_mp_record_bg(reader, 'MyInfo/MP_BackLadderRecord', lang)])
        save_i16_imgs(out_root, lang, 'FxDesktop', 'MyInfo/MP_BackWinningRecord',
                      [make_mp_record_bg(reader, 'MyInfo/MP_BackWinningRecord', lang)])
        # 4. In-Match Tutorial Bubbles
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserCtrl', [make_user_ctrl(reader, 'Game/UserCtrl', lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Game/UserCtrl2P', [make_user_ctrl(reader, 'Game/UserCtrl2P', lang)])
        # 5. Create Room Mode Cards & Badges
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/Battle_bt01', make_battle_bt01(reader, lang))
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/new_bigAIBattleSeason2',
                      [make_season2_badge(reader, 'Lobby/new_bigAIBattleSeason2', lang)])
        save_i16_imgs(out_root, lang, 'FxStage', 'Lobby/new_smallAIBattleSeason2',
                      [make_season2_badge(reader, 'Lobby/new_smallAIBattleSeason2', lang)])
        # 6. Room Settings Cards
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Roominfo_Normal_bt01',
                      make_roominfo_card(reader, 'Prepare/Roominfo_Normal_bt01',
                                         'CHẾ ĐỘ THƯỜNG' if lang == 'vi' else 'NORMAL MODE'))
        save_i16_imgs(out_root, lang, 'FxMap', 'Prepare/Roominfo_Gametype_bt01',
                      make_roominfo_card(reader, 'Prepare/Roominfo_Gametype_bt01',
                                         'LOẠI TRÒ CHƠI' if lang == 'vi' else 'GAME TYPE'))
        # 7. SandBox Load button
        save_i16_imgs(out_root, lang, 'FxContents', 'SandBox/BTReset', [make_sandbox_btreset(reader, lang)])
        # 8. Login Server Buttons (crisp HAPPY + readable disabled contrast on both DREAM & HAPPY)
        for entry, lbl in (
            ('LoginStage/LO_SerDre', 'DREAM'),
            ('LoginStage/LO_SerHa', 'HAPPY'),
            ('LoginStage/LO_SerDre2P', 'DREAM'),
            ('LoginStage/LO_SerHa2P', 'HAPPY'),
        ):
            save_i16_imgs(out_root, lang, 'FxDesktop', entry, [make_login_server_btn(reader, lang, entry, lbl)])

    # VI-specific sprites
    save_i16_imgs(out_root, 'vi', 'fx', 'CustomMap/Normal_bt01_1', [make_normal_bt01_1_vi(reader)])
    save_i16_imgs(out_root, 'vi', 'FxStage', 'Lobby/Monster2_bt01', make_monster2_bt01_vi(reader))
    for entry in ('Lobby/CAStage', 'Lobby/CAStageRenew', 'Lobby/CAStage_Ladder'):
        save_jpg(out_root, 'vi', 'FxStage', entry, make_lobby_castage_vi(reader, entry))
    save_jpg(out_root, 'vi', 'FxDesktop', 'LoginStage/CAStage', make_login_castage_vi(reader))
    for num, lbl in (('01', 'TẤT CẢ'), ('02', 'THƯỜNG'), ('03', 'CAO CẤP'), ('04', 'SIÊU CẤP')):
        save_i16_imgs(out_root, 'vi', 'FxContents', f'CharacterSelectAll/CAStage_CharSetUpDlg_BT{num}',
                      [make_char_tab(reader, f'CharacterSelectAll/CAStage_CharSetUpDlg_BT{num}', lbl, small=True)])
        save_i16_imgs(out_root, 'vi', 'FxContents', f'CharacterSelectAll/CharSetUpDlg_BT{num}',
                      [make_char_tab(reader, f'CharacterSelectAll/CharSetUpDlg_BT{num}', lbl, small=False)])

    # EN-specific sprites
    make_en_custommap_sprites(reader, out_root)
    save_jpg(out_root, 'en', 'FxMap', 'Prepare/CAStage', make_prepare_castage_en(reader))

    # Print counts
    for lang in ('vi', 'en'):
        files = sorted((out_root / lang).rglob('*'))
        files = [f for f in files if f.is_file()]
        print(f'Generated {lang}: {len(files)} sprite files')
        generated[lang] = files

    if preview_dir:
        preview_dir.mkdir(parents=True, exist_ok=True)
        # Render compact review sheets for VI & EN!
        for lang in ('vi', 'en'):
            items = []
            for f in generated[lang]:
                rel = f.relative_to(out_root / lang).as_posix()
                if rel.endswith('.jpg') or 'ShopMainBG' in rel or 'Roominfo' in rel or 'Monster2' in rel or 'new_big' in rel or 'new_small' in rel:
                    continue
                im = Image.open(f).convert('RGBA')
                if 'S_IcoInfo' in rel:
                    im = im.resize((im.width * 3, im.height * 3), Image.NEAREST)
                items.append((rel.replace('.png', ''), im))
            # Layout into 1300px wide sheet
            x, y, rh = 8, 22, 0
            placed = []
            for lbl, im in items:
                if x + im.width + 12 > 1300 and x > 8:
                    x = 8; y += rh + 24; rh = 0
                placed.append((x, y, lbl, im))
                x += im.width + 12; rh = max(rh, im.height)
            canvas = Image.new('RGBA', (1300, max(y + rh + 12, 100)), (28, 34, 48, 255))
            dr = ImageDraw.Draw(canvas)
            for px, py, lbl, im in placed:
                dr.text((px, py - 13), lbl.split('/')[-2] if '/' in lbl else lbl, fill=(255, 240, 120, 255))
                dr.rectangle([px, py, px + im.width - 1, py + im.height - 1], fill=(16, 24, 42, 255))
                canvas.alpha_composite(im, (px, py))
            canvas.save(preview_dir / f'preview_{lang}_sprites.png')
        # Also save ShopMainBG RGB preview + Monster2_bt01[1] + Season2 preview!
        for lang in ('vi', 'en'):
            im = Image.open(out_root / lang / 'FxStage/Shop/ShopMainBG/0.png')
            im.convert('RGB').crop((10, 120, 420, 270)).save(preview_dir / f'preview_{lang}_ShopMainBG_crop.png')
        Image.open(out_root / 'vi/FxStage/Lobby/Monster2_bt01/1.png').save(preview_dir / 'preview_vi_Monster2_sel.png')
        Image.open(out_root / 'vi/FxStage/Lobby/new_bigAIBattleSeason2/0.png').crop((0, 0, 107, 184)).save(
            preview_dir / 'preview_vi_Season2.png')
        Image.open(out_root / 'vi/FxDesktop/LoginStage/CAStage.jpg').crop((580, 460, 800, 600)).save(
            preview_dir / 'preview_vi_LoginCAStage_corner.png')
        print(f'Saved visual previews in {preview_dir}')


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
    image_dirs = {lang: args.polish / 'l10n/images' / lang for lang in ('vi', 'en')}
    build_all(args.kr, args.out, idf_mod, i16_mod, image_dirs=image_dirs, vn_root=args.vn, preview_dir=args.preview)


if __name__ == '__main__':
    main()
