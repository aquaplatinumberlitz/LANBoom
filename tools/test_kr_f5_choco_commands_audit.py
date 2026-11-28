"""Exercise the F5 audit with real inputs and in-memory drift."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import unittest
from unittest.mock import patch

from tools import kr_f5_choco_commands_audit as audit


READ_TEXT = Path.read_text


class F5ChocoCommandsAuditTests(unittest.TestCase):
    def cli(self, *args, overrides=None):
        stdout, stderr = io.StringIO(), io.StringIO()
        overrides = overrides or {}

        def read(path, *args, **kwargs):
            if path in overrides:
                return overrides[path]
            return READ_TEXT(path, *args, **kwargs)

        with patch.object(Path, "read_text", read), redirect_stdout(stdout), redirect_stderr(stderr):
            status = audit.main(args)
        return status, stdout.getvalue(), stderr.getvalue()

    def mutate(self, relative, path, value):
        target = audit.ROOT / relative
        doc = json.loads(target.read_text(encoding="utf-8"))
        cursor = doc
        for key in path[:-1]:
            cursor = cursor[key]
        cursor[path[-1]] = value
        return {target: json.dumps(doc)}

    def replace_source(self, relative, original, replacement):
        target = audit.ROOT / relative
        source = target.read_text(encoding="utf-8")
        self.assertIn(original, source)
        return {target: source.replace(original, replacement, 1)}

    def assert_drift(self, label, overrides):
        status, stdout, stderr = self.cli("--check", "--json", overrides=overrides)
        self.assertEqual((status, stderr), (1, ""))
        result = json.loads(stdout)
        self.assertEqual(result["status"], "fail")
        self.assertIn(label, result["error"])
        self.assertNotIn(str(audit.ROOT), stdout)
        return stdout

    def test_checked_in_contract(self):
        status, stdout, stderr = self.cli("--check", "--json")
        self.assertEqual((status, stderr), (0, ""))
        result = json.loads(stdout)
        self.assertEqual(result["status"], "pass")
        self.assertEqual(result["evidence"], ["#849", "#866", "#889"])
        self.assertEqual(result["framing"], {
            "prefix_bytes": 1, "header_bytes": 36, "body_offset": 37,
            "body_codec": "shared transport XOR", "choco_association": "candidate",
        })
        self.assertEqual(result["choco"]["in_type"], 730)
        self.assertEqual(result["choco"]["send_types"], {"chat_guild_shout_whisper": 763, "team_chat": 259})
        self.assertEqual(result["plaza_cases"], [496, *range(498, 519), 521, 522, 525, 643, 644])
        self.assertEqual(result["messenger"]["friend_ids"]["add_request"], 0x4003)
        self.assertEqual(result["messenger"]["guild_list_id"], 0x7003)
        self.assertEqual(result["messenger"]["note_ids"]["send"], 0x6002)
        self.assertEqual(result["rust_wire_status"], "unmeasured")
        self.assertEqual(result["runtime"], "not run")

    def test_rust_whitespace_and_comments_do_not_affect_pass(self):
        original = 'F5SocialAnchor::choco_packet("P_CHOCO_WHISPERMSG"),'
        overrides = self.replace_source(audit.WIRE, original,
                                        'F5SocialAnchor :: choco_packet(/* RTTI */ "P_CHOCO_WHISPERMSG"),')
        status, stdout, stderr = self.cli("--check", overrides=overrides)
        self.assertEqual((status, stderr), (0, ""))
        self.assertIn("remains unmeasured", stdout)

    def test_framing_and_plaza_opcode_drift(self):
        for relative, path, replacement in (
            (audit.FRAMING, ("framing", "frame_geometry", "prefix_bytes"), True),
            (audit.FRAMING, ("framing", "frame_geometry", "header_bytes"), 35),
            (audit.FRAMING, ("framing", "body_codec", "key_init"), "sequence XOR 0"),
            (audit.FRAMING, ("framing", "body_codec", "status"), "CHOCO checksum confirmed"),
            (audit.MESSENGER, ("choco", "packet_type_in"), 731),
            (audit.MESSENGER, ("choco", "send_types", "team_chat"), 260),
            (audit.MESSENGER, ("dispatcher", "cases", "644"), "0x12345"),
            (audit.COMMANDS, ("outer", "accepted_subtypes"), [0, 1, 2, 3, 4, 5, 6, 8]),
        ):
            with self.subTest(path=path):
                self.assert_drift(str(path[-1]), self.mutate(relative, path, replacement))

    def test_command_id_and_field_drift(self):
        for relative, path, label, replacement in (
            (audit.COMMANDS, ("choco", 3, "subtype_gates", 2), "subtype_gates", 5),
            (audit.COMMANDS, ("choco", 3, "fields", 1, "encoding"), "encoding", "UTF-16LE"),
            (audit.COMMANDS, ("choco", 2, "fields", 1, "count"), "count", "u8, 0..3"),
            (audit.COMMANDS, ("choco", 5, "fields", 1, "range"), "range", "0..2"),
            (audit.FRAMING, ("friend_guild_note", "friend", "system_id"), "system_id", 0x4004),
            (audit.COMMANDS, ("friend", "add_request", "data_fields", 6), "data_fields", "string[255]"),
            (audit.COMMANDS, ("friend", "accept", "scalar_fields"), "scalar_fields", 4),
            (audit.COMMANDS, ("friend", "block", "decimal"), "decimal", 16389.0),
            (audit.COMMANDS, ("guild", "notice", "subcommands", "4", 2), "subcommands", "u16"),
            (audit.COMMANDS, ("guild", "list", "entry_fields", 2), "entry_fields", "string[64] +88"),
            (audit.COMMANDS, ("note", "send"), "#889.note.send", "0x6006"),
            (audit.COMMANDS, ("note", "send_blob_offsets", 1), "send_blob_offsets", "+1252:1024"),
            (audit.COMMANDS, ("note", "process_response_fields", 1), "process_response_fields", "u16"),
        ):
            with self.subTest(path=path):
                self.assert_drift(label, self.mutate(relative, path, replacement))

    def test_rust_anchor_removal_promotion_and_policy_drift(self):
        for relative, original, replacement, label in (
            (audit.WIRE, 'F5SocialAnchor::choco_packet("P_CHOCO_WHISPERMSG"),',
             '// F5SocialAnchor::choco_packet("P_CHOCO_WHISPERMSG"),', "anchor registry"),
            (audit.WIRE, "opcode: None,\n            name: Some(name)",
             "opcode: Some(730),\n            name: Some(name)", "unmeasured provenance"),
            (audit.WIRE, "port: reader.u16()?", "port: reader.u8()?.into()", "connect reply read order"),
            (audit.SERVICE, "        F5SocialGroup::Note,\n", "", "anchor projection"),
            (audit.SERVICE, "summary.unmeasured_wire_anchors += 1;",
             "summary.unmeasured_wire_anchors += 0;", "unmeasured anchor count"),
            (audit.SERVICE, "F5MessageKind::Guild => self.f5_policy.guild_chat",
             "F5MessageKind::Guild => true", "policy gates"),
        ):
            with self.subTest(label=label):
                self.assert_drift(label, self.replace_source(relative, original, replacement))

    def test_malformed_evidence_fails_closed(self):
        target = audit.ROOT / audit.COMMANDS
        for source, label in (
            ('{"build":"wrong","build":"KR00967"}', "duplicate JSON key"),
            ('{"number": NaN}', "invalid JSON constant"),
            ("[]", "expected an object"),
            ("{", "malformed JSON"),
        ):
            with self.subTest(label=label):
                self.assert_drift(label, {target: source})
        self.assert_drift("friend: drift", self.mutate(audit.COMMANDS, ("friend",), []))

    def test_json_output_does_not_echo_private_input(self):
        target = audit.ROOT / audit.COMMANDS
        original = target.read_text(encoding="utf-8").rstrip()
        for sample, label in (
            ("/".join(("", "home", "admin", "test-input")), "host path"),
            (".".join(("203", "0", "113", "41")), "IP literal"),
            (":".join(("2001", "db8", "", "41")), "IP literal"),
        ):
            with self.subTest(label=label):
                # Escape one character to make sure the decoded value is checked.
                encoded = f"\\u{ord(sample[0]):04x}{sample[1:]}"
                output = self.assert_drift(label, {target: original[:-1] + f', "extra": "{encoded}"}}'})
                self.assertNotIn(sample, output)

    def test_missing_input_fails_in_text_mode(self):
        is_file = Path.is_file

        def missing_service(path):
            return path != audit.ROOT / audit.SERVICE and is_file(path)

        with patch.object(Path, "is_file", missing_service):
            status, stdout, stderr = self.cli("--check")
        self.assertEqual((status, stdout), (1, ""))
        self.assertIn(audit.SERVICE, stderr)
        self.assertNotIn(str(audit.ROOT), stderr)


if __name__ == "__main__":
    unittest.main()
