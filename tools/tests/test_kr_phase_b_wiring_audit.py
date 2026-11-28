"""Tests for the read-only Phase B wiring audit."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

from tools import kr_phase_b_wiring_audit as audit


class PhaseBWiringAuditTests(unittest.TestCase):
    def test_live_repository_audit_has_all_pillars_and_pending_gaps(self) -> None:
        report = audit.audit_repo()
        self.assertTrue(report["ok"])
        self.assertEqual(set(report["pillars"]), {"B1", "B2", "B3", "B4"})
        self.assertTrue(all(report["pillars"][key]["files"] for key in report["pillars"]))
        self.assertTrue(any(report["pillars"][key]["pending_opcodes"] for key in report["pillars"]))
        self.assertTrue(any(report["pillars"][key]["pending_capabilities"] for key in report["pillars"]))
        self.assertEqual(report["pcr_benefit_exclusion"]["profiles"], [])

    def test_json_output_is_deterministic_and_path_free(self) -> None:
        first = io.StringIO()
        second = io.StringIO()
        with contextlib.redirect_stdout(first):
            self.assertEqual(audit.main(["--json"]), 0)
        with contextlib.redirect_stdout(second):
            self.assertEqual(audit.main(["--json"]), 0)
        self.assertEqual(first.getvalue(), second.getvalue())
        self.assertNotIn("/home/admin/", first.getvalue())

    def test_pcr_room_benefit_profile_leak_fails(self) -> None:
        with self._fixture() as root:
            profile = root / "server/profiles/f6-events-disabled.json"
            data = json.loads(profile.read_text())
            data["systems"]["PCRoomBenefit"] = {"enabled": True}
            profile.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaises(audit.AuditError):
                audit.audit_repo(root)
            self.assertEqual(audit.main(["--check"], root=root), 1)

    def test_duplicate_evidence_key_fails_closed(self) -> None:
        with self._fixture() as root:
            path = root / "docs/evidence/content/f4-only.json"
            path.write_text('{"schema":"x","schema":"y","build":"KR00967"}', encoding="utf-8")
            with self.assertRaises(audit.AuditError):
                audit.audit_repo(root)

    @contextlib.contextmanager
    def _fixture(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "docs/evidence/content").mkdir(parents=True)
            (root / "server/profiles").mkdir(parents=True)
            (root / "rust/crates/kr-wire/src/kr00967").mkdir(parents=True)
            (root / "rust/crates/kr-service/src/room_modes").mkdir(parents=True)
            for pillar, globs in audit.PILLAR_GLOBS.items():
                prefix = {"B1": "f4", "B2": "f2", "B3": "f3", "B4": "f5"}[pillar]
                (root / "docs/evidence/content" / f"{prefix}-only.json").write_text(
                    json.dumps({"schema": f"fixture.{pillar}.v1", "build": "KR00967", "dispatch": {"opcode": 185}}),
                    encoding="utf-8",
                )
            profile = {"schema": "kre.f6-events-policy.v1", "default_enabled": False, "systems": {}}
            (root / "server/profiles/f6-events-disabled.json").write_text(json.dumps(profile), encoding="utf-8")
            for relatives in (*audit.WIRE.values(), *audit.SERVICE.values()):
                for relative in relatives:
                    path = root / relative
                    path.parent.mkdir(parents=True, exist_ok=True)
                    content = "const EXCLUDED_SYSTEM: &str = \"PCRoomBenefit\";"
                    if relative.endswith("f6_runtime.rs"):
                        content += " PCRoomBenefit remains excluded by F6EventPolicy."
                    path.write_text(content, encoding="utf-8")
            yield root


if __name__ == "__main__":
    unittest.main()
