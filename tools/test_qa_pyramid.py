#!/usr/bin/env python3
"""Fast unit tests for QA pyramid coverage audit, map preflight, and PVP-SMOKE-1V1."""

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.qa.pyramid import build_coverage_report, preflight_golden_maps
from tools.qa.pvp_smoke import evaluate_events


class QaPyramidTests(unittest.TestCase):
    def test_coverage_separates_pass_scoped_and_preserves_207(self):
        cov = build_coverage_report(None)
        self.assertEqual(cov["registered_ids"], 207)
        sc = cov["status_counts_strict"]
        self.assertEqual(sum(sc.values()), 207)
        self.assertGreaterEqual(len(cov["escaped_bug_ledger"]), 10)
        self.assertIn("data_or_packet_only", cov["oracle_counts"])

    def test_map_preflight_patrit14_and_xmas06(self):
        pf = preflight_golden_maps()
        self.assertTrue(pf["ok"], pf["errors"])
        pat = pf["maps"]["Patrit14"]["patrit14_blocks"]
        self.assertEqual((pat["total"], pat["pushable"], pat["immutable"]), (138, 26, 112))
        self.assertTrue(pat["matches_namu_138_26_112"])
        xmas = pf["maps"]["Xmas06"]
        self.assertTrue(xmas["gold_only_drops"])
        self.assertEqual(xmas["kr_golden_verdict"], "authentic_kr_gold_only_not_a_bug")
        self.assertTrue(xmas["pack_items_separated"])
        self.assertFalse(xmas["pack_items_field_present"])

    def test_pvp_smoke_catches_bomb_before_go_and_double_result(self):
        bad = [
            {"event": "native_tls_room_s2c", "opcode": 196, "ts_ms": 1000},
            {"event": "native_tls_room_request", "opcode": 118, "ts_ms": 2000},  # before GO (+3000ms)
            {"event": "native_tls_room_s2c", "opcode": 175, "ts_ms": 8000},
            {"event": "native_tls_room_s2c", "opcode": 175, "ts_ms": 8100},  # duplicate result!
            {"event": "native_tls_room_soft_guard_ignored", "opcode": 122, "ts_ms": 9000},
        ]
        res = evaluate_events(bad)
        self.assertFalse(res["pass_all_trace_checks"])
        self.assertFalse(res["checks"]["no_bomb_before_go"])
        self.assertFalse(res["checks"]["result_once_per_round"])
        self.assertFalse(res["checks"]["zero_soft_guards"])
        self.assertFalse(res["checks"]["round_2_started"])

    def test_pvp_smoke_passes_clean_full_lifecycle(self):
        good = [
            {"event": "native_tls_economy_lucci_135_sent", "stage": "lobby_enter"},
            {"event": "native_tls_lucci_rate_300_sent", "stage": "lobby_enter"},
            {"event": "native_tls_room_s2c", "opcode": 196, "ts_ms": 1000},
            {"event": "native_tls_room_request", "opcode": 118, "ts_ms": 4200},
            {"event": "native_tls_room_request", "opcode": 124, "ts_ms": 4800},
            {"event": "native_tls_room_s2c", "opcode": 170, "ts_ms": 6000},
            {"event": "native_tls_room_s2c", "opcode": 175, "ts_ms": 8000},
            {"event": "native_tls_room_s2c", "opcode": 180, "ts_ms": 9000},
            {"event": "native_tls_room_s2c", "opcode": 196, "ts_ms": 12000},
            {"event": "native_tls_room_s2c", "opcode": 175, "ts_ms": 18000},
            {"event": "native_tls_economy_lucci_135_sent", "stage": "lobby_enter"},
        ]
        res = evaluate_events(good)
        self.assertTrue(res["pass_all_trace_checks"], res["checks"])
        self.assertEqual(res["metrics"]["results_per_stream"], {"default": [1, 1]})

    def test_pvp_smoke_tracks_streams_and_missing_timestamps(self):
        events = [
            {"event": "native_tls_economy_lucci_135_sent", "stage": "lobby_enter"},
            {"event": "native_tls_lucci_rate_300_sent", "stage": "lobby_enter"},
            {"event": "native_tls_room_s2c", "opcode": 196, "stream_id": 4},
            {"event": "native_tls_room_s2c", "opcode": 196, "stream_id": 8},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_s2c", "opcode": 170, "stream_id": 4},
            {"event": "native_tls_room_s2c", "opcode": 175, "stream_id": 4},
            {"event": "native_tls_room_s2c", "opcode": 175, "stream_id": 8},
            {"event": "native_tls_room_s2c", "opcode": 180, "stream_id": 4},
        ]
        res = evaluate_events(events)
        self.assertFalse(res["timing_available"])
        self.assertIsNone(res["checks"]["no_bomb_before_go"])
        self.assertTrue(res["checks"]["result_once_per_round"])
        self.assertEqual(res["metrics"]["rounds_max_per_stream"], 1)


if __name__ == "__main__":
    unittest.main()
