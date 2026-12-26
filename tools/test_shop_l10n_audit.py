#!/usr/bin/env python3
"""Regression tests for Shop icon normalization and dynamic Pet L10n keys."""

from pathlib import Path
import unittest

import shop_l10n_audit as audit


KR_ROOT = Path('/home/admin/boom/clients/kr-00967')


class ShopL10nAuditTest(unittest.TestCase):
    def test_normalize_rules_cover_verified_broken_icons(self):
        self.assertEqual(audit.normalize_kr00967_icon(59, 600_001, 'Item/Pet001'), 'Item/ItemPet001')
        self.assertEqual(audit.normalize_kr00967_icon(59, 600_002, 'Item/Pet002'), 'Item/ItemPet002')
        self.assertEqual(audit.normalize_kr00967_icon(59, 150_549, 'Item/Pet010'), 'Item/ItemPet010')
        self.assertEqual(audit.normalize_kr00967_icon(59, 150_151, 'Item/AvatarDeco'), 'Item/ItemPet004')
        self.assertEqual(audit.normalize_kr00967_icon(60, 610_002, 'ItemItemPetKey'), 'Item/ItemPetKey')
        self.assertEqual(audit.normalize_kr00967_icon(34, 150_443, 'ItemHammer11'), 'Icon/ItemHammer11')
        self.assertEqual(audit.normalize_kr00967_icon(34, 151_619, 'Icon/ItemHammer16'), 'Icon/ItemHammer08')
        self.assertEqual(
            audit.normalize_kr00967_icon(15, 1_700_028, 'LineFriends/ItemSpeaker_Line_Brown'),
            'Item/ItemSpeaker_Line_Brown',
        )
        # CA.exe `0x1169f20` auto-prepends `Icon/` for `item_type == 32`.
        self.assertEqual(audit.normalize_kr00967_icon(32, 150_510, 'ItemStarSeed'), 'ItemStarSeed')
        self.assertEqual(audit.normalize_kr00967_icon(32, 153_407, 'IconRedJamStone'), 'RedJamStone')
        self.assertEqual(audit.normalize_kr00967_icon(32, 153_406, 'Icon/Monthly_Speaker'), 'Monthly_Speaker')
        self.assertEqual(audit.normalize_kr00967_icon(13, 1_700_103, 'Item/LucciBagX50'), 'Item/LucciBagx50')
        self.assertEqual(audit.normalize_kr00967_icon(20, 10_023, 'Item/MotionBlur'), 'Item/AdvMotionBlur')
        self.assertEqual(
            audit.normalize_kr00967_icon(26, 1_600_159, 'Icon/SetCharDeco_0073Icon'),
            'Icon/SetCharDeco_0073icon',
        )
        # Non-direct cosmetic/bomb rows stay untouched.
        self.assertEqual(audit.normalize_kr00967_icon(19, 1_500_001, 'Item/AvatarDeco'), 'Item/AvatarDeco')
        self.assertEqual(audit.normalize_kr00967_icon(14, 7_024, 'Item/Bomb015'), 'Item/Bomb015')

    def test_rust_normalization_parity(self):
        rust_file = audit.REPO / 'rust/crates/kr-wire/src/kr00967/f4_shop_mypage/fxstock.rs'
        self.assertEqual(audit.check_rust_parity(rust_file), [])

    @unittest.skipUnless(KR_ROOT.is_dir(), 'local KR 00967 client not present')
    def test_full_kr00967_shop_icons_and_pet_l10n_keys_pass(self):
        report = audit.audit_shop_and_pet_l10n(KR_ROOT)
        self.assertEqual(report['broken_direct_icons'], [])
        self.assertEqual(report['broken_indirect_icons'], [])
        self.assertEqual(report['stock_items_issues'], [])
        self.assertEqual(report['missing_pet_ability_desc'], [])
        self.assertEqual(report['dup_keys'], [])
        self.assertEqual(report['zero_bundles'], [])
        self.assertEqual(report['empty_icons'], [])
        self.assertEqual(report['hangul_names'], [])
        self.assertEqual(report['raw_key_names'], [])
        self.assertEqual(report['garbled_names'], [])
        self.assertEqual(report['rust_parity_missing'], [])
        self.assertTrue(report['ok'])


if __name__ == '__main__':
    unittest.main()
