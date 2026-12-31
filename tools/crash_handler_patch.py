#!/usr/bin/env python3
"""Append the `.crash` in-process crash reporter section to a KR 00967 `CA.exe`
copy (`vi`, `en`, or `ko`) so fatal crashes on **both native Windows and Wine**
automatically write:
  - `crash.txt` (UTC time, pid/tid, exception code/name/flags/params, EIP + module+offset,
    registers, guarded EBP backtrace, and top-of-stack DWORDs)
  - `crash.dmp` (best-effort `MiniDumpNormal` via `dbghelp.dll!MiniDumpWriteDump`)

Paths are read from `LANBOOM_CRASH_LOG` / `LANBOOM_CRASH_DMP` at startup; falls back
to `crash.txt` in the working directory if unset. Chains `AddressOfEntryPoint` cleanly
without modifying `.image`, `.repair`, `.l10n`, `.m8wait`, or `.lucci`.
"""
import argparse
import hashlib
import pefile
import struct
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
HOOK_C = HERE / 'crash_handler_hook.c'
SECTION_NAME = b'.crash\x00\x00'


def _align(value: int, alignment: int) -> int:
    return (value + alignment - 1) & ~(alignment - 1)


def _compile_hook(base_va: int) -> tuple[bytes, int]:
    """Compile `crash_handler_hook.c` as a flat i386 freestanding blob at `base_va`.
    Returns `(blob_bytes, crash_install_va)`.
    """
    with tempfile.TemporaryDirectory(prefix='lanboom-crash-hook-') as td:
        work = Path(td)
        obj = work / 'crash.o'
        elf = work / 'crash.elf'
        blob = work / 'crash.bin'
        script = work / 'link.ld'
        script.write_text(
            f'SECTIONS {{\n'
            f'  . = {base_va:#x};\n'
            f'  .all : {{ *(.text*) *(.rodata*) *(.data*) *(.bss*) *(COMMON) BYTE(0) }}\n'
            f'  /DISCARD/ : {{ *(.comment) *(.note*) *(.eh_frame*) }}\n'
            f'}}\n'
        )
        subprocess.run(
            [
                'clang', '--target=i386-none-elf', '-O2', '-ffreestanding', '-fno-pic',
                '-fno-builtin', '-fno-stack-protector', '-fno-asynchronous-unwind-tables',
                '-mno-sse', '-Wall', '-Werror',
                '-c', str(HOOK_C), '-o', str(obj),
            ],
            check=True,
        )
        subprocess.run(
            ['ld.lld', '-m', 'elf_i386', '-T', str(script), '-o', str(elf), str(obj)],
            check=True,
        )
        subprocess.run(
            ['llvm-objcopy', '-O', 'binary', '-j', '.all', str(elf), str(blob)],
            check=True,
        )
        syms: dict[str, int] = {}
        nm_out = subprocess.run(
            ['llvm-nm', str(elf)], check=True, capture_output=True, text=True
        ).stdout
        for line in nm_out.splitlines():
            parts = line.split()
            if len(parts) == 3:
                syms[parts[2]] = int(parts[0], 16)
        if 'crash_install' not in syms:
            raise RuntimeError('missing crash_install symbol in compiled .crash blob')
        return blob.read_bytes(), syms['crash_install']


def _build_entry_stub(stub_va: int, install_va: int, prev_ep_va: int) -> bytes:
    """`pushad; pushfd; call crash_install; popfd; popad; jmp prev_ep_va` (12B)."""
    out = bytearray()
    out.extend(b'\x60\x9c')  # pushad; pushfd
    out.extend(b'\xe8' + struct.pack('<i', install_va - (stub_va + len(out) + 5)))
    out.extend(b'\x9d\x61')  # popfd; popad
    out.extend(b'\xe9' + struct.pack('<i', prev_ep_va - (stub_va + len(out) + 5)))
    return bytes(out)


def apply_bytes(image: bytes) -> tuple[bytes, str]:
    """Return `(patched_pe_bytes, sha256_hex)` with `.crash` appended and EP chained."""
    data = bytearray(image)
    pe = pefile.PE(data=image, fast_load=True)
    if any(sec.Name.rstrip(b'\x00') == b'.crash' for sec in pe.sections):
        raise ValueError('.crash section already present')

    ib = pe.OPTIONAL_HEADER.ImageBase
    sec_align = pe.OPTIONAL_HEADER.SectionAlignment
    file_align = pe.OPTIONAL_HEADER.FileAlignment
    prev_ep_va = ib + pe.OPTIONAL_HEADER.AddressOfEntryPoint

    last = pe.sections[-1]
    new_rva = _align(last.VirtualAddress + max(last.Misc_VirtualSize, last.SizeOfRawData), sec_align)
    new_raw = _align(len(data), file_align)
    sec_va = ib + new_rva

    # Place the 12-byte entry stub (padded to 16B) at offset 0 of `.crash`.
    stub_pad = 16
    blob, install_va = _compile_hook(sec_va + stub_pad)
    stub = _build_entry_stub(sec_va, install_va, prev_ep_va)
    assert len(stub) <= stub_pad
    payload = stub + b'\x90' * (stub_pad - len(stub)) + blob
    new_vsize = len(payload)
    new_rsize = _align(new_vsize, file_align)

    sec_tbl_end = last.get_file_offset() + 40
    if sec_tbl_end + 40 > pe.OPTIONAL_HEADER.SizeOfHeaders or any(data[sec_tbl_end:sec_tbl_end + 40]):
        raise ValueError('no room for .crash section header')

    data[sec_tbl_end:sec_tbl_end + 40] = struct.pack(
        '<8sIIIIIIHHI',
        SECTION_NAME,
        new_vsize,
        new_rva,
        new_rsize,
        new_raw,
        0, 0, 0, 0,
        0xE0000060,  # MEM_WRITE | MEM_EXECUTE | MEM_READ | CNT_INITIALIZED_DATA | CNT_CODE
    )
    coff_off = pe.DOS_HEADER.e_lfanew + 4
    num_sec = struct.unpack_from('<H', data, coff_off + 2)[0]
    struct.pack_into('<H', data, coff_off + 2, num_sec + 1)
    opt_off = coff_off + 20
    # AddressOfEntryPoint (+16 in OptionalHeader)
    struct.pack_into('<I', data, opt_off + 16, new_rva)
    # SizeOfImage (+56 in OptionalHeader)
    struct.pack_into('<I', data, opt_off + 56, _align(new_rva + new_vsize, sec_align))
    # Clear CheckSum (+64 in OptionalHeader)
    struct.pack_into('<I', data, opt_off + 64, 0)

    if len(data) < new_raw:
        data.extend(b'\x00' * (new_raw - len(data)))
    data.extend(payload)
    data.extend(b'\x00' * (new_rsize - len(payload)))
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
