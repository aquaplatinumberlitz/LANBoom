#!/usr/bin/env python3
"""Reproducible F6-01 BingBing (`럭키빙빙`) client asset & 2-byte unlock builder.

What this tool does on an ISOLATED client staging directory (never mutates main/Codex):
1. Optionally overlays the newest L10n v14 VI pack (`pha-d-l10n-pack-v14`) so all sprites
   (including crisp `N.VỤ CLAN` and `Siêu Cấp` banners) are up to date.
2. Extracts the 100% original Boom VN (`vn-116/fx.idx`) `GlobalUI/BtGachapon` (`77x110`,
   5 states) and injects it into `FxDesktop.idx/.idd` as `GlobalUI/BtBingBing`.
3. Renders `Shop/S_BtLotGetFive` (`56x290`, 5 states matching `Shop/S_BtLotReset` with
   `"QUAY 5 LẦN"` and clean bottom transparency so it clears `S_BtLotReset` at `y=264`)
   and injects it into `FxStage.idx/.idd`.
4. Applies the exact fail-closed 2-byte unlock patch in `CA.exe` at VA `0x4960a0`
   (`IsBingBingEnabled`): `xor al, al` (`32 c0`) -> `mov al, 1` (`b0 01`), verifying
   the full 16-byte function prologue before patching.
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import struct
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, "/home/admin/boom/repos/boom-re/tools")
sys.path.insert(0, "/home/admin/boom/repos/boom-re-l10n/tools")
sys.path.insert(0, str(REPO_ROOT / "tools"))

import idf  # type: ignore
import i16  # type: ignore
import l10n_949x as codec  # type: ignore

BINGBING_UNLOCK_VA = 0x4960A0
IMAGE_BASE = 0x400000
EXPECTED_ORIG_PROLOGUE = bytes.fromhex("558bec51894dfc32c08be55dc3cccccc")
EXPECTED_PATCHED_PROLOGUE = bytes.fromhex("558bec51894dfc" + "b001" + "8be55dc3cccccc")

FONT_CANDIDATES = (
    "/usr/share/fonts/TTF/OpenSans-CondensedBold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSansCondensed-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
)


def pick_font(size: int) -> ImageFont.FreeTypeFont:
    for p in FONT_CANDIDATES:
        if Path(p).is_file():
            return ImageFont.truetype(p, size)
    raise FileNotFoundError("No bold TTF font available for S_BtLotGetFive")


def extract_pack_entry(idx_path: Path, idd_path: Path, target: str) -> bytes:
    cipher = idx_path.read_bytes()
    key = int.from_bytes(cipher[:4], "little")
    plain = idf.decrypt_idx(cipher, key)
    _, ents, _ = idf.parse_idx(plain)
    for name, off, size, c, d in ents:
        if name.lower() == target.lower():
            with idd_path.open("rb") as stream:
                stream.seek(off)
                raw = stream.read(size)
            if len(raw) != size:
                raise ValueError(f"Truncated pack entry: {idd_path}/{name}")
            return idf.unpack_entry(name, raw, c, d)
    raise KeyError(f"{target} not found in {idx_path}")


def upsert_pack_entries(idx_path: Path, idd_path: Path, entries_map: dict[str, bytes]) -> None:
    """Insert or replace entries in an `.idx/.idd` pair, preserving case-insensitive sort order
    required by `CA.exe`'s binary search, with full round-trip verification."""
    cipher = idx_path.read_bytes()
    key = int.from_bytes(cipher[:4], "little")
    plain_in = idf.decrypt_idx(cipher, key)
    ver, ents, end = idf.parse_idx(plain_in)
    if ver is None or end != len(plain_in):
        raise ValueError(f"Unsupported or corrupt idx format: {idx_path}")

    default_ekey = next((ek for _, _, _, ek, crc in ents if ek and crc not in (0, 1)), 0)
    remaining = {k.lower(): (k, v) for k, v in entries_map.items()}
    cur_size = idd_path.stat().st_size

    new_ents: list[tuple[str, int, int, int, int]] = []
    with idd_path.open("ab") as idd_stream:
        for name, off, size, ekey, crc in ents:
            hit = remaining.pop(name.lower(), None)
            if hit is not None:
                _, blob = hit
                if blob.startswith(b"\xff\xd8\xff"):
                    ekey = 0
                    new_crc = 0
                    raw = blob
                else:
                    new_crc = idf._crc32(ekey, blob) if (ekey and crc not in (0, 1)) else crc
                    raw = idf.encrypt_entry(blob, ekey) if ekey else blob
                if idf.unpack_entry(name, raw, ekey, new_crc) != blob:
                    raise ValueError(f"Round-trip check failed replacing {name}")
                new_ents.append((name, cur_size, len(raw), ekey, new_crc))
                idd_stream.write(raw)
                cur_size += len(raw)
            else:
                new_ents.append((name, off, size, ekey, crc))

        for _, (name, blob) in remaining.items():
            if blob.startswith(b"\xff\xd8\xff"):
                ekey = 0
                new_crc = 0
                raw = blob
            else:
                ekey = default_ekey
                new_crc = idf._crc32(ekey, blob) if ekey else 0
                raw = idf.encrypt_entry(blob, ekey) if ekey else blob
            if idf.unpack_entry(name, raw, ekey, new_crc) != blob:
                raise ValueError(f"Round-trip check failed inserting {name}")
            new_ents.append((name, cur_size, len(raw), ekey, new_crc))
            idd_stream.write(raw)
            cur_size += len(raw)

    # Critical: CA.exe binary-searches `.idx` entries using case-insensitive ASCII/cp949 order!
    new_ents.sort(key=lambda e: e[0].lower())

    plain_out = bytearray()
    plain_out.extend(struct.pack("<III", 0, ver, len(new_ents)))
    for name, off, size, ekey, crc in new_ents:
        name_bytes = name.encode("cp949")
        plain_out.extend(struct.pack("<i", len(name_bytes)))
        plain_out.extend(name_bytes)
        plain_out.extend(struct.pack("<IIII", off, size, ekey, crc))

    new_cipher = codec.encrypt_idx(bytes(plain_out), key)
    idx_path.write_bytes(new_cipher)

    # Full round-trip verification after write
    ver2, ents2, end2 = idf.parse_idx(idf.decrypt_idx(idx_path.read_bytes(), key))
    if ver2 != ver or end2 != len(plain_out) or len(ents2) != len(new_ents):
        raise ValueError(f"Post-write idx verification failed: {idx_path}")
    for name, expected_blob in entries_map.items():
        got = extract_pack_entry(idx_path, idd_path, name)
        if got != expected_blob:
            raise ValueError(f"Post-write payload mismatch for {name}")


def build_sbtlotgetfive(reset_blob: bytes, preview_path: Path | None = None, *, lang="vi") -> bytes:
    """Render `Shop/S_BtLotGetFive` (`56x290`, 5 states x `56x58`) styled after `S_BtLotReset`
    with clean golden-orange 'QUAY 5 LẦN' plates that leave 8px transparent margin at bottom."""
    parsed = i16.parse(reset_blob)
    (h, w), raw_img = parsed["sizes"][0], parsed["images"][0]
    if (w, h) != (56, 290):
        raise ValueError(f"Unexpected S_BtLotReset dimensions: {(w, h)}")
    rgba, _, _ = i16.decode_image(raw_img, w, h)
    ref_img = Image.frombytes("RGBA", (w, h), rgba)
    row_h = h // 5

    # 5 button states: normal, pressed, disabled, hover, focus (gold/orange accent to stand out from blue Reset)
    palettes = [
        ((245, 162, 20), (218, 108, 8), (255, 248, 220), (88, 36, 0)),     # normal
        ((215, 128, 10), (185, 84, 5), (255, 232, 180), (70, 24, 0)),      # pressed
        ((130, 145, 165), (105, 118, 138), (190, 200, 212), (62, 72, 86)), # disabled
        ((255, 192, 48), (240, 132, 16), (255, 255, 240), (96, 42, 0)),    # hover
        ((255, 184, 38), (232, 122, 12), (255, 252, 232), (90, 38, 0)),    # focus
    ]

    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(canvas)
    f_top = pick_font(12)
    f_bot = pick_font(11)

    for state_idx, (top_c, bot_c, txt_c, out_c) in enumerate(palettes):
        y0 = state_idx * row_h
        # Keep 50px tall button inside 58px frame (clear 8px gap above S_BtLotReset at y=264!)
        bh = 48
        # Build chevron polygon matching S_BtLotReset silhouette (left-pointing bevel)
        poly_outer = [(12, y0 + 1), (w - 3, y0 + 1), (w - 1, y0 + 3), (w - 1, y0 + bh - 3), (w - 3, y0 + bh - 1), (12, y0 + bh - 1), (1, y0 + bh // 2)]
        poly_inner = [(14, y0 + 4), (w - 4, y0 + 4), (w - 4, y0 + bh - 4), (14, y0 + bh - 4), (5, y0 + bh // 2)]
        draw.polygon(poly_outer, fill=(232, 236, 242, 255), outline=(22, 34, 64, 255))
        draw.polygon(poly_inner, fill=(*top_c, 255), outline=(*bot_c, 255))
        # Subtle lower-half shading for 3D button bevel (without wiping upper half)
        shade = Image.new("RGBA", (w, bh), (0, 0, 0, 0))
        sd = ImageDraw.Draw(shade)
        sd.polygon([(x, y - y0) for x, y in poly_inner], fill=(*top_c, 255))
        # Clip lower half to bot_c
        lower = Image.new("RGBA", (w, bh), (0, 0, 0, 0))
        ld = ImageDraw.Draw(lower)
        ld.rectangle([0, bh // 2, w, bh], fill=(*bot_c, 160))
        mask = Image.new("L", (w, bh), 0)
        md = ImageDraw.Draw(mask)
        md.polygon([(x, y - y0) for x, y in poly_inner], fill=255)
        shade.paste(Image.alpha_composite(shade, lower), (0, 0), mask)
        canvas.paste(shade, (0, y0), mask)

        # Draw crisp two-line Vietnamese text centered inside button body (x=12..52)
        cx = 32
        title, count = ("SPIN", "5x") if lang == "en" else ("QUAY", "5 LẦN")
        lines = [(title, f_top, y0 + 9), (count, f_bot, y0 + 25)]
        for text, font, ty in lines:
            bb = draw.textbbox((0, 0), text, font=font)
            tw = bb[2] - bb[0]
            tx = int(cx - tw / 2)
            for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1), (1, 1)):
                draw.text((tx + dx, ty + dy), text, font=font, fill=(*out_c, 255))
            draw.text((tx, ty), text, font=font, fill=(*txt_c, 255))

    # Snap alpha strictly to 0 or 255 because S_BtLotReset is RGB565 color-key (no 8-bit alpha channel)
    px = canvas.load()
    for yy in range(h):
        for xx in range(w):
            r, g, b, a = px[xx, yy]
            if a < 128:
                px[xx, yy] = (0, 0, 0, 0)
            else:
                px[xx, yy] = (r, g, b, 255)

    if preview_path is not None:
        preview_path.parent.mkdir(parents=True, exist_ok=True)
        canvas.save(preview_path)

    return i16.encode(reset_blob, [canvas.tobytes()])


def _va_to_off(pe, va: int) -> int:
    rva = va - pe.OPTIONAL_HEADER.ImageBase
    for sec in pe.sections:
        start = sec.VirtualAddress
        span = max(sec.Misc_VirtualSize, sec.SizeOfRawData)
        if start <= rva < start + span:
            return sec.PointerToRawData + (rva - start)
    raise ValueError(f"VA {hex(va)} not mapped in PE sections")


def apply_bytes(image: bytes) -> tuple[bytes, str]:
    """Apply the fail-closed 2-byte `IsBingBingEnabled` (`0x4960a0`) unlock patch to PE bytes.

    Returns `(patched_bytes, sha256_hex)`. Rejects unexpected prologues and double-patches;
    callers needing idempotency should use `patch_ca_exe_unlock_bingbing`.
    """
    import pefile

    pe = pefile.PE(data=image, fast_load=True)
    off = _va_to_off(pe, BINGBING_UNLOCK_VA)
    cur = image[off : off + len(EXPECTED_ORIG_PROLOGUE)]
    if cur != EXPECTED_ORIG_PROLOGUE:
        raise ValueError(
            f"Refusing to patch BingBing gate: unexpected bytes at VA {hex(BINGBING_UNLOCK_VA)} "
            f"(got {cur.hex()}, expected {EXPECTED_ORIG_PROLOGUE.hex()})"
        )
    buf = bytearray(image)
    buf[off + 7 : off + 9] = b"\xb0\x01"
    out = bytes(buf)
    return out, hashlib.sha256(out).hexdigest()


def patch_ca_exe_unlock_bingbing(ca_exe: Path) -> str:
    import pefile

    raw = ca_exe.read_bytes()
    pe = pefile.PE(data=raw, fast_load=True)
    off = _va_to_off(pe, BINGBING_UNLOCK_VA)
    cur = raw[off : off + len(EXPECTED_ORIG_PROLOGUE)]
    if cur == EXPECTED_PATCHED_PROLOGUE:
        return "already_patched"
    patched, _ = apply_bytes(raw)
    ca_exe.write_bytes(patched)
    return "patched_2_bytes"


def overlay_v14_pack(game_dir: Path, v14_root: Path, lang: str = "vi") -> int:
    copied = 0
    for src_dir in (v14_root / f"949x-{lang}", v14_root / "shared", v14_root / "shared" / lang):
        if not src_dir.is_dir():
            continue
        for item in sorted(src_dir.iterdir()):
            if item.is_file() and item.suffix.lower() in (".idx", ".idd", ".ssd", ".ini", ".bik"):
                shutil.copy2(item, game_dir / item.name)
                copied += 1
    return copied


def main() -> None:
    ap = argparse.ArgumentParser(description="Build F6-01 BingBing sprites + 2-byte unlock in isolated client dir")
    ap.add_argument("--game-dir", type=Path, required=True, help="Isolated staged game directory containing CA.exe & packs")
    ap.add_argument("--vn-client", type=Path, default=Path("/home/admin/boom/clients/vn-116"))
    ap.add_argument("--v14-pack", type=Path, default=Path("/home/admin/boom/repos/boom-kr-server/local/runs/pha-d-l10n-pack-v14"))
    ap.add_argument("--preview-dir", type=Path, default=None)
    args = ap.parse_args()

    if args.v14_pack and args.v14_pack.is_dir():
        n = overlay_v14_pack(args.game_dir, args.v14_pack, "vi")
        print(f"[v14] Overlaid {n} latest L10n v14 VI files onto {args.game_dir}")

    # 1. Original Boom VN GlobalUI/BtGachapon -> GlobalUI/BtBingBing in FxDesktop
    bt_gachapon_blob = extract_pack_entry(args.vn_client / "fx.idx", args.vn_client / "fx.idd", "GlobalUI/BtGachapon")
    upsert_pack_entries(
        args.game_dir / "FxDesktop.idx",
        args.game_dir / "FxDesktop.idd",
        {"GlobalUI/BtBingBing": bt_gachapon_blob},
    )
    print(f"[pack] Injected original vn-116 GlobalUI/BtBingBing ({len(bt_gachapon_blob)} B) into FxDesktop")

    # 2. Shop/S_BtLotGetFive in FxStage
    reset_blob = extract_pack_entry(args.game_dir / "FxStage.idx", args.game_dir / "FxStage.idd", "Shop/S_BtLotReset")
    preview_five = (args.preview_dir / "built_sbtlotgetfive.png") if args.preview_dir else None
    get_five_blob = build_sbtlotgetfive(reset_blob, preview_five)
    upsert_pack_entries(
        args.game_dir / "FxStage.idx",
        args.game_dir / "FxStage.idd",
        {"Shop/S_BtLotGetFive": get_five_blob},
    )
    print(f"[pack] Injected Shop/S_BtLotGetFive ({len(get_five_blob)} B) into FxStage")

    # 3. 2-byte unlock patch in isolated CA.exe
    status = patch_ca_exe_unlock_bingbing(args.game_dir / "CA.exe")
    sha = hashlib.sha256((args.game_dir / "CA.exe").read_bytes()).hexdigest()[:12]
    print(f"[patch] CA.exe IsBingBingEnabled (0x4960a0): {status} (sha={sha})")


if __name__ == "__main__":
    main()
