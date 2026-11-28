"""Tests for the live Wine F4 B1 fast-path analyzer."""

from contextlib import redirect_stdout
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f4_b1_probe_analyzer as analyzer


def row(direction, opcode, payload=b"", *, raw=False):
    key_direction = "dir" if raw else "direction"
    key_payload = "body_hex" if raw else "payload_hex"
    value_direction = {"C2S": "C->S", "S2C": "S->C"}[direction] if raw else direction
    return {key_direction: value_direction, "opcode": opcode, key_payload: payload.hex()}


def populated23():
    # #867: flag/count, one 62-byte record prefix, common blob length 0,
    # then the six-byte post-loop suffix.  The test payload is raw little
    # endian, which the analyzer accepts alongside KR masked primitives.
    return bytes((1, 1)) + bytes(62) + bytes(4) + bytes(6)


class ProbeAnalyzerTests(unittest.TestCase):
    def test_raw_tcp_decoder_and_normalized_events_are_both_accepted(self):
        raw = json.dumps(row("S2C", 23, b"\0" * 6, raw=True)).encode() + b"\n"
        events = analyzer.parse_capture(raw)
        self.assertEqual(events[0].direction, "S2C")
        self.assertEqual(events[0].payload, b"\0" * 6)
        normalized = analyzer.parse_capture(json.dumps([row("S2C", 23, b"\0" * 6)]))
        self.assertEqual(events, normalized)

    def test_unlock_shop_and_mypage_flow(self):
        records = [
            row("S2C", 23, populated23()),
            row("S2C", 135, bytes((2 ^ 0x5A,)) + (16 ^ 0x96CA5395).to_bytes(4, "big")),
            row("C2S", 573), row("S2C", 297, b"\x01"), row("C2S", 38),
            row("C2S", 109), row("S2C", 20), row("C2S", 535),
            row("C2S", 201), row("C2S", 702), row("C2S", 548),
            row("C2S", 519), row("S2C", 235), row("S2C", 106),
            row("S2C", 291), row("S2C", 428), row("C2S", 566),
        ]
        report = analyzer.analyze_events(analyzer.parse_capture("\n".join(json.dumps(x) for x in records)))
        self.assertTrue(report["packet23"]["profile23_populated"])
        self.assertTrue(report["packet23"]["profile_plus_f8_unlocked"])
        self.assertTrue(report["balance135"]["valid"])
        self.assertEqual(report["balance135"]["frames"][0]["remain_lucci"], 16)
        self.assertTrue(report["shop_opened"])
        self.assertTrue(report["mypage_opened"])
        self.assertTrue(report["shop"]["intent_14"])
        self.assertFalse(report["fallback"]["tooltip_only_keepalive"])
        self.assertEqual(report["shop"]["observed"]["C2S"], [573, 38, 109, 535])

    def test_empty_profile_and_keepalive_are_not_unlocks(self):
        records = [row("S2C", 23, b"\0" * 6), row("C2S", 528),
                   row("C2S", 715), row("C2S", 15)]
        report = analyzer.analyze_events(analyzer.parse_capture("\n".join(json.dumps(x) for x in records)))
        self.assertTrue(report["packet23"]["profile23_empty"])
        self.assertFalse(report["packet23"]["profile23_populated"])
        self.assertFalse(report["shop_opened"])
        self.assertFalse(report["mypage_opened"])
        self.assertTrue(report["fallback"]["tooltip_only_keepalive"])
        self.assertEqual(report["fallback"]["observed"], [528, 715, 15])

    def test_malformed_packet23_is_reported_and_flow_warns(self):
        records = [row("S2C", 23, b"\x01\x01"), row("C2S", 573)]
        report = analyzer.analyze_events(analyzer.parse_capture(json.dumps(records)))
        self.assertEqual(report["packet23"]["frames"][0]["status"], "truncated")
        self.assertFalse(report["shop_opened"])
        self.assertTrue(report["warnings"])

    def test_cli_writes_json_report(self):
        records = [row("S2C", 23, populated23()), row("C2S", 573)]
        with TemporaryDirectory() as tmp:
            source = Path(tmp) / "tcp-decoded.jsonl"
            output = Path(tmp) / "report.json"
            source.write_text("\n".join(json.dumps(x) for x in records) + "\n", encoding="utf-8")
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                rc = analyzer.main(["--tcp-jsonl", str(source), "--json", "--out", str(output)])
            self.assertEqual(rc, 0)
            self.assertTrue(json.loads(stdout.getvalue())["shop_opened"])
            report = json.loads(output.read_text(encoding="utf-8"))
            self.assertTrue(report["shop_opened"])
            self.assertEqual({entry["issue"] for entry in report["evidence"]},
                             {"#857", "#867", "#876", "#880", "#885"})

    def test_invalid_direction_and_hex_fail_closed(self):
        with self.assertRaises(ValueError):
            analyzer.parse_capture(json.dumps({"direction": "udp", "opcode": 1, "payload_hex": ""}))
        with self.assertRaises(ValueError):
            analyzer.parse_capture(json.dumps({"dir": "S->C", "opcode": 1, "body_hex": "0"}))


if __name__ == "__main__":
    unittest.main()
