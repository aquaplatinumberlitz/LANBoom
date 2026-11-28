"""Exercise the read-only F6 audit against the checkout and in-memory drift."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from tools import kr_f6_event_trigger_audit as audit


class F6EventTriggerAuditTests(unittest.TestCase):
    def cli(self, *args, inputs=None):
        read_text = Path.read_text

        def read(path, *, encoding):
            relative = path.relative_to(audit.ROOT)
            if inputs is not None and relative in inputs:
                value = inputs[relative]
                if isinstance(value, Exception):
                    raise value
                return value
            return read_text(path, encoding=encoding)

        out, err = io.StringIO(), io.StringIO()
        with patch.object(Path, "read_text", read), redirect_stdout(out), redirect_stderr(err):
            code = audit.main(list(args), root=audit.ROOT)
        return code, out.getvalue(), err.getvalue()

    def replace(self, path, before, after):
        original = (audit.ROOT / path).read_text(encoding="utf-8")
        self.assertEqual(original.count(before), 1, f"fixture anchor: {before}")
        return {path: original.replace(before, after, 1)}

    def assert_drift(self, inputs, label):
        code, out, err = self.cli("--check", "--json", inputs=inputs)
        self.assertEqual(code, 1)
        self.assertEqual(err, "")
        report = json.loads(out)
        self.assertEqual(report["status"], "fail")
        self.assertIn(label, report["error"])
        return out

    def test_pass_in_both_cli_modes(self):
        code, out, err = self.cli("--check")
        self.assertEqual(code, 0, err)
        self.assertIn("PASS", out)
        self.assertEqual(err, "")
        code, out, err = self.cli("--json")
        self.assertEqual(code, 0, err)
        self.assertEqual(err, "")
        report = json.loads(out)
        self.assertEqual(report["status"], "pass")
        self.assertEqual(report["build"], "KR 00967")
        self.assertEqual(set(report["evidence"]), {"#858", "#896"})
        for path in report["sources"] + list(report["evidence"].values()):
            self.assertFalse(Path(path).is_absolute())

        trigger = report["trigger"]
        self.assertEqual((trigger["s2c_opcode"], trigger["c2s_opcode"]), (321, 174))
        self.assertEqual(trigger["event_id_range"], [0, 0x14E])
        self.assertEqual(trigger["auxiliary_a_range"], [0, 24])
        self.assertTrue(trigger["entity_acceptance_required"])
        self.assertEqual(trigger["c2s_body_bytes"], "10 + 4 * pair_count")
        self.assertEqual(trigger["rust_scope"], "anchor_only")

        rewards = report["rewards"]
        self.assertEqual(rewards["553"]["body_bytes"], 4)
        self.assertEqual(rewards["553"]["phase"], {"1": "start", "other": "end"})
        self.assertEqual(set(rewards["553"]["kind"]), {"1", "2"})
        self.assertEqual(rewards["418"]["rust_handler"], "0xD852C0")
        self.assertEqual(rewards["418"]["observed_handler"], "0xD847C0")
        self.assertEqual(rewards["418"]["rust_scope"], "static_candidate_prefix")
        self.assertNotIn("4", rewards["418"]["status_keys"])
        self.assertIn("4", rewards["419"]["status_keys"])
        self.assertEqual(rewards["419"]["rust_scope"], "anchor_only")
        self.assertEqual(report["policy"][audit.EXCLUDED], {"excluded": True, "enableable": False})
        self.assertEqual(report["limits"]["runtime_capture"], "pending")
        self.assertEqual(report["limits"]["reply_linkage_to_174"], "unknown")
        self.assertIn("mismatch", report["limits"]["idb_identity"])

    def test_evidence_reformatting_does_not_change_audit(self):
        original = (audit.ROOT / audit.TRIGGERS).read_text(encoding="utf-8")
        reformatted = json.dumps(json.loads(original), sort_keys=True, indent=4)
        self.assertEqual(self.cli("--json", inputs={audit.TRIGGERS: reformatted}), self.cli("--json"))

    def test_mutated_evidence_fails_closed(self):
        cases = (
            (audit.FLOW, '"c2s_opcode": 174', '"c2s_opcode": 175', "#858"),
            (audit.FLOW, '"opcodes": [418, 419]', '"opcodes": [418, 420]', "#858"),
            (audit.TRIGGERS, '"event_id": [0, 334]', '"event_id": [0, 335]', "#896"),
            (audit.TRIGGERS, "10 + 4 * pair_count", "10 + 2 * pair_count", "#896"),
            (audit.TRIGGERS, '"1": "start"', '"1": "end"', "#896"),
            (audit.TRIGGERS, "All except 0, 2, 3", "1 only", "#896"),
            (audit.TRIGGERS, "1 only, after catalog", "1 or 4, after catalog", "#896"),
            (audit.TRIGGERS, '"flag_offset": "+0x84"', '"flag_offset": "+0x85"', "#896"),
        )
        for path, before, after, issue in cases:
            with self.subTest(anchor=before):
                self.assert_drift(self.replace(path, before, after), f"{issue} pinned evidence")

    def test_malformed_or_missing_input_does_not_leak_values(self):
        private_value = "/".join(("", "home", "admin", "fixture")) + " " + ".".join(
            map(str, (192, 0, 2, 10))
        )
        original = (audit.ROOT / audit.TRIGGERS).read_text(encoding="utf-8")
        duplicate = original.replace('"build":', '"build": "duplicate", "build":', 1)
        for value, label in (
            (duplicate, "#896: malformed evidence JSON"),
            ('{"invalid": NaN}', "#896: malformed evidence JSON"),
            (original.replace("Wave AC", private_value), "#896 pinned evidence"),
            (FileNotFoundError(private_value), "#896: cannot read"),
        ):
            with self.subTest(label=label):
                out = self.assert_drift({audit.TRIGGERS: value}, label)
                for part in private_value.split():
                    self.assertNotIn(part, out)
        code, out, err = self.cli("--check", inputs={audit.TRIGGERS: OSError(private_value)})
        self.assertEqual((code, out), (1, ""))
        self.assertIn("#896: cannot read", err)
        for part in private_value.split():
            self.assertNotIn(part, err)
        with redirect_stderr(io.StringIO()) as err, self.assertRaises(SystemExit) as failure:
            audit.main([f"--check={private_value}"])
        self.assertEqual(failure.exception.code, 2)
        for part in private_value.split():
            self.assertNotIn(part, err.getvalue())

    def test_rust_opcode_bound_decode_and_reward_drift(self):
        cases = (
            (audit.WIRE, "Event ID <= 0x14E", "Event ID <= 0x14F", "321->174 bound"),
            (audit.WIRE, "OPCODE: u16 = 553", "OPCODE: u16 = 554", "553 Rust candidate opcode"),
            (audit.WIRE, "        419,", "        420,", "419 Rust anchor"),
            (audit.WIRE, "exact_body::<7>(prefix)", "exact_body::<8>(prefix)", "exact byte count"),
            (audit.WIRE, "body[1..3]", "body[..2]", "f6_events.rs reviewed Rust tokens"),
            (audit.RUNTIME, "        amount: i64,", "        amount: u64,", "runtime trusted reward"),
        )
        for path, before, after, label in cases:
            with self.subTest(anchor=before):
                self.assert_drift(self.replace(path, before, after), label)

    def test_pc_room_benefit_must_stay_excluded_from_evidence_and_claims(self):
        cases = (
            (audit.FLOW, audit.EXCLUSION, "PC room event opt-in is supported.", "#858"),
            (audit.TRIGGERS, f'["{audit.EXCLUSION}"]', "[]", "#896"),
            (audit.POLICY, "system.eq_ignore_ascii_case(EXCLUDED_SYSTEM)",
             "system == EXCLUDED_SYSTEM", "PCRoomBenefit policy claim"),
            (audit.POLICY, '    "CAPass",\n    "Câu cá",', '    "pcroombenefit",\n    "Câu cá",',
             "PCRoomBenefit must not be on either policy allowlist"),
            (audit.RUNTIME, "        claim.reward.validate()",
             '        if claim.system == "PCRoomBenefit" { return Ok(ClaimOutcome::Granted); }\n'
             "        claim.reward.validate()", "PCRoomBenefit must not be a wire anchor"),
            (audit.RUNTIME, "        claim.reward.validate()",
             "        return Ok(ClaimOutcome::Granted);\n"
             "        claim.reward.validate()", "f6_runtime.rs reviewed Rust tokens"),
        )
        for path, before, after, label in cases:
            with self.subTest(anchor=before, path=path.name):
                self.assert_drift(self.replace(path, before, after), label)


if __name__ == "__main__":
    unittest.main()
