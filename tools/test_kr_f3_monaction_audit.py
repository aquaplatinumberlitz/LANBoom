"""Test the read-only F3 audit against pinned inputs and intentional drift."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
from shutil import copyfile
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f3_monaction_audit as audit


class MonActionAuditTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        paths = [path for path, _ in audit.EVIDENCE_PINS.values()] + [audit.WIRE, audit.RUNTIME]
        for path in paths:
            target = self.root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            copyfile(audit.ROOT / path, target)

    def cli(self, *args):
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            code = audit.main(list(args), root=self.root)
        return code, stdout.getvalue(), stderr.getvalue()

    def assert_drift(self, label):
        code, stdout, stderr = self.cli("--check", "--json")
        self.assertEqual(code, 1)
        self.assertEqual(stderr, "")
        result = json.loads(stdout)
        self.assertEqual(result["status"], "fail")
        self.assertIn(label, result["error"])
        return stdout

    def replace(self, path, before, after):
        target = self.root / path
        original = target.read_text(encoding="utf-8")
        self.assertEqual(original.count(before), 1, "mutation must target one anchor")
        target.write_text(original.replace(before, after, 1), encoding="utf-8")
        return original

    def test_pinned_inputs_pass_in_both_cli_formats(self):
        code, stdout, stderr = self.cli("--check")
        self.assertEqual(code, 0)
        self.assertIn("PASS", stdout)
        self.assertEqual(stderr, "")
        code, stdout, stderr = self.cli("--json")
        self.assertEqual(code, 0)
        self.assertEqual(stderr, "")
        report = json.loads(stdout)
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["build"], "KR 00967")
        self.assertEqual(set(report["evidence"]), {"#870", "#881", "#883"})
        self.assertEqual(report["limits"]["runtime_capture"], "pending")
        self.assertEqual(report["limits"]["original_server_authority"], "unknown")
        self.assertIn("recorded mismatch", report["limits"]["idb_identity"])
        for path in report["sources"] + list(report["evidence"].values()):
            self.assertFalse(Path(path).is_absolute())

    def test_evidence_anchor_drift(self):
        cases = (
            ("#870", audit.BOSS, '"current": "vtable+196"', '"current": "vtable+204"'),
            ("#881", audit.AUTHORITY, '"server_owner_algorithm": "unknown"',
             '"server_owner_algorithm": "confirmed"'),
            ("#881", audit.AUTHORITY, '"sub12_effect": "destroy box then invoke 203 reader"',
             '"sub12_effect": "spawn boss"'),
            ("#883", audit.MONSTER_TABLE, '"classAllDie": 26', '"classAllDie": 27'),
            ("#883", audit.MONSTER_TABLE, ', "stage_choices": [20, 11, 23]', ''),
            ("#883", audit.MONSTER_TABLE, '"idb_digest_match": false', '"idb_digest_match": true'),
        )
        for issue, path, before, after in cases:
            with self.subTest(issue=issue, anchor=before):
                original = self.replace(path, before, after)
                self.assert_drift(f"{issue} pinned evidence")
                (self.root / path).write_text(original, encoding="utf-8")

    def test_missing_input_is_a_clean_nonzero_exit(self):
        (self.root / audit.BOSS).unlink()
        code, stdout, stderr = self.cli("--check")
        self.assertEqual(code, 1)
        self.assertEqual(stdout, "")
        self.assertIn("#870: cannot read", stderr)
        self.assertNotIn(str(self.root), stderr)
        self.assert_drift("#870: cannot read")

    def test_duplicate_json_keys_are_rejected_even_with_the_same_value(self):
        self.replace(audit.AUTHORITY, '"source": "kr_static",',
                     '"source": "kr_static", "source": "kr_static",')
        self.assert_drift("#881: malformed evidence JSON")

    def test_rust_wire_anchor_drift(self):
        cases = (
            ("owner_gate_va: 0xB91F60", "owner_gate_va: 0xB91F61", "CP405_STATIC"),
            ("F3JumpTableEntry::fallback(184)", "F3JumpTableEntry::fallback(183)", "S2C 204"),
            ("112, 6, 0xE5D691, 0xE610C0", "112, 6, 0xE5D691, 0xE5E640", "S2C 132"),
            ("160, 34, 0xE5D610, 0xE72490", "160, 34, 0xE5D610, 0xE683C0", "S2C 180"),
            ("let session_or_owner = reader.dword()?", "let session_or_owner = reader.word()?",
             "impl MonActionStep132Candidate"),
            ("validate_selector(Self::OPCODE, selector, 14..=16)?",
             "validate_selector(Self::OPCODE, selector, 13..=16)?", "impl MonActionStep180Candidate"),
        )
        for before, after, label in cases:
            with self.subTest(anchor=before):
                original = self.replace(audit.WIRE, before, after)
                self.assert_drift(label)
                (self.root / audit.WIRE).write_text(original, encoding="utf-8")

    def test_rust_runtime_guard_drift(self):
        cases = (
            ("present: false", "present: true", "impl DispatchEvidence"),
            ("        _ => return Err(F3WireError::InvalidMonActionOpcode(wire_opcode)),",
             "        203 => todo!(),\n        _ => return Err(F3WireError::InvalidMonActionOpcode(wire_opcode)),",
             "validate_mon_action_body"),
            ("if self.host_id != Some(actor_id) {", "if self.host_id != Some(actor_id) && false {",
             "impl F3PveRuntime"),
            ("if attack.damage == 0 || attack.damage > monster.hp {",
             "// if attack.damage == 0 || attack.damage > monster.hp {\n        if false {",
             "impl F3PveRuntime"),
            ("wave <= self.waves_started || self.monsters.iter().any(|monster| monster.hp != 0)",
             "wave <= self.waves_started", "impl F3PveRuntime"),
            ("next_stage != current_stage.saturating_add(1)",
             "next_stage < current_stage.saturating_add(1)", "impl F3PveRuntime"),
        )
        for before, after, label in cases:
            with self.subTest(anchor=before):
                original = self.replace(audit.RUNTIME, before, after)
                self.assert_drift(label)
                (self.root / audit.RUNTIME).write_text(original, encoding="utf-8")

    def test_json_key_order_and_rust_comments_do_not_change_pins(self):
        path = self.root / audit.BOSS
        record = json.loads(path.read_text(encoding="utf-8"))
        path.write_text(json.dumps(record, sort_keys=True), encoding="utf-8")
        self.replace(audit.RUNTIME, "self.monsters[index].hp -= attack.damage;",
                     "self.monsters[index].hp -= /* unit fixture */ attack.damage;")
        self.assertEqual(self.cli("--check")[0], 0)

    def test_diagnostics_do_not_echo_fixture_values(self):
        sample_path = "/" + "/".join(("home", "admin", "fixture"))
        sample_ip = ".".join(map(str, (192, 0, 2, 7)))
        self.replace(audit.AUTHORITY, '"source": "kr_static",',
                     f'"source": "kr_static", "injected": "{sample_path} {sample_ip}",')
        stdout = self.assert_drift("#881 pinned evidence")
        for value in (sample_path, sample_ip, str(self.root)):
            self.assertNotIn(value, stdout)


if __name__ == "__main__":
    unittest.main()
