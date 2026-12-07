"""Tests for Pha D integration without client assets."""
import csv
import io
from pathlib import Path
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from PIL import Image, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent))

import pha_d_build_l10n_pack as pack


class AssemblyTests(unittest.TestCase):
    def test_v4_sources_and_sprite_flags_are_pinned(self):
        self.assertEqual(pack.POLISH_REF, 'bf45c3afb2ec5ff7162972ffc12662b38c5be5cd')
        source = (pack.TOOLS / 'pha_d_build_l10n_pack.py').read_text(encoding='utf-8')
        for flag in ("'--images'", "'--en'", "'--allow-shape-change'", "'--image-dir'"):
            self.assertIn(flag, source)

    def test_dry_check_needs_no_game(self):
        with TemporaryDirectory() as scratch:
            run = subprocess.run([sys.executable, '-B', pack.TOOLS / 'pha_d_build_l10n_pack.py',
                                  '--dry-check'], cwd=scratch, check=True, capture_output=True, text=True)
        self.assertIn('selftest ok', run.stdout)

    def test_fallback_does_not_fill_frames_of_authoritative_entry(self):
        with TemporaryDirectory() as scratch:
            stage = Path(scratch)
            for layer, file, data in [
                ('input', 'Pack/exists/0.png', b'input'),
                ('en', 'Pack/exists/0.png', b'fallback'),
                ('en', 'Pack/exists/1.png', b'no mixed atlas'),
                ('en', 'Pack/missing/0.png', b'english'),
                ('vi', 'Pack/missing/0.png', b'vietnamese'),
                ('en', 'Pack/room.jpg', b'background'),
            ]:
                p = stage / layer / file
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(data)
            out = stage / 'out'
            report = pack.merge_images(stage / 'input', [stage / 'en', stage / 'vi'], out)
            self.assertEqual(report['fallback_entries'], ['Pack/missing', 'Pack/room'])
            self.assertEqual((out / 'Pack/exists/0.png').read_bytes(), b'input')
            self.assertFalse((out / 'Pack/exists/1.png').exists())
            self.assertEqual((out / 'Pack/missing/0.png').read_bytes(), b'vietnamese')
            self.assertEqual((out / 'Pack/room.jpg').read_bytes(), b'background')

    def test_vietnamese_status_adapter_does_not_mutate_source(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source = root / 'source'
            source.mkdir()
            original = 'id,vi,status\nA,Việt,translated\nB,,review\n'
            (source / 'catalog.csv').write_text(original, encoding='utf-8')
            (source / 'catalog_en.csv').write_text('id,en,en_status\nA,English,manual\n', encoding='utf-8')
            catalogs, stats = pack.prepare_catalogs(source, root)
            with catalogs['vi'].open(encoding='utf-8', newline='') as stream:
                rows = list(csv.DictReader(stream))
            self.assertEqual([(r['vi'], r['vi_status']) for r in rows],
                             [('Việt', 'translated'), ('', 'review')])
            self.assertEqual(stats['en']['rows'], 1)
            self.assertEqual((source / 'catalog.csv').read_text(encoding='utf-8'), original)

    def test_v5_overrides_and_shop_categories_encode_cleanly(self):
        overrides = pack.read_json(pack.TOOLS / 'l10n_v5_overrides.json')
        for req in (
            'ThemeDefault',
            'Pet_Say_Prepare_001_-1_00',
            'Pet_Say_Prepare_058_-1_00',
            'CustomMap_Search_Desc',
            'CustomMap_MyPC_Desc',
            'GuildGrade99',
            'PRERANK',
            'CAPass_PointShop_ToolTIp',
            'CAPass_PointShop_ItemDays',
            'MapLevelAtRank',
            'PeriodChange_fail',
            'MPProfileSlot_FestaGrade',
            'MPProfileSlot_FestaPoint',
            'MPProfileSlot_Star',
            'FullMoonWishes_Reward_FishProbUp',
            'CCFesta_NoticeOpenTimeMsg',
            'CCFesta_MaxGradePoint',
            'CCFesta_LastGrade',
            'CCFesta_MaxPlayCount',
            'CCFesta_MaxPlayTime',
            'CCFesta_MissionMax',
            'CreateDlgGameTypeIamWriggle',
            'CreateDlgGameTypePopcade',
            'MagicBox_Category00_1',
            'MagicBox_Category06_2',
            'PREEA2',
            'PRESPD2',
            'LadderGrade',
            'LadderPreGrade',
        ):
            self.assertIn(req, overrides['extra_keys'])
            self.assertTrue(overrides['extra_keys'][req]['vi'])
            self.assertTrue(overrides['extra_keys'][req]['en'])
        self.assertEqual(overrides['vi']['Object'], '')
        self.assertEqual(overrides['en']['Object'], '')
        self.assertEqual(overrides['vi']['ShopVIP_VIPTabString'], 'VIP')
        self.assertEqual(overrides['en']['ShopVIP_VIPTabString'], 'VIP')
        self.assertEqual(len(overrides['exe_literal_rows']), 10)
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            for lang in ('vi', 'en'):
                out = root / f'shop_{lang}.ini'
                pack.write_shop_categories_ini(out, lang)
                lines = [ln for ln in out.read_text(encoding='utf-8').splitlines()
                         if ln and not ln.startswith('#')]
                self.assertEqual(len(lines), 38)
        self.assertIn((3, 7, 'Tier'), pack.SHOP_CATEGORIES['en'])
        self.assertNotIn((3, 7, 'Rank'), pack.SHOP_CATEGORIES['en'])

    def test_ui_linter_catches_stretched_and_overflow_labels(self):
        base_extra = {
            k: {'vi': 'OK', 'en': 'OK'}
            for k in (
                'ThemeDefault',
                'Pet_Say_InGame_001_05_00',
                'Pet_Say_Prepare_001_1_00',
                'Pet_Say_Prepare_001_-1_00',
                'Pet_Say_Prepare_001_65535_00',
                'Pet_Say_InGame_001_65535_00',
                'Pet_Say_Prepare_058_-1_00',
                'Pet_Say_Prepare_058_65535_00',
                'CustomMap_Search_Desc',
                'CustomMap_MyPC_Desc',
                'CustomMap_Festa_Desc',
                'AlreadyHaveGuild',
                'SB_Default',
            )
        }
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            (root / 'catalog.csv').write_text(
                'id,ko,vi,status\n'
                'PRELEVEL,난 이 도,C  ấp,translated\n'
                'MPProfileSlot00,자 기 소 개,Giới thiệu bản thân quá dài tràn khung,translated\n'
                'MPDecoSlot09,단짱배경,Nền bậc cao thủ,translated\n'
                'SubMyItem00,프리미엄,Cao cấp,translated\n'
                'SubMyItem01,아이템,Vật phẩm,translated\n'
                'SubMyItem02,캐릭터,Nhân vật,translated\n'
                'SubMyItem03,이모션,Biểu cảm,translated\n'
                'SubMyItem04,슬롯,Ô trang trí,translated\n',
                encoding='utf-8',
            )
            (root / 'catalog_en.csv').write_text(
                'id,ko,en,en_status\n'
                'PRELEVEL,난 이 도,Lv.,manual\n'
                'MPProfileSlot00,자 기 소 개,Bio,manual\n'
                'MPDecoSlot09,단짱배경,Pro BG,manual\n'
                'SubMyItem00,프리미엄,VIP,manual\n'
                'SubMyItem01,아이템,Items,manual\n'
                'SubMyItem02,캐릭터,Gear,manual\n'
                'SubMyItem03,이모션,Emotes,manual\n'
                'SubMyItem04,슬롯,Slots,manual\n',
                encoding='utf-8',
            )
            ov = root / 'overrides.json'
            pack.json_write(ov, {'vi': {}, 'en': {}, 'extra_keys': base_extra})
            self.assertEqual(pack.ui_linter.lint(root, ov), 1)
            pack.json_write(
                ov,
                {
                    'vi': {
                        'PRELEVEL': 'Cấp',
                        'MPProfileSlot00': 'Giới thiệu',
                        'MPDecoSlot09': 'Phông',
                        'SubMyItem00': 'VIP',
                        'SubMyItem01': 'Đồ',
                        'SubMyItem02': 'Nhân vật',
                        'SubMyItem03': 'Cử chỉ',
                        'SubMyItem04': 'Ô đồ',
                    },
                    'en': {},
                    'extra_keys': base_extra,
                },
            )
            self.assertEqual(pack.ui_linter.lint(root, ov), 0)
            # CCFesta narrow room panel overflow (> 115px) & extra_key format mismatch are rejected
            bad_extra = dict(base_extra)
            bad_extra['CCFesta_MaxGradePoint'] = {'vi': 'Điểm hạng tối đa mùa này: %s / %s', 'en': '%s/%s pt'}
            pack.json_write(ov, {'vi': {
                'PRELEVEL': 'Cấp',
                'MPProfileSlot00': 'Giới thiệu',
                'MPDecoSlot09': 'Phông',
                'SubMyItem00': 'VIP',
                'SubMyItem01': 'Đồ',
                'SubMyItem02': 'Nhân vật',
                'SubMyItem03': 'Cử chỉ',
                'SubMyItem04': 'Ô đồ',
            }, 'en': {}, 'extra_keys': bad_extra})
            self.assertEqual(pack.ui_linter.lint(root, ov), 1)
            bad_extra['CCFesta_MaxGradePoint'] = {'vi': '%s/%s đ', 'en': '%d/%s pt'}
            pack.json_write(ov, {'vi': {
                'PRELEVEL': 'Cấp',
                'MPProfileSlot00': 'Giới thiệu',
                'MPDecoSlot09': 'Phông',
                'SubMyItem00': 'VIP',
                'SubMyItem01': 'Đồ',
                'SubMyItem02': 'Nhân vật',
                'SubMyItem03': 'Cử chỉ',
                'SubMyItem04': 'Ô đồ',
            }, 'en': {}, 'extra_keys': bad_extra})
            self.assertEqual(pack.ui_linter.lint(root, ov), 1)
            pack.json_write(ov, {'vi': {
                'PRELEVEL': 'Cấp',
                'MPProfileSlot00': 'Giới thiệu',
                'MPDecoSlot09': 'Phông',
                'SubMyItem00': 'VIP',
                'SubMyItem01': 'Đồ',
                'SubMyItem02': 'Nhân vật',
                'SubMyItem03': 'Cử chỉ',
                'SubMyItem04': 'Ô đồ',
            }, 'en': {}, 'extra_keys': base_extra})
            (root / 'catalog_en.csv').write_text(
                (root / 'catalog_en.csv').read_text(encoding='utf-8') + 'Rank,순위,#%d,manual\n',
                encoding='utf-8',
            )
            self.assertEqual(
                pack.ui_linter.lint(root, ov, shop_categories={'vi': (), 'en': ((3, 7, 'Rank'),)}),
                1,
            )

    def test_run_l10n_build_handles_large_extra_keys_via_file(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            fake_tools = root / 'tools'
            fake_tools.mkdir()
            out_json = root / 'seen.json'
            (fake_tools / 'l10n_build.py').write_text(
                'import json, pathlib, sys\n'
                'EXTRA_KEYS = {}\n'
                'def main():\n'
                '    pathlib.Path(sys.argv[1]).write_text(json.dumps({"count": len(EXTRA_KEYS)}))\n',
                encoding='utf-8',
            )
            huge_extra = {f'Pet_Say_Prepare_{i:04d}_-1_00': {'vi': 'x' * 80, 'en': 'y' * 80} for i in range(2500)}
            pack.run_l10n_build(fake_tools, huge_extra, [out_json], scratch=root)
            self.assertEqual(pack.read_json(out_json)['count'], 2500)


class StaticValidationTests(unittest.TestCase):
    def test_recipe_images_are_string_versions(self):
        self.assertEqual(pack.player_images('ko', {'FxStage': 0}), 'kr')
        for lang in ('vi', 'en'):
            self.assertEqual(pack.player_images(lang, {'FxStage': 40, 'FxDesktop': 13}), 'pha-d-53')

    def test_compatibility_rejects_wrong_input_and_removes_temporary_pin_on_failure(self):
        image = bytearray(pack.APPROVED_RANGE.stop)
        shared = bytes(pack.APPROVED_RANGE.stop - pack.APPROVED_RANGE.start)
        with self.assertRaisesRegex(ValueError, 'select_manual_login'):
            pack.compatible_exe(image, 'vi', shared)
        for offset, old, _ in pack.MANUAL_LOGIN:
            data = bytes.fromhex(old)
            image[offset:offset + len(data)] = data
        known = pack.native_pe_wait_compat.KNOWN.copy()

        def fail(source, sha):
            self.assertEqual(pack.native_pe_wait_compat.KNOWN[sha], 'vi')
            raise ValueError('synthetic wait patch failure')

        with (patch.object(pack.native_pe_wait_compat, 'patch_bytes', fail),
              self.assertRaisesRegex(ValueError, 'synthetic wait patch failure')):
            pack.compatible_exe(image, 'vi', shared)
        self.assertEqual(pack.native_pe_wait_compat.KNOWN, known)

    def test_pack_verifier_rejects_cross_tail_or_changed_bytes(self):
        base = [('image', 0, 3, 0, 0)]
        local = [('image', 3, 4, 0, 0)]
        merged = [('image', 5, 4, 0, 0)]
        idf = SimpleNamespace(unpack_entry=lambda name, data, key, crc: data)
        checked = []
        inputs = (idf, base, local, merged)
        streams = (io.BytesIO(b'KR!'), io.BytesIO(b'KR!abcd'), io.BytesIO(b'KR!VIabcd'))
        tail = dict(kr_bytes=3, delta=2, end=9)
        self.assertEqual(pack.verify_index_entries(*inputs, *streams, tail, checked.append),
                         {'sprites': 1})
        self.assertEqual(checked, [b'abcd'])
        with self.assertRaisesRegex(ValueError, 'sai offset'):
            pack.verify_index_entries(*inputs, *streams, tail | {'end': 8}, checked.append)
        with self.assertRaisesRegex(ValueError, 'khác bản riêng'):
            pack.verify_index_entries(*inputs, *streams[:2], io.BytesIO(b'KR!VIABCD'),
                                      tail, checked.append)

    def test_ui_requires_all_keys_and_measures_decoded_control_bytes(self):
        values = dict.fromkeys(pack.codec.UI_TEXT_LIMITS, 'a')
        values['ChatToAll'] = '<ệệệệệệ>'
        fragment = ''.join(f'<Elem><key>{key}</key><string>{value}</string></Elem>'
                           for key, value in values.items()).replace('<ệệệệệệ>', '&lt;ệệệệệệ&gt;')
        xml = pack.client_string_ui_texts(fragment)
        pairs = b''.join(pack.codec.packed(key.encode()) + pack.codec.packed(pack.codec.encode(value))
                         for key, value in values.items())
        ssi = pack.ssi_ui_texts(struct.pack('<H', len(values)) + pairs)
        self.assertEqual(xml, values)
        self.assertEqual(ssi, values)
        self.assertEqual(pack.check_ui_texts(xml, 'fixture')['ChatToAll'], 14)
        with self.assertRaisesRegex(ValueError, 'ChatToAll.*15.*14'):
            pack.check_ui_texts(ssi | {'ChatToAll': '<ệệệệệệa>'}, 'fixture')
        xml.pop('ChatToAll')
        with self.assertRaisesRegex(ValueError, 'không đọc được đủ'):
            pack.check_ui_texts(xml, 'fixture')


class ResultAtlasTests(unittest.TestCase):
    SIZE = (93, 12)
    CELLS = [(0, 0, 5, 12), (5, 0, 39, 12), (39, 0, 93, 12)]
    LABELS = (None, 'BATTLE', 'BATTLE')

    def setUp(self):
        self.original = Image.new('RGBA', self.SIZE)
        self.original.putpixel((4, 6), (200, 200, 20, 255))  # KR pixel at a shared edge.
        self.original.putpixel((2, 5), (250, 250, 20, 255))
        self.atlas = pack.render_result_atlas(
            self.original, self.SIZE, self.CELLS, self.LABELS, ImageFont.load_default,
        )

    def validate(self, atlas):
        pack.validate_result_atlas(atlas, self.SIZE, self.CELLS, self.LABELS, self.original)

    def test_labels_fit_and_center_without_touching_kr_cell(self):
        mark, *labels = self.CELLS
        self.assertEqual(self.atlas.crop(mark).tobytes(), self.original.crop(mark).tobytes())
        for box in labels:
            cell = self.atlas.crop(box)
            left, top, right, bottom = cell.getchannel('A').getbbox()
            self.assertGreaterEqual(left, 1)
            self.assertLessEqual(right, cell.width - 1)
            self.assertLessEqual(abs(left - (cell.width - right)), 1)
            self.assertLessEqual(abs(top - (cell.height - bottom)), 1)

    def test_validator_rejects_edges_empty_cells_and_changed_kr_pixels(self):
        for x in (5, 38, 39, 92):
            with self.subTest(x=x):
                atlas = self.atlas.copy()
                atlas.putpixel((x, 6), (0, 0, 0, 1))
                with self.assertRaisesRegex(ValueError, f'alpha tràn biên tại cột {x}'):
                    self.validate(atlas)
        atlas = self.atlas.copy()
        atlas.paste((0, 0, 0, 0), self.CELLS[1])
        with self.assertRaisesRegex(ValueError, 'ô rỗng'):
            self.validate(atlas)
        atlas = self.atlas.copy()
        atlas.putpixel((4, 6), (0, 0, 0, 0))
        with self.assertRaisesRegex(ValueError, 'pixel KR đã đổi'):
            self.validate(atlas)
        with self.assertRaisesRegex(ValueError, 'sai kích thước'):
            self.validate(self.atlas.crop((0, 0, 92, 12)))

    def test_trailing_plus_label_has_crisp_vertical_and_horizontal_cross(self):
        fonts = {sz: ImageFont.truetype('DejaVuSansCondensed-Bold.ttf', sz) for sz in range(8, 15)}
        for txt in ('NHIỆM VỤ+', 'MISSION+'):
            lbl = pack.result_label(txt, (839, 0, 891, 12), fonts.__getitem__,
                                    ((255, 252, 224), (255, 188, 72)))
            # Inspect the rightmost 6 columns (excluding 1px dark right outline):
            # the 5x5 '+' cross must have a vertical column of 5 bright yellow pixels AND horizontal 5px arm!
            px = lbl.load()
            cx = lbl.width - 4
            v_bright = sum(1 for y in range(lbl.height) if px[cx, y][3] == 255 and px[cx, y][0] > 200)
            self.assertEqual(v_bright, 5, txt)
            h_bright = max(
                sum(1 for x in range(lbl.width - 6, lbl.width - 1) if px[x, y][3] == 255 and px[x, y][0] > 200)
                for y in range(lbl.height)
            )
            self.assertEqual(h_bright, 5, txt)

    def test_v6_clean_kr_base_guard_and_pet_constant(self):
        self.assertEqual(pack.v5_sprites.PET_LIMITLESS_UNSEAL_VI, 'GỠ ẤN\nVÔ HẠN')
        reader = pack.v5_sprites.PackReader(Path('/nonexistent'), None, None)
        with self.assertRaisesRegex(ValueError, 'forbids non-KR'):
            reader.read_blob('vi', 'FxDesktop', 'LoginStage/LO_SerHa')
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            src = root / 'images_review.csv'
            src.write_text('pack,entry,status,status_en,notes\nFxStage,Shop/BT_Hide,translated,translated,\n',
                           encoding='utf-8')
            out = pack.prepare_images_review(
                src, root,
                custom_entries={'vi': {('FxStage', 'Shop/BT_Hide')}, 'en': {('FxStage', 'Shop/BT_Hide')}},
            )
            with out.open(encoding='utf-8') as stream:
                rows = list(csv.DictReader(stream))
            self.assertEqual((rows[0]['status'], rows[0]['status_en']), ('custom_v6', 'custom_v6'))

    def test_v8_pixel_linter_word_wrap_hangul_and_pack_text_roundtrip(self):
        # Verify CustomTileList DetailDesc templates translate cleanly with zero Hangul
        for ko in (
            '물풍선',
            '스페셜! 3번 부활 가능 (부서지면 부활 횟수도 차감. 여러 개를 설치해도 최대 부활 횟수만 적용)',
            '컨베이어 벨트 (아래쪽 > 위쪽 이동, 속도2)',
            '뱀파이어 컨베이어 벨트 (오른쪽 -> 왼쪽 이동, 속도3)',
            '스페셜! 보라팀이 오래 밟으면 보라팀 승리',
        ):
            for lang in ('vi', 'en'):
                tr = pack.translate_detail_desc(ko, lang)
                self.assertTrue(tr)
                self.assertIsNone(pack.HANGUL_RE.search(tr))
        # Verify XML comment stripping & verify_pack_text_blob validation
        xml_u8 = b'<?xml version="1.0" encoding="UTF-8"?><Root Title="Hello"/>'
        pack.verify_pack_text_blob('CustomMap/Test', struct.pack('<I', len(xml_u8)) + xml_u8)
        with self.assertRaisesRegex(ValueError, 'còn Hangul'):
            bad = '<?xml version="1.0"?><Root Title="물풍선"/>'.encode('utf-8')
            pack.verify_pack_text_blob('CustomMap/Test', struct.pack('<I', len(bad)) + bad)
        # Verify greedy character-wrap linter catches mid-word Vietnamese split at CI_ViewNotice (265px)
        w_ci = pack.ui_linter.MULTI_LINE_WRAP_BOXES['CI_ViewNotice']
        bad_notice = 'Vật phẩm mua hoặc được tặng sẽ được lưu giữ ở kho tạm!'  # splits 'tạm' across 265px
        self.assertTrue(pack.ui_linter.simulate_char_wrap_midword(bad_notice, w_ci))
        good_notice = pack.read_json(pack.TOOLS / 'l10n_v5_overrides.json')['vi']['CI_ViewNotice']
        self.assertEqual(pack.ui_linter.simulate_char_wrap_midword(good_notice, w_ci), [])

    def test_overlay_v9_sprites_replaces_prior_entries_and_updates_custom_keys(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            for lang in ('vi', 'en'):
                old_dir = root / f'image-dir-{lang}' / 'FxStage/Lobby/SuperF2_bt'
                old_dir.mkdir(parents=True)
                (old_dir / '0.png').write_bytes(b'old0')
                (old_dir / '9.png').write_bytes(b'stale9')
                v9_dir = root / 'v9' / lang / 'FxStage/Lobby/SuperF2_bt'
                v9_dir.mkdir(parents=True)
                (v9_dir / '0.png').write_bytes(b'new0')
                (v9_dir / '1.png').write_bytes(b'new1')
                (root / 'v9' / lang / 'notes.json').write_text('{}', encoding='utf-8')
            images = {'vi': {'custom_keys': set()}, 'en': {'custom_keys': set()}}
            pack.overlay_v9_sprites(root / 'v9', root, images)
            for lang in ('vi', 'en'):
                dst = root / f'image-dir-{lang}' / 'FxStage/Lobby/SuperF2_bt'
                self.assertEqual((dst / '0.png').read_bytes(), b'new0')
                self.assertEqual((dst / '1.png').read_bytes(), b'new1')
                self.assertFalse((dst / '9.png').exists())
                self.assertEqual(images[lang]['v9_overlaid_files'], 2)
                self.assertIn(('FxStage', 'Lobby/SuperF2_bt'), images[lang]['custom_keys'])


if __name__ == '__main__':
    unittest.main()
