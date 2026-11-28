"""Exercise the read-only F5/F7 audit against committed inputs and drift."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f5_f7_wire_audit as audit


class WireAuditTests(unittest.TestCase):
    inputs = (
        audit.EVIDENCE_F7, audit.EVIDENCE_FLOW, audit.EVIDENCE_F5,
        audit.CUSTOM_MAP_RS, audit.F5_SOCIAL_RS, audit.CHOCO_CHAT_RS,
    )

    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.originals = {relative: (audit.ROOT / relative).read_bytes() for relative in self.inputs}
        for relative, raw in self.originals.items():
            target = self.root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(raw)

    def cli(self, *args):
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            status = audit.main(args, root=self.root)
        return status, stdout.getvalue(), stderr.getvalue()

    def update_json(self, relative, mutate):
        doc = json.loads(self.originals[relative])
        mutate(doc)
        (self.root / relative).write_text(json.dumps(doc), encoding="utf-8")

    def replace_source(self, relative, old, new):
        raw = self.originals[relative].decode("utf-8")
        self.assertIn(old, raw)
        (self.root / relative).write_text(raw.replace(old, new, 1), encoding="utf-8")

    def assert_drift(self, message):
        status, stdout, stderr = self.cli("--check", "--json")
        self.assertEqual(status, 1)
        self.assertEqual(stderr, "")
        result = json.loads(stdout)
        self.assertEqual(result["status"], "fail")
        self.assertIn(message, result["error"])
        return result["error"]

    def test_committed_anchors_pass_read_only(self):
        status, stdout, stderr = self.cli("--check", "--json")
        self.assertEqual((status, stderr), (0, ""))
        result = json.loads(stdout)
        self.assertEqual(result["status"], "pass")
        self.assertEqual(result["custom_map"], {
            "packet_type": 666, "handled_subtypes": list(range(19, 31)) + list(range(32, 39)),
            "default_gap": [31],
        })
        self.assertEqual(result["f5"]["plaza_cases"], [496, *range(498, 519), 521, 522, 525, 643, 644])
        self.assertEqual(result["f5"]["choco_input"], 730)
        self.assertEqual(result["f5"]["choco_send"], {"chat_guild_shout_whisper": 763, "team_chat": 259})
        self.assertEqual(result["f5"]["numeric_anchors"], "evidence_only")
        self.assertEqual(result["rust_wire_status"], "unmeasured")
        self.assertEqual(result["exclusion"], "PCRoomBenefit is excluded by policy.")
        self.assertEqual({relative: (self.root / relative).read_bytes() for relative in self.inputs},
                         self.originals)

    def test_either_evidence_dispatcher_rejects_handled_subtype_31(self):
        for relative in (audit.EVIDENCE_F7, audit.EVIDENCE_FLOW):
            with self.subTest(relative=relative):
                def handle_default_subtype(doc):
                    dispatcher = doc.get("f7", doc)["dispatcher"]
                    dispatcher["handled_subtypes"][12] = 31

                self.update_json(relative, handle_default_subtype)
                self.assert_drift("handled subtype drift")
                (self.root / relative).write_bytes(self.originals[relative])

    def test_rust_subtype_range_and_rejection_drift(self):
        self.replace_source(audit.CUSTOM_MAP_RS, "subtype_range: (19, 38)", "subtype_range: (19, 37)")
        self.assert_drift("subtype range")
        self.replace_source(audit.CUSTOM_MAP_RS, "=> Err(CustomMapError::UnmeasuredWireContract)",
                            "=> Ok(())")
        self.assert_drift("no longer rejects")

    def test_disagreeing_handler_address_and_packet_anchor_fail(self):
        self.update_json(audit.EVIDENCE_FLOW, lambda doc: doc["f7"]["handlers"].update({"19": "0x5A5591"}))
        self.assert_drift("handler drift")
        (self.root / audit.EVIDENCE_FLOW).write_bytes(self.originals[audit.EVIDENCE_FLOW])
        self.replace_source(audit.CUSTOM_MAP_RS, "reader_va: 0x4D6980", "reader_va: 0x4D6981")
        self.assert_drift("reader or writer drift")

    def test_plaza_case_and_choco_opcode_drift(self):
        self.update_json(audit.EVIDENCE_F5, lambda doc: doc["dispatcher"]["cases"].pop("503"))
        self.assert_drift("Plaza dispatcher or case drift")
        self.update_json(audit.EVIDENCE_F5, lambda doc: doc["choco"]["send_types"].update(team_chat=260))
        self.assert_drift("CHOCO dispatcher, subtype range or opcode drift")

    def test_choco_rust_registry_drift(self):
        self.replace_source(audit.F5_SOCIAL_RS, 'choco_packet("P_CHOCO_WHISPERMSG")',
                            'choco_packet("P_CHOCO_CHATMSG")')
        self.assert_drift("Rust F5 CHOCO or Plaza anchor inventory drift")

    def test_exclusion_mutations_fail_even_with_other_correct_mentions(self):
        mutations = (
            (audit.EVIDENCE_F7, lambda doc: doc["limitations"].remove(audit.EXCLUSION)),
            (audit.EVIDENCE_F7, lambda doc: doc["limitations"].append(audit.EXCLUSION)),
            (audit.EVIDENCE_FLOW, lambda doc: doc["limitations"].__setitem__(
                -1, audit.EXCLUSION + " Except during testing.",
            )),
            (audit.EVIDENCE_FLOW, lambda doc: doc["f7"].update(pCroOmBenefit={"enabled": True})),
            (audit.EVIDENCE_F5, lambda doc: doc["limitations"].append(audit.EXCLUSION)),
        )
        for relative, mutate in mutations:
            with self.subTest(relative=relative):
                self.update_json(relative, mutate)
                self.assert_drift("exclusion invariant drift")
                (self.root / relative).write_bytes(self.originals[relative])

    def test_duplicate_keys_fail_instead_of_discarding_earlier_value(self):
        path = self.root / audit.EVIDENCE_F5
        path.write_bytes(b'{"build":"other",' + self.originals[audit.EVIDENCE_F5][1:])
        self.assert_drift("duplicate JSON key")

    def test_private_metadata_is_rejected_without_echoing_it(self):
        path = self.root / audit.EVIDENCE_F7
        samples = ("/".join(("", "home", "admin", "sample")),
                   ".".join(("198", "18", "1", "2")), ".".join(("10", "5", "4", "3")),
                   "fd" + "12::5")
        for token in samples:
            # Encode the first character to exercise the decoded JSON scan.
            raw = self.originals[audit.EVIDENCE_F7].decode().rstrip()
            path.write_text(raw[:-1] + f', "extra": "\\u{ord(token[0]):04x}{token[1:]}"}}', encoding="utf-8")
            message = self.assert_drift("private metadata")
            self.assertNotIn(token, message)
            self.assertNotIn(str(self.root), message)

    def test_missing_rust_input_fails_without_exposing_host_path(self):
        (self.root / audit.CHOCO_CHAT_RS).unlink()
        status, stdout, stderr = self.cli("--check")
        self.assertEqual((status, stdout), (1, ""))
        self.assertIn("choco_chat.rs", stderr)
        self.assertNotIn(str(self.root), stderr)


if __name__ == "__main__":
    unittest.main()
