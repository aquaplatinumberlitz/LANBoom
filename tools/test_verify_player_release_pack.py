#!/usr/bin/env python3
"""Tests for `verify_player_release_pack` release artifact gate."""
from pathlib import Path
import unittest

import verify_player_release_pack as gate

KNOWN_UNPATCHED_TAR = Path(
    '/home/admin/boom/repos/boom-kr-server/local/runs/qa1224-shop-l10n-pack/LANBoom-Linux.tar.gz'
)


class VerifyPlayerReleasePackTest(unittest.TestCase):
    @unittest.skipUnless(KNOWN_UNPATCHED_TAR.is_file(), 'historical unpatched tar not present')
    def test_gate_catches_unpatched_qa1224_ca_exe(self):
        report = gate.verify_player_tar(KNOWN_UNPATCHED_TAR, langs=('vi',))
        self.assertFalse(report['ok'])
        joined = '\n'.join(report['errors'])
        self.assertIn('missing 2-dropdown string F6Menu/MagicMarket', joined)


if __name__ == '__main__':
    unittest.main()
