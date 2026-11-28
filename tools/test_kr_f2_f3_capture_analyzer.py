"""Exercise the capture analyzer using synthetic events and checked-in evidence."""

from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from tools import kr_f2_f3_capture_analyzer as analyzer


def event(opcode, direction="C2S", role="host", **fields):
    return {"direction": direction, "opcode": opcode, "sender_role": role,
            "payload_hex": "00Aa", "ts_ms": 5, **fields}


def capture(*events):
    return analyzer.parse_capture(json.dumps(events).encode())


def encoded(value, width):
    return (value ^ analyzer.KR_UINT_MASK[width]).to_bytes(width, "big")


def fields(*items):
    return b"".join(encoded(value, width) for value, width in items)


def encoded_blob(data):
    # KR blob outer: encoded u32 byte length followed by the encoded byte
    # stream. Test data is structural and contains no player text.
    out = bytearray(encoded(len(data), 4))
    for at in range(0, len(data), 4):
        chunk = data[at:at + 4]
        width = 4 if len(chunk) == 4 else (2 if len(chunk) >= 2 else 1)
        out.extend(encoded(int.from_bytes(chunk[:width], "little"), width))
    return bytes(out)


def start_blob():
    inner = bytearray([0x18, 0, 0, 0, 0, 0])
    inner.extend(b"\0" * 16)
    inner.extend((7).to_bytes(4, "little"))
    inner.extend((213).to_bytes(2, "little"))
    inner.extend((3).to_bytes(4, "little"))
    inner.extend(b"Map")
    inner.extend((4).to_bytes(4, "little"))
    inner.extend(bytes((0, 0, 1, 0, 0, 0, 0)))
    inner.extend(b"\0" * 26)
    inner[1:5] = (len(inner) - 5).to_bytes(4, "little")
    return encoded_blob(bytes(inner))


class CaptureAnalyzerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.evidence = analyzer.load_evidence()

    def report(self, a, b=None):
        return analyzer.analyze_captures(a, b, evidence=self.evidence)

    def test_json_array_and_jsonl_have_the_same_events(self):
        records = [event(80, map_name="Sample"), event(185, "S2C", "server", payload_hex="")]
        body = ("\n".join(json.dumps(row) + "\r\n" for row in records)).encode()
        normalized = analyzer.parse_capture(body)
        self.assertEqual(normalized.events, capture(*records).events)
        self.assertEqual(normalized.sha256, hashlib.sha256(body).hexdigest())
        self.assertEqual(analyzer.parse_capture(b"[]").events, ())

    def test_malformed_capture_is_rejected_with_safe_location(self):
        bad_fields = (
            ({"opcode": True}, "opcode"),
            ({"opcode": -1}, "opcode"),
            ({"direction": "S->C"}, "direction"),
            ({"sender_role": "team_a"}, "sender_role"),
            ({"ts_ms": 1.5}, "ts_ms"),
            ({"payload_hex": "001"}, "payload_hex"),
            ({"payload_hex": "0g"}, "payload_hex"),
            ({"map_name": 5}, "map_name"),
            ({"note": None}, "note"),
        )
        for fields, message in bad_fields:
            with self.subTest(fields=fields), self.assertRaisesRegex(ValueError, f"event 1: .*{message}"):
                capture(event(1, **fields) if "opcode" not in fields else {**event(1), **fields})
        for body, message in ((b"[null]", "event 1"), (b"[{}", "JSON array"),
                              (b"\n{bad", "line 2"), (b"\xff", "UTF-8")):
            with self.subTest(body=body), self.assertRaisesRegex(ValueError, message):
                analyzer.parse_capture(body)

    def test_exact_anchor_matches_require_the_correct_direction_and_wire_opcode(self):
        events = [event(op) for op in (185, 474, 633, 670)]
        events += [event(op, "S2C", "server") for op in (165, 185, 474, 633)]
        rows = {(r["direction"], r["opcode"]): r for r in self.report(capture(*events))["opcodes"]}
        ghost = rows["S2C", 185]["static_wire_anchor"]
        self.assertEqual((ghost["symbol"], ghost["handler_va"], ghost["hexrays_case"]),
                         ("RebirthToGhost", "0xe67470", 165))
        self.assertEqual(ghost["source"], "kr_static")
        for key in (("S2C", 165), ("C2S", 185), ("C2S", 474), ("S2C", 633)):
            self.assertIsNone(rows[key]["static_wire_anchor"])
        self.assertEqual(rows["S2C", 474]["static_wire_anchor"]["dispatcher_va"], "0xd68c90")
        self.assertEqual(rows["C2S", 633]["static_wire_anchor"]["feature"], "F5")
        self.assertEqual(rows["C2S", 670]["static_wire_anchor"]["caller_vas"], ["0x583530", "0x583e80"])

    def test_wave_m_valid_frames_get_bounded_candidate_summaries(self):
        item = fields((7, 4), (8, 2), (9, 4), (0, 2)) + b"\x00" * 8 + fields((10, 4), (11, 1))
        row_225 = fields((1, 1)) + b"".join(fields((100 + n, 4), (0, 2)) for n in range(8))
        records = [
            event(204, "S2C", "server", payload_hex=fields((7, 2), (3, 1)).hex()),
            event(132, payload_hex=fields((16, 4), (7, 2), (0, 2), (8, 4)).hex()),
            event(180, payload_hex=fields((7, 2), (4, 2), (11, 2), (12, 2)).hex()),
            event(219, "S2C", "server", payload_hex=fields((1, 1), (2, 1), (1, 4)).hex() + item.hex()),
            event(225, "S2C", "server", payload_hex=row_225.hex()),
            event(317, "S2C", "server", payload_hex=(
                fields((1, 1), (2, 1), (3, 4), (4, 4))
                + b"".join(encoded(n, 2) for n in range(8)) + encoded(9, 4)
            ).hex()),
            event(566, payload_hex=encoded(6, 1).hex()),
        ]
        rows = {(row["direction"], row["opcode"]): row
                for row in self.report(capture(*records))["opcodes"]}
        self.assertEqual(rows["S2C", 204]["frame_annotations"][0]["status"], "candidate_unmeasured")
        self.assertEqual(rows["S2C", 204]["frame_annotations"][0]["summary"],
                         {"object_id": 7, "owner_slot": 3})
        self.assertEqual(rows["C2S", 132]["frame_annotations"][0]["summary"]["kind"], 0)
        self.assertEqual(rows["C2S", 180]["frame_annotations"][0]["summary"]["u16_fields"], [11, 12])
        self.assertEqual(rows["S2C", 219]["frame_annotations"][0]["summary"]["groups"][0]["item_count"], 1)
        self.assertEqual(rows["S2C", 225]["frame_annotations"][0]["summary"]["row_count"], 1)
        self.assertEqual(rows["S2C", 317]["frame_annotations"][0]["summary"]["ok"], 1)
        self.assertEqual(rows["C2S", 566]["frame_annotations"][0]["summary"]["action_byte"], 6)
        self.assertEqual(rows["C2S", 566]["frame_candidate"]["static_provenance"]["issue"], "#809")

    def test_r5_frame_anchors_and_bounded_decoders(self):
        create81 = fields((3, 2)) + b"abc" + fields((0, 2), (0, 4), (1, 4)) + b"\0" * 44
        body106 = (
            fields((2, 1), (7, 4)) + b"\0" * 7 + fields((0x63, 4))
            + encoded_blob(b"p") + b"\0" * 3 + fields((0, 2)) + fields((0, 2))
            + encoded_blob(b"") + fields((0, 1)) + b"\0" * 17
            + fields((0, 2), (0, 1), (0, 1), (255, 1), (0, 1), (0, 4), (0, 1))
            + b"\0" * 15 + fields((0, 2))
        )
        body121 = fields((0, 1)) + start_blob() + fields((0, 1), (0, 1))
        records = [
            event(81, payload_hex=create81.hex()),
            event(86, "S2C", "server", payload_hex=(fields((0, 1), (1, 2), (0, 4),
                                                              (0, 1), (0, 1), (0, 1),
                                                              (0, 1))).hex()),
            event(87, "S2C", "server", payload_hex=fields((0, 1), (1, 1), (1, 2),
                                                            (0, 1), (0, 1), (0, 1)).hex()),
            event(97, "S2C", "server", payload_hex=fields((0, 1)).hex()),
            event(106, "S2C", "server", payload_hex=body106.hex()),
            event(110, "S2C", "server", payload_hex=fields((2, 1), (0x65, 4), (1, 1)).hex()),
            event(117, "S2C", "server", payload_hex=fields((0, 2), (213, 2), (4, 4)).hex()),
            event(121, "S2C", "server", payload_hex=body121.hex()),
            event(196, "S2C", "server", payload_hex=fields((0, 1), (1, 4), (213, 2)).hex()),
            event(197, "S2C", "server", payload_hex=fields((1, 4), (0, 1), (2, 4),
                                                             (3, 4), (1, 1)).hex()),
            event(198, "S2C", "server", payload_hex=fields((1, 4), (2, 4), (3, 4),
                                                             (0, 1)).hex()),
            event(199, "S2C", "server", payload_hex=fields((1, 4), (0, 1), (1, 1),
                                                             (2, 2), (3, 4), (4, 1),
                                                             (5, 1)).hex()),
            event(203, "S2C", "server", payload_hex=(fields((1, 1), (7, 2), (2, 1),
                                                              (3, 2)) + b"\0" * 28).hex()),
            event(205, "S2C", "server", payload_hex=fields((7, 2), (0, 4), (0, 4)).hex()),
            event(291, "S2C", "server", payload_hex=fields((0, 1)).hex()),
            event(306, "S2C", "server", payload_hex=(fields((12, 1), (1, 2), (2, 2),
                                                              (3, 2), (4, 2), (1, 1),
                                                              (7, 2), (2, 1), (3, 2))
                                                     + b"\0" * 28).hex()),
            event(428, "S2C", "server", payload_hex=fields((2, 2), (0, 1)).hex()),
        ]
        rows = {(r["direction"], r["opcode"]): r for r in self.report(capture(*records))["opcodes"]}
        self.assertEqual(rows["C2S", 81]["frame_annotations"][0]["summary"]["team_selector"], 1)
        self.assertEqual(rows["S2C", 106]["frame_annotations"][0]["summary"]["room_slot"], 2)
        self.assertEqual(rows["S2C", 110]["frame_annotations"][0]["summary"]["team"], 3)
        self.assertEqual(rows["S2C", 117]["frame_annotations"][0]["summary"]["local_map_code"], 213)
        self.assertEqual(rows["S2C", 121]["frame_annotations"][0]["summary"]["row_count"], 1)
        self.assertEqual(rows["S2C", 203]["frame_annotations"][0]["summary"]["object_data_bytes"], 28)
        self.assertEqual(rows["S2C", 428]["frame_annotations"][0]["summary"]["present"], False)
        for opcode in (81, 86, 87, 97, 106, 110, 117, 121, 196, 197, 198, 199, 203, 205, 291, 306, 428):
            direction = "C2S" if opcode == 81 else "S2C"
            self.assertTrue(rows[direction, opcode]["frame_candidate"]["static_provenance"].get("references"))

    def test_r5_truncated_frames_fail_closed(self):
        keys = [("C2S", 81), ("S2C", 86), ("S2C", 87), ("S2C", 97), ("S2C", 106),
                ("S2C", 110), ("S2C", 117), ("S2C", 121), ("S2C", 203),
                ("S2C", 205), ("S2C", 291), ("S2C", 306), ("S2C", 428)]
        for direction, opcode in keys:
            with self.subTest(direction=direction, opcode=opcode):
                annotation = analyzer.classify_frame(direction, opcode, "")
                self.assertEqual(annotation["decode_status"], "truncated")
                self.assertIn("error", annotation)

    def test_wave_x_room_mode_86_87_offsets_are_bounded(self):
        body86 = fields((1, 1), (0x1234, 2), (0xabcdef01, 4),
                        (1, 1), (19, 1), (2, 1), (1, 1))
        body87 = fields((1, 1), (0x1234, 2), (0xaa, 1),
                        (19, 1), (1, 1), (1, 1))
        rows = {(row["direction"], row["opcode"]): row for row in self.report(capture(
            event(86, "S2C", "server", payload_hex=body86.hex()),
            event(87, "S2C", "server", payload_hex=body87.hex()),
        ))["opcodes"]}
        self.assertEqual(rows["S2C", 86]["frame_annotations"][0]["summary"], {
            "opaque": 0xabcdef01, "policy": 1, "result": 1,
            "room_mode": 19, "session": 0x1234, "slot": 2, "tail_bool": True,
        })
        self.assertEqual(rows["S2C", 87]["frame_annotations"][0]["summary"], {
            "policy": 1, "result": 1, "room_mode": 19,
            "session": 0x1234, "tail_bool": True,
        })
        self.assertEqual(rows["S2C", 86]["frame_candidate"]["static_provenance"]["issue"], "#851")
        self.assertEqual(rows["S2C", 87]["frame_candidate"]["static_provenance"]["issue"], "#851")

    def test_wave_x_win_rule_and_f4_b1_anchors(self):
        records = [
            event(110, "S2C", "server"), event(132, payload_hex=""),
            event(153, "S2C", "server"), event(155, "S2C", "server"),
            event(156, "S2C", "server"), event(165, "S2C", "server"),
            event(170, "S2C", "server"),
            event(196, "S2C", "server"), event(197, "S2C", "server"),
            event(198, "S2C", "server"),
            event(23, "S2C", "server"), event(573), event(297, "S2C", "server"),
            event(38), event(109), event(519), event(535),
            event(229, "S2C", "server"), event(235, "S2C", "server"),
            event(201), event(702), event(548), event(69),
        ]
        rows = {(row["direction"], row["opcode"]): row
                for row in self.report(capture(*records))["opcodes"]}
        for key in (("S2C", 110), ("C2S", 132), ("S2C", 153), ("S2C", 155),
                    ("S2C", 156), ("S2C", 165), ("S2C", 170),
                    ("S2C", 196), ("S2C", 197), ("S2C", 198)):
            with self.subTest(key=key):
                candidate = rows[key]["frame_candidate"]
                self.assertEqual(candidate["static_provenance"]["issue"], "#852")
        for key in (("S2C", 23), ("C2S", 573), ("S2C", 297), ("C2S", 38),
                    ("C2S", 109), ("C2S", 519), ("C2S", 535), ("S2C", 229),
                    ("S2C", 235), ("C2S", 201), ("C2S", 702), ("C2S", 548),
                    ("C2S", 69)):
            with self.subTest(key=key):
                self.assertEqual(rows[key]["frame_candidate"]["static_provenance"]["issue"], "#857")

    def test_wave_x_f4_b1_decoders_and_string_redaction(self):
        body519 = fields((7, 1), (2, 1), (0x12345678, 4), (6, 2)) + b"SECRET"
        records = [
            event(297, "S2C", "server", payload_hex=fields((1, 1)).hex()),
            event(573, payload_hex=fields((7, 1)).hex()),
            event(109, payload_hex=fields((1, 1)).hex()),
            event(519, payload_hex=body519.hex()),
        ]
        report = self.report(capture(*records))
        rows = {(row["direction"], row["opcode"]): row for row in report["opcodes"]}
        self.assertEqual(rows["S2C", 297]["frame_annotations"][0]["summary"], {"ok": 1})
        self.assertEqual(rows["C2S", 573]["frame_annotations"][0]["summary"], {"local_index": 7})
        self.assertEqual(rows["C2S", 109]["frame_annotations"][0]["summary"], {"value": 1})
        self.assertEqual(rows["C2S", 519]["frame_annotations"][0]["summary"], {
            "index": 7, "slot": 2, "token": 0x12345678, "string_length": 6,
        })
        self.assertNotIn("SECRET", analyzer.render_report(report))

    def test_wave_x_new_decoders_fail_closed_on_truncation(self):
        for direction, opcode in (("S2C", 86), ("S2C", 87), ("S2C", 297),
                                  ("C2S", 573), ("C2S", 109), ("C2S", 519)):
            with self.subTest(direction=direction, opcode=opcode):
                annotation = analyzer.classify_frame(direction, opcode, "")
                self.assertEqual(annotation["decode_status"], "truncated")
                self.assertIn("error", annotation)
        bad = analyzer.classify_frame("S2C", 297, fields((2, 1)).hex())
        self.assertEqual(bad["decode_status"], "out_of_range")

    def test_wave_z_packet23_shop_headers_and_privacy_safe_summaries(self):
        # #867 documents this literal six-byte zero-record envelope.  The
        # summary contains lengths and counts only, never record/blob bytes.
        zero = analyzer.classify_frame("S2C", 23, "000000000000")
        self.assertEqual(zero["decode_status"], "ok")
        self.assertEqual(zero["summary"], {
            "flag": 0, "record_count": 0, "common_blob_len": 0,
            "body_length": 6, "layout": "zero_record_exact",
        })
        self.assertEqual(analyzer.classify_frame("S2C", 23, "000000")
                         ["decode_status"], "truncated")

        result = analyzer.classify_frame("S2C", 229, (encoded(47, 1) + b"\x00\x01").hex())
        self.assertEqual(result["summary"], {"result": 47, "trailing_bytes": 2})
        purchase = analyzer.classify_frame(
            "C2S", 535, fields((0x12345678, 4), (2, 4)).hex())
        self.assertEqual(purchase["decode_status"], "ok")
        self.assertEqual(purchase["summary"], {
            "stage_context": 0x12345678, "record_count": 2,
        })
        self.assertEqual(analyzer.classify_frame("C2S", 535, encoded(1, 4).hex())
                         ["decode_status"], "truncated")
        self.assertNotIn("payload", analyzer.render_report({"summary": zero["summary"]}))

    def test_wave_z_protocol_anchors_cover_858_866_and_867(self):
        expected = {
            ("S2C", 553): "#858", ("S2C", 418): "#858", ("S2C", 419): "#858",
            ("C2S", 174): "#858", ("C2S", 666): "#858",
            ("S2C", 496): "#866", ("S2C", 644): "#866",
            ("S2C", 730): "#866", ("S2C", 763): "#866", ("C2S", 259): "#866",
            ("S2C", 23): "#867", ("S2C", 229): "#867", ("C2S", 535): "#867",
        }
        for key, issue in expected.items():
            with self.subTest(key=key):
                direction, opcode = key
                self.assertTrue(analyzer.frame_anchor(direction, opcode))
                annotation = analyzer.classify_frame(direction, opcode, "")
                references = annotation["static_provenance"].get("references", [])
                self.assertIn(issue, {row["issue"] for row in references} |
                              {annotation["static_provenance"]["issue"]})
        self.assertFalse(analyzer.frame_anchor("C2S", 175))
        self.assertEqual(analyzer.CUSTOMMAP_SUBTYPES,
                         tuple(range(19, 31)) + tuple(range(32, 39)))

    def test_wave_z_f6_headers_fail_closed_and_redact_tail(self):
        header553 = analyzer.classify_frame(
            "S2C", 553, fields((3, 1), (9, 2), (1, 1)).hex())
        self.assertEqual(header553["decode_status"], "ok")
        self.assertEqual(header553["summary"], {"prefix": 3, "sub_op": 9, "tail_byte": 1})
        header418 = analyzer.classify_frame(
            "S2C", 418, fields((1, 1), (2, 2), (0x1234, 4)).hex() + "deadbeef")
        self.assertEqual(header418["decode_status"], "ok")
        self.assertEqual(header418["summary"]["header_value"], 0x1234)
        self.assertEqual(header418["summary"]["trailing_bytes"], 4)
        for opcode in (553, 418, 419):
            self.assertEqual(analyzer.classify_frame("S2C", opcode, "")
                             ["decode_status"], "truncated")

    def test_wave_m_truncated_frames_are_annotated_without_crashing(self):
        records = [
            event(204, "S2C", "server", payload_hex="00"),
            event(132, payload_hex=""),
            event(180, payload_hex="00"),
            event(219, "S2C", "server", payload_hex=encoded(1, 1).hex()),
            event(225, "S2C", "server", payload_hex=encoded(1, 1).hex()),
            event(317, "S2C", "server", payload_hex=encoded(1, 1).hex()),
            event(566, payload_hex=""),
        ]
        rows = {(row["direction"], row["opcode"]): row
                for row in self.report(capture(*records))["opcodes"]}
        for key in rows:
            with self.subTest(key=key):
                self.assertEqual(rows[key]["frame_annotations"][0]["decode_status"], "truncated")
                self.assertIn("error", rows[key]["frame_annotations"][0])

    def test_wave_m_out_of_range_fields_are_annotated(self):
        records = [
            event(204, "S2C", "server", payload_hex=fields((7, 2), (8, 1)).hex()),
            event(132, payload_hex=fields((1, 4), (7, 2), (0xFFFF, 2)).hex()),
            event(180, payload_hex=fields((7, 2), (6, 2), (13, 1), (0, 1)).hex()),
            event(219, "S2C", "server", payload_hex=encoded(65, 1).hex()),
            event(225, "S2C", "server", payload_hex=encoded(33, 1).hex()),
            event(317, "S2C", "server", payload_hex=fields((2, 1), (0, 1), (0, 4), (0, 4)).hex()),
        ]
        rows = {(row["direction"], row["opcode"]): row
                for row in self.report(capture(*records))["opcodes"]}
        for key in rows:
            with self.subTest(key=key):
                self.assertEqual(rows[key]["frame_annotations"][0]["decode_status"], "out_of_range")
                self.assertIn("error", rows[key]["frame_annotations"][0])

    def test_direct_classifier_rejects_bad_hex_as_data(self):
        annotation = analyzer.classify_frame("C2S", 566, "not-hex")
        self.assertEqual(annotation["decode_status"], "error")
        self.assertIn("payload_hex", annotation["error"])

    def test_jump_table_wire_annotation_uses_case_plus_twenty(self):
        body = fields((100, 4), (2, 1), (300, 4), (400, 4), (5, 1))
        annotation = analyzer.classify_frame("S2C", 197, body.hex())
        self.assertEqual(annotation["status"], "candidate_unmeasured")
        self.assertEqual(annotation["summary"]["case_index"], 177)
        self.assertEqual(annotation["summary"]["fields"], [100, 2, 300, 400, 5])
        self.assertEqual(annotation["decode_status"], "ok")

    def test_raw_and_shifted_case_matches_remain_static(self):
        cases = {9: "0xe6aa90", 80: "0xe6d730", 135: "0xe67640", 136: "0xe67770", 177: "0xe751f0"}
        opcodes = set(cases) | {case + 20 for case in cases} | {185}
        events = [event(op, "S2C", "server") for op in opcodes] + [event(135)]
        rows = self.report(capture(*events))["opcodes"]
        for row in rows:
            opcode = row["opcode"]
            with self.subTest(direction=row["direction"], opcode=opcode):
                self.assertEqual(row["authority_status"], "unknown")
                if row["direction"] == "C2S":
                    self.assertNotIn("f3_jump_table_check", row)
                    continue
                check = row["f3_jump_table_check"]
                self.assertEqual((check["dispatcher_va"], check["jump_table_va"]), ("0xe5d3a0", "0xe5de9c"))
                self.assertEqual((check["raw_opcode"], check["opcode_minus_20"]), (opcode, opcode - 20))
                self.assertEqual(check["wire_mapping_status"], "unknown")
                for key, case in (("raw_case_match", opcode), ("minus_20_case_match", opcode - 20)):
                    anchor = check[key]
                    if case in cases:
                        self.assertEqual((anchor["static_case_label"], anchor["handler_va"]), (case, cases[case]))
                        self.assertEqual(anchor["wire_mapping_status"], "unknown")
                    else:
                        self.assertIsNone(anchor)

    def test_reversed_roles_classify_each_direction_and_explain_the_observations(self):
        shared = [
            event(10, ts_ms=9), event(10, ts_ms=2), event(10, "S2C", "server"),
            event(11), event(11, role="guest"), event(12), event(16, role="guest"),
            event(17, "S2C", "server"), event(18, "S2C", "host"),
            event(19, map_name="MapA"), event(19, role="guest", map_name="MapB"),
        ]
        report = self.report(
            capture(*shared, event(13), event(14, map_name="MapA")),
            capture(*shared, event(13, role="guest"), event(14, map_name="MapB"), event(15),
                    event(17, "S2C", "host")),
        )
        self.assertEqual({(r["direction"], r["opcode"]): r["authority_candidate"] for r in report["opcodes"]}, {
            ("C2S", 10): "follows_host", ("S2C", 10): "server_originated",
            ("C2S", 11): "both_clients", ("C2S", 12): "follows_host",
            ("C2S", 13): "inconclusive", ("C2S", 14): "inconclusive", ("C2S", 15): "inconclusive",
            ("C2S", 16): "inconclusive", ("S2C", 17): "inconclusive", ("S2C", 18): "inconclusive",
            ("C2S", 19): "inconclusive",
        })
        self.assertEqual(report["captures"]["host_a"]["sender_role_layout"]["host"], "client_a")
        self.assertEqual(report["captures"]["host_b"]["sender_role_layout"]["host"], "client_b")
        self.assertEqual(report["opcodes"][0]["observations"]["host_a"], [
            {"map_name": None, "sender_role_counts": {"host": 2}, "first_ts_ms": 2, "last_ts_ms": 9},
        ])
        self.assertTrue(all(row["authority_status"] == "unknown" for row in report["opcodes"]))
        self.assertEqual(set(report["authority_questions"].values()), {"unknown"})
        self.assertEqual(report["authority_questions"]["monster_hp"], "unknown")

    def test_second_capture_is_optional_and_empty_is_not_evidence(self):
        host_a = capture(event(185, "S2C", "server"))
        single = self.report(host_a)
        self.assertNotIn("host_b", single["captures"])
        self.assertEqual(single["opcodes"][0]["authority_candidate"], "inconclusive")
        paired = self.report(host_a, capture())
        self.assertEqual(paired["captures"]["host_b"]["event_count"], 0)
        self.assertEqual(paired["opcodes"][0]["observations"]["host_b"], [])
        self.assertEqual(paired["opcodes"][0]["authority_candidate"], "inconclusive")

    def test_output_rejects_private_data_in_decoded_keys_and_values(self):
        markers = (
            "/" + "home/" + "admin/capture",
            "gateway " + ".".join(("10", "0", "0", "1")) + ".",
            ".".join(("172", "31", "1", "2")),
            ".".join(("192", "168", "1", "2")),
            ".".join(("198", "18", "1", "2")),
            "fd00" + "::1",
            "-----BEGIN RSA " + "PRIVATE KEY-----",
            "-----BEGIN " + "PRIVATE KEY-----",
            "OCID" + "1.synthetic",
        )
        for n, marker in enumerate(markers):
            with self.subTest(marker_index=n):
                with self.assertRaisesRegex(ValueError, "^report contains private data$"):
                    analyzer.render_report({marker: "value"})
                report = self.report(capture(event(1, map_name=marker)))
                with self.assertRaisesRegex(ValueError, "^report contains private data$"):
                    analyzer.render_report(report)

    def test_cli_writes_reproducible_report_and_drops_payload_and_note(self):
        with TemporaryDirectory() as temp, redirect_stdout(io.StringIO()) as stdout:
            host_a, host_b, out = (Path(temp) / name for name in ("a.json", "b.jsonl", "out.json"))
            row = event(633, note="capture note stays local", payload_hex="cafebabe", map_name="눈밭")
            host_a.write_text(json.dumps([row]), encoding="utf-8")
            host_b.write_text(json.dumps(row) + "\n", encoding="utf-8")
            args = ["--host-a", str(host_a), "--host-b", str(host_b)]
            analyzer.main(args)
            analyzer.main([*args, "--out", str(out)])
            self.assertEqual(out.read_bytes(), stdout.getvalue().encode())
            self.assertEqual(json.loads(stdout.getvalue())["opcodes"][0]["authority_candidate"], "follows_host")
            for private in (str(host_a), str(host_b), row["payload_hex"], row["note"]):
                self.assertNotIn(private, stdout.getvalue())

    def test_cli_refuses_to_write_or_echo_private_output(self):
        with TemporaryDirectory() as temp, redirect_stdout(io.StringIO()) as stdout, redirect_stderr(io.StringIO()) as stderr:
            host_a, out = (Path(temp) / name for name in ("a.json", "out.json"))
            marker = "/" + "home/" + "admin/capture"
            # The slash is escaped in the input JSON and decoded before screening.
            host_a.write_text(json.dumps([event(1, map_name=marker)]).replace("/", r"\/"), encoding="utf-8")
            with self.assertRaises(SystemExit) as code:
                analyzer.main(["--host-a", str(host_a), "--out", str(out)])
            self.assertEqual(code.exception.code, 1)
            self.assertIn("report contains private data", stderr.getvalue())
            self.assertNotIn(marker, stderr.getvalue())
            self.assertEqual(stdout.getvalue(), "")
            self.assertFalse(out.exists())

    def test_self_check(self):
        with redirect_stdout(io.StringIO()) as stdout:
            analyzer.main(["--self-check"])
        self.assertEqual(stdout.getvalue(), "F2/F3 capture analyzer self-check OK\n")


if __name__ == "__main__":
    unittest.main()
