"""Offline checks for coverage, negative controls and recovery; no Wine imports."""

import json
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

from PIL import Image

from qa.cases import registry
from qa.model import (
    WRITES,
    audit,
    audit_host_drop,
    browse_pairs,
    check_bomb_hold,
    check_golem_room,
    check_purchase,
    check_rewards,
    check_separate_traps,
    monkey,
    pairs,
    pairwise,
    setup_window,
    snow_strikes,
    walk,
)
from qa.report import Report


class RunnerTests(unittest.TestCase):
    def test_registry_inventory_denominator_and_priority_partition(self):
        from qa.cases import registry
        rows = registry()
        self.assertEqual(len(rows), 207)
        self.assertEqual(sum(c.priority == "P0" for c in rows), 103)
        self.assertEqual(sum(c.priority == "P1" for c in rows), 93)
        self.assertEqual(sum(c.priority == "P2" for c in rows), 11)
        self.assertEqual(len({c.id for c in rows}), len(rows))
        self.assertEqual(sum(bool(c.recipe) for c in rows), 196)

    def test_inventory_current_verdict_override_preserves_raw_statuses(self):
        from qa.inventory import inventory

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            run = root / "raw-pass"
            run.mkdir()
            (run / "qa_report.json").write_text(json.dumps({
                "identity": {"inputs": {"server": "s", "client": "c", "db": "d"}},
                "cases": {"GE-BUG-005": {"status": "PASS"}},
            }))
            out = inventory(root, overrides=[{
                "id": "GE-BUG-005", "status": "NOT TESTED", "reason": "incomplete"
            }])
            row = next(r for r in out["rows"] if r["id"] == "GE-BUG-005")
            self.assertEqual(row["history"], "NOT TESTED")
            self.assertEqual(row["statuses"], ["PASS"])
            self.assertEqual(row["override"]["reason"], "incomplete")

    def test_inventory_rejects_duplicate_registry_ids(self):
        from types import SimpleNamespace
        from qa.inventory import _registered_cases

        with patch("qa.inventory.registry", return_value=[
            SimpleNamespace(id="DUP"), SimpleNamespace(id="DUP")
        ]):
            with self.assertRaisesRegex(AssertionError, "duplicate registered QA ID"):
                _registered_cases()

    def test_inventory_verdict_summary_enforces_registered_id_invariant(self):
        from qa.inventory import STATES, _summary

        rows = [
            {"id": "A", "priority": "P0", "recipe": True, "history": "PASS"},
            {"id": "B", "priority": "P1", "recipe": False, "history": "BLOCKED"},
            {"id": "C", "priority": "P2", "recipe": False, "history": "NOT TESTED"},
        ]
        result = _summary(rows)
        self.assertEqual(result["total"]["registered"], 3)
        self.assertEqual(result["total"]["tested"], 1)
        self.assertEqual(sum(result["total"][state] for state in STATES), 3)
        self.assertEqual(result["levels"]["P1"]["BLOCKED"], 1)

    def test_inventory_candidate_filter_rejects_other_hash_and_external_pass(self):
        from qa.inventory import inventory

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            def report(name, server, status):
                run = root / name
                run.mkdir()
                (run / "qa_report.json").write_text(json.dumps({
                    "identity": {"inputs": {"server": server, "client": "client-a", "db": "db-a"}},
                    "fixture": "fixture-a",
                    "cases": {"PVP-FOUR": {"status": status}},
                }))
            report("old", "server-old", "PASS")
            report("current", "server-current", "BLOCKED")

            out = inventory(root, [{"id": "PVP-FOUR", "status": "PASS"}],
                            {"server": "server-current", "client": "client-a", "db": "db-a", "fixture": "fixture-a"})
            row = next(r for r in out["rows"] if r["id"] == "PVP-FOUR")
            self.assertEqual(out["reports"], 2)
            self.assertEqual(out["candidate_reports"], 1)
            self.assertEqual(row["history"], "BLOCKED")
            self.assertEqual(row["statuses"], ["BLOCKED"])
            self.assertEqual(out["metrics"]["first_tested"], 0)

    def test_inventory_candidate_filter_reads_runner_fixture_identity(self):
        from qa.inventory import inventory

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            run = root / "current"
            run.mkdir()
            (run / "qa_report.json").write_text(json.dumps({
                "identity": {"inputs": {"server": "s", "player": "c", "db": "d"},
                             "fixture": "f"},
                "cases": {"PVP-FOUR": {"status": "PASS"}},
            }))
            out = inventory(root, candidate={"server": "s", "client": "c", "db": "d", "fixture": "f"})
            self.assertEqual(out["candidate_reports"], 1)
            self.assertEqual(next(r for r in out["rows"] if r["id"] == "PVP-FOUR")["history"], "PASS")

    def test_inventory_candidate_uses_latest_attempt_for_current_verdict(self):
        from qa.inventory import inventory

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            for name, status, mtime in (("old", "FAIL", 1), ("new", "BLOCKED", 2)):
                run = root / name
                run.mkdir()
                report = run / "qa_report.json"
                report.write_text(json.dumps({
                    "identity": {"inputs": {"server": "s", "client": "c", "db": "d"},
                                 "fixture": "f"},
                    "cases": {"PVP-FOUR": {"status": status}},
                }))
                import os
                os.utime(report, (mtime, mtime))
            out = inventory(root, candidate={"server": "s", "client": "c", "db": "d", "fixture": "f"})
            row = next(r for r in out["rows"] if r["id"] == "PVP-FOUR")
            self.assertEqual(row["statuses"], ["BLOCKED", "FAIL"])
            self.assertEqual(row["history"], "BLOCKED")

    def test_inventory_audit_collapses_retries_and_preserves_next_action(self):
        from qa.inventory import audit_rows

        rows = [{
            "id": "PVP-FOUR", "priority": "P0", "recipe": True,
            "history": "FAIL", "statuses": ["NOT TESTED", "FAIL", "FAIL"],
            "runs": 3,
        }, {
            "id": "WINDOW-SCALE", "priority": "P1", "recipe": False,
            "history": "NOT TESTED", "statuses": [], "runs": 0,
        }]
        audit = audit_rows(rows)
        self.assertEqual([row["id"] for row in audit], ["PVP-FOUR", "WINDOW-SCALE"])
        self.assertEqual(audit[0]["statuses"], ["FAIL", "NOT TESTED"])
        self.assertEqual(audit[0]["disposition"], "attempted-fail")
        self.assertIn("triage", audit[0]["next"])
        self.assertEqual(audit[1]["disposition"], "unseen")
        self.assertIn("recipe", audit[1]["next"])

    def test_inventory_metrics_count_ids_once(self):
        from qa.inventory import _metrics

        rows = [
            {"id": "A", "history": "PASS", "first_tested_run": "r1"},
            {"id": "B", "history": "FAIL", "first_tested_run": "r2"},
            {"id": "C", "history": "NOT TESTED", "first_tested_run": None},
        ]
        metrics = _metrics(rows)
        self.assertEqual(metrics["first_tested"], 2)
        self.assertEqual(metrics["pass_ids_count"], 1)
        self.assertEqual(metrics["open_ids"], ["B", "C"])

    def test_preflight_catches_missing_ui_anchor_before_wine(self):
        from types import SimpleNamespace
        from qa.preflight import required_reference_keys, validate_references

        case = SimpleNamespace(recipe="pvp", steps="create join ready play result return_room leave")
        self.assertEqual(set(required_reference_keys([case])),
                         {"login", "lobby", "choose", "find", "room", "ready", "match", "result"})
        with tempfile.TemporaryDirectory() as d:
            refs = Path(d) / "refs.json"
            refs.write_text(json.dumps({"login": [str(refs), []]}))
            missing = validate_references(refs, [case])
            self.assertEqual({row["key"] for row in missing},
                             {"lobby", "choose", "find", "room", "ready", "match", "result"})

    def test_preflight_catches_unshare_before_wine(self):
        from qa.preflight import validate_runtime_environment

        with patch("qa.preflight.shutil.which", return_value=None):
            self.assertEqual(validate_runtime_environment(),
                             [{"key": "unshare", "reason": "command not found"}])

        class Probe:
            returncode = 1
            stderr = "unshare: unshare failed: Operation not permitted\n"

        with patch("qa.preflight.shutil.which", return_value="/usr/bin/unshare"), \
             patch("qa.preflight.subprocess.run", return_value=Probe()):
            missing = validate_runtime_environment()
        self.assertEqual(missing[0]["key"], "unshare")
        self.assertIn("Operation not permitted", missing[0]["reason"])

    def test_pve_hero_static_gate_keeps_missing_semantics_explicit(self):
        from qa.pve_hero import build_from_paths, build_readiness

        census = {"build": "KR00967", "maps": [{
            "name": "CAhero01", "family": "CAhero", "category": "rpg",
            "parse": "exact", "scripted": True,
            "script_tags": ["mapscript", "mapscriptoption"],
            "width": 15, "height": 13, "spawns": 8,
            "drops": [["Item/ItemBomb", 1000]],
        }]}
        catalog = {"families": [{"family": "CAhero", "maps": {"exact": ["CAhero01"]}}]}
        matrix = {"maps": [{"name": "CAhero01", "parse": "exact", "has_script": "yes"}]}
        probe = {"runs": [{"map": "CAhero01", "map_code": 94, "status": "ok",
                            "run": "r5d-f2modes/CAhero01"}]}
        plan = {"experiments": [{
            "map": "CAhero01", "authority_status": "unknown",
            "wire_status": "pending_wine_capture",
            "question_refs": ["stage_clear"],
            "acceptance": {"blocked": "missing oracle", "observable": "result marker",
                           "pass": "receipt", "fail": "mismatch"},
        }]}
        report = build_readiness(census, catalog, matrix, probe, plan)
        self.assertEqual(report["static_fixture_status"], "PASS")
        self.assertFalse(report["runtime_ready"])
        self.assertEqual(report["missing_oracle"], [
            "objective", "target_set", "completion_trigger", "settlement_and_relogin"
        ])
        self.assertEqual(report["runtime_blockers"], [
            "authority_status_not_confirmed", "wire_status_not_captured",
            "oracle_objective_not_confirmed", "oracle_target_set_not_confirmed",
            "oracle_completion_trigger_not_confirmed",
            "oracle_settlement_and_relogin_not_confirmed",
        ])
        self.assertEqual(report["acceptance"]["question_refs"], ["stage_clear"])
        root = Path(__file__).resolve().parents[1]
        pinned = build_from_paths(
            root / "docs/content/census.json",
            root / "docs/evidence/content/f3-pve-catalog.json",
            root / "docs/evidence/content/f3-script-authority-matrix.json",
            root / "docs/evidence/item-families/f2-wine-probe-r5.json",
            root / "docs/evidence/content/f3-wine-probe-plan.json",
        )
        self.assertEqual(pinned["static_fixture"]["map_code"], 94)
        self.assertEqual(pinned["missing_oracle"], report["missing_oracle"])
        self.assertEqual(pinned["runtime_blockers"], [
            "authority_status_not_confirmed", "wire_status_not_captured",
            "oracle_objective_not_confirmed", "oracle_target_set_not_confirmed",
            "oracle_completion_trigger_not_confirmed",
            "oracle_settlement_and_relogin_not_confirmed",
        ])

    def test_pve_hero_runtime_oracle_requires_evidence_for_every_semantic_field(self):
        from qa.pve_hero import REQUIRED_ORACLE, runtime_oracle_blockers

        base = {
            "authority_status": "confirmed", "wire_status": "captured",
            "oracle": {
                field: {"status": "confirmed", "source": "kr_runtime",
                        "evidence": ["run/receipt.json"]}
                for field in REQUIRED_ORACLE
            },
        }
        self.assertEqual(runtime_oracle_blockers(base), [])
        for field in REQUIRED_ORACLE:
            broken = json.loads(json.dumps(base))
            broken["oracle"][field]["evidence"] = []
            self.assertEqual(runtime_oracle_blockers(broken),
                             [f"oracle_{field}_evidence_missing"])
        broken = json.loads(json.dumps(base))
        broken["oracle"]["target_set"]["source"] = "analyst_inference"
        self.assertEqual(runtime_oracle_blockers(broken),
                         ["oracle_target_set_source_invalid"])

    def test_pve_hero_fixture_gate_pairs_map_and_rules_sidecar(self):
        from qa.pve_hero import validate_packaged_fixture

        map_payload = {
            "name": "CAhero01", "map_code": 94, "width": 15, "height": 13,
            "scripted": True,
            "spawns": [[0, 0], [14, 0], [1, 0], [13, 0],
                       [0, 12], [1, 12], [13, 12], [14, 12]],
            "cells": [[0, -1, -1]] * 195,
            "placements": [], "payload_sha256": "a" * 64,
        }
        rules_payload = {"terrain": {
            "width": 15, "height": 13, "kinds": [0] * 195,
            "map_sha256": "a" * 64,
        }}
        report = validate_packaged_fixture(map_payload, rules_payload)
        self.assertEqual(report["status"], "PASS")
        self.assertEqual(report["cells"], 195)
        self.assertEqual(report["spawns"], 8)
        for key, value in (("map_code", 95), ("scripted", False)):
            broken = dict(map_payload, **{key: value})
            with self.assertRaisesRegex(ValueError, "packaged fixture mismatch"):
                validate_packaged_fixture(broken, rules_payload)
        broken_rules = {"terrain": dict(rules_payload["terrain"], map_sha256="b" * 64)}
        with self.assertRaisesRegex(ValueError, "rules map hash mismatch"):
            validate_packaged_fixture(map_payload, broken_rules)

    def test_bond_fixture_readiness_keeps_missing_semantics_explicit(self):
        from qa.item_oracle import validate_bond_fixture

        metadata = {
            "schema": "lanboom-qa-item-fixture-v3", "case": "bond",
            "qa_only": True, "source_server_or_client_modified": False,
            "placement": {"name": "Item/ItemBond", "probability": 100, "x": 1, "y": 11},
            "fixed_floor": [11, 1, 224],
            "hidden_floor": [[11, 3, 69], [11, 4, 69]],
            **{key: "a" * 64 for key in (
                "source_forest_sha256", "candidate_forest_sha256",
                "candidate_rules_sha256", "pack_manifest_sha256",
                "package_manifest_sha256", "archive_sha256")},
        }
        fixture = {
            "server": "local/runs/qa1228-item-forest07-fixtures-r6/"
                      "BoomServer-Linux-bond-qa-only-r6.tar.gz",
            "semantic_oracle": {
                "map": "Forest07", "bond_trap_host_route": [["Space", 0.16]]
            },
        }
        report = validate_bond_fixture(fixture, metadata)
        self.assertEqual(report["fixture_status"], "PASS")
        self.assertFalse(report["runtime_ready"])
        self.assertEqual(report["missing_oracle"], [
            "trigger_and_capture", "effect_and_bomb_interaction",
            "expiry_and_charge_consumption", "peer_visible_effect",
            "round_reset_and_relogin",
        ])
        with self.assertRaisesRegex(ValueError, "fixed floor mismatch"):
            validate_bond_fixture(fixture, dict(metadata, fixed_floor=[11, 1, 225]))

    def test_bond_trap_probe_pins_fixture_placement_kind(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('def item_bond_trap', 1)[1].split('def item_vehicle', 1)[0]
        self.assertIn('expected_place_kind = int(oracle.get("placement_kind", 224))', branch)
        self.assertIn('item_kind") == expected_place_kind', branch)
        self.assertIn('"placement_kind": expected_place_kind', branch)

    def test_item_start_allows_pinned_forest12_and_forest24_maps(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('def _item_start', 1)[1].split('def _item_pickup', 1)[0]
        self.assertIn('expected_map in {"Forest12", "Forest24"}', branch)
        self.assertIn('host.map(expected_map, map_index=map_index)', branch)
        self.assertIn('host.xdo("key", "Escape")', branch)
        self.assertIn('guest.xdo("key", "Escape")', branch)
        self.assertIn('host.click(400, 300)', branch)
        self.assertIn('item_warmup_match', branch)

    def test_coloring_readiness_pins_golden_and_both_map_variants(self):
        from qa.f2_coloring import build_readiness

        catalog = {"maps": {
            name: {**values, "geometry": "PASS"}
            for name, values in {
                "Coloring01": {"code": 213, "width": 15, "height": 13, "spawns": 4},
                "Fm_Coloring03": {"code": 301, "width": 15, "height": 13, "spawns": 4},
            }.items()
        }}
        golden = {"modes": [{
            "id": "GE-MODE-036", "room_mode_id": 36,
            "component": "CColoringComponent (0x637910, game_type=149)",
            "status": "CONFIRMED", "respawn": True,
            "codex_test": "Coloring01 & Fm_Coloring03: nổ bóng phải hồi sinh",
            "pass_fail": "FAIL nếu Fm_Coloring03 rơi về PvP thường",
            "win_condition": "Hết giờ đội tô nhiều ô màu hơn thắng",
            "lanboom_divergence": "obstacle and score FAIL",
        }]}
        report = build_readiness(catalog, golden)
        self.assertEqual(report["static_fixture_status"], "PASS")
        self.assertFalse(report["runtime_ready"])
        self.assertEqual(report["maps"]["Fm_Coloring03"]["code"], 301)
        self.assertIn("respawn_after_bomb", report["missing_oracle"])
        with self.assertRaisesRegex(FileNotFoundError, "Fm_Coloring03"):
            build_readiness({"maps": {"Coloring01": catalog["maps"]["Coloring01"]}}, golden)

    def test_sensor_fixture_readiness_keeps_duration_and_peer_unknown(self):
        from qa.item_oracle import validate_sensor_fixture

        metadata = {
            "schema": "lanboom-qa-item-fixture-v3", "case": "sensor",
            "qa_only": True, "source_server_or_client_modified": False,
            "placement": {"name": "Item/ItemSensor", "probability": 100, "x": 1, "y": 11},
            "fixed_floor": [11, 1, 152],
            "hidden_floor": [[11, 3, 69], [11, 4, 69]],
            **{key: "b" * 64 for key in (
                "source_forest_sha256", "candidate_forest_sha256",
                "candidate_rules_sha256", "pack_manifest_sha256",
                "package_manifest_sha256", "archive_sha256")},
        }
        fixture = {"server": "local/runs/qa1228-item-forest07-fixtures-r5/"
                             "BoomServer-Linux-sensor-qa-only-r5.tar.gz"}
        report = validate_sensor_fixture(fixture, metadata)
        self.assertEqual(report["fixture_status"], "PASS")
        self.assertFalse(report["runtime_ready"])
        self.assertEqual(report["missing_oracle"], [
            "activation_effect", "duration_and_expiry", "charge_consumption",
            "peer_visible_effect", "round_reset_and_relogin",
        ])
        with self.assertRaisesRegex(ValueError, "fixed floor mismatch"):
            validate_sensor_fixture(fixture, dict(metadata, fixed_floor=[11, 1, 146]))

    def test_f2_mode_readiness_pins_representatives_without_runtime_pass(self):
        from qa.f2_modes import build_readiness

        census = {"build": "KR00967", "maps": [
            {"name": "Baseball03", "family": "Baseball", "parse": "exact",
             "width": 15, "height": 13, "spawns": 8, "scripted": True},
            {"name": "Kart02", "family": "Kart", "parse": "exact",
             "width": 15, "height": 13, "spawns": 4, "scripted": False},
            {"name": "Rabbit01", "family": "Rabbit", "parse": "exact",
             "width": 15, "height": 13, "spawns": 8, "scripted": True},
            {"name": "Hamster01", "family": "Hamster", "parse": "exact",
             "width": 15, "height": 13, "spawns": 8, "scripted": True},
            {"name": "Wriggle01", "family": "Wriggle", "parse": "exact",
             "width": 15, "height": 13, "spawns": 4, "scripted": True},
        ]}
        catalog = {"families": [
            {"family": family, "maps": [{"name": name} for name in names]}
            for family, names in {
                "Baseball": ["Baseball03"], "Kart": ["Kart02"],
                "Rabbit": ["Rabbit01"], "Hamster": ["Hamster01"],
                "Wriggle": ["Wriggle01"],
            }.items()
        ]}
        report = build_readiness(census, catalog, {"status": "static_complete_runtime_pending"},
                                 {"status": "static_complete_runtime_pending"})
        self.assertEqual(report["cases"]["GE-BUG-004"]["static_catalog_status"], "PASS")
        self.assertEqual(report["cases"]["GE-BUG-004"]["representatives"][0]["map_code"], 21)
        self.assertFalse(report["cases"]["GE-BUG-004"]["runtime_ready"])
        self.assertIn("current_qa_fixture_not_pinned",
                      report["cases"]["GE-BUG-006"]["runtime_blockers"])

        package_catalog = {"maps": {
            "Baseball03": {"geometry": "PASS", "width": 15, "height": 13, "spawns": 8},
        }}
        package_report = build_readiness(
            census, catalog, {"status": "static_complete_runtime_pending"},
            {"status": "static_complete_runtime_pending"},
            package_catalog=package_catalog,
        )
        self.assertTrue(package_report["cases"]["GE-BUG-004"]["representatives"][0]
                        ["current_package_present"])
        self.assertFalse(package_report["cases"]["GE-BUG-004"]["representatives"][1]
                         ["current_package_present"])
        self.assertIn("Kart02:current_package_missing",
                      package_report["cases"]["GE-BUG-004"]["static_errors"])
        self.assertIn("authoritative_objective_or_settlement_oracle_missing",
                      package_report["cases"]["GE-BUG-004"]["runtime_blockers"])

        complete_package = {"maps": {
            name: {"geometry": "PASS", "width": 15, "height": 13, "spawns": spawns}
            for name, spawns in (("Baseball03", 8), ("Kart02", 4),
                                 ("Rabbit01", 8), ("Hamster01", 8), ("Wriggle01", 4))
        }}
        complete_report = build_readiness(
            census, catalog, {"status": "static_complete_runtime_pending"},
            {"status": "static_complete_runtime_pending"},
            package_catalog=complete_package,
        )
        self.assertIn("bounded_interaction_fixture_not_pinned",
                      complete_report["cases"]["GE-BUG-004"]["runtime_blockers"])
        self.assertNotIn("current_qa_fixture_not_pinned",
                         complete_report["cases"]["GE-BUG-004"]["runtime_blockers"])

    def test_room_list_detection_distinguishes_lobby_shell(self):
        from qa.actions import room_list_visible

        from PIL import Image

        shell = Image.new("RGB", (800, 600), (0, 62, 166))
        room = shell.copy()
        for x in range(220, 350):
            for y in range(65, 110):
                room.putpixel((x, y), (54, 202, 253))
        self.assertFalse(room_list_visible(shell))
        self.assertTrue(room_list_visible(room))

    def test_create_uses_shared_room_button_coordinate(self):
        source = (Path(__file__).resolve().parent / "qa" / "actions.py").read_text()
        branch = source.split("def create(", 1)[1].split("def hold(", 1)[0]
        self.assertIn("self.hover(288, 68)", branch)
        self.assertIn("self.click(288, 80)", branch)
        self.assertIn("self.click(288, 89)", branch)
        self.assertIn("compact create", branch)

    def test_f2_objective_probe_cannot_pass_from_map_entry_only(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split("def f2_mode_probe(", 1)[1].split("    def item_potion(", 1)[0]
        self.assertIn('objective_event_ok', branch)
        self.assertIn('map/lifecycle evidence is insufficient', branch)
        self.assertIn('expect_objective_c2s_opcodes', branch)
        self.assertIn('expect_objective_s2c_opcodes', branch)
        self.assertIn('objective_candidates', branch)
        self.assertIn('objective_c2s_opcodes', branch)
        self.assertIn('objective_s2c_opcodes', branch)

    def test_f2_objective_probe_does_not_treat_bomb_tick_as_objective(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split("def f2_mode_probe(", 1)[1].split("    def item_potion(", 1)[0]
        self.assertIn('expected_objective_c2s', branch)
        self.assertIn('expected_objective_s2c', branch)
        self.assertIn('e.get("opcode") in expected_objective_c2s', branch)
        self.assertIn('e.get("opcode") in expected_objective_s2c', branch)

    def test_f2_probe_can_pin_an_ordered_map_choice_before_objective(self):
        wine = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        probe = wine.split("def f2_mode_probe(", 1)[1].split("    def item_potion(", 1)[0]
        self.assertIn('map_index = spec.get("map_index")', probe)
        self.assertIn('host.map(name, map_index=int(map_index))', probe)
        actions = (Path(__file__).resolve().parent / "qa" / "actions.py").read_text()
        picker = actions.split("def map(", 1)[1].split("def join(", 1)[0]
        self.assertIn('map_index is not None', picker)
        self.assertIn('208 + 16 * map_index', picker)
        self.assertIn('map_index must be an integer between 0 and 31', picker)

    def test_f2_probe_uses_last_map_event_after_explicit_picker_selection(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split("def f2_mode_probe(", 1)[1].split("    def item_potion(", 1)[0]
        self.assertIn('for event in reversed(self.events()[opened:])', branch)
        self.assertIn('F2 fixture produced no map selection', branch)

    def test_map_index_waits_for_selection_after_picker_marker(self):
        source = (Path(__file__).resolve().parent / "qa" / "actions.py").read_text()
        branch = source.split("if map_index is not None:", 1)[1].split("if name in FOREST_ROWS:", 1)[0]
        self.assertIn('selection_mark = self.batch.mark(self.name, "map-index-select")', branch)
        self.assertIn('self.batch.events()[selection_mark:]', branch)
        self.assertIn('no map selection event for', branch)

    def test_kart_active_item_fixture_pins_its_own_routes(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('elif setup_mode == "vehicle_mount":', 1)[1].split(
            'else:\n                pickup_mark = self._item_pickup', 1
        )[0]
        self.assertIn('vehicle_route = spec.get("vehicle_route")', branch)
        self.assertIn('item_route = spec.get("item_route")', branch)
        self.assertIn('route=vehicle_route', branch)
        self.assertIn('item_route if item_route is not None', branch)

    def test_kart_dedicated_arm_route_does_not_require_floor_pickup(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('elif setup_mode == "vehicle_mount_use":', 1)[1].split(
            'else:\n                pickup_mark = self._item_pickup', 1
        )[0]
        self.assertIn('dedicated-arm', branch)
        self.assertNotIn('self._item_pickup(\n                    guest,\n                    name', branch)
        self.assertIn('vehicle pickup as setup', branch)

    def test_kart_dedicated_arm_route_requires_vehicle_setup_and_use_packets(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('elif setup_mode == "vehicle_mount_use":', 1)[1].split(
            'else:\n                pickup_mark = self._item_pickup', 1
        )[0]
        self.assertLess(branch.index('pickup_mark = self.mark'), branch.index('self._item_pickup'))
        self.assertIn('checks["dedicated_arm_setup_ok"] = bool(pickup_124)', source)
        self.assertIn('dedicated-arm emitted {matched_uses}/{charges}', source)

    def test_kart_dedicated_arm_readiness_requires_acquisition_and_semantic_oracles(self):
        from qa.item_oracle import active_item_runtime_readiness

        spec = {
            "name": "nitro",
            "wire_kind": 153,
            "setup_mode": "vehicle_mount_use",
        }
        report = active_item_runtime_readiness(spec)
        self.assertFalse(report["runtime_ready"])
        self.assertEqual(report["use_slot"], "0x3C")
        self.assertEqual(
            report["missing_oracle"],
            [
                "acquisition",
                "activation_input",
                "effect",
                "charge_consumption",
                "peer_view",
                "round_reset",
            ],
        )
        spec["runtime_oracle"] = {
            field: {"status": "confirmed"}
            for field in (
                "acquisition",
                "activation_input",
                "effect",
                "charge_consumption",
                "peer_view",
                "round_reset",
            )
        }
        self.assertTrue(active_item_runtime_readiness(spec)["runtime_ready"])

    def test_active_item_candidate_maps_are_static_leads_not_runtime_ready(self):
        from qa.item_oracle import active_item_candidate_maps

        report = active_item_candidate_maps()
        self.assertEqual(report["schema"], "qa.active-item-candidates.v1")
        self.assertEqual(
            [row["map"] for row in report["candidates"]],
            ["Kart02", "Kart05", "Kart06", "Kart07", "Kart14", "Kart15", "Kart16"],
        )
        kart02 = report["candidates"][0]
        self.assertEqual(kart02["fixture_lead"], "floor_placement")
        self.assertEqual(kart02["placement_items"], ["Item/Nitro", "Item/Nitro", "Item/Nitro"])
        kart05 = report["candidates"][1]
        self.assertEqual(kart05["fixture_lead"], "weighted_drop")
        self.assertFalse(kart05["runtime_ready"])
        self.assertEqual(
            kart05["missing_oracle"],
            ["acquisition", "activation_input", "effect", "charge_consumption",
             "peer_view", "round_reset"],
        )

    def test_kart_dedicated_arm_runner_stops_before_clients_without_oracle(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        self.assertIn("active_item_runtime_readiness(active_spec)", source)
        self.assertIn('save(dest / "active-item-readiness.json", readiness)', source)
        self.assertIn('return "BLOCKED", f"{readiness[\'name\']} dedicated-arm fixture missing confirmed oracle:', source)

    def test_kart_active_item_fixture_rejects_nitro_fuel_mismatch(self):
        from qa.item_oracle import validate_active_item_fixture

        fixture = {"active_item": {"name": "nitro", "wire_kind": 153}}
        payload = {
            "name": "Kart02",
            "placements": [{"name": "Item/Nitro", "x": 1, "y": 8}],
        }
        rules = {"floor": {"fixed": [[8, 1, 153]]}}
        report = validate_active_item_fixture(fixture, payload, rules)
        self.assertEqual(report["status"], "PASS")
        self.assertEqual(report["expected_floor"], [8, 1, 153])
        with self.assertRaisesRegex(ValueError, "coordinate order mismatch"):
            validate_active_item_fixture(
                fixture,
                payload,
                {"floor": {"fixed": [[1, 8, 153]]}},
            )
        with self.assertRaisesRegex(ValueError, "missing Item/Nitro"):
            validate_active_item_fixture(
                fixture,
                {**payload, "placements": [{"name": "Item/Fuel", "x": 1, "y": 8}]},
                rules,
            )

    def test_captain_start_recipe_uses_host_team_and_host_start(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split('elif case.recipe == "captain-start":', 1)[1].split(
            'elif case.recipe == "role-contact":', 1
        )[0]
        self.assertLess(branch.index("a.team()"), branch.index("b.ready(a, coop=True)"))
        self.assertLess(branch.index("b.ready(a, coop=True)"), branch.index("a.start_match(b"))
        self.assertNotIn("a.ready(b, coop=True)", branch)
        self.assertNotIn("b.start_match(a", branch)

    def test_pve_result_samples_both_seats_before_luckycard_probe(self):
        source = (Path(__file__).resolve().parent / "qa" / "wine.py").read_text()
        branch = source.split("def coop_result(", 1)[1].split("    @staticmethod", 1)[0]
        self.assertIn("ThreadPoolExecutor(max_workers=2)", branch)
        self.assertIn("initial = dict(zip(pair, pool.map", branch)
        self.assertLess(branch.index("initial = dict(zip(pair, pool.map"),
                         branch.index("pixels = list(crop.getdata())"))

    def test_early_create_does_not_wait_for_room_reference(self):
        source = (Path(__file__).resolve().parent / "qa" / "actions.py").read_text()
        branch = source.split("if allow_unverified_room:", 1)[1].split("self.batch.event(start,", 1)[0]
        self.assertIn('elif early:', branch)
        self.assertLess(branch.index('elif early:'), branch.index('self.screen("room", 10 if early else 16)'))
        self.assertIn('if early:', source)
        self.assertIn('wait_early_map_button', source)
        self.assertIn('return start', source)
        self.assertIn('self.click(709, 457)', source)
        self.assertIn('_early_picker_opened', source)
        self.assertIn('_early_picker_obs', source)
        map_branch = source.split("def map(", 1)[1].split("start = self.batch.mark(self.name, \"map\")", 1)[0]
        self.assertIn("early_from is not None and require_early", map_branch)
        self.assertIn("elif early_from is not None and require_early:", map_branch)

    def test_early_picker_blocks_when_setup_wins_the_transition(self):
        import time
        from qa.actions import wait_early_picker

        class Batch:
            def events(self):
                return [{"event": "native_tls_room_setup_written"}]

        class Client:
            batch = Batch()

            def frame(self):
                return object()

            def visible(self, name, frame):
                return False

        with self.assertRaisesRegex(FileNotFoundError, "missed early picker window"):
            wait_early_picker(Client(), time.monotonic() + 1)

    def test_early_picker_accepts_picker_before_setup(self):
        import time
        from qa.actions import wait_early_picker

        class Batch:
            def events(self):
                return []

        class Client:
            batch = Batch()

            def frame(self):
                return "picker"

            def visible(self, name, frame):
                return name == "ai_list" and frame == "picker"

        self.assertEqual(wait_early_picker(Client(), time.monotonic() + 1), "picker")

    def test_window_search_retries_transient_timeout_before_focus(self):
        import subprocess
        import time
        from unittest.mock import Mock
        from qa.actions import Client

        batch = Mock(deadline=time.monotonic() + 10)
        process = Mock()
        process.poll.return_value = None
        with patch.object(Client, "xdo", side_effect=[
            subprocess.TimeoutExpired("search", 4), "17\n", ""
        ]) as xdo:
            client = Client(batch, "A", ":1", process)
        self.assertEqual(client.window, "17")
        self.assertEqual([call.args[0] for call in xdo.call_args_list], ["search", "search", "windowfocus"])

    def test_scanner_semantic_negative_control_is_required_when_pinned(self):
        from qa.wine import Batch

        with tempfile.TemporaryDirectory() as d:
            batch = Batch.__new__(Batch)
            batch.cfg = {
                "semantic_oracle": {
                    "scanner_cell": [11, 1],
                    "hidden_item_cell": [11, 3],
                    "distance_tiles": 2,
                    "negative_hidden_item_cell": [11, 4],
                }
            }
            batch.dest = Path(d)
            before = Image.new("RGB", (608, 560), "black")
            after = before.copy()
            # Positive target changes; the out-of-range control stays black.
            for x in range(128, 168):
                for y in range(480, 520):
                    after.putpixel((x, y), (255, 255, 255))
            result = batch._scanner_semantic_evidence(before, after)
            self.assertEqual(result["status"], "PASS")
            self.assertEqual(result["negative_control"]["distance_tiles"], 3)
            self.assertTrue(result["negative_control"]["unchanged"])

    def test_scanner_semantic_negative_control_rejects_unbounded_reveal(self):
        from qa.wine import Batch

        with tempfile.TemporaryDirectory() as d:
            batch = Batch.__new__(Batch)
            batch.cfg = {
                "semantic_oracle": {
                    "scanner_cell": [11, 1],
                    "hidden_item_cell": [11, 3],
                    "distance_tiles": 2,
                    "negative_hidden_item_cell": [11, 4],
                }
            }
            batch.dest = Path(d)
            before = Image.new("RGB", (608, 560), "black")
            after = before.copy()
            for x in range(128, 208):
                for y in range(480, 520):
                    after.putpixel((x, y), (255, 255, 255))
            result = batch._scanner_semantic_evidence(before, after)
            self.assertEqual(result["status"], "FAIL")
            self.assertFalse(result["negative_control"]["unchanged"])

    def test_item_evidence_replay_checks_hashes_but_keeps_gameplay_blocked(self):
        from qa.item_replay import replay

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            run = root / "local/runs/scanner"
            run.mkdir(parents=True)
            wire = run / "wire.jsonl"
            wire.write_text(json.dumps({"dir": "c2s", "opcode": 127,
                                        "crc": "verified"}) + "\n", encoding="utf-8")
            import hashlib
            evidence = root / "evidence.json"
            evidence.write_text(json.dumps({
                "case": "ITEM-SCANNER-USE", "status": "BLOCKED",
                "source_runs": [{"path": "local/runs/scanner",
                                 "files": {"wire.jsonl": hashlib.sha256(wire.read_bytes()).hexdigest()}}],
                "unresolved": ["visual effect", "peer effect"],
            }), encoding="utf-8")
            result = replay(evidence, root)
            self.assertEqual(result["evidence_status"], "PASS")
            self.assertEqual(result["gameplay_status"], "BLOCKED")
            self.assertEqual(result["status"], "BLOCKED")
            self.assertEqual(result["observed_packets"], 1)
            self.assertEqual(result["runs"][0]["files"]["wire.jsonl"]["status"], "PASS")

            evidence.write_text(json.dumps({
                "case": "ITEM-SCANNER-USE", "status": "BLOCKED",
                "source_runs": [{"path": "local/runs/scanner",
                                 "files": {"wire.jsonl": "0"}}],
            }), encoding="utf-8")
            bad = replay(evidence, root)
            self.assertEqual(bad["evidence_status"], "FAIL")
            self.assertEqual(bad["status"], "FAIL")
            self.assertEqual(bad["runs"][0]["files"]["wire.jsonl"]["status"], "FAIL")

    @patch("qa.golem.time.sleep")
    def test_boss_realigns_on_late_drift_but_never_accepts_stuck_arrow(self, _sleep):
        from qa.golem import align_boss_strike

        frames = iter([(244, 199), (249, 209), (242, 206), (242, 204)])
        moves = []
        hold = lambda key, seconds: moves.append(key)
        self.assertEqual(align_boss_strike(frames.__next__, hold, 239), (242, 204))
        self.assertEqual(moves, ["Left"])
        moves.clear()
        self.assertEqual(align_boss_strike(lambda: (229, 208), hold, 239), (229, 208))
        self.assertEqual(moves, ["Right"] * 6)

    def test_stage_actor_oracle_needs_distinguishable_outfits(self):
        from qa.golem import require_stage_outfits

        host = [(2, "kr-slot-t19-125", "kr-item-1601031"),
                (2, "kr-slot-t19-130", "kr-item-1601029"),
                (2, "kr-slot-t19-131", "kr-item-1601030")]
        require_stage_outfits([2, 3], [*host, (2, "kr-slot-t5-217", "kr-item-1600033")])
        for gear in ([], host[:-1], [*host, (3, *host[-1][1:])]):
            with self.assertRaisesRegex(FileNotFoundError, "monster456"):
                require_stage_outfits([2, 3], gear)
        with self.assertRaises(FileNotFoundError):
            require_stage_outfits([3, 2], host)

    def test_handover_before_play_excludes_next_stage(self):
        from qa.golem import check_handover

        def packet(opcode, label):
            return dict(event="native_tls_room_s2c", opcode=opcode, label=label, stream_id=8)

        leave = packet(170, "departure170-19")
        transfer = packet(204, "mon-transfer204")
        plant = packet(159, "bomb159")
        stage = [packet(600, "stage600"), packet(204, "stage-monhost204")]
        check_handover([leave, transfer, plant, *stage], 8, 1)
        check_handover([leave, plant, *stage], 8, 0)
        for sequence in ([leave, plant, *stage], [leave, plant, transfer],
                         [leave, dict(transfer, stream_id=4), plant], [leave, transfer, transfer, plant]):
            with self.assertRaisesRegex(AssertionError, "transfers"):
                check_handover(sequence, 8, 1)

    def test_last_coop_player_needs_real_trap_and_correct_recipient(self):
        from qa.golem import check_last_player

        rows = [
            dict(event="native_tls_room_request", opcode=118),
            dict(event="native_tls_room_s2c", opcode=159, stream_id=8),
            dict(event="native_tls_room_request", opcode=127, subtype=17),
            dict(event="native_tls_room_request", opcode=127, subtype=19),
            dict(event="native_tls_room_s2c", opcode=175, stream_id=8),
            dict(event="native_tls_room_s2c", opcode=180, stream_id=8),
        ]
        receipt = dict(matches=[(3, "MonGolem01", "complete", "all_dead")],
                       players=[(0, 0, 2, "loss", "left"), (1, 0, 3, "loss", "present")],
                       ledger=[(3, 2, 0, 0), (3, 3, 30, 30)])
        before = dict(players=[(2, 5, 7, 1), (3, 9, 6, 1)])
        after = dict(players=[(2, 5, 7, 1), (3, 39, 36, 1)])
        check_last_player(rows, 8, receipt, [2, 3], True, before, after)
        staged = dict(receipt, matches=[(3, "MonWarsBBR", "complete", "all_dead")])
        check_last_player(rows, 8, staged, [2, 3], True, before, after, "MonWarsBBR")
        for invalid in (receipt, dict(staged, matches=[*staged["matches"], *receipt["matches"]]),
                        dict(staged, ledger=[(3, 2, 30, 30), (3, 3, 30, 30)])):
            with self.assertRaises(AssertionError):
                check_last_player(rows, 8, invalid, [2, 3], True, before, after, "MonWarsBBR")
        for bad in (rows[:1] + rows[2:], rows[:2] + rows[3:], [*rows, rows[-1]]):
            with self.assertRaises(AssertionError):
                check_last_player(bad, 8, receipt, [2, 3], True, before, after)
        with self.assertRaises(AssertionError):
            check_last_player(rows, 4, receipt, [2, 3], True, before, after)
        with self.assertRaises(AssertionError):
            check_last_player(rows, 8, receipt, [2, 3], True, before, before)

    def test_wave_hit_after_both_confirmed_deaths_is_not_a_removal(self):
        from qa.model import wave_hits

        death = dict(event="native_tls_room_request", opcode=127, subtype=19)
        peer = dict(event="native_tls_room_s2c", opcode=170, label="life170-19", stream_id=4)
        hit = dict(event="native_tls_coop_hit", object=0)
        other = dict(peer, stream_id=8)
        self.assertEqual(wave_hits([death, peer, death, other, hit]), ([], [hit]))
        for rows in ([death, peer, hit, death, other], [death, peer, death, peer, hit],
                     [death, peer, other, hit]):
            self.assertEqual(wave_hits(rows), ([hit], []))

    def test_four_seats_reject_captain_retained_in_normal_rematch(self):
        from qa.four import check_round

        events = [
            dict(event="native_tls_room_s2c", stream_id=i, opcode=op)
            for i in range(4) for op in (196, 159, 159, 175, 180)
        ]
        receipt = dict(matches=[(7, "Forest07", "complete", "elimination")],
                       players=[(i, team, 20 + i, "win" if team else "loss", "present")
                                for i, team in enumerate((5, 0, 5, 0))],
                       ledger=[(7, 20 + i, n, n) for i, n in enumerate((100, 30, 100, 30))])
        before = dict(cash=[], equipped=[], inventory=[], players=[(20, 0, 0, 1), (21, 0, 0, 1)])
        after = dict(before, players=[(pid, x, g, 1) for _, pid, x, g in receipt["ledger"]])
        check_round(events, receipt, before, after, False)
        # Four correct results on the default map do not prove selection.
        with self.assertRaisesRegex(AssertionError, "Forest12"):
            check_round(events, receipt, before, after, False, map_name="Forest12")
        stale = [dict(e, opcode=op, label=f"captain{op}-init")
                 for e in events if e["opcode"] == 196 for op in (204, 205, 204, 205)]
        with self.assertRaisesRegex(AssertionError, "wrong mode"):
            check_round(events + stale, receipt, before, after, False)
        with self.assertRaises(AssertionError):
            check_round(events[:-1], receipt, before, after, False)
        receipt["ledger"].append(receipt["ledger"][0])
        with self.assertRaises(AssertionError):
            check_round(events, receipt, before, after, False)

    def test_rescue_cannot_settle_before_second_blue_death(self):
        from qa.four import check_rescue_order

        place = dict(event="native_tls_room_request", opcode=118)
        trap = dict(event="native_tls_room_request", opcode=127, subtype=17)
        save, death = (dict(trap, subtype=n) for n in (18, 19))
        rank = dict(event="native_tls_room_s2c", opcode=175)
        start = [place] * 3 + [trap, save, place, trap, death, place, trap]
        check_rescue_order(start + [death, rank])
        for rows in (start + [rank, death], start[:4] + start[5:] + [death, rank]):
            with self.assertRaisesRegex(AssertionError, "rescue"):
                check_rescue_order(rows)

    def test_transfer_rejects_rematch_that_needed_a_second_elimination(self):
        from qa.four import check_round

        events = [dict(event="native_tls_room_s2c", stream_id=i, opcode=op,
                       label={204: "captain204-init", 205: "captain205-init"}.get(op))
                  for i in range(4) for op in (204, 205, 204, 205, 196, 159, 175, 180)]
        receipt = dict(matches=[(8, "Forest07", "complete", "elimination")],
                       players=[(i, t, i, "loss" if t else "win", "present")
                                for i, t in enumerate((5, 0, 0, 5))],
                       ledger=[(8, i, n, n) for i, n in enumerate((30, 100, 100, 30))])
        before = dict(players=[(i, 0, 0, 1) for i in range(4)], cash=[], equipped=[], inventory=[])
        after = dict(before, players=[(i, n, n, 1) for _, i, n, _ in receipt["ledger"]])
        check_round(events, receipt, before, after, True, 2)
        late = [e for row in events for e in ([row, row] if row["opcode"] == 159 else [row])]
        with self.assertRaisesRegex(AssertionError, "placements"):
            check_round(late, receipt, before, after, True, 2)

    def test_captain_contact_ignores_cancelled_post_death_placement(self):
        from qa.four import check_three_teams

        teams = (5, 0, 1, 5, 0, 1)
        players = [(i, team, 20 + i, "win" if team == 5 else "loss", "present")
                   for i, team in enumerate(teams)]
        amounts = [100 if team == 5 else 30 for team in teams]
        receipt = {
            "matches": [(7, "Forest07", "complete", "elimination")],
            "players": players,
            "ledger": [(7, 20 + i, amount, amount) for i, amount in enumerate(amounts)],
        }
        before = {"cash": [], "equipped": [], "inventory": [],
                  "players": [(20 + i, 0, 0, 1) for i in range(6)]}
        after = dict(before, players=[(20 + i, amount, amount, 1)
                                      for i, amount in enumerate(amounts)])
        events = [
            {"event": "native_tls_room_s2c", "stream_id": stream, "opcode": opcode,
             "label": "captain204-init" if opcode == 204 else
                      "captain205-init" if opcode == 205 else None}
            for stream in range(6)
            for opcode in (204, 205, 204, 205, 204, 205, 196, 159, 159, 159, 159, 175, 180)
        ]
        events[0:0] = [
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_s2c", "opcode": 160, "stream_id": 8},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 17},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 19},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 17},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 19},
        ]
        check_three_teams(events, receipt, before, after, True, False, contact=True)

    def test_captain_six_checks_only_two_captain_eliminations(self):
        from qa.four import check_three_teams

        teams = (5, 0, 1, 0, 5, 1)
        players = [(i, team, 20 + i, "win" if team == 5 else "loss", "present")
                   for i, team in enumerate(teams)]
        amounts = [100 if team == 5 else 30 for team in teams]
        receipt = {
            "matches": [(8, "Forest07", "complete", "elimination")],
            "players": players,
            "ledger": [(8, 20 + i, amount, amount) for i, amount in enumerate(amounts)],
        }
        before = {"cash": [], "equipped": [], "inventory": [],
                  "players": [(20 + i, 0, 0, 1) for i in range(6)]}
        after = dict(before, players=[(20 + i, amount, amount, 1)
                                      for i, amount in enumerate(amounts)])
        events = [
            {"event": "native_tls_room_s2c", "stream_id": stream, "opcode": opcode,
             "label": "captain204-init" if opcode == 204 else
                      "captain205-init" if opcode == 205 else None}
            for stream in range(6)
            for opcode in (204, 205, 204, 205, 204, 205, 196, 159, 159, 175, 180)
        ]
        events[0:0] = [
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 17},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 19},
            {"event": "native_tls_room_request", "opcode": 118},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 17},
            {"event": "native_tls_room_request", "opcode": 127, "subtype": 19},
        ]
        check_three_teams(events, receipt, before, after, True, False)

    def test_deliberate_host_exit_does_not_hide_another_disconnect(self):
        eof = dict(event="native_tls_owned_stream_ended", stream_id=8, ok=False,
                   guard="native_stream_eof", opcode=None)
        audit_host_drop([{}, eof, {}], 1, 2, 8)
        for rows in ([eof, {}, {}], [{}, {}, eof], [{}, dict(eof, stream_id=4), {}],
                     [{}, dict(eof, guard="unexpected"), {}], [{}, eof, eof],
                     [{}, eof, dict(eof, stream_id=12)]):
            with self.assertRaises(AssertionError):
                audit_host_drop(rows, 1, 2, 8)

    def test_forest12_requires_both_initial_and_selected_maps(self):
        from qa.catalog import require_maps

        for recipe in ("pvp-forest12", "captain-forest12", "pvp-time-forest12", "captain-time-forest12"):
            for missing in ("Forest07", "Forest12"):
                with self.assertRaisesRegex(FileNotFoundError, missing):
                    require_maps(recipe, {"maps": {"Forest07", "Forest12"} - {missing}})

    def test_coop_requires_packaged_stages_before_wine(self):
        from qa.catalog import require_maps

        partial = {"maps": {"MonWarsBBR": {}, "Fm_MonSeal01": {}}}
        require_maps("boss-timeout", partial)
        require_maps("purchase", partial)
        for recipe in ("roster-MonSeal01", "seal-hit", "seal-defeat"):
            with self.assertRaisesRegex(FileNotFoundError, "MonSeal01"):
                require_maps(recipe, partial)
        with self.assertRaisesRegex(FileNotFoundError, "MonGolem01"):
            require_maps("boss-win", partial)
        partial["maps"]["MonGolem01"] = {}
        require_maps("boss-win", partial)

    def test_pve_hero_current_fixture_gate_pins_map_identity(self):
        from qa.catalog import require_maps, require_pve_hero_fixture

        catalog = {"maps": {"CAhero01": {
            "code": 94, "geometry": "PASS", "width": 15, "height": 13, "spawns": 8,
        }}}
        require_maps("pve-hero", catalog)
        require_pve_hero_fixture(catalog)
        for key, value in (("code", 95), ("width", 19), ("spawns", 4), ("geometry", "FAIL")):
            broken = {"maps": {"CAhero01": dict(catalog["maps"]["CAhero01"], **{key: value})}}
            with self.assertRaisesRegex(ValueError, "CAhero01 fixture mismatch"):
                require_pve_hero_fixture(broken)
        with self.assertRaisesRegex(FileNotFoundError, "CAhero01"):
            require_pve_hero_fixture({"maps": {}})

    def test_pve_hero_recipe_admission_rejects_wrong_geometry(self):
        from qa.catalog import require_maps

        for key, value in (("code", 95), ("width", 19), ("spawns", 4),
                           ("geometry", "FAIL")):
            catalog = {"maps": {"CAhero01": {
                "code": 94, "geometry": "PASS", "width": 15,
                "height": 13, "spawns": 8,
            }}}
            catalog["maps"]["CAhero01"][key] = value
            with self.assertRaisesRegex(ValueError, "CAhero01 fixture mismatch"):
                require_maps("pve-hero", catalog)

    def test_catalog_missing_manifest_is_a_package_blocker(self):
        from qa.catalog import inspect

        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "missing-manifest.tar.gz"
            import tarfile

            with tarfile.open(archive, "w:gz") as bundle:
                info = tarfile.TarInfo("BoomServer/config.template.json")
                payload = b"{}"
                info.size = len(payload)
                bundle.addfile(info, __import__("io").BytesIO(payload))
            with self.assertRaisesRegex(FileNotFoundError, "manifest.json"):
                inspect(archive, Path(tmp))

    def test_catalog_accepts_kr_or_repo_shop_and_rejects_mismatch(self):
        import hashlib, io, json, struct, tarfile
        from qa.catalog import inspect

        def make_stock(item_id):
            body = struct.pack("<I", 1)  # count
            body += struct.pack("<IB", 1, 1)  # key, kind
            body += struct.pack("<I", 4) + b"test"  # title
            body += struct.pack("<III", 0, item_id, 1)  # value, item, qty
            body += struct.pack("<I", 4) + b"icon"  # icon
            body += struct.pack("<II", 100, 100)  # price, ref
            body += b"\x00" * 12 + struct.pack("<B", 0) + b"\x00" * 83
            return b"\x00" * 13 + b"\x00" + body

        def make_archive(path, item_id):
            map_bytes = json.dumps({
                "name": "Forest07", "map_code": 7, "width": 15, "height": 13,
                "spawns": [[0, 0]] * 8,
            }).encode()
            manifest = json.dumps({"files": {
                "Forest07.json": hashlib.sha256(map_bytes).hexdigest(),
            }}).encode()
            with tarfile.open(path, "w:gz") as bundle:
                for name, payload in (
                    ("BoomServer/pack-data/Forest07.json", map_bytes),
                    ("BoomServer/pack-data/manifest.json", manifest),
                    *(
                        (f"BoomServer/shop-ssi1/fxstock{i}.ini", make_stock(item_id))
                        for i in range(4)
                    ),
                ):
                    info = tarfile.TarInfo(name)
                    info.size = len(payload)
                    bundle.addfile(info, io.BytesIO(payload))

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            kr_dir, repo_dir = root / "kr", root / "repo"
            kr_dir.mkdir()
            repo_dir.mkdir()
            for i in range(4):
                (kr_dir / f"fxstock{i}.ini").write_bytes(make_stock(10))
                (repo_dir / f"fxstock{i}.ini").write_bytes(make_stock(20))
            for label, item_id, expected in (("kr", 10, "kr-00967"), ("repo", 20, "server/shop-ssi1")):
                arc = root / f"{label}.tar.gz"
                make_archive(arc, item_id)
                res = inspect(arc, kr_dir, repo_shop=repo_dir)
                self.assertEqual(res["errors"], [])
                self.assertEqual(res["shop_oracles"]["fxstock0.ini"], expected)
            bad = root / "bad.tar.gz"
            make_archive(bad, 99)
            res = inspect(bad, kr_dir, repo_shop=repo_dir)
            self.assertEqual(res["errors"], [f"fxstock{i}.ini" for i in range(4)])
            self.assertEqual(res["shop_oracles"]["fxstock0.ini"], "mismatch")

    def test_separate_traps_distinguish_misses_survival_and_missing_peer(self):
        def request(op, subtype=None):
            return {"event": "native_tls_room_request", "opcode": op, "subtype": subtype}

        shared = [request(118), *({"event": "native_tls_room_s2c", "opcode": 159, "stream_id": n}
                                  for n in (4, 8))]
        pair = shared * 2 + [request(127, 17)] * 2
        check_separate_traps(pair + [request(127, 19)] * 2)
        with self.assertRaises(FileNotFoundError):
            check_separate_traps(shared * 2)
        with self.assertRaisesRegex(AssertionError, "repeated traps"):
            check_separate_traps((pair + [request(127, 21)]) * 2)
        with self.assertRaisesRegex(AssertionError, "shared placement"):
            check_separate_traps(shared + shared[:-1] + [request(127, 17), request(127, 19)] * 2)

    def test_snow_hits_must_be_separate_and_broadcast_after_three_on_one_id(self):
        def both(op):
            return [{"event": "native_tls_room_s2c", "opcode": op, "stream_id": n} for n in (4, 8)]

        plant = [{"event": "native_tls_room_request", "opcode": 118}, *both(159)]
        hit = {"event": "native_tls_coop_hit", "object": 9, "a": 1, "b": 0}
        strike = [*plant, hit]
        spread = strike * 2 + plant + [dict(hit, object=8)]
        self.assertEqual(snow_strikes(spread)["lethal"], 0)
        with self.assertRaisesRegex(AssertionError, "early"):
            snow_strikes(spread + both(205))
        self.assertEqual(snow_strikes(strike * 3 + both(205)[:1], final=False)["lethal"], 1)
        with self.assertRaisesRegex(AssertionError, "missing"):
            snow_strikes(strike * 3 + both(205)[:1])
        removed = strike * 3 + both(205)
        self.assertTrue(snow_strikes(removed + plant)["followup"])
        self.assertTrue(snow_strikes(plant + [hit] * 3 + both(205))["blocked"])
        with self.assertRaisesRegex(AssertionError, "duplicate"):
            snow_strikes(removed + strike + both(205))

    def test_plan(self):
        cases = registry()
        self.assertEqual(len(cases), len({c.id for c in cases}))
        self.assertEqual(
            [
                sum(c.id.startswith("RC3-") and c.priority == level for c in cases)
                for level in ["P0", "P1", "P2"]
            ],
            [5, 6, 5],
        )
        for c in cases:
            self.assertIn(
                walk(c.steps.split(), "login" if c.steps.startswith("login") else "lobby"),
                ["lobby", "login"],
                c.id,
            )

    def test_unlock_bag_before_purchase(self):
        from types import SimpleNamespace

        from run_qa import select

        # CLI argument order must not cause a write before the clean-bag assertion.
        suite = select(SimpleNamespace(tier="T2", case=["RC3-14", "BAG-EMPTY"], lane=None))
        self.assertEqual([case.id for case in suite], ["CATALOG", "BAG-EMPTY", "RC3-14"])

    def test_replay(self):
        for seed in range(75):
            path = monkey(seed)
            self.assertEqual(path, monkey(seed))
            self.assertFalse(set(path) & WRITES)
            self.assertLessEqual(len(path), 8)
            self.assertEqual(walk(path), "lobby")
        with self.assertRaises(ValueError):
            walk(["profile", "buy"])

    def test_default_golem_needs_a_preview_or_selection_not_just_request_96(self):
        request = {"event": "native_tls_room_request", "opcode": 96}
        selected = {"event": "native_tls_room_map_selected", "map_name": "MonGolem01"}
        with self.assertRaisesRegex(FileNotFoundError, "preview_MonGolem01"):
            check_golem_room([request], preview=False)
        check_golem_room([request], preview=True)
        check_golem_room([request, selected], preview=False)
        for preview in (False, True):
            with self.assertRaises(AssertionError):
                check_golem_room([selected, dict(selected, map_name="MonPen01")], preview=preview)
            with self.assertRaisesRegex(AssertionError, "connection closed"):
                check_golem_room([request, {"event": "native_tls_owned_stream_ended"}], preview=preview)

    def test_golem_removal_needs_both_views_and_both_streams(self):
        from qa.golem import check_lane

        def reply(op, stream):
            return {"event": "native_tls_room_s2c", "opcode": op, "stream_id": stream}

        events = [
            {"event": "native_tls_room_request", "opcode": 118},
            reply(159, 4), reply(159, 8),
            {"event": "native_tls_coop_hit", "stage": 0, "object": 4, "a": 1, "b": 0},
            reply(205, 4), reply(205, 8),
        ]
        # Two clients after the first hit of hit94; moving stones overlap in some frames.
        images = {"before": [[107, 79, 98, 101], [70, 102, 102, 103]],
                  "after": [[70, 70, 73, 74], [67, 69, 71, 69]]}
        self.assertEqual(check_lane(events, images), 1)
        with self.assertRaises(AssertionError):
            check_lane(events[:-1] + [reply(205, 4)], images)
        images["after"][1] = images["before"][1]
        with self.assertRaises(AssertionError):
            check_lane(events, images)

    def test_golem_victory_roster_excludes_boss_and_duplicates(self):
        from qa.golem import defeated

        hits = [{"event": "native_tls_coop_hit", "stage": 0, "object": i, "a": 1, "b": 0}
                for i in range(4, 22)]
        self.assertEqual(defeated(hits[::-1]), set(range(4, 22)))
        with self.assertRaises(AssertionError):
            defeated([*hits[:-1], hits[0]])
        with self.assertRaises(AssertionError):
            defeated([dict(hits[0], object=0), *hits[1:]])
        with self.assertRaises(AssertionError):
            defeated([*hits[:-1], dict(hits[-1], a=0)])

    def test_golem_loss_needs_both_unfinished_routes_and_confirmed_elimination(self):
        from qa.golem import lost_lane

        death = {"event": "native_tls_room_request", "opcode": 127, "subtype": 19}
        reply = {"event": "native_tls_room_s2c", "opcode": 170, "label": "life170-19"}
        both = [death, reply]
        self.assertTrue(lost_lane(both, {4, 8, 10}))
        self.assertFalse(lost_lane([death], set()))
        self.assertFalse(lost_lane([reply], set()))
        self.assertFalse(lost_lane([dict(death, subtype=17), reply], set()))
        self.assertFalse(lost_lane(both, {4, 5, 8, 9, 12, 13, 19, 20, 21}))
        self.assertFalse(lost_lane(both, {6, 7, 10, 11, 14, 15, 16, 17, 18}))

    def test_hold_separates_replant_from_repeat_and_missing_peer(self):
        request = {"event": "native_tls_room_request", "opcode": 118}
        a, b = ({"event": "native_tls_room_s2c", "opcode": 159, "stream_id": i} for i in (4, 8))
        for group in ([request, a], [request, a, b]):
            seats = len(group) - 1
            check_bomb_hold(group * 2, group, seats=seats)
            with self.assertRaisesRegex(AssertionError, "cannot replant"):
                check_bomb_hold(group, [], seats=seats)
        with self.assertRaisesRegex(AssertionError, "missing recipient"):
            check_bomb_hold([request, a] * 2, [request, a])

    def test_pairwise(self):
        rows = list(browse_pairs())
        self.assertTrue(all(walk(path) == "lobby" for _, path in rows))
        self.assertEqual(len(set().union(*(pairs(row) for row, _ in rows))), 12)
        covered = pairwise({"a": [0, 1], "b": [0, 1]}, lambda row: row["a"] != row["b"])
        self.assertEqual(len(covered), 2)
        self.assertTrue(all(row["a"] != row["b"] for row in covered))

    def test_window(self):
        create, team = [{"event": "native_tls_room_request", "opcode": op} for op in [585, 97]]
        ready = {"event": "native_tls_room_setup_written"}
        self.assertTrue(setup_window([create, team, ready], 97))
        self.assertFalse(setup_window([team, create, ready, team], 97))
        guest = dict(team, opcode=95)
        self.assertFalse(setup_window([create, team, ready, guest], 95))
        self.assertTrue(setup_window([create, guest, ready], 95))
        with self.assertRaisesRegex(AssertionError, "97"):
            setup_window(
                [
                    create,
                    team,
                    {"event": "native_tls_owned_stream_ended", "guard": "room_request", "opcode": 97},
                ],
                97,
            )
        guard = {"event": "native_tls_soft_guard_ignored", "opcode": 97, "stream_id": 4}
        audit([guard], [97], 8)
        audit([guard], [585], 4)
        with self.assertRaises(AssertionError):
            audit([guard], [97], 4)

    def test_transactions(self):
        before, after = {2: (0, 0), 3: (50, 50)}, {2: (30, 30), 3: (150, 150)}
        win, loss = ("a", 3, 100, 100), ("a", 2, 30, 30)
        check_rewards(before, after, [win, loss], [2, 3])
        for bad in [[win, win], [loss], [win, ("b", 2, 30, 30)], [win, ("a", 2, 0, 0)]]:
            with self.assertRaises(AssertionError):
                check_rewards(before, after, bad, [2, 3])
        for bad in [(1, 2), (0, 1), (10, 1)]:
            with self.assertRaises(AssertionError):
                check_purchase((10, 0), bad, 9)

    def test_single_hit_does_not_resolve_column_or_bridge(self):
        cases = {c.id: c for c in registry()}
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            names = ("SNOW-COLUMN", "SNOW-HIT", "TURTLE-BRIDGE", "TURTLE-HIT")
            report = Report(root, {}, False, [cases[k] for k in names])
            self.addCleanup(report.lock.close)
            for key in names:
                report.begin(cases[key])
                report.end(cases[key], "PASS" if key.endswith("-HIT") else "BLOCKED", key)
            report.coverage({"maps": {m: {"geometry": "PASS"} for m in ("MonSnowBear07", "MonTurtle01")}})
            data = json.loads((root / "coverage.json").read_bytes())
            for arena, goal in (("MonSnowBear07", "column"), ("MonTurtle01", "bridge")):
                self.assertEqual(data["maps"][arena][goal]["behavior"], "BLOCKED")
                self.assertEqual(data["maps"][arena]["hit"]["behavior"], "PASS")
            self.assertEqual(data["multiplayer"]["snow-column"]["behavior"], "BLOCKED")

    def test_desktop_coverage_requires_real_login(self):
        cases = {c.id: c for c in registry()}
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            report = Report(root, {}, False, [cases[k] for k in ("TRAY-SERVER", "S1-INVITE", "O1-20")])
            self.addCleanup(report.lock.close)
            for key in ("TRAY-SERVER", "S1-INVITE"):
                report.begin(cases[key])
                report.end(cases[key], "PASS", "desktop only")
            report.coverage({})
            states = json.loads((root / "coverage.json").read_bytes())["lifecycle"]
            self.assertEqual(states["login"]["behavior"], "NOT TESTED")
            self.assertEqual(states["tray"]["behavior"], "PASS")
            report.begin(cases["O1-20"])
            report.end(cases["O1-20"], "PASS", "account")
            report.coverage({})
            states = json.loads((root / "coverage.json").read_bytes())["lifecycle"]
            self.assertEqual(states["login"]["behavior"], "PASS")
            self.assertEqual(states["heartbeat"]["display"], "NOT TESTED")

    def test_replay_and_launcher_modals_do_not_claim_login_or_gameplay(self):
        cases = {c.id: c for c in registry()}
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            selected = [cases[k] for k in ("SHOP-SELL-NAME", "ZOMBIE-CLOCK", "ROLE-MARKER", "MODAL-HOVER")]
            report = Report(root, {}, False, selected)
            self.addCleanup(report.lock.close)
            for case in selected:
                report.begin(case)
                report.end(case, "PASS", "offline")
            report.coverage({})
            result = json.loads((root / "coverage.json").read_bytes())
            self.assertEqual(result["lifecycle"]["login"]["behavior"], "NOT TESTED")
            self.assertEqual(result["lifecycle"]["modal-hover"]["display"], "PASS")
            self.assertEqual(result["lifecycle"]["modal-hover"]["behavior"], "NOT TESTED")
            self.assertEqual(result["equipment"]["sell-name"]["display"], "PASS")
            self.assertEqual(result["equipment"]["sell"]["behavior"], "NOT TESTED")
            self.assertEqual(result["multiplayer"]["role-marker"]["behavior"], "NOT TESTED")

    def test_golem_relay_window_rejects_ambiguous_delivery(self):
        from qa.golem_replay import pair_window

        def state(at, side, key):
            return [at, side, "udp", 0, 0, 16, key]

        edges = [state(100, "A", "a"), state(200, "B", "a"), state(300, "A", "lost")]
        relay = [("I", 120, "a", "ok"), ("O", 160, "a", "ok"),
                 ("I", 310, "lost", "ok"), ("O", 340, "lost", "ok"),
                 ("I", 90_000_000_000, "a", "ok"), ("O", 90_000_000_100, "a", "ok")]
        result = pair_window(edges, relay, 0, 500)
        self.assertEqual((result["sent"], result["egress"], result["complete"], result["missing"]),
                         (2, 2, 1, 1))
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            pair_window(edges, relay + [("I", 130, "a", "ok")], 0, 500)
        with self.assertRaisesRegex(ValueError, "reversed"):
            pair_window(edges, [("I", 180, "a", "ok"), ("O", 150, "a", "ok")], 0, 500)

    def test_release_counts_exclude_diagnostic_on_same_archive(self):
        from qa.status import reviewed

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            run = root / "probe"
            run.mkdir()
            case = next(c for c in registry() if c.id == "GOLEM-SYNC")
            identity = {"inputs": {"player": "archive", "server": "s1"}}
            report = Report(run, identity, False, [case])
            self.addCleanup(report.lock.close)
            report.begin(case)
            report.end(case, "PASS", "test")
            selector = "probe:GOLEM-SYNC"
            self.assertEqual(reviewed(root, selector)["cases"][case.id]["status"], "PASS")
            (run / "build.json").write_text(json.dumps(dict(original="stock", client="changed")))
            with self.assertRaisesRegex(ValueError, "diagnostic"):
                reviewed(root, selector)
            (run / "build.json").unlink()
            identity["experiment"] = "modified client"
            report.flush()
            with self.assertRaisesRegex(ValueError, "diagnostic"):
                reviewed(root, "probe")

    def test_language_isolation(self):
        from qa.status import counts, reviewed

        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            run = root / "ko"
            run.mkdir()
            cases = registry()[:1]
            identity = {"inputs": {"server": "s", "player": "p"}, "language": "ko"}
            report = Report(run, identity, False, cases)
            report.lock.close()
            with self.assertRaisesRegex(ValueError, "unverified runtime language"):
                reviewed(root, "ko")
            (run / "build.json").write_text(json.dumps({"language": "ko"}))
            legacy = {"identity": {"inputs": identity["inputs"]}, "cases": {}}
            with self.assertRaisesRegex(ValueError, "mixed QA languages"):
                counts([legacy, reviewed(root, "ko")], [])

    def test_resume(self):
        cases = registry()[:2]
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            report = Report(root, {"build": 1}, False, cases)
            report.begin(cases[0])
            report.end(cases[0], "FAIL", "crash")
            report.begin(cases[1])
            report.lock.close()
            recovered = Report(root, {"build": 1}, True, cases)
            self.assertEqual(recovered.data["next"], cases[1].id)
            self.assertEqual(recovered.begin(cases[1]).name, "2")
            recovered.end(cases[1], "PASS", "ok")
            recovered.begin(cases[0])
            recovered.end(cases[0], "PASS", "retry")
            recovered.lock.close()
            row = json.loads(recovered.file.read_bytes())["cases"][cases[0].id]
            self.assertEqual(row["status"], "FLAKY")
            self.assertEqual(row["attempts"][0]["reason"], "crash")
            with self.assertRaises(ValueError):
                Report(root, {"build": 2}, True, cases)

    def test_shop_gear_blockers_have_explicit_runtime_recipes(self):
        cases = {case.id: case for case in registry()}
        self.assertEqual(cases["SHOP-CATEGORIES"].recipe, "shop-visual-extended")
        self.assertEqual(cases["SHOP-TEXT"].recipe, "shop-text")
        self.assertEqual(cases["GEAR-CYCLE"].recipe, "gear-cycle")
        self.assertEqual(cases["GE-BUG-013"].recipe, "chardeco-layers")
        self.assertEqual(cases["GEAR-CYCLE"].lane, "B")
        self.assertEqual(cases["GE-BUG-013"].lane, "B")

    def test_battle_item_blockers_use_shared_runtime_handlers(self):
        cases = {case.id: case for case in registry()}
        self.assertEqual(cases["ITEM-SCANNER-RUNTIME"].recipe, "item-scanner")
        self.assertEqual(cases["ITEM-BOND-TRAP-RUNTIME"].recipe, "item-bond-trap")
        self.assertEqual(cases["ITEM-POTION-RUNTIME"].recipe, "item-potion")
        self.assertEqual(cases["ITEM-SCANNER-RUNTIME"].steps.split()[-1], "quit_match")
        self.assertEqual(cases["ITEM-BOND-TRAP-RUNTIME"].steps.split()[-1], "quit_match")

    def test_bot_preference_has_bounded_runtime_recipe(self):
        cases = {case.id: case for case in registry()}
        self.assertEqual(cases["BOT-PREFERENCE"].recipe, "bot-preference")
        self.assertEqual(cases["BOT-PREFERENCE"].lane, "C")

    def test_gebug009_has_bounded_runtime_recipe(self):
        cases = {case.id: case for case in registry()}
        self.assertEqual(cases["GE-BUG-009"].recipe, "gebug009")
        self.assertEqual(cases["GE-BUG-009"].lane, "C")
