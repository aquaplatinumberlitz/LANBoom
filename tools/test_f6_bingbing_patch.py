#!/usr/bin/env python3
"""Unit tests for `f6_bingbing_assets.apply_bytes` (`0x4960a0` unlock)."""
import hashlib
import pefile
import unittest
from pathlib import Path

import f6_bingbing_assets as FBA

BASE = Path('/home/admin/boom/repos/boom-kr-server/local/runs/user-live-20261230/player/data/payload/languages')


class F6BingBingPatchTest(unittest.TestCase):
    @unittest.skipUnless((BASE / 'vi/CA.exe').exists(), 'staged vi/CA.exe not present')
    def test_apply_bytes_and_guards_across_languages(self):
        for lang in ('vi', 'en', 'ko'):
            path = BASE / lang / 'CA.exe'
            if not path.exists():
                continue
            orig = path.read_bytes()
            patched, sha = FBA.apply_bytes(orig)
            self.assertEqual(sha, hashlib.sha256(patched).hexdigest())
            self.assertEqual(len(patched), len(orig))
            pe = pefile.PE(data=patched, fast_load=True)
            off = FBA._va_to_off(pe, FBA.BINGBING_UNLOCK_VA)
            self.assertEqual(
                patched[off : off + len(FBA.EXPECTED_PATCHED_PROLOGUE)],
                FBA.EXPECTED_PATCHED_PROLOGUE,
            )
            # Only the 2 bytes at +7..+9 (`32 c0` -> `b0 01`) may change.
            diffs = [i for i, (a, b) in enumerate(zip(orig, patched)) if a != b]
            self.assertEqual(diffs, [off + 7, off + 8])
            # Double-patch must be rejected by `apply_bytes`.
            with self.assertRaises(ValueError):
                FBA.apply_bytes(patched)
            # Corrupted prologue must be rejected.
            bad = bytearray(orig)
            bad[off] ^= 0xFF
            with self.assertRaises(ValueError):
                FBA.apply_bytes(bytes(bad))


if __name__ == '__main__':
    unittest.main()
