"""Unit tests for the fail-closed F4 profile-23 audit."""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f4_profile23_audit as audit


class Profile23AuditTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.root = audit.ROOT
        cls.relative_files = [
            *audit.EVIDENCE.values(),
            audit.COSMETICS,
            audit.INVENTORY,
            "tools/kr_f4_profile23_audit.py",
        ]

    def temp_repo(self) -> TemporaryDirectory:
        temporary = TemporaryDirectory()
        root = Path(temporary.name)
        for relative in self.relative_files:
            target = root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(self.root / relative, target)
        return temporary

    def test_pinned_sources_pass_and_report_contract(self) -> None:
        report = audit.audit_repo()
        self.assertTrue(report["ok"])
        self.assertEqual(report["evidence"], ["#857", "#867", "#845"])
        self.assertIn("profile23_zero_record_6", report["anchors"])
        self.assertTrue(report["no_pub_removals"])

    def test_packet23_zero_record_drift_fails_closed(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.EVIDENCE["packet23"]
            data = json.loads(path.read_text())
            data["confirmed"]["packet23"]["zero_record_minimum"]["bytes_hex"] = "00 00 00 00 00"
            path.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, r"#867 packet 23 six-byte minimum"):
                audit.audit_repo(root)

    def test_shop_and_mypage_opcode_removal_fails_closed(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.EVIDENCE["gates"]
            data = json.loads(path.read_text())
            data["confirmed"]["shop_entry"]["packets"] = [
                packet
                for packet in data["confirmed"]["shop_entry"]["packets"]
                if packet["opcode"] != 109
            ]
            path.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, r"#857 Shop opcode 109"):
                audit.audit_repo(root)

    def test_visual_anchor_value_drift_fails_closed(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.COSMETICS
            text = path.read_text(encoding="utf-8")
            path.write_text(text.replace("opcode: 106,", "opcode: 107,", 1), encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, r"cosmetics\.rs missing opcode"):
                audit.audit_repo(root)

    def test_566_single_byte_framing_drift_fails_closed(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.INVENTORY
            text = path.read_text(encoding="utf-8")
            path.write_text(text.replace("put(self.a.into(), Width::U8)", "put(self.a.into(), Width::U16)", 1), encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, r"inventory\.rs 566 single-byte framing"):
                audit.audit_repo(root)

    def test_duplicate_json_keys_are_rejected(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.EVIDENCE["gates"]
            path.write_text('{"schema":"x","schema":"y"}', encoding="utf-8")
            with self.assertRaisesRegex(audit.AuditError, "duplicate JSON key"):
                audit.audit_repo(root)

    def test_security_scan_rejects_host_path_and_private_address_without_echo(self) -> None:
        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.EVIDENCE["gates"]
            data = json.loads(path.read_text())
            forbidden_path = "/".join(("", "home", "admin", "secret"))
            data["next_measurement"] = forbidden_path
            path.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaises(audit.AuditError) as raised:
                audit.audit_repo(root)
            self.assertNotIn(forbidden_path, str(raised.exception))

            data["next_measurement"] = "198." + "18.0.1"
            path.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaises(audit.AuditError):
                audit.audit_repo(root)

    def test_cli_check_json_and_drift_exit_codes(self) -> None:
        good = subprocess.run(
            [sys.executable, str(self.root / "tools/kr_f4_profile23_audit.py"), "--json"],
            cwd=self.root,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(good.returncode, 0, good.stderr)
        self.assertTrue(json.loads(good.stdout)["ok"])

        with self.temp_repo() as temporary:
            root = Path(temporary)
            path = root / audit.COSMETICS
            path.write_text(path.read_text().replace("0xAE3360", "0xAE3361", 1), encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(root / "tools/kr_f4_profile23_audit.py"), "--check"],
                cwd=root,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 1)
            self.assertIn("FAIL:", result.stderr)
            self.assertIn("drift:", result.stderr)
            self.assertNotIn(str(root), result.stderr)


if __name__ == "__main__":
    unittest.main()
