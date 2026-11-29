"""Unit tests for the Phase B2 live Wine win-rule probe."""

from contextlib import redirect_stdout
import hashlib
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from tools import kr_b2_win_rule_probe as probe


WORKTREE = Path(__file__).resolve().parents[1]


def row(direction, opcode, payload=b"", *, raw=False):
    if raw:
        return {"dir": {"C2S": "C->S", "S2C": "S->C"}[direction],
                "opcode": opcode, "body_hex": payload.hex()}
    return {"direction": direction, "opcode": opcode, "payload_hex": payload.hex()}


def jsonl(records):
    return "".join(json.dumps(item) + "\n" for item in records)


def report_for(records):
    capture = probe.parse_capture(jsonl(records))
    return probe.analyze_events(capture.events, malformed=capture.malformed)


class B2WinRuleProbeTests(unittest.TestCase):
    def test_happy_path_f2_round_reaches_all_end_packets(self):
        records = [
            row("S2C", 241, raw=True), row("S2C", 106), row("S2C", 106),
            row("S2C", 121), row("C2S", 99, raw=True), row("S2C", 153),
            row("S2C", 212, bytes.fromhex("58 5a 5b")),  # subtype 2, slots 0 and 1
            row("C2S", 182, bytes.fromhex("5f 5a"), raw=True),  # kind 5, slot 0
            row("S2C", 175, bytes.fromhex("96ca5394 00")), row("S2C", 180), row("S2C", 241),
        ]
        report = report_for(records)
        stages = report["stage_progression"]
        self.assertEqual(stages["status"], "observed")
        self.assertEqual([step["opcode"] for step in stages["matched"]], [106, 121, 99, 153])
        self.assertEqual(stages["opcodes"]["S2C_106"]["count"], 2)
        self.assertEqual(report["in_round"]["status"], "observed")
        self.assertEqual(report["in_round"]["opcodes"]["S2C_212"]["selector_counts"], {2: 1})
        self.assertEqual(report["round_end"]["status"], "observed")
        self.assertEqual([step["line"] for step in report["round_end"]["matched"]], [9, 10, 11])
        self.assertEqual(report["round_end"]["opcodes"]["S2C_241"]["count"], 2)
        self.assertEqual(report["static_evaluators"]["status"], "design")
        self.assertIn("does not prove client acceptance", report["authority_note"])

    def test_aborted_mid_round_is_not_a_live_win_rule_proof(self):
        report = report_for([
            row("S2C", 241), row("S2C", 106), row("S2C", 121), row("C2S", 99), row("S2C", 153),
            row("S2C", 357, bytes.fromhex("53 5a")), row("S2C", 180), row("S2C", 241),
        ])
        self.assertEqual(report["stage_progression"]["status"], "observed")
        self.assertEqual(report["in_round"]["status"], "observed")
        self.assertEqual(report["round_end"]["status"], "not_observed")
        self.assertEqual(report["round_end"]["opcodes"]["S2C_175"]["status"], "not_observed")
        self.assertEqual(report["round_end"]["opcodes"]["S2C_180"]["status"], "observed")
        self.assertIn("not observed", report["warnings"][0])

    def test_wrong_directions_do_not_count(self):
        report = report_for([
            row("S2C", 106), row("S2C", 121), row("S2C", 99), row("S2C", 153),
            row("S2C", 229), row("C2S", 175), row("C2S", 180), row("C2S", 241),
        ])
        stages = report["stage_progression"]
        self.assertEqual(stages["status"], "not_observed")
        self.assertEqual(stages["remaining"], [99, 153])
        self.assertEqual(stages["opcodes"]["C2S_99"]["count"], 0)
        self.assertEqual(report["in_round"]["status"], "not_observed")
        self.assertEqual(report["round_end"]["opcodes"]["S2C_175"]["count"], 0)

    def test_end_progression_cannot_use_login_refresh_or_span_two_starts(self):
        for events, remaining in [
            ([241, 121, 175, 180], [241]),
            ([121, 175, 121, 180, 241], [180, 241]),
        ]:
            with self.subTest(events=events):
                end = report_for([row("S2C", opcode) for opcode in events])["round_end"]
                self.assertTrue(all(packet["status"] == "observed" for packet in end["opcodes"].values()))
                self.assertEqual(end["status"], "not_observed")
                self.assertEqual(end["remaining"], remaining)

    def test_direction_specific_selectors_and_body_shapes(self):
        rows = report_for([
            row("C2S", 182, bytes.fromhex("58 5a 5b 5a")),
            row("S2C", 182, bytes.fromhex("a569" * 5)),
            row("S2C", 182, bytes.fromhex("a569" * 5 + "5b")),
            row("S2C", 351, bytes.fromhex("a56d")),  # subtype 4 prefix only
            row("S2C", 351, b"\xa5"),
            row("S2C", 659, bytes.fromhex("96ca01e9")),  # command 21116 (unknown)
            row("S2C", 185, bytes.fromhex("59")),
        ])["in_round"]["opcodes"]
        self.assertEqual(rows["C2S_182"]["selector_counts"], {2: 1})
        self.assertEqual(rows["S2C_182"]["body_length_counts"], {10: 1, 11: 1})
        self.assertNotIn("selector_counts", rows["S2C_182"])
        self.assertEqual(rows["S2C_351"]["selector_counts"], {4: 1})
        self.assertEqual(rows["S2C_351"]["short_selector_count"], 1)
        self.assertEqual(rows["S2C_659"]["selector_counts"], {21116: 1})
        self.assertEqual(rows["S2C_185"]["selector_counts"], {3: 1})

    def test_malformed_records_are_skipped_and_reported(self):
        raw = "\n".join([
            "[]",
            json.dumps(row("S2C", 106)),
            json.dumps({"direction": "S2C", "opcode": 121, "payload_hex": "0"}),
            "not-json",
            json.dumps({"dir": "udp", "opcode": 99, "body_hex": ""}),
            json.dumps({"dir": "S->C", "opcode": True, "body_hex": ""}),
            json.dumps({"dir": "S->C", "opcode": 175, "body_hex": "bad!"}),
            json.dumps({"dir": "S->C", "opcode": 175, "body_hex": None}),
            json.dumps(row("S2C", 99, raw=True)),
        ]).encode() + b"\n\xff\n" + jsonl([row("S2C", 153)]).encode()
        capture = probe.parse_capture(raw)
        self.assertEqual([event.line for event in capture.events], [2, 9, 11])
        self.assertEqual(len(capture.malformed), 8)
        report = probe.analyze_events(capture.events, malformed=capture.malformed)
        self.assertEqual(report["malformed_records"]["count"], 8)
        self.assertEqual(report["round_end"]["opcodes"]["S2C_175"]["status"], "not_observed")
        self.assertIn("malformed capture records were skipped", report["warnings"])

    def test_both_jsonl_spellings_normalize_to_same_events(self):
        records = [("S2C", 175, b"abc"), ("C2S", 99, b"\x00\xff")]
        normalized = probe.parse_capture(jsonl([row(*item) for item in records]))
        raw = probe.parse_capture("\ufeff" + jsonl([row(*item, raw=True) for item in records]))
        self.assertEqual(normalized.events, raw.events)
        self.assertEqual(normalized.events[0].direction, "S2C")
        self.assertEqual(normalized.events[0].payload, b"abc")

    def test_missing_body_is_distinct_from_empty_body(self):
        report = report_for([{"direction": "S2C", "opcode": 180}, row("S2C", 180)])
        packet = report["round_end"]["opcodes"]["S2C_180"]
        self.assertEqual(packet["count"], 2)
        self.assertEqual(packet["missing_body_count"], 1)
        self.assertEqual(packet["body_length_counts"], {0: 1})

    def test_cli_json_and_out(self):
        with TemporaryDirectory(dir=WORKTREE) as tmp:
            source = Path(tmp) / "tcp-decoded.jsonl"
            output = Path(tmp) / "report.json"
            content = jsonl([row("S2C", 175)]).encode()
            source.write_bytes(content)
            stdout = io.StringIO()
            with redirect_stdout(stdout):
                rc = probe.main(["--tcp-jsonl", str(source), "--json", "--out", str(output)])
            self.assertEqual(rc, 0)
            rendered = output.read_text(encoding="utf-8")
            self.assertEqual(stdout.getvalue(), rendered)
            report = json.loads(rendered)
            self.assertEqual(report["schema"], probe.SCHEMA)
            self.assertEqual(report["capture_sha256"], hashlib.sha256(content).hexdigest())
            self.assertEqual(report["round_end"]["opcodes"]["S2C_175"]["status"], "observed")

            stdout = io.StringIO()
            with redirect_stdout(stdout):
                self.assertEqual(probe.main(["--tcp-jsonl", str(source), "--out", str(output)]), 0)
            self.assertEqual(stdout.getvalue(), "")


if __name__ == "__main__":
    unittest.main()
