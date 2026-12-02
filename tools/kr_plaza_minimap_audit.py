"""Kiểm tra tĩnh minimap KR 00967. Chỉ đọc client và bản PE unpacked.

Quét pack: --client CLIENT_00967. Đối chiếu địa chỉ CP406: thêm
--unpacked-pe KR_FULL_EXE (cần pefile, capstone). --write chỉ ghi metadata
vào hồ sơ của repo và yêu cầu cả hai nguồn đúng SHA-256.
"""

import argparse
import hashlib
import json
import struct
from pathlib import Path

if __package__:
    from .content_census import Pack, sha256
else:
    from content_census import Pack, sha256

REPORT = Path(__file__).resolve().parents[1] / "docs/evidence/content/c4-plaza-minimap-audit.json"
PACKED_SHA = "a52545c14b1fea423de655c3163d6360b628d61c1cd472b46fdbc8a9ffe15f4e"
UNPACKED_SHA = "cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b"
STEMS = ("MiniMap", "MiniMapLine", "MiniMapUserView", "MiniMapIconMy",
         "MiniMapIconCouple", "MiniMapIconObject")
SPRITES = tuple(f"Square/SQ_{stem}" for stem in STEMS)
OTHER_ASSETS = ("Square/SQ_BtMiniMap00", "Square/SQ_BtMiniMap01",
                "Map/Square01", "Etc/Square01_mm", "Theme/Square",
                "Map/LobbySquare01", "Etc/LobbySquare01_mm")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def scan_packs(root, names=SPRITES + OTHER_ASSETS):
    """Đọc mọi cặp .idx/.idd cấp gốc; băm nội dung đã giải mã của entry khớp."""
    indexes = sorted(root.glob("*.idx"))
    require(indexes and {p.stem for p in indexes} == {p.stem for p in root.glob("*.idd")},
            "Thiếu cặp .idx/.idd hoặc không có pack.")
    hits = {name.casefold(): {"name": name, "matches": []} for name in names}
    packs = []
    for idx in indexes:
        pack = Pack(root, idx.stem)
        idd_size = pack.idd.stat().st_size
        row = {"pack": idx.stem, "entries": len(pack.order),
               "idx_sha256": sha256(idx), "idd_bytes": idd_size}
        if idx.stem in ("FxDesktop", "FxMap"):
            row["idd_sha256"] = sha256(pack.idd)
        packs.append(row)
        for name, offset, size, _ in pack.order:
            require(offset + size <= idd_size, f"Entry vượt giới hạn pack {idx.name}.")
            if hit := hits.get(name.casefold()):
                require(sum(n == name for n, *_ in pack.order) == 1,
                        f"Tên trùng trong pack {idx.name}.")
                payload = pack.read(name)
                require(len(payload) == size, f"Entry đọc thiếu trong pack {idx.name}.")
                hit["matches"].append({"pack": idx.stem, "entry": name, "bytes": size,
                                       "decoded_sha256": hashlib.sha256(payload).hexdigest()})
    return {"packs": packs, "assets": list(hits.values())}


def scan_pe(packed, unpacked):
    """Kiểm quan hệ giữa toán hạng x86, vtable và chuỗi trên PE đã pin."""
    import capstone as cs
    import pefile
    from capstone import x86_const as x86

    def raw_section(pe, va):
        rva = va - pe.OPTIONAL_HEADER.ImageBase
        section = pe.get_section_by_rva(rva)
        return section is not None and 0 <= rva - section.VirtualAddress < section.SizeOfRawData

    require(sha256(unpacked) == UNPACKED_SHA, "PE unpacked không khớp SHA-256 của CP406.")
    packed_pe = pefile.PE(str(packed), fast_load=True)
    pe = pefile.PE(str(unpacked), fast_load=True)
    base = pe.OPTIONAL_HEADER.ImageBase
    require(base == 0x400000 and pe.FILE_HEADER.Machine == 0x14C, "PE phải là x86 tại base 0x400000.")
    require(not any(raw_section(packed_pe, va) for va in (0x112AAB8, 0x112BCC4)),
            "Địa chỉ kiểm tra có dữ liệu trên đĩa trong PE đóng gói.")
    md = cs.Cs(cs.CS_ARCH_X86, cs.CS_MODE_32)
    md.detail = True

    def read(va, size):
        require(raw_section(pe, va) and raw_section(pe, va + size - 1), f"VA không có dữ liệu: {va:#x}.")
        return pe.get_data(va - base, size)

    def insn(va, mnemonic):
        i = next(md.disasm(read(va, 15), va, count=1), None)
        require(i is not None and i.mnemonic == mnemonic, f"Lệnh khác dự kiến tại {va:#x}.")
        return i

    def pushed_string(va):
        operand, = insn(va, "push").operands
        require(operand.type == x86.X86_OP_IMM, f"Không thấy địa chỉ chuỗi tại {va:#x}.")
        value, nul, _ = read(operand.imm, 80).partition(b"\0")
        require(nul, f"Chuỗi không kết thúc tại {va:#x}.")
        return f"0x{operand.imm:X}", value.decode("ascii")

    def verify(va, mnemonic, operands):
        i = insn(va, mnemonic)
        require(i.op_str == operands, f"Toán hạng khác dự kiến tại {va:#x}.")

    def verify_slot(table, slot, target):
        value, = struct.unpack("<I", read(table + slot, 4))
        require(value == target, f"Slot vtable khác dự kiến tại {table + slot:#x}.")

    resources = []
    for i, (stem, path) in enumerate(zip(STEMS, SPRITES, strict=True)):
        query = 0x112A0CB + i * 0x20
        registration = 0x88C0F7 + i * 0x36
        offset = 0x67D0 + i * 4
        key_va, key = pushed_string(query)
        path_va, actual_path = pushed_string(registration)
        require(key == f"ITE_SQUARE_SQ_{stem.upper()}" and path == actual_path
                and pushed_string(registration + 5) == (key_va, key),
                f"Ánh xạ tài nguyên khác dự kiến: {key}.")
        verify(query + 8, "call", "0x1219880")
        verify(query + 16, "mov", f"dword ptr [{'ecx' if i % 2 == 0 else 'edx'} + {offset:#x}], eax")
        resources.append({"index": offset // 4, "offset": f"0x{offset:X}", "key": key, "key_va": key_va,
                          "path": path, "path_va": path_va, "register_va": f"0x{registration:X}",
                          "lookup_va": f"0x{query + 8:X}", "store_va": f"0x{query + 16:X}"})
    verify_slot(0x178BB08, 0xB0, 0x11298C0)
    verify_slot(0x178BB08, 0xC0, 0x112B280)
    verify_slot(0x17903EC, 0xC, 0x12197A0)
    verify(0x1129995, "call", "0x112a0a0")
    verify(0x121989C, "mov", "edx, dword ptr [ecx + 0xc]")
    verify(0x12197E6, "call", "0x880620")
    verify(0x112EB39, "call", "0x112a920")
    verify(0x112AAB8, "mov", "dword ptr [eax + 0x67cc], 1")
    verify(0x112B30D, "call", "0x112b6b0")
    verify(0x112B6BF, "cmp", "dword ptr [eax + 0x67cc], 0")
    verify(0x112B6C6, "jne", "0x112b6f3")
    verify(0x112B746, "mov", "edx, dword ptr [ecx + 0x67e4]")
    verify(0x112BAB4, "mov", "ecx, dword ptr [eax + 0x67e0]")
    verify(0x112BCBE, "mov", "eax, dword ptr [edx + 0x67dc]")
    verify(0x112BCC4, "mov", "ecx, dword ptr [eax]")
    verify(0x112BCC6, "mov", "edx, dword ptr [ecx + 0x24]")
    verify(0x112BCFD, "mov", "edx, dword ptr [ecx + 0x28]")
    require(pushed_string(0x112A1DF)[1] == OTHER_ASSETS[0], "Tên sprite nút minimap khác dự kiến.")
    return {
        "image_base": "0x400000",
        "packed_va_file_backed": False,
        "initializer": {"stage_vtable": "0x178BB08", "slot": "0xB0", "target": "0x11298C0",
                        "call": "0x1129995", "helper": "0x112A0A0"},
        "sprite_lookup": {"wrapper": "0x1219880", "vtable": "0x17903EC", "slot": "0xC",
                          "target": "0x12197A0", "path_lookup": "0x880620"},
        "map_load": {"opcode": 495, "reader": "0x112EAB0", "call": "0x112EB39", "target": "0x112A920",
                     "show_flag_offset": "0x67CC", "set_flag": "0x112AAB8"},
        "draw": {"stage_vtable": "0x178BB08", "slot": "0xC0", "target": "0x112B280", "call": "0x112B30D",
                 "helper": "0x112B6B0", "gate": "0x112B6BF", "object_load": "0x112B746",
                 "couple_load": "0x112BAB4", "own_load": "0x112BCBE", "null_read": "0x112BCC4"},
        "resources": resources,
    }


def audit(root, unpacked=None):
    packed = root / "CA.exe"
    require(sha256(packed) == PACKED_SHA, "CA.exe đóng gói không khớp bản 00967 đã pin.")
    report = {"id": "C4-PLAZA-ASSETS", "source": "kr_static", "status": "confirmed",
              "build": "KR 00967", "CA.exe_sha256": PACKED_SHA, **scan_packs(root)}
    if unpacked is not None:
        pe = scan_pe(packed, unpacked)
        report["kr-full.exe_sha256"] = UNPACKED_SHA
        report["resources"] = pe.pop("resources")
        report["pe"] = pe
        # Historical observations are citations, not outputs of the static scan.
        report["historical_context"] = {
            "source": "kr_runtime",
            "r45-c4-plaza-v8": {
                "overlay_report": "Tomb12/plaza-art-overlay-A.json",
                "overlay_sha256": "e133c7affe6ff124b5b76302d47c3048cb134efb74232e45143a3bb976013a06",
                "exception_log": "Tomb12/native-A.log",
                "exception_log_sha256": "6c63945fa14c7f91ce422ddeb1125b59d5af4c55a8a504f5cd5c1cd2e6cd0b2f",
                "overlay_base_idd_sha256": "515d5a90cf4a615478be5a3bfa8d97dc72e33bf60d913a75a54b7509a82ec9ea",
                "limit": "Overlay VN đã được ghi vào pack bản sao, chưa chứng minh client nạp từng entry.",
            },
            "r45-c4-plaza-v17": {
                "checkpoint": "CP406",
                "flag_override_report": "Tomb12/plaza-minimap-patch-A.json",
                "flag_override_sha256": "ee4941e084bf88c99725c9f6203db8dba670c31a2801169d8c2cd02fd2bb0b6d",
                "opcodes_in_CP406_WIRE": {"c2s": [638, 641, 647], "s2c": [495]},
                "limit": "Lượt đạt tắt nhánh vẽ minimap; không nghiệm thu minimap.",
            },
        }
        report["scope_limits"] = [
            "Đối chiếu tên entry trong các pack ở cấp gốc; không kết luận về asset ngoài bộ client được quét.",
            "Chưa biết vì sao lookup vẫn trả null trên bản sao đã ghép sprite VN.",
            "Không đo runtime mới, không kiểm điều kiện writer 654 và không đổi contract gói tin.",
        ]
    return report


def render(report):
    def encode(value):
        return json.dumps(value, ensure_ascii=False)

    def group(value):
        if isinstance(value, list) and value:
            return "[\n    " + ",\n    ".join(map(encode, value)) + "\n  ]"
        if isinstance(value, dict):
            return "{\n    " + ",\n    ".join(f"{encode(k)}: {encode(v)}" for k, v in value.items()) + "\n  }"
        return encode(value)

    return "{\n  " + ",\n  ".join(f"{encode(k)}: {group(v)}" for k, v in report.items()) + "\n}\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", type=Path, required=True)
    parser.add_argument("--unpacked-pe", type=Path)
    parser.add_argument("--write", action="store_true", help="Ghi hồ sơ JSON của repo.")
    args = parser.parse_args(argv)
    if args.write:
        if args.unpacked_pe is None:
            parser.error("--write cần --unpacked-pe của CP406.")
        output = REPORT.resolve()
        if (output.is_relative_to(args.client.resolve()) or output == args.unpacked_pe.resolve()
                or REPORT.is_symlink() or (REPORT.exists() and REPORT.stat().st_nlink > 1)):
            parser.error("Không ghi đè đầu vào audit.")
    try:
        data = render(audit(args.client, args.unpacked_pe))
        if args.write:
            REPORT.write_text(data, encoding="utf-8")
        else:
            print(data, end="")
    except (OSError, ValueError, ImportError, struct.error) as exc:
        parser.exit(1, f"Audit không hoàn tất: {exc}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
