import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("kr_f3_coop_probe_report.py")


class CoopProbeReportTests(unittest.TestCase):
    def make_probe(self, *, cleanup=True, gate_hold=False):
        root = Path(tempfile.mkdtemp())
        (root / "batch-summary.json").write_text(json.dumps({
            "batches": {"synthetic": {"runs": [{
                "run": "synthetic/MapA", "map": "MapA", "map_code": 501,
                "status": "failed" if gate_hold else "ok",
                **({"server_gate": "allow_coop_single_team_start pending"} if gate_hold else {}),
                "opcode_counts": {"C2S_104": 1, "S2C_121": 1, "C2S_99": 1, "S2C_153": 1,
                                  "S2C_203": 2, "S2C_204": 1, "S2C_205": 1,
                                  "S2C_306": 1, "C2S_132": 2, "C2S_180": 1},
            }]}}
        }), encoding="utf-8")
        run = root / "synthetic" / "MapA" / "service"
        run.mkdir(parents=True)
        (run.parent / "cleanup.json").write_text(json.dumps({"scratch_removed": cleanup}), encoding="utf-8")
        (run.parent / "capture-analyzed.json").write_text(json.dumps({
            "events": [
                {"direction": "C2S", "opcode": 104, "ts_ms": 1},
                {"direction": "S2C", "opcode": 121, "ts_ms": 2},
                {"direction": "C2S", "opcode": 99, "ts_ms": 3},
                {"direction": "S2C", "opcode": 153, "ts_ms": 4},
                {"direction": "S2C", "opcode": 203, "ts_ms": 5},
            ]}
        ), encoding="utf-8")
        (run / "rust-events.jsonl").write_text(json.dumps({"direction": "S2C", "opcode": 204}) + "\n", encoding="utf-8")
        return root

    def run_report(self, root, *extra):
        out_json, out_md = root / "report.json", root / "report.md"
        command = [sys.executable, str(SCRIPT), "--probe-dir", str(root),
                   "--out-json", str(out_json), "--out-md", str(out_md), *extra]
        return subprocess.run(command, text=True, capture_output=True), out_json, out_md

    def test_all_maps_ok_and_pve_opcodes(self):
        root = self.make_probe()
        result, out_json, out_md = self.run_report(root, "--check")
        self.assertEqual(result.returncode, 0, result.stderr)
        report = json.loads(out_json.read_text())
        item = report["maps"][0]
        self.assertEqual(item["outcome"], "started-ok")
        self.assertEqual(item["start_gate"]["observed"], [104, 121, 99, 153])
        self.assertEqual(item["pve_coop"]["opcode_counts"]["203"], 1)
        self.assertEqual(set(item["pve_coop"]["opcode_counts"]), {"132", "180", "203", "204", "205", "306"})
        self.assertTrue(report["summary"]["cleanup_all_scratch_removed"])
        self.assertNotIn("/home/admin/", out_json.read_text() + out_md.read_text())

    def test_missing_cleanup_fails_closed(self):
        root = self.make_probe()
        (root / "synthetic" / "MapA" / "cleanup.json").unlink()
        result, _, _ = self.run_report(root, "--check")
        self.assertEqual(result.returncode, 1)

    def test_false_cleanup_fails_closed(self):
        root = self.make_probe(cleanup=False)
        result, out_json, _ = self.run_report(root, "--check")
        self.assertEqual(result.returncode, 1)
        self.assertFalse(json.loads(out_json.read_text())["summary"]["cleanup_all_scratch_removed"])

    def test_server_gate_hold_diagnosis(self):
        root = self.make_probe(gate_hold=True)
        result, out_json, out_md = self.run_report(root)
        self.assertEqual(result.returncode, 0, result.stderr)
        item = json.loads(out_json.read_text())["maps"][0]
        self.assertEqual(item["outcome"], "failed")
        self.assertEqual(item["failure"]["stage"], "server-gate")
        self.assertIn("allow_coop_single_team_start", item["failure"]["reason"])
        self.assertIn("server-gate", out_md.read_text())


if __name__ == "__main__":
    unittest.main()
