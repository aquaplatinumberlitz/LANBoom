"""Unit tests for the offline, fail-closed F2 wire/rules audit."""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import tempfile
import unittest

from tools import kr_f2_wire_rules_audit as audit


class F2WireRulesAuditTests(unittest.TestCase):
    def test_checked_in_contract_passes(self):
        report = audit.run_check()
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["concrete_wire"], {"175": True, "180": True, "185": True})
        self.assertEqual(report["service_mode_wire_literals"], [])
        self.assertIn(212, report["inround_opcodes"])
        self.assertIn(659, report["inround_opcodes"])

    def test_missing_pinned_family_fails_closed(self):
        with self._fixture() as root:
            path = root / audit.EVIDENCE["core"]
            data = json.loads(path.read_text(encoding="utf-8"))
            data["status_by_family"].pop("Zombie")
            path.write_text(json.dumps(data), encoding="utf-8")
            report = audit.audit(root)
            self.assertEqual(report["status"], "fail")
            self.assertTrue(any("family set" in error for error in report["errors"]))
            with self.assertRaises(ValueError):
                audit.run_check(root)

    def test_unmeasured_mode_opcode_cannot_be_added_to_service(self):
        with self._fixture() as root:
            path = root / "rust/crates/kr-service/src/room_modes/adapter.rs"
            path.write_text(path.read_text(encoding="utf-8") + "\nlet _ = packet(212, vec![]);\n", encoding="utf-8")
            report = audit.audit(root)
            self.assertEqual(report["status"], "fail")
            self.assertTrue(any("promoted" in error for error in report["errors"]))

    def test_measured_result_codec_drift_is_an_error(self):
        with self._fixture() as root:
            path = root / "rust/crates/kr-wire/src/kr00967/battle.rs"
            text = path.read_text(encoding="utf-8").replace("pub fn rank175_players", "pub fn rank_players", 1)
            path.write_text(text, encoding="utf-8")
            report = audit.audit(root)
            self.assertEqual(report["status"], "fail")
            self.assertTrue(any("175" in error for error in report["errors"]))

    def test_private_metadata_is_rejected_without_echoing_value(self):
        with self._fixture() as root:
            path = root / audit.EVIDENCE["result"]
            data = json.loads(path.read_text(encoding="utf-8"))
            data["limits"].append("private path /home/hidden")
            path.write_text(json.dumps(data), encoding="utf-8")
            report = audit.audit(root)
            self.assertEqual(report["status"], "fail")
            self.assertTrue(any("private" in error for error in report["errors"]))
            self.assertNotIn("hidden", " ".join(report["errors"]))

    def _fixture(self):
        temporary = tempfile.TemporaryDirectory()
        root = Path(temporary.name)
        paths = [*audit.EVIDENCE.values(), *audit.WIRE_FILES,
                 Path("rust/crates/kr-service/src/room_io.rs")]
        paths.extend(Path("rust/crates/kr-service/src/room_modes").glob("*.rs"))
        paths.append(Path("rust/crates/kr-service/src/room_modes/rules.json"))
        for relative in paths:
            target = root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(audit.ROOT / relative, target)
        return _TemporaryRoot(temporary, root)


class _TemporaryRoot:
    def __init__(self, temporary, root):
        self.temporary = temporary
        self.root = root

    def __enter__(self):
        return self.root

    def __exit__(self, *args):
        self.temporary.cleanup()


if __name__ == "__main__":
    unittest.main()
