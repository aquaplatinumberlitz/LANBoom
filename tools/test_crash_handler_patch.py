#!/usr/bin/env python3
"""Unit tests for `tools/crash_handler_patch.py`."""
import pefile
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import crash_handler_patch as CHP

CA_CANDIDATES = (
    Path('/home/admin/boom/repos/boom-re-l10n/l10n/.cache/poptag-client/CA.exe'),
    Path('/home/admin/boom/clients/kr-00967/CA.exe'),
    Path('/home/admin/boom/repos/boom-kr-server/local/runs/user-live-20261230/player/data/payload/languages/vi/CA.exe'),
)


def unpatched_ca():
    for path in CA_CANDIDATES:
        if not path.exists():
            continue
        pe = pefile.PE(data=path.read_bytes(), fast_load=True)
        if not any(sec.Name.rstrip(b'\x00') == b'.crash' for sec in pe.sections):
            return path
    return None


class TestCrashHandlerPatch(unittest.TestCase):
    def test_compiles_and_chains_entry_point_on_vi_ca(self):
        source = unpatched_ca()
        if source is None:
            self.skipTest('no unpatched CA.exe fixture present')
        src = source.read_bytes()
        orig_pe = pefile.PE(data=src, fast_load=True)
        orig_ep_va = orig_pe.OPTIONAL_HEADER.ImageBase + orig_pe.OPTIONAL_HEADER.AddressOfEntryPoint

        patched, sha = CHP.apply_bytes(src)
        self.assertEqual(len(sha), 64)

        pe = pefile.PE(data=patched, fast_load=True)
        last = pe.sections[-1]
        self.assertEqual(last.Name.rstrip(b'\x00'), b'.crash')
        self.assertEqual(last.Characteristics & 0xE0000020, 0xE0000020)
        self.assertEqual(pe.OPTIONAL_HEADER.AddressOfEntryPoint, last.VirtualAddress)
        self.assertGreater(pe.OPTIONAL_HEADER.SizeOfImage, orig_pe.OPTIONAL_HEADER.SizeOfImage)

        # Verify entry stub starts with pushad; pushfd; call; popfd; popad; jmp orig_ep_va
        stub = patched[last.PointerToRawData:last.PointerToRawData + 14]
        self.assertEqual(stub[:3], b'\x60\x9c\xe8')
        self.assertEqual(stub[7:10], b'\x9d\x61\xe9')
        stub_va = pe.OPTIONAL_HEADER.ImageBase + last.VirtualAddress
        jmp_rel = struct.unpack_from('<i', stub, 10)[0]
        self.assertEqual(stub_va + 14 + jmp_rel, orig_ep_va)

        # Refuse double-patching
        with self.assertRaises(ValueError):
            CHP.apply_bytes(patched)


if __name__ == '__main__':
    unittest.main()
