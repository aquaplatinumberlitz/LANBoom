"""Exercise the F4 B1 audit with isolated copies of its repository inputs."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f4_shop_mypage_wire_audit as audit


SCRIPT = Path("tools/kr_f4_shop_mypage_wire_audit.py")
INPUTS = (*audit.EVIDENCE.values(), audit.ACCOUNT, audit.COSMETICS, audit.INVENTORY)


class WireAuditTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for relative in (*INPUTS, SCRIPT):
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(audit.ROOT / relative, target)

    def mutate_evidence(self, label, keys, update):
        target = self.root / audit.EVIDENCE[label]
        data = json.loads(target.read_text(encoding="utf-8"))
        container = data
        for key in keys[:-1]:
            container = container[key]
        key = keys[-1]
        container[key] = update(container[key])
        target.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
        return target

    def run_cli(self, *arguments):
        return subprocess.run([sys.executable, str(SCRIPT), *arguments], cwd=self.root,
                              capture_output=True, text=True, check=False)

    def test_committed_evidence_and_rust_pass(self):
        report = audit.audit_repo(self.root)
        self.assertTrue(report["ok"])
        self.assertEqual(report["evidence"], ["#867", "#876", "#880", "#885"])
        self.assertEqual(report["shop"]["c2s"], [573, 38, 109, 535, 524])
        self.assertEqual(report["shop"]["s2c"], [297, 20, 229, 135])
        self.assertEqual(report["shop"]["on_nonzero_297"], [38, 109])
        self.assertEqual(report["shop"]["context_intent_offset"], 0x230)
        self.assertEqual(report["mypage"]["c2s"], [201, 702, 548, 69, 519, 566])
        self.assertEqual(report["mypage"]["s2c"], [69, 235, 428])
        self.assertEqual(report["mypage"]["notification_type"], 35)
        self.assertEqual(report["fixed_payload_offsets"]["s2c_20"]["remain_lucci"], 6)
        self.assertEqual(report["fixed_payload_offsets"]["s2c_428"]["present"], 2)

    def test_formatting_changes_preserve_the_audit(self):
        self.mutate_evidence("#867", ("confirmed", "shop_handshake", "c2s_573"),
                             lambda value: value.replace(": ", ":\n  "))
        path = self.root / audit.INVENTORY
        text = path.read_text(encoding="utf-8")
        path.write_text(text.replace("pub const OPCODE: u32 = 566;",
                                     "pub const /* one-byte notification */ OPCODE : u32 = 566 ;"),
                        encoding="utf-8")
        self.assertTrue(audit.audit_repo(self.root)["ok"])

    def test_shop_handshake_branch_or_intent_drift_fails(self):
        mutations = (
            ("#867", ("confirmed", "shop_handshake", "s2c_297"),
             lambda value: value.replace("38 and 109", "109 and 38"), r"s2c_297: value drift"),
            ("#876", ("s2c_20", "fixed_reads"),
             lambda value: [*value[:3], value[4], value[3], value[5]], r"fixed_reads\[3\]"),
            ("#876", ("s2c_20", "intent", "getter"),
             lambda value: value.replace("+0x230", "+0x234"), r"intent\.getter"),
            ("#876", ("s2c_20", "intent", "writer_status"),
             lambda value: value.replace("do not attribute", "attribute"), r"intent\.writer_status"),
            ("#876", ("catalog", "c2s38", "separation"),
             lambda value: value.replace("not the list", "and the list"), r"c2s38\.separation"),
            ("#876", ("cshop_onpacket", "handlers"),
             lambda rows: [[230, va] if opcode == 229 else [opcode, va] for opcode, va in rows],
             r"Shop handler 229"),
        )
        self.assert_mutations_fail(mutations)

    def test_mypage_routes_and_guard_drift_fail(self):
        mutations = (
            ("#880", ("confirmed", "mypage_routes", "548"), lambda _: "u8 1", r"mypage_routes\.548"),
            ("#880", ("confirmed", "equip_519", "send"),
             lambda value: value.replace("u32 token", "u16 token"), r"equip_519\.send"),
            ("#880", ("confirmed", "equip_519", "ack"), lambda _: "Confirmed 519->235 ACK", r"equip_519\.ack"),
            ("#867", ("confirmed", "mypage_and_items", "s2c_235_reader"),
             lambda value: value.replace("tail!=0", "tail==0"), r"s2c_235_reader"),
            ("#880", ("confirmed", "pet_428", "wire"),
             lambda value: value.replace("present != 0", "present == 0"), r"pet_428\.wire"),
            ("#880", ("confirmed", "notification_566", "site"),
             lambda value: value.replace("type-35", "type-34"), r"notification_566\.site"),
        )
        self.assert_mutations_fail(mutations)

    def test_purchase_gift_and_wallet_drift_fail(self):
        def alter_summary(identifier, old, new):
            return lambda rows: [
                {**row, "summary": row["summary"].replace(old, new)} if row["id"] == identifier else row
                for row in rows
            ]

        mutations = (
            ("#885", ("findings",), alter_summary("c2s535", "+0xDD60", "+0xDD64"), r"c2s535\.summary"),
            ("#885", ("findings",), alter_summary("c2s524-retry", "emits 524", "emits 525"), r"c2s524-retry\.summary"),
            ("#885", ("findings",), alter_summary("s2c229", "always read", "optionally read"), r"s2c229\.summary"),
            ("#885", ("findings",), alter_summary("s2c135", "u32 remainLucci", "u16 remainLucci"), r"s2c135\.summary"),
            ("#885", ("findings",), lambda rows: [*rows, rows[0]], r"duplicate finding ID"),
            ("#885", ("runtime", "status"), lambda _: "confirmed", r"runtime\.status"),
        )
        self.assert_mutations_fail(mutations)

    def assert_mutations_fail(self, mutations):
        for label, keys, update, message in mutations:
            with self.subTest(evidence=label, diagnostic=message):
                path = self.mutate_evidence(label, keys, update)
                try:
                    with self.assertRaisesRegex(audit.AuditError, message):
                        audit.audit_repo(self.root)
                finally:
                    shutil.copyfile(audit.ROOT / audit.EVIDENCE[label], path)

    def test_rust_codec_and_anchor_drift_even_with_comment_decoys(self):
        cases = (
            (audit.INVENTORY, "pub const OPCODE: u32 = 20;", "pub const OPCODE: u32 = 21;", r"20: Rust anchor"),
            (audit.INVENTORY, "let mut values = [0; 4];", "let mut values = [0; 5];", r"20 decode: Rust layout"),
            (audit.INVENTORY, "usize::from(self.u16()?)", "usize::from(self.u8()?)", r"reader text: Rust layout"),
            (audit.INVENTORY, "put(self.a.into(), Width::U8)", "put(self.a.into(), Width::U16)", r"566 encode: Rust layout"),
            (audit.COSMETICS, "dispatcher_va: 0x1072B10,", "dispatcher_va: 0x1072B11,", r"Shop stage gate"),
            (audit.COSMETICS, "reader_va: 0xD60B50,", "reader_va: 0xD60B51,", r"428: Rust anchor"),
            (audit.COSMETICS, "room_slot: u16::from_le_bytes", "room_slot: u16::from_be_bytes", r"428 header decode"),
            (audit.ACCOUNT, "payload[1..5]", "payload[0..4]", r"135 decode: Rust layout"),
        )
        for path, original, changed, diagnostic in cases:
            with self.subTest(diagnostic=diagnostic):
                target = self.root / path
                source = target.read_text(encoding="utf-8")
                self.assertIn(original, source)
                decoys = f"\n// {original}\n/* /* nested comment */ {original} */\n"
                target.write_text(source.replace(original, changed, 1) + decoys, encoding="utf-8")
                try:
                    with self.assertRaisesRegex(audit.AuditError, diagnostic):
                        audit.audit_repo(self.root)
                finally:
                    target.write_text(source, encoding="utf-8")

    def test_identity_missing_and_bad_json_fail_closed(self):
        self.assert_mutations_fail((
            ("#876", ("source", "sha256"), lambda _: "0" * 64, r"source\.sha256"),
            ("#885", ("ida", "read_only"), lambda _: 1, r"ida\.read_only: missing field or wrong type"),
        ))
        target = self.root / audit.EVIDENCE["#867"]
        for raw, diagnostic in (
            (b'{"schema": "first", "schema": "second"}', "duplicate JSON key"),
            (b'{"status": NaN}', "invalid JSON constant"),
            (b'{', "malformed JSON"),
            (b'\xff', "cannot read UTF-8"),
        ):
            with self.subTest(diagnostic=diagnostic):
                target.write_bytes(raw)
                with self.assertRaisesRegex(audit.AuditError, diagnostic):
                    audit.audit_repo(self.root)
        target.unlink()
        with self.assertRaisesRegex(audit.AuditError, "#867: missing source"):
            audit.audit_repo(self.root)

    def test_both_cli_modes_return_failure_on_drift(self):
        result = self.run_cli("--check")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("PASS:", result.stdout)
        result = self.run_cli("--check", "--json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(json.loads(result.stdout)["ok"])

        self.mutate_evidence("#867", ("confirmed", "shop_handshake", "c2s_109"), lambda _: "u8 0")
        result = self.run_cli("--check")
        self.assertEqual(result.returncode, 1)
        self.assertFalse(result.stdout)
        self.assertIn("FAIL: #867", result.stderr)
        result = self.run_cli("--json")
        self.assertEqual(result.returncode, 1)
        self.assertFalse(result.stderr)
        self.assertEqual(json.loads(result.stdout), {"ok": False, "error": "#867.confirmed.shop_handshake.c2s_109: value drift"})

    def test_private_input_is_rejected_without_echo(self):
        values = ["/".join(("", "home", "admin", "sensitive")), ".".join(("192", "0", "2", "19")),
                  ":".join(("2001", "db8", "", "19"))]
        target = self.root / audit.EVIDENCE["#880"]
        source = target.read_text(encoding="utf-8")
        for value in values:
            with self.subTest():
                # Deliberately escape the metadata to exercise the decoded scan.
                escaped = "".join(f"\\u{ord(char):04x}" for char in value)
                target.write_text(source.rstrip()[:-1] + f',"{escaped}": true}}', encoding="utf-8")
                result = self.run_cli("--json")
                self.assertEqual(result.returncode, 1)
                self.assertFalse(json.loads(result.stdout)["ok"])
                self.assertNotIn(value, result.stdout + result.stderr)
                self.assertNotIn(str(self.root), result.stdout + result.stderr)
        result = self.run_cli(values[0])
        self.assertEqual(result.returncode, 2)
        self.assertNotIn(values[0], result.stderr)


if __name__ == "__main__":
    unittest.main()
