#!/usr/bin/env python3
"""Pack authentic Boom VN (vn-116) result sprites into vi/FxStage.idx of LANBoom-Linux.tar.gz.

Replaces (VI only; EN stays untouched):
  - Game/Win      -> THẮNG!!    (4 frames matching KR CGOWinGlyph x-offsets, 1 atlas image)
  - Game/Lose     -> SẶC NƯỚC!! (5 frames matching KR CGOLoseGlyph x-offsets, 1 atlas image, baseline-aligned dot below)
  - Game/Draw     -> HOÀ!!      (5 frames matching KR CGODrawGlyph x-offsets, 1 atlas image)
  - Game/Perfect  -> HOÀN HẢO!! (8 frames matching KR CGOPerfectGlyph x-offsets, 1 atlas image)
  - Game/ResultImg fr[61..64]   -> THẮNG, HOÀN HẢO, SẶC NƯỚC, HOÀ!!
"""
import hashlib, io, json, struct, sys, tarfile, tempfile
from pathlib import Path
from PIL import Image

WORK = Path('/home/admin/boom/work/l10n-icon-audit')
VN_ROOT = Path('/home/admin/boom/clients/vn-116')
OUT_PREV = Path('/home/admin/.gemini/antigravity-cli/brain/0099de78-ed30-4d00-98bc-bcb6543813eb/vn_result_sprites')
PLY_TAR = WORK / 'local/runs/qa1225-bcam-pack/LANBoom-Linux.tar.gz'
PLY_TMP = PLY_TAR.with_suffix('.vnres.tmp.tar.gz')

sys.path.insert(0, '/home/admin/boom/repos/boom-re/tools')
sys.path.insert(0, '/home/admin/boom/repos/boom-re-l10n/tools')
sys.path.insert(0, str(WORK / 'tools'))

import idf, i16
import l10n_v5_sprites as sp
import f6_bingbing_assets as fba


def sha256(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def snap_1bit(im: Image.Image, edge_rgb=(14, 16, 20), thresh=88) -> Image.Image:
    im = im.convert('RGBA')
    px = im.load()
    for y in range(im.height):
        for x in range(im.width):
            r, g, b, a = px[x, y]
            if a >= thresh:
                if a < 255:
                    t = a / 255.0
                    r = int(round(r * t + edge_rgb[0] * (1.0 - t)))
                    g = int(round(g * t + edge_rgb[1] * (1.0 - t)))
                    b = int(round(b * t + edge_rgb[2] * (1.0 - t)))
                px[x, y] = (r, g, b, 255)
            else:
                px[x, y] = (0, 0, 0, 0)
    return im


def fit_badge(src: Image.Image, slot_w: int, slot_h: int, pad_x=1, pad_y=0) -> Image.Image:
    bb = src.getchannel('A').getbbox()
    if bb:
        src = src.crop(bb)
    max_w = slot_w - 2 * pad_x
    max_h = slot_h - 2 * pad_y
    scale = min(max_w / src.width, max_h / src.height, 1.0)
    nw = max(1, int(round(src.width * scale)))
    nh = max(1, int(round(src.height * scale)))
    scaled = snap_1bit(src.resize((nw, nh), Image.Resampling.LANCZOS), edge_rgb=(14, 16, 20), thresh=88)
    out = Image.new('RGBA', (slot_w, slot_h), (0, 0, 0, 0))
    out.paste(scaled, ((slot_w - nw) // 2, (slot_h - nh) // 2), scaled)
    return out


def encode_single_image_i16(kr_template_blob: bytes, atlas: Image.Image, frame_records: list[bytes]) -> bytes:
    """Build a valid 1-image I16 v2 blob using kr_template_blob's pixel format (RLE RGB565/BGR)."""
    parsed = i16.parse(kr_template_blob)
    assert len(parsed['images']) == 1, 'template must be 1-image'
    nfr = len(frame_records)
    assert nfr == parsed['nframes'], f'frame count mismatch: {nfr} vs {parsed["nframes"]}'
    w, h = atlas.size
    header = struct.pack('<4I', nfr, 2, 1, parsed['unk'])
    sizes = struct.pack('<II', h, w)  # height first!
    fake_orig = header + sizes + b''.join(frame_records) + struct.pack('<I', len(parsed['images'][0])) + parsed['images'][0]
    rgba = snap_1bit(atlas, edge_rgb=(14, 16, 20), thresh=96).tobytes()
    out = i16.encode(fake_orig, [rgba])
    # Round-trip check
    rt = i16.parse(out)
    assert rt['nframes'] == nfr and rt['sizes'] == [(h, w)]
    return out


def load_vn_entries():
    entries = {}
    for name, raw, _meta in idf.iter_pack(VN_ROOT, 'fx'):
        if name in ('Game/Win', 'Game/Lose', 'Game/Draw', 'Game/Perfect'):
            p = i16.parse(raw)
            imgs = [Image.open(io.BytesIO(b)).convert('RGBA') for _, b in i16.to_pngs(raw)]
            frames = [struct.unpack('<12i', rec) for rec in p['frames']]
            entries[name] = (imgs, frames)
        elif name == 'Game/ResultImg':
            p = i16.parse(raw)
            imgs = [Image.open(io.BytesIO(b)).convert('RGBA') for _, b in i16.to_pngs(raw)]
            frames = [struct.unpack('<12i', rec) for rec in p['frames']]
            entries[name] = (imgs, frames)
    return entries


def crop_vn_glyph(imgs, fr):
    _ox, _oy, _u, img_i, x0, y0, x1, y1, _dw, _dh, _ex, _ey = fr
    im = imgs[img_i].crop((x0, y0, x1, y1))
    bb = im.getchannel('A').getbbox()
    return im.crop(bb) if bb else im


def assemble_banner(vn_entries, name: str, order, dys, gaps, guide_y: int,
                    kr_x: list[int], center_x: int, slice_groups: list[tuple[int, int]],
                    split_last_excl: bool = False,
                    target_h: int = 59, max_w: int = 402):
    """Assemble baseline-locked Boom VN banner, scaled to match KR's exact 59px height
    and top-aligned to KR's y=0..59 slot so it never overlaps the result summary table."""
    imgs, frames = vn_entries[name]
    glyphs = [crop_vn_glyph(imgs, frames[i]) for i in order]
    h_raw = max(dy + g.height for dy, g in zip(dys, glyphs)) + 2
    xs = []
    x = 1
    for gi, g in enumerate(glyphs):
        xs.append((x, x + g.width))
        x += g.width + (gaps[gi] if gi < len(gaps) else 0)
    w_raw = x + 1
    atlas_raw = Image.new('RGBA', (w_raw, h_raw), (0, 0, 0, 0))
    for (x0, _x1), dy, g in zip(xs, dys, glyphs):
        atlas_raw.alpha_composite(g, (x0, dy))

    # Build raw slice x boundaries before scaling
    raw_slices = []
    if split_last_excl:
        excl_x0, excl_x1 = xs[-1]
        mid = (excl_x0 + excl_x1) // 2
        for g0, g1 in slice_groups:
            sx0 = 0 if g0 == 0 else xs[g0][0]
            sx1 = xs[g1][1]
            raw_slices.append((sx0, sx1))
        raw_slices.append((excl_x0, mid))
        raw_slices.append((mid, w_raw))
    else:
        for gi, (g0, g1) in enumerate(slice_groups):
            sx0 = 0 if gi == 0 else raw_slices[-1][1]
            sx1 = w_raw if gi == len(slice_groups) - 1 else xs[g1][1] + (gaps[g1] if g1 < len(gaps) else 0) // 2
            raw_slices.append((sx0, sx1))

    # Crop tight vertically so top pixel sits cleanly at y=0, then scale proportionally to KR height/width
    bb = atlas_raw.getchannel('A').getbbox()
    bx0, by0, bx1, by1 = bb if bb else (0, 0, w_raw, h_raw)
    cropped = atlas_raw.crop((0, by0, w_raw, by1))
    scale = min(target_h / cropped.height, max_w / max(1, bx1 - bx0), 1.0)
    w = max(1, int(round(cropped.width * scale)))
    h = max(1, int(round(cropped.height * scale)))
    atlas = snap_1bit(cropped.resize((w, h), Image.Resampling.LANCZOS), edge_rgb=(14, 16, 20), thresh=88)

    slices = []
    for gi, (rx0, rx1) in enumerate(raw_slices):
        sx0 = 0 if gi == 0 else slices[-1][1]
        sx1 = w if gi == len(raw_slices) - 1 else max(sx0 + 1, min(w - 1, int(round(rx1 * scale))))
        slices.append((sx0, sx1))

    assert len(slices) == len(kr_x), f'{name}: {len(slices)} slices vs {len(kr_x)} kr_x'
    start_x = center_x - w // 2
    # Center vertically inside KR's exact 0..59 slot (never hanging below y=59 into summary table!)
    oy = -(max(0, (target_h - h) // 2))

    recs = []
    for (sx0, sx1), kx in zip(slices, kr_x):
        # CA.exe draws I16 sprites at (screen_x - ox, screen_y - oy), proven to +-0px live in Wine.
        ox = kx - (start_x + sx0)
        dw = sx1 - sx0
        recs.append(struct.pack('<12i', ox, oy, -1, 0, sx0, 0, sx1, h, dw, h, 0, 0))
    print(f'  {name}: raw={w_raw}x{by1 - by0} scale={scale:.3f} -> atlas={w}x{h} start_x={start_x} oy={oy} slices={slices}')
    return atlas, recs


def main():
    vn = load_vn_entries()

    # Exact baseline-locked specs verified by user in vn_assembled_sheet_v4.png
    banner_specs = {
        'Game/Win': dict(
            order=[0, 1, 2, 3, 4, 5],
            dys=[20, 20, 0, 20, 18, 19],
            gaps=[1, 1, 1, 1, 2],
            guide_y=75,
            kr_x=[178, 277, 306, 381],
            center_x=307,
            slice_groups=[(0, 1), (2, 2), (3, 4), (5, 5)],
            target_h=58,
            max_w=258,
        ),
        'Game/Lose': dict(
            order=[0, 1, 2, 3, 4, 5, 6, 7],
            dys=[10, 0, 10, 11, 11, 0, 10, 10],
            gaps=[1, 1, 22, 1, 1, 1, 2],
            guide_y=66,
            kr_x=[153, 220, 293, 363, 432],
            center_x=321,
            slice_groups=[(0, 1), (2, 2), (3, 4), (5, 6), (7, 7)],
            target_h=58,
            max_w=336,
        ),
        'Game/Draw': dict(
            order=[0, 1, 2, 3],
            dys=[11, 11, 0, 10],
            gaps=[1, 1, 2],
            guide_y=70,
            kr_x=[124, 198, 269, 334, 431],
            center_x=305,
            slice_groups=[(0, 0), (1, 1), (2, 2)],
            split_last_excl=True,
            target_h=58,
            max_w=362,
        ),
        'Game/Perfect': dict(
            order=[0, 1, 2, 3, 4, 5, 6, 7],
            dys=[15, 13, 4, 15, 15, 0, 13, 13],
            gaps=[1, 1, 1, 22, 1, 1, 1],
            guide_y=68,
            kr_x=[104, 158, 208, 261, 310, 360, 410, 459],
            center_x=305,
            slice_groups=[(i, i) for i in range(8)],
            target_h=58,
            max_w=402,
        ),
    }

    # Extract authentic VN small row badges (fr[61..64])
    res_imgs, res_frs = vn['Game/ResultImg']
    vn_badges = {}
    for fid in (61, 62, 63, 64):
        _ox, _oy, _u, ii, x0, y0, x1, y1, _dw, _dh, _ex, _ey = res_frs[fid]
        vn_badges[fid] = res_imgs[ii].crop((x0, y0, x1, y1))

    with tarfile.open(PLY_TAR, 'r:gz') as tin, tempfile.TemporaryDirectory() as td:
        tdp = Path(td)
        member_names = set(tin.getnames())
        base_idd = tin.extractfile('data/payload/base/FxStage.idd').read()
        base_len = len(base_idd)
        ko_tail = tin.extractfile('data/payload/tails/ko/FxStage.idd.tail').read() if 'data/payload/tails/ko/FxStage.idd.tail' in member_names else b''
        kr_dir = tdp / 'kr'
        kr_dir.mkdir()
        (kr_dir / 'FxStage.idx').write_bytes(tin.extractfile('data/payload/languages/ko/FxStage.idx').read())
        (kr_dir / 'FxStage.idd').write_bytes(base_idd + ko_tail)
        kr_reader = sp.PackReader(kr_dir, idf, i16)

        shared_tail_name = 'data/payload/tails/vi/FxStage.idd.tail'
        idd_p = tdp / 'FxStage.idd'
        idd_p.write_bytes(base_idd + tin.extractfile(shared_tail_name).read())
        vi_idx_name = 'data/payload/languages/vi/FxStage.idx'
        vi_idx_p = tdp / 'vi_FxStage.idx'
        vi_idx_p.write_bytes(tin.extractfile(vi_idx_name).read())

        vi_dir = tdp / 'vi'
        vi_dir.mkdir()
        (vi_dir / 'FxStage.idx').write_bytes(vi_idx_p.read_bytes())
        (vi_dir / 'FxStage.idd').write_bytes(idd_p.read_bytes())
        vi_reader = sp.PackReader(vi_dir, idf, i16)

        updates = {}
        for name, kw in banner_specs.items():
            kr_blob = kr_reader.read_blob('kr', 'FxStage', name)
            atlas, recs = assemble_banner(vn, name, **kw)
            new_blob = encode_single_image_i16(kr_blob, atlas, recs)
            updates[name] = new_blob
            print(f'  encoded {name}: {len(new_blob)}B (kr={len(kr_blob)}B)')

        # Patch VI Game/ResultImg keeping ALL other existing VI cells intact!
        res_blob_vi = fba.extract_pack_entry(vi_idx_p, idd_p, 'Game/ResultImg')
        res_parsed = i16.parse(res_blob_vi)
        res_vi_imgs = []
        for (h_i, w_i), raw_i in zip(res_parsed['sizes'], res_parsed['images']):
            if raw_i and w_i > 0 and h_i > 0:
                rgba_i, _, _ = i16.decode_image(raw_i, w_i, h_i)
                res_vi_imgs.append(Image.frombytes('RGBA', (w_i, h_i), rgba_i))
            else:
                res_vi_imgs.append(Image.new('RGBA', (max(1, w_i), max(1, h_i)), (0, 0, 0, 0)))

        # fr[61] = img 11 (0, 0, 64, 16) -> THẮNG
        # fr[62] = img 11 (0, 16, 64, 32) -> HOÀN HẢO
        # fr[63] = img 12 (0, 0, 62, 16) -> SẶC NƯỚC
        # fr[64] = img 12 (62, 0, 125, 16) -> HOÀ!!
        slots = [
            (61, 11, (0, 0, 64, 16)),
            (62, 11, (0, 16, 64, 32)),
            (63, 12, (0, 0, 62, 16)),
            (64, 12, (62, 0, 125, 16)),
        ]
        mod_imgs = [None] * len(res_vi_imgs)
        for fid, ii, (x0, y0, x1, y1) in slots:
            slot_img = fit_badge(vn_badges[fid], x1 - x0, y1 - y0, pad_x=1, pad_y=0)
            # Clear cell first, then paste crisp 1-bit VN badge
            res_vi_imgs[ii].paste((0, 0, 0, 0), (x0, y0, x1, y1))
            res_vi_imgs[ii].paste(slot_img, (x0, y0), slot_img)
            mod_imgs[ii] = res_vi_imgs[ii].convert('RGBA').tobytes()
            print(f'  patched ResultImg fr[{fid}] img={ii} box=({x0},{y0},{x1},{y1})')

        new_res_blob = i16.encode(res_blob_vi, mod_imgs)
        rt_res = i16.parse(new_res_blob)
        assert rt_res['frames'] == res_parsed['frames'], 'ResultImg frames changed!'
        updates['Game/ResultImg'] = new_res_blob
        print(f'  encoded Game/ResultImg: {len(new_res_blob)}B (orig_vi={len(res_blob_vi)}B)')

        fba.upsert_pack_entries(vi_idx_p, idd_p, updates)
        for k, expected in updates.items():
            got = fba.extract_pack_entry(vi_idx_p, idd_p, k)
            assert got == expected, f'round-trip mismatch for {k}'

        new_vi_idx = vi_idx_p.read_bytes()
        full_idd = idd_p.read_bytes()
        assert full_idd[:base_len] == base_idd, 'base idd modified!'
        new_tail = full_idd[base_len:]

        m_bytes = tin.extractfile('data/manifest.json').read()
        manifest = json.loads(m_bytes)
        for entry in manifest['languages']['vi']['files']:
            if entry['path'] == 'FxStage.idx':
                entry['payload']['bytes'] = len(new_vi_idx)
                entry['payload']['sha256'] = sha256(new_vi_idx)
                break
        else:
            raise RuntimeError('missing vi/FxStage.idx in manifest')

        updated_tail = False
        for entry in manifest.get('packs', []):
            for part in entry.get('parts', []):
                if part.get('path') == 'payload/tails/vi/FxStage.idd.tail':
                    part['bytes'] = len(new_tail)
                    part['sha256'] = sha256(new_tail)
                    entry['bytes'] = len(full_idd)
                    entry['sha256'] = sha256(full_idd)
                    updated_tail = True
        assert updated_tail, 'missing vi FxStage tail in manifest'

        repl = {
            vi_idx_name: new_vi_idx,
            shared_tail_name: new_tail,
        }
        new_m = json.dumps(manifest, indent=2, ensure_ascii=False).encode('utf-8')
        if m_bytes.endswith(b'\n') and not new_m.endswith(b'\n'):
            new_m += b'\n'
        repl['data/manifest.json'] = new_m
        if 'data/launcher.json' in member_names:
            lr = tin.extractfile('data/launcher.json').read()
            launcher = json.loads(lr)
            launcher['manifest_sha256'] = sha256(new_m)
            nl = json.dumps(launcher, indent=2, ensure_ascii=False).encode('utf-8')
            if lr.endswith(b'\n') and not nl.endswith(b'\n'):
                nl += b'\n'
            repl['data/launcher.json'] = nl
        if 'data/manifest.sha256' in member_names:
            repl['data/manifest.sha256'] = (sha256(new_m) + '\n').encode('ascii')

        with tarfile.open(PLY_TMP, 'w:gz', format=tarfile.PAX_FORMAT) as tout:
            for m in tin.getmembers():
                if m.name in repl:
                    b = repl[m.name]
                    nm = tarfile.TarInfo(name=m.name)
                    nm.size = len(b); nm.mode = m.mode; nm.uid = m.uid; nm.gid = m.gid
                    nm.uname = m.uname; nm.gname = m.gname; nm.mtime = m.mtime
                    tout.addfile(nm, io.BytesIO(b))
                elif m.isfile():
                    tout.addfile(m, tin.extractfile(m))
                else:
                    tout.addfile(m)

    PLY_TMP.replace(PLY_TAR)
    print(f'DONE {PLY_TAR} sha256={sha256(PLY_TAR.read_bytes())[:16]}')


if __name__ == '__main__':
    main()
