"""Tests for the R6 live Wine readiness audit."""

from __future__ import annotations

from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import unittest
from unittest.mock import patch

if __package__:
    from . import kr_r6_live_readiness_audit as audit
else:
    import kr_r6_live_readiness_audit as audit


PRIVATE_PATH = "/".join(("", "home", "admin", "fixture"))


class R6ReadinessAuditTests(unittest.TestCase):
    def run_check(self):
        output, errors = StringIO(), StringIO()
        with redirect_stdout(output), redirect_stderr(errors):
            code = audit.main(["--check", "--json"])
        raw = output.getvalue()
        self.assertEqual(errors.getvalue(), "")
        self.assertNotIn(PRIVATE_PATH.rsplit("/", 1)[0] + "/", raw)
        return code, raw

    def assert_failure(self, message):
        code, raw = self.run_check()
        self.assertEqual(code, 1)
        report = json.loads(raw)
        self.assertIs(report["ok"], False)
        self.assertIn(message, report["error"])

    def test_live_repo_coverage_and_deterministic_json(self):
        code, raw = self.run_check()
        self.assertEqual(code, 0)
        self.assertEqual(self.run_check(), (code, raw))
        result = json.loads(raw)
        self.assertTrue(result["ok"])
        f2, f3 = (result["evidence"][key] for key in ("f2", "f3"))
        self.assertEqual(f2["verified_maps"], {
            "r5c-capong": ["CAPong01", "Coloring01"],
            "r5d-f2modes": ["CAhero01", "Clover01", "RescueET01", "SnowyFields01", "Zombie04"],
        })
        self.assertEqual(f2["run_count"], 13)
        self.assertEqual(len(f2["r5b_gate_maps"]), 5)
        self.assertEqual(f3["run_count"], 6)
        self.assertEqual(f3["coop_pve_maps"], ["MonSnowBear07", "PopcadeB01", "Zzolman01"])
        self.assertTrue(f3["b1_profile23"]["s2c_23_empty"])
        self.assertFalse(f3["b1_profile23"]["shop_opened"])
        targets = {row["id"]: row for row in result["next_live_wine_verification_targets"]}
        self.assertEqual(targets["f2-start-load-retry"]["maps"], ["SnowyFields07"])
        self.assertEqual(targets["f3-coop-start-load-retry"]["maps"], ["MonGolem01", "MonPen01"])
        flags = {row["field"]: row["default"] for row in result["opt_in_flags"]}
        self.assertIs(flags["emit_f4_profile_23"], False)
        self.assertIs(flags["allow_coop_single_team_start"], False)
        self.assertIsNone(flags["diagnostic_coop_room_mode"])

    def test_failed_or_missing_cleanup_on_success_and_failure_runs(self):
        f2 = audit._read_json(audit.ROOT, audit.F2)
        f3 = audit._read_json(audit.ROOT, audit.F3)
        cases = (
            f2["batches"]["r5c-capong"]["runs"][0],
            f2["batches"]["r5b-type107"]["runs"][0],
            f3["r5e_coop_pve"]["successful_maps"][0],
            f3["r5e_coop_pve"]["pre_room_failures"][0],
            f3["f4_b1_profile23_v1"],
        )
        with patch.object(audit, "_read_json", side_effect=[f2, f3] * (2 * len(cases))):
            for index, run in enumerate(cases):
                with self.subTest(run=index):
                    with patch.dict(run["cleanup"], scratch_removed=1):
                        self.assert_failure("scratch_removed must be true")
                    with patch.dict(run["cleanup"]):
                        del run["cleanup"]["scratch_removed"]
                        self.assert_failure("missing keys: scratch_removed")

    def test_opt_in_drift_fails_closed(self):
        account, room, room_io = audit.SERVICE_FILES
        cases = (
            (room_io, "    pub allow_coop_single_team_start: bool,\n", "", "missing opt-in flag"),
            (room_io, "    pub(crate) diagnostic_coop_room_mode: Option<u8>,\n", "",
             "missing opt-in flag"),
            (account, "#[serde(default)]\n    #[cfg(not(test))]\n    pub emit_f4_profile_23",
             '#[serde(default = "enabled")]\n    #[cfg(not(test))]\n    pub emit_f4_profile_23',
             "emit_f4_profile_23 must use plain"),
            (room, "allow_coop_single_team_start: false,", "allow_coop_single_team_start: true,",
             "room default for allow_coop_single_team_start is not false"),
        )
        read = Path.read_text
        for locator, before, after, error in cases:
            def fixture(path, *args, **kwargs):
                original = read(path, *args, **kwargs)
                if path == audit.ROOT / locator:
                    self.assertIn(before, original)
                    return original.replace(before, after, 1)
                return original

            with self.subTest(locator=locator), patch.object(Path, "read_text", fixture):
                self.assert_failure(error)

    def test_untrusted_map_path_fails_without_echoing_it(self):
        f2 = audit._read_json(audit.ROOT, audit.F2)
        f3 = audit._read_json(audit.ROOT, audit.F3)
        f2["batches"]["r5c-capong"]["runs"][0]["map"] = PRIVATE_PATH
        with patch.object(audit, "_read_json", side_effect=[f2, f3]):
            self.assert_failure("map must be a map identifier")


if __name__ == "__main__":
    unittest.main()
