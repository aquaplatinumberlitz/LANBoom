"""Unit tests for the Phase B4 live-capture analyzer."""

from contextlib import redirect_stdout
import hashlib
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from tools import kr_b4_probe_analyzer as analyzer


WORKTREE = Path(__file__).resolve().parents[1]


def row(direction, opcode, payload=b"", *, raw=False, **extra):
    if raw:
        result = {"dir": {"C2S": "C->S", "S2C": "S->C"}[direction],
                  "opcode": opcode, "body_hex": payload.hex()}
    else:
        result = {"direction": direction, "opcode": opcode, "payload_hex": payload.hex()}
    result.update(extra)
    return result


def analyze(*records):
    return analyzer.analyze_events(analyzer.parse_capture("\n".join(map(json.dumps, records))))


class B4ProbeAnalyzerTests(unittest.TestCase):
    def test_both_jsonl_spellings_and_f5_categories(self):
        report = analyze(
            row("S2C", 730, b"\x03hello", raw=True),
            row("C2S", 763, b"\x5bguild"),
            row("C2S", 259, b"\x02team"),
            row("C2S", 614, b"\x5eguild"),
            row("S2C", 0x6002, b"note"),
            row("S2C", 0x4003),
            row("S2C", 496, b"plaza"),
            row("C2S", 647, raw=True),
            row("S2C", 497), row("C2S", 496), row("S2C", 654),
        )
        choco = report["f5"]["choco"]
        self.assertEqual(choco["observed"], 3)
        self.assertEqual(choco["frames"][0]["marker_candidates"], [{"value": 3, "encoding": "literal"}])
        self.assertEqual(choco["frames"][1]["marker_candidates"], [{"value": 1, "encoding": "kr_masked"}])
        self.assertNotIn("marker_candidates", choco["frames"][2])
        messenger = report["f5"]["messenger"]["frames"]
        self.assertEqual([f["name"] for f in messenger], ["GuildNotice", "NoteSend", "FriendAdd"])
        self.assertEqual(messenger[0]["marker_candidates"][0]["value"], 4)
        self.assertIn("system_id_only", messenger[2]["match"])
        self.assertEqual([f["opcode"] for f in report["f5"]["plaza"]["frames"]], [496, 647])
        self.assertEqual(report["f5"]["plaza"]["frames"][1]["frame_status"], "matches_static_boundary")

    def test_note_codec_boundary_does_not_establish_wire_mapping(self):
        # Encoded u32 command 0x6002, u32 length 2, then the opaque body.
        envelope = bytes.fromhex("96ca3397 96ca5397 1234")
        frames = analyze(row("C2S", 0x6002, envelope), row("S2C", 0x6002, envelope[:-1]),
                         row("C2S", 0x6003, envelope))["f5"]["messenger"]["frames"]
        self.assertEqual(frames[0]["inner_envelope_candidate"],
                         {"declared_payload_length": 2, "frame_status": "matches_static_boundary"})
        self.assertEqual(frames[1]["inner_envelope_candidate"]["frame_status"], "truncated")
        self.assertEqual(frames[2]["inner_envelope_candidate"]["frame_status"], "command_mismatch")

    def test_f6_opcodes_direction_and_exact_boundaries(self):
        # Wire bytes under the existing KR masked integer profile.
        trigger = bytes.fromhex("42 58 a427")  # auxiliary_a = 24, id = 334
        request = trigger + bytes.fromhex("a56a a56d a568 a56c a56f")  # x=3, y=4, one cell
        lobby = bytes.fromhex("5b a56d 96ca5396")  # group 1, status 4, key 3
        f6 = analyze(
            row("S2C", 321, trigger + b"entity"),
            row("C2S", 174, request, raw=True),
            row("S2C", 553, bytes.fromhex("5b a49d 5b")),
            row("S2C", 418, lobby + bytes.fromhex("96ca539d a56b 1234")),
            row("S2C", 419, lobby),
            row("C2S", 419, lobby),
        )["f6"]
        self.assertEqual(f6["observed_opcodes"], [321, 174, 553, 418, 419])
        self.assertEqual([x["frame_status"] for x in f6["frames"]], ["matches_static_boundary"] * 5)
        s321, c174, s553, s418, s419 = f6["frames"]
        self.assertEqual(s321["prefix"], {"auxiliary_a": 24, "auxiliary_b": 2, "event_id": 334})
        self.assertTrue(s321["matches_static_guard"])
        self.assertEqual(s321["entity_tail_length"], 6)
        self.assertEqual((c174["x"], c174["y"], c174["cell_count"]), (3, 4, 1))
        self.assertEqual(s553["fields"], {"kind": 1, "value": 500, "phase": 1})
        self.assertEqual(s418["item_prefix"], {"extra": 8, "text_length": 2})
        self.assertNotIn("item_prefix", s419)
        self.assertEqual(f6["direction_mismatches"][0]["expected_direction"], "S2C")

    def test_f6_truncation_length_mismatches_and_guards(self):
        request = bytes.fromhex("42 58 a427 a56a a56d a568 a56c a56f")
        lobby = bytes.fromhex("58 a568 96ca5396")  # group 2, status 1
        report = analyze(
            row("S2C", 321, b""),
            row("S2C", 321, bytes.fromhex("43 58 a426")),  # auxiliary_a = 25, id = 335
            row("C2S", 174, request[:-1]),
            row("C2S", 174, request + b"x"),
            row("S2C", 553, bytes(5)),
            row("S2C", 419, lobby + bytes.fromhex("96ca539d a56b 12")),
            row("S2C", 418, bytes.fromhex("5a a569 96ca5395 00")),
        )
        frames = report["f6"]["frames"]
        self.assertEqual([f["frame_status"] for f in frames], [
            "truncated", "matches_static_boundary", "truncated", "length_mismatch",
            "length_mismatch", "truncated", "length_mismatch",
        ])
        self.assertFalse(frames[1]["matches_static_guard"])
        self.assertFalse(frames[5]["matches_static_item_group"])

    def test_pcr_room_benefit_is_excluded_and_flagged(self):
        report = analyze(
            row("S2C", 418, b"\0" * 7, kind="PCRoomBenefit"),
            row("C2S", 666, b"\x13", system="pc_room_benefit"),
            row("S2C", 419, pc_room_benefit=True),
            row("S2C", 322),  # Out of the F6 allowlist, with no PCRoomBenefit attribution.
            row("S2C", 553, b"\0" * 4, pc_room_benefit=False),
        )
        self.assertEqual(report["f6"]["observed_opcodes"], [553])
        excluded = report["pcr_room_benefit"]["frames"]
        self.assertEqual([f["line"] for f in excluded], [1, 2, 3])
        self.assertTrue(all(f["status"] == "excluded_by_policy" for f in excluded))
        self.assertEqual(report["f6"]["pcr_room_benefit_excluded"], 3)
        self.assertEqual(report["f7"]["custom_map_type_666"]["observed"], 0)

    def test_f7_type_666_subtype_markers_and_related_candidates(self):
        f7 = analyze(
            row("S2C", 666, b"\x13a"), row("C2S", 666, b"\x1fb"),
            row("S2C", 666, b"\x7cc"), row("S2C", 666, b"\x27d"), row("C2S", 666),
            row("S2C", 273, b"meta"), row("C2S", 273),
            row("S2C", 121), row("S2C", 153), row("C2S", 121),
            row("S2C", 117), row("S2C", 238), row("S2C", 86, b"\x13\x02\x9a"),
        )["f7"]
        markers = [f["marker_candidates"] for f in f7["custom_map_type_666"]["frames"]]
        self.assertEqual(markers, [
            [{"value": 19, "encoding": "literal", "static_dispatch": "handled"}],
            [{"value": 31, "encoding": "literal", "static_dispatch": "default_gap"}],
            [{"value": 38, "encoding": "kr_masked", "static_dispatch": "handled"}],
            [], [],
        ])
        self.assertEqual(f7["room_sync"]["observed"], 1)
        self.assertEqual(f7["room_sync"]["custom_map_mapping"], "unknown")
        self.assertEqual([f["opcode"] for f in f7["transfer_candidates"]["frames"]], [121, 153])
        self.assertEqual(f7["transfer_candidates"]["frames"][0]["custom_map_mapping"], "unknown")

    def test_malformed_hex_is_rejected(self):
        for frame in (row("S2C", 666, payload_hex="abc"),
                      row("S2C", 666, raw=True, body_hex="zz"),
                      row("S2C", 666, payload_hex=None)):
            with self.subTest(frame=frame):
                with self.assertRaisesRegex(ValueError, "event 2:.*hex byte pairs"):
                    analyzer.parse_capture("\n" + json.dumps(frame))

    def test_cli_json_and_out(self):
        with TemporaryDirectory(dir=WORKTREE) as tmp:
            source = Path(tmp) / "tcp-decoded.jsonl"
            output = Path(tmp) / "report.json"
            raw = (json.dumps(row("S2C", 666, b"\x20body")) + "\n").encode()
            source.write_bytes(raw)
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                rc = analyzer.main(["--tcp-jsonl", str(source), "--json", "--out", str(output)])
            self.assertEqual(rc, 0)
            self.assertEqual(stdout.getvalue(), output.read_text(encoding="utf-8"))
            report = json.loads(stdout.getvalue())
            self.assertEqual(report["f7"]["custom_map_type_666"]["observed"], 1)
            self.assertEqual(report["capture_sha256"], hashlib.sha256(raw).hexdigest())

            stdout = io.StringIO()
            with redirect_stdout(stdout):
                rc = analyzer.main(["--tcp-jsonl", str(source), "--out", str(output)])
            self.assertEqual(rc, 0)
            self.assertEqual(stdout.getvalue(), "")

            source.write_text(json.dumps(row("S2C", 666, payload_hex="!")), encoding="utf-8")
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                rc = analyzer.main(["--tcp-jsonl", str(source), "--json", "--out", str(output)])
            self.assertEqual(rc, 1)
            self.assertFalse(json.loads(stdout.getvalue())["ok"])
            self.assertEqual(json.loads(output.read_text(encoding="utf-8")), report)


if __name__ == "__main__":
    unittest.main()
