"""Kiểm tra ma trận C0 bằng tài liệu đã commit và PE giả lập nhỏ."""

import copy
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from tools import kr_c0_full_game_audit as audit

SCRIPT = "tools/kr_c0_full_game_audit.py"


def fixture_pe(base=audit.IMAGE_BASE, direct=False):
    data = bytearray(0x400)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3C, 0x80)
    data[0x80:0x86] = b"PE\0\0\x4c\x01"
    struct.pack_into("<H", data, 0x86, 1)
    struct.pack_into("<H", data, 0x94, 0xE0)
    struct.pack_into("<H", data, 0x98, 0x10B)
    struct.pack_into("<I", data, 0x98 + 28, base)
    section = 0x98 + 0xE0
    struct.pack_into("<IIII", data, section + 8, 0x100, 0x1000, 0x200, 0x200)
    struct.pack_into("<I", data, section + 36, 0x60000020)
    if direct:
        # cmp [ebp-8], 106; je tới 0x401031.
        data[0x210:0x216] = bytes.fromhex("83 7d f8 6a 74 1b")
    else:
        # Hai opcode khác nhau đến cùng case; mục giữa đi mặc định.
        data[0x210:0x213] = bytes.fromhex("0f b6 88")
        struct.pack_into("<I", data, 0x213, 0x401050)
        data[0x217:0x21A] = bytes.fromhex("ff 24 8d")
        struct.pack_into("<I", data, 0x21A, 0x401040)
        struct.pack_into("<II", data, 0x240, 0x401080, 0x401084)
        data[0x250:0x253] = b"\x01\x00\x01"
    return bytes(data)


class StaticPETest(unittest.TestCase):
    def test_checks_build_digest_machine_and_base(self):
        raw = fixture_pe()
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            audit.PE(raw)
        other_base = fixture_pe(base=0x500000)
        with self.assertRaisesRegex(ValueError, "image base"):
            audit.PE(other_base, expected_sha=audit.sha(other_base))
        wrong_machine = raw[:0x84] + b"\x64\x86" + raw[0x86:]
        with self.assertRaisesRegex(ValueError, "x86"):
            audit.PE(wrong_machine, expected_sha=audit.sha(wrong_machine))

    def test_reads_opcode_table_and_skips_default(self):
        raw = fixture_pe()
        pe = audit.PE(raw, expected_sha=audit.sha(raw))
        table = audit.decode_table(pe, "test", 0x401000, 0x401017, 106, 3, 0x401080)
        self.assertEqual(table["cases"], {"106": "0x401084", "108": "0x401084"})
        self.assertEqual(table["selector_table_va"], "0x401050")
        with self.assertRaisesRegex(ValueError, "không có đủ byte"):
            pe.read(0x4010FF, 2)

    def test_reads_direct_equality_branch(self):
        raw = fixture_pe(direct=True)
        pe = audit.PE(raw, expected_sha=audit.sha(raw))
        case = audit.decode_direct_case(pe, "test", 0x401000, 0x401010, 106)
        self.assertEqual(case["case_va"], "0x401031")
        with self.assertRaisesRegex(ValueError, "Sai giá trị"):
            audit.decode_direct_case(pe, "test", 0x401000, 0x401010, 428)


class MatrixTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.matrix = json.loads((audit.ROOT / audit.MATRIX).read_bytes())

    def test_ci_checks_outputs_without_pe_or_rust(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            paths = [SCRIPT, audit.REPORT, audit.MATRIX, *self.matrix["input_sha256"]]
            for relative in paths:
                dest = root / relative
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(audit.ROOT / relative, dest)

            def check():
                return subprocess.run([sys.executable, str(root / SCRIPT), "--check"],
                                      cwd=root, capture_output=True, text=True, check=False)

            checked = check()
            self.assertEqual(checked.returncode, 0, checked.stderr)

            # Nguồn protocol đổi thì đầu ra có hash cũ không còn đúng.
            source = root / "docs/protocol/f5-plaza-and-messenger-wire-re.md"
            original = source.read_bytes()
            source.write_bytes(original + b"\n")
            self.assertIn("không đồng bộ", check().stderr)
            source.write_bytes(original)
            report = root / audit.REPORT
            edited = report.read_bytes() + b"\n"
            report.write_bytes(edited)
            self.assertIn(report.name, check().stderr)
            self.assertEqual(report.read_bytes(), edited)
            shutil.copyfile(audit.ROOT / audit.REPORT, report)
            saved = root / audit.MATRIX
            modified = copy.deepcopy(self.matrix)
            modified["pe_scan"]["rtti_descriptor_names"] += 1
            saved.write_text(json.dumps(modified), encoding="utf-8")
            self.assertIn("Digest snapshot", check().stderr)

    def test_unmapped_new_catalog_system_fails_closed(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            for relative in (audit.CLASSIFICATION, audit.CATALOG):
                dest = root / relative
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(audit.ROOT / relative, dest)
            catalog = root / audit.CATALOG
            data = json.loads(catalog.read_bytes())
            data["rows"].append({"kind": "system", "name": "Hệ thống thử mới"})
            catalog.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Hệ thống thử mới"):
                audit.classification_index(root, audit.feature_rows())

    def test_runtime_keeps_distinct_from_adjacent_unverified_flow(self):
        features = {row["id"]: row for row in self.matrix["features"]}
        for live_id, pending_id, phase in (
            ("cosmetics", "pet_projection", "C1"),
            ("b2_popcade_multiplayer", "popcade_solo", "C3"),
            ("coop_boss_win", "stage_clear", "C3"),
            ("whisper", "friends", "C4"),
            ("custom_map_tabs", "custom_map", "C5"),
        ):
            with self.subTest(live_id=live_id):
                self.assertEqual(features[live_id]["classification"], audit.LIVE)
                self.assertEqual(features[pending_id]["classification"], audit.ACTIVE)
                self.assertEqual(features[pending_id]["phase"], phase)
                self.assertIsNone(features[pending_id]["runtime_locator"])
        self.assertEqual(features["nexon_cafe"]["entrypoint"], "excluded_policy")
        self.assertEqual(features["dice"]["candidate_phase"], "C5")

    def test_pinned_opcode_mismatch_rejected_even_after_rehash(self):
        snapshot = copy.deepcopy(self.matrix["pe_scan"])
        table = next(row for row in snapshot["tables"] if row["jump_va"] == "0xE5D409")
        table["cases"]["185"] = table["cases"]["165"]
        with self.assertRaisesRegex(ValueError, "game/185"):
            audit.verify_snapshot(snapshot, audit.feature_rows())


if __name__ == "__main__":
    unittest.main()
