#!/usr/bin/env python3
"""Append the `.lucci` code-cave section to a KR 00967 `CA.exe` copy (`vi`, `en`, or `ko`)
so `S->C 149` (`0x95`: `u8 row, u8 col, u8 state, u8 play_sfx`) switches `CGOTileStatic`
states (e.g. `Tile17_Static/Lucci00`: `0=S00Off`, `1=G01On`, `2=G02Drop`, `3=G03Wait`)
and optionally plays SFX `0x94` (`Wave/Obj_SpitOutLucci`).

Verified live on Wine (`qa1230-lucci-patch-r2`): all 8/8 `PangLand03` towers switched
synchronously on Client A and Client B with `errs=0, disc=0`.
Stock unpatched KR 00967 clients safely ignore `S->C 149` via dispatcher `default:`.
"""
import argparse
import hashlib
import pefile
import struct
from pathlib import Path

SECTION_NAME = b'.lucci\x00\x00'
HOOK_VA = 0x00E5DCA9
HOOK_RESUME_VA = 0x00E5DCB3
DISPATCH_RET_VA = 0x00E5DDB2
EXPECTED_PREIMAGE = bytes.fromhex('8b45f083b8746c000000')

FN_IS_VALID_CELL = 0x00EA5D90
FN_CELL_INDEX = 0x00EB7190
FN_HAS_SLOT = 0x00EBC1C0
FN_GRID_AT = 0x00ED1130
FN_SET_STATE = 0x00B33270
FN_AUDIO_INST = 0x0054EAF0
FN_AUDIO_PLAY = 0x00D1CD10

# Prologue checks verified across `vi`, `en`, and `ko` `CA.exe` builds.
PROLOGUE_CHECKS = (
    (HOOK_VA, EXPECTED_PREIMAGE, 'S->C dispatcher default hook'),
    (FN_IS_VALID_CELL, bytes.fromhex('558bec83ec08'), 'map::is_valid_cell'),
    (FN_CELL_INDEX, bytes.fromhex('558bec83ec18'), 'map::cell_index'),
    (FN_HAS_SLOT, bytes.fromhex('558bec83ec08'), 'map::has_slot'),
    (FN_GRID_AT, bytes.fromhex('558bec83ec08'), 'tile_grid::at'),
    (FN_SET_STATE, bytes.fromhex('558bec51894dfc'), 'CGOTileStatic::set_state'),
    (FN_AUDIO_PLAY, bytes.fromhex('558bec6aff'), 'AudioMgr::play_sfx'),
)


class _Asm:
    def __init__(self, base_va: int):
        self.base = base_va
        self.buf = bytearray()
        self.labels: dict[str, int] = {}
        self.fixups: list[tuple[int, str]] = []

    @property
    def pc(self) -> int:
        return self.base + len(self.buf)

    def label(self, name: str) -> None:
        self.labels[name] = self.pc

    def emit(self, bs: bytes) -> None:
        self.buf.extend(bs)

    def rel32_to_va(self, opcode: bytes, target_va: int) -> None:
        self.buf.extend(opcode)
        self.buf.extend(struct.pack('<i', target_va - (self.pc + 4)))

    def rel32_to_label(self, opcode: bytes, name: str) -> None:
        self.buf.extend(opcode)
        self.fixups.append((len(self.buf), name))
        self.buf.extend(b'\x00\x00\x00\x00')

    def finalize(self) -> bytes:
        for off, name in self.fixups:
            target = self.labels[name]
            struct.pack_into('<i', self.buf, off, target - (self.base + off + 4))
        return bytes(self.buf)


def build_cave(cave_va: int) -> bytes:
    """Assemble the 276-byte `.lucci` handler cave at `cave_va`."""
    a = _Asm(cave_va)
    # cmp dword ptr [ebp-0x20], 0x95 (raw opcode saved by S->C dispatcher 0x00e5d3ca)
    a.emit(b'\x81\x7d\xe0\x95\x00\x00\x00')
    a.rel32_to_label(b'\x0f\x84', 'handle_149')

    # Non-149: replay replaced 10 bytes and resume at 0x00e5dcb3
    a.emit(EXPECTED_PREIMAGE)
    a.rel32_to_va(b'\xe9', HOOK_RESUME_VA)

    a.label('handle_149')
    a.emit(b'\x53\x56\x57')        # push ebx; push esi; push edi
    a.emit(b'\x83\xec\x10')        # sub esp, 0x10 ([esp+0]=row, +4=col, +8=state, +12=sfx)

    for disp in (0, 4, 8, 12):
        a.emit(b'\x8b\x4d\x08')    # mov ecx, [ebp+0x8]
        a.emit(b'\x8b\x01')        # mov eax, [ecx]
        a.emit(b'\xff\x50\x3c')    # call [eax+0x3c] (read_u8)
        a.emit(b'\x0f\xb6\xc0')    # movzx eax, al
        a.emit(bytes([0x89, 0x44, 0x24, disp]))  # mov [esp+disp], eax

    # this ([ebp-0x10]) -> stage ([+0x6c54]) -> map ([+0x1df06c])
    a.emit(b'\x8b\x4d\xf0')
    a.emit(b'\x85\xc9')
    a.rel32_to_label(b'\x0f\x84', 'done')
    a.emit(b'\x8b\x81\x54\x6c\x00\x00')
    a.emit(b'\x85\xc0')
    a.rel32_to_label(b'\x0f\x84', 'done')
    a.emit(b'\x8b\xb0\x6c\xf0\x1d\x00')
    a.emit(b'\x85\xf6')
    a.rel32_to_label(b'\x0f\x84', 'done')

    # KR 00967 map helpers take `(row=[ebp+8], col=[ebp+0xc])` (`push col; push row`).
    a.emit(b'\x8b\x5c\x24\x00')    # mov ebx, [esp+0]   (row)
    a.emit(b'\x8b\x7c\x24\x04')    # mov edi, [esp+4]   (col)
    a.emit(b'\x57\x53')            # push edi (col); push ebx (row)
    a.emit(b'\x8b\xce')            # mov ecx, esi
    a.rel32_to_va(b'\xe8', FN_IS_VALID_CELL)
    a.emit(b'\x85\xc0')
    a.rel32_to_label(b'\x0f\x84', 'done')

    a.emit(b'\x57\x53')            # push edi (col); push ebx (row)
    a.emit(b'\x8b\xce')
    a.rel32_to_va(b'\xe8', FN_CELL_INDEX)
    a.emit(b'\x8b\xf8')            # mov edi, eax (idx)

    a.emit(b'\x57')                # push edi (idx)
    a.emit(b'\x8b\xce')
    a.rel32_to_va(b'\xe8', FN_HAS_SLOT)
    a.emit(b'\x84\xc0')
    a.rel32_to_label(b'\x0f\x84', 'done')

    a.emit(b'\x57')                # push edi (idx)
    a.emit(b'\x8d\x8e\xf4\x1c\x00\x00')  # lea ecx, [esi+0x1cf4]
    a.rel32_to_va(b'\xe8', FN_GRID_AT)
    a.emit(b'\x85\xc0')
    a.rel32_to_label(b'\x0f\x84', 'done')
    a.emit(b'\x8b\x08')            # mov ecx, [eax] (CGOTileStatic*)
    a.emit(b'\x85\xc9')
    a.rel32_to_label(b'\x0f\x84', 'done')

    # tile->set_state(state)
    a.emit(b'\x8b\x54\x24\x08')
    a.emit(b'\x52')
    a.rel32_to_va(b'\xe8', FN_SET_STATE)

    # if (play_sfx != 0) AudioMgr::instance()->play_sfx(0x94, 1, 0)
    a.emit(b'\x83\x7c\x24\x0c\x00')
    a.rel32_to_label(b'\x0f\x84', 'done')
    a.rel32_to_va(b'\xe8', FN_AUDIO_INST)
    a.emit(b'\x85\xc0')
    a.rel32_to_label(b'\x0f\x84', 'done')
    a.emit(b'\x6a\x00')
    a.emit(b'\x6a\x01')
    a.emit(b'\x68\x94\x00\x00\x00')
    a.emit(b'\x8b\xc8')
    a.rel32_to_va(b'\xe8', FN_AUDIO_PLAY)

    a.label('done')
    a.emit(b'\x83\xc4\x10')
    a.emit(b'\x5f\x5e\x5b')
    a.rel32_to_va(b'\xe9', DISPATCH_RET_VA)
    return a.finalize()


def _align(value: int, alignment: int) -> int:
    return (value + alignment - 1) & ~(alignment - 1)


def _va_to_off(pe: pefile.PE, va: int) -> int:
    rva = va - pe.OPTIONAL_HEADER.ImageBase
    for sec in sorted(pe.sections, key=lambda s: s.Misc_VirtualSize):
        if sec.VirtualAddress <= rva < sec.VirtualAddress + sec.SizeOfRawData:
            return rva - sec.VirtualAddress + sec.PointerToRawData
    raise ValueError(f'VA out of PE sections: {va:#x}')


def apply_bytes(image: bytes) -> tuple[bytes, str]:
    """Return `(patched_pe_bytes, sha256_hex)` after strict preimage verification."""
    data = bytearray(image)
    pe = pefile.PE(data=image, fast_load=True)
    if any(sec.Name.rstrip(b'\x00') == b'.lucci' for sec in pe.sections):
        raise ValueError('.lucci section already present')
    for va, expected, label in PROLOGUE_CHECKS:
        off = _va_to_off(pe, va)
        actual = bytes(data[off:off + len(expected)])
        if actual != expected:
            raise ValueError(f'byte mismatch at {label} ({va:#x}): {actual.hex()} != {expected.hex()}')

    ib = pe.OPTIONAL_HEADER.ImageBase
    sec_align = pe.OPTIONAL_HEADER.SectionAlignment
    file_align = pe.OPTIONAL_HEADER.FileAlignment
    last = pe.sections[-1]
    new_rva = _align(last.VirtualAddress + max(last.Misc_VirtualSize, last.SizeOfRawData), sec_align)
    new_raw = _align(len(data), file_align)
    cave_va = ib + new_rva
    cave = build_cave(cave_va)
    new_rsize = _align(len(cave), file_align)
    new_vsize = len(cave)

    sec_tbl_end = last.get_file_offset() + 40
    if sec_tbl_end + 40 > pe.OPTIONAL_HEADER.SizeOfHeaders or any(data[sec_tbl_end:sec_tbl_end + 40]):
        raise ValueError('no room for .lucci section header')

    data[sec_tbl_end:sec_tbl_end + 40] = struct.pack(
        '<8sIIIIIIHHI',
        SECTION_NAME,
        new_vsize,
        new_rva,
        new_rsize,
        new_raw,
        0, 0, 0, 0,
        0x60000020,  # MEM_EXECUTE | MEM_READ | CNT_CODE
    )
    coff_off = pe.DOS_HEADER.e_lfanew + 4
    num_sec = struct.unpack_from('<H', data, coff_off + 2)[0]
    struct.pack_into('<H', data, coff_off + 2, num_sec + 1)
    opt_off = coff_off + 20
    struct.pack_into('<I', data, opt_off + 56, _align(new_rva + new_vsize, sec_align))
    struct.pack_into('<I', data, opt_off + 64, 0)

    if len(data) < new_raw:
        data.extend(b'\x00' * (new_raw - len(data)))
    data.extend(cave)
    data.extend(b'\x00' * (new_rsize - len(cave)))

    hook_off = _va_to_off(pe, HOOK_VA)
    jmp = b'\xe9' + struct.pack('<i', cave_va - (HOOK_VA + 5)) + b'\x90' * 5
    data[hook_off:hook_off + len(jmp)] = jmp
    out = bytes(data)
    return out, hashlib.sha256(out).hexdigest()


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('src', type=Path)
    ap.add_argument('out', type=Path)
    args = ap.parse_args()
    if args.src.resolve() == args.out.resolve():
        raise SystemExit('refusing to overwrite source exe in-place')
    patched, sha = apply_bytes(args.src.read_bytes())
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(patched)
    print(f'wrote {args.out} ({len(patched)}B, sha256={sha})')


if __name__ == '__main__':
    main()
