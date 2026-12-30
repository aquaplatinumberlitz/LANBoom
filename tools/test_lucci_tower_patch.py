#!/usr/bin/env python3
"""Unit tests for `tools/lucci_tower_patch.py`."""
import hashlib
import pefile
import unittest
from pathlib import Path

import lucci_tower_patch as LTP

SAMPLE_VI = Path('/home/admin/boom/repos/boom-kr-server/local/runs/user-live-20261229/player/data/payload/languages/vi/CA.exe')


class LucciTowerPatchTest(unittest.TestCase):
    def test_cave_uses_row_then_col_argument_order(self):
        cave = LTP.build_cave(0x0226D000)
        self.assertEqual(len(cave), 276)
        # Confirmed visually on PangLand03 (`qa1230-lucci-patch-r2`): `push edi (col); push ebx (row)`
        # must appear twice (is_valid_cell and cell_index).
        self.assertEqual(cave.count(b'\x57\x53\x8b\xce\xe8'), 2)
        self.assertEqual(cave.count(b'\x53\x57\x8b\xce\xe8'), 0)

    @unittest.skipUnless(SAMPLE_VI.exists(), 'sample vi/CA.exe not staged')
    def test_apply_bytes_and_guards(self):
        orig = SAMPLE_VI.read_bytes()
        patched, sha = LTP.apply_bytes(orig)
        self.assertEqual(sha, hashlib.sha256(patched).hexdigest())
        pe = pefile.PE(data=patched, fast_load=True)
        self.assertEqual(pe.sections[-1].Name.rstrip(b'\x00'), b'.lucci')
        # Double-patch must be rejected.
        with self.assertRaises(ValueError):
            LTP.apply_bytes(patched)
        # Corrupted hook preimage must be rejected.
        bad = bytearray(orig)
        orig_pe = pefile.PE(data=orig, fast_load=True)
        hook_off = LTP._va_to_off(orig_pe, LTP.HOOK_VA)
        bad[hook_off] ^= 0xFF
        with self.assertRaises(ValueError):
            LTP.apply_bytes(bytes(bad))


if __name__ == '__main__':
    unittest.main()
