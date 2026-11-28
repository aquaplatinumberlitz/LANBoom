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


def wire_string(data=b""):
    return encoded(len(data), 2) + data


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
            event(132, payload_hex=(fields((16, 4), (7, 2), (0, 2)) + wire_string(b"AB")).hex()),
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

        result = analyzer.classify_frame("S2C", 229, (encoded(47, 1) + encoded(0, 2) * 8).hex())
        self.assertEqual(result["summary"], {
            "result": 47, "period_word_count": 8, "has_item_prefix": False,
        })
        purchase = analyzer.classify_frame(
            "C2S", 535, (fields((0x12345678, 4), (2, 4))
                         + (bytes(34) + wire_string() * 2) * 2).hex())
        self.assertEqual(purchase["decode_status"], "ok")
        self.assertEqual(purchase["summary"], {
            "stage_context": 0x12345678, "record_count": 2, "record_string_lengths": [[0, 0], [0, 0]],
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

    def assert_frame(self, direction, opcode, body, summary, status="ok"):
        frame = analyzer.classify_frame(direction, opcode, body.hex())
        self.assertEqual(frame["decode_status"], status, frame)
        self.assertEqual(frame["summary"], summary)

    def assert_bad_frame(self, direction, opcode, body, status):
        frame = analyzer.classify_frame(direction, opcode, body.hex())
        self.assertEqual(frame["decode_status"], status, frame)
        self.assertIn("error", frame)
        self.assertNotIn("summary", frame)

    def test_wave_ae_f6_553_selects_ui_keys_only_for_known_kinds(self):
        for kind, name in ((1, "Lucci"), (2, "Exp")):
            for phase in (0, 1, 255):
                with self.subTest(kind=kind, phase=phase):
                    start = phase == 1
                    self.assert_frame("S2C", 553, fields((kind, 1), (500, 2), (phase, 1)), {
                        "prefix": kind, "sub_op": 500, "tail_byte": phase, "event_kind": name,
                        "phase": "start" if start else "end",
                        "ui_key": f"LuckyEvent{'Start' if start else 'End'}Msg_{name}",
                    })
        for kind in (0, 3, 255):
            self.assert_frame("S2C", 553, fields((kind, 1), (500, 2), (1, 1)),
                              {"prefix": kind, "sub_op": 500, "tail_byte": 1})
        body = fields((1, 1), (500, 2), (1, 1))
        for cut in range(len(body)):
            self.assert_bad_frame("S2C", 553, body[:cut], "truncated")
        self.assert_bad_frame("S2C", 553, body + b"x", "error")

    def test_wave_ae_f6_lobby_status_selects_the_correct_guarded_tail(self):
        errors = {
            418: {0: "PowerUpKitFail", 2: "PowerUpKitInvenFull", 3: "PowerUpKitUnlimitedFull"},
            419: {0: "InstanceRewardFail", 2: "InstanceRewardInvenFail",
                  3: "InstanceRewardUnlimitedFull", 4: "InstanceRewardFull"},
        }
        extra = encoded(27, 4)
        tail = extra + wire_string(b"sample-text")
        for opcode, keys in errors.items():
            for status in (0, 1, 2, 3, 4, 5, 65535):
                with self.subTest(opcode=opcode, status=status):
                    prefix = fields((1, 1), (status, 2), (17, 4))
                    summary = {"prefix": 1, "sub_op": status, "header_value": 17}
                    if status in keys:
                        summary["ui_key"] = keys[status]
                    if (opcode == 418 and status not in keys) or status == 1:
                        self.assert_frame("S2C", opcode, prefix, summary, "opaque_static_layout")
                        self.assert_frame("S2C", opcode, prefix + tail, {
                            **summary, "extra": 27, "string_length": 11,
                        })
                        for cut in range(1, len(tail)):
                            self.assert_bad_frame("S2C", opcode, prefix + tail[:cut], "truncated")
                        self.assert_bad_frame("S2C", opcode, prefix + tail + b"x", "error")
                        oversized = extra + encoded(analyzer.MAX_DIAGNOSTIC_STRING + 1, 2)
                        self.assert_bad_frame("S2C", opcode, prefix + oversized, "out_of_range")
                    else:
                        self.assert_frame("S2C", opcode, prefix, summary)
                        self.assert_frame("S2C", opcode, prefix + tail,
                                          {**summary, "trailing_bytes": len(tail)})
                    self.assert_bad_frame("S2C", opcode, prefix[:-1], "truncated")

    def test_wave_ae_f6_trigger_and_request_check_guards_and_count(self):
        trigger = fields((24, 1), (255, 1), (334, 2))
        prefix = {"auxiliary_a": 24, "auxiliary_b": 255, "event_id": 334}
        self.assert_frame("S2C", 321, trigger, prefix, "opaque_static_layout")
        self.assert_frame("S2C", 321, trigger + b"entity payload", {
            **prefix, "trailing_bytes": 14,
        }, "opaque_static_layout")
        claim = trigger + fields((400, 2), (120, 2), (2, 2), (3, 2), (10, 2), (4, 2), (11, 2))
        self.assert_frame("C2S", 174, claim, {
            **prefix, "x": 400, "y": 120, "pair_count": 2,
            "cell_samples": [{"y_cell": 3, "x_cell": 10}, {"y_cell": 4, "x_cell": 11}],
        })
        zero = fields((0, 1), (0, 1), (0, 2), (0, 2), (65535, 2), (0, 2))
        self.assert_frame("C2S", 174, zero, {
            "auxiliary_a": 0, "auxiliary_b": 0, "event_id": 0, "x": 0, "y": 65535,
            "pair_count": 0, "cell_samples": [],
        })
        for direction, opcode, body in (("S2C", 321, trigger), ("C2S", 174, claim)):
            for cut in range(len(body)):
                with self.subTest(opcode=opcode, cut=cut):
                    self.assert_bad_frame(direction, opcode, body[:cut], "truncated")
            for bad in (fields((25, 1), (0, 1), (334, 2)), fields((24, 1), (0, 1), (335, 2))):
                self.assert_bad_frame(direction, opcode, bad + body[4:], "out_of_range")
        self.assert_bad_frame("C2S", 174, claim + b"x", "error")
        self.assert_bad_frame("C2S", 174, claim[:8] + encoded(65535, 2), "out_of_range")
        count = analyzer.MAX_EVENT_CELL_SAMPLES + 1
        long_claim = claim[:8] + encoded(count, 2) + fields((3, 2), (10, 2)) * count
        summary = analyzer.classify_frame("C2S", 174, long_claim.hex())["summary"]
        self.assertEqual(summary["pair_count"], count)
        self.assertEqual(len(summary["cell_samples"]), analyzer.MAX_EVENT_CELL_SAMPLES)

    def test_wave_ae_f6_provenance_separates_observed_pin_and_excludes_pc_room(self):
        records = [event(opcode, direction, payload_hex="")
                   for direction, opcode in (("S2C", 321), ("C2S", 174), ("S2C", 553),
                                             ("S2C", 418), ("S2C", 419), ("S2C", 548))]
        report = self.report(capture(*records))
        for row in report["opcodes"]:
            provenance = row["frame_candidate"]["static_provenance"]
            if row["opcode"] == 548:  # Existing plaza range is not a #896 event fallback.
                self.assertEqual(provenance["issue"], "#866")
                continue
            with self.subTest(opcode=row["opcode"]):
                frame = row["frame_annotations"][0]
                self.assertEqual(frame["static_provenance"], provenance)
                self.assertEqual(frame["status"], "candidate_unmeasured")
                self.assertEqual(row["authority_status"], "unknown")
                self.assertEqual(provenance["issue"], "#896")
                self.assertEqual(provenance["idb_identity_status"], "mismatch_expected_pin")
                self.assertEqual(provenance["excluded_by_policy"], ["PCRoomBenefit"])
                evidence = json.loads((analyzer.ROOT / provenance["evidence"]).read_bytes())
                self.assertEqual(provenance["idb_sha256"], evidence["source"]["observed_idb_sha256_before_open"])
                self.assertEqual(provenance["idb_sha256_expected"], evidence["source"]["requested_idb_sha256"])
                self.assertTrue((analyzer.ROOT / provenance["protocol"]).is_file())
                if row["opcode"] != 174:
                    self.assertIn(evidence["dispatch"][str(row["opcode"])]["handler"].lower(),
                                  provenance["locator"])
                if row["opcode"] in (321, 174):
                    self.assertEqual(provenance["trigger_route"], "S2C 321 -> C2S 174 if an entity accepts")
                flipped = "C2S" if row["direction"] == "S2C" else "S2C"
                self.assertIsNone(analyzer.classify_frame(flipped, row["opcode"], ""))
        analyzer.render_report(report)

    def test_wave_ae_choco_selector_frames_decode_only_legal_complete_layouts(self):
        whisper = wire_string(b"recipient") + wire_string(b"message")
        guild = wire_string(b"guild") + encoded(12345, 4)
        shout = fields((2, 1), (3, 1), (4, 1), (5, 1), (2, 1)) + wire_string(b"a") + wire_string(b"bc")
        for direction, opcode, subtype, body, name, details in (
            ("S2C", 730, 6, whisper, "P_CHOCO_WHISPERMSG", {"string_lengths": [9, 7]}),
            ("S2C", 730, 3, whisper, "P_CHOCO_WHISPERMSG", {"string_lengths": [9, 7]}),
            ("C2S", 763, 7, whisper, "P_CHOCO_WHISPERMSG", {"string_lengths": [9, 7]}),
            ("S2C", 730, 4, guild, "P_CHOCO_GUILDCHATMSG", {"string_lengths": [5]}),
            ("C2S", 763, 1, guild, "P_CHOCO_GUILDCHATMSG", {"string_lengths": [5]}),
            ("S2C", 730, 5, shout, "P_CHOCO_SHOUTMSG", {"string_lengths": [1, 2], "entry_count": 2}),
            ("S2C", 730, 0, fields((1, 1), (0, 1)), "P_RES_CHOCO_EVENT", {"flags": [1, 0]}),
            ("S2C", 730, 3, wire_string(b"chat"), "P_CHOCO_CHATMSG", {"string_lengths": [4]}),
        ):
            with self.subTest(opcode=opcode, subtype=subtype, name=name):
                frame = analyzer.classify_frame(direction, opcode, body.hex(), choco_subtype=subtype)
                self.assertEqual(frame["decode_status"], "ok", frame)
                self.assertEqual(frame["status"], "candidate_unmeasured")
                self.assertEqual(frame["static_provenance"]["issue"], "#889")
                self.assertTrue((analyzer.ROOT / frame["static_provenance"]["evidence"]).is_file())
                summary = dict(frame["summary"])
                self.assertRegex(summary.pop("layout_locator"), r"^0x[0-9a-f]+$")
                self.assertEqual(summary, {"packet_class": name, "choco_subtype": subtype, **details})
        self.assert_frame("C2S", 259, wire_string(b"team"), {
            "packet_class": "P_CHOCO_TEAMCHATMSG", "layout_locator": "0x4d6670", "string_lengths": [4],
        })
        self.assert_frame("C2S", 763, whisper, {"body_length": len(whisper)}, "opaque_static_layout")
        self.assert_frame("S2C", 763, whisper, {"body_length": len(whisper)}, "opaque_static_layout")
        self.assertIsNone(analyzer.classify_frame("C2S", 730, whisper.hex()))

    def test_wave_ae_choco_keeps_ambiguous_layouts_opaque_and_rejects_bad_bounds(self):
        ambiguous = wire_string(b"ab") + encoded(1, 1) + wire_string(b"x")
        frame = analyzer.classify_frame("S2C", 730, ambiguous.hex(), choco_subtype=5)
        self.assertEqual(frame["decode_status"], "opaque_static_layout")
        self.assertEqual(frame["summary"], {
            "choco_subtype": 5, "body_length": len(ambiguous),
            "candidate_classes": ["P_CHOCO_GUILDCHATMSG", "P_CHOCO_SHOUTMSG"],
        })
        whisper = wire_string(b"name") + wire_string(b"text")
        cases = [(7, whisper[:cut], "truncated") for cut in range(len(whisper))]
        cases += [(7, whisper + b"x", "error"),
                  (7, encoded(analyzer.MAX_DIAGNOSTIC_STRING + 1, 2), "out_of_range"),
                  (8, whisper, "out_of_range"), (True, whisper, "out_of_range"),
                  (0, wire_string(), "out_of_range"),  # 730 selector 0 is the event.
                  (1, wire_string(b"guild"), "truncated"),
                  (2, bytes(4) + encoded(0, 1), "out_of_range"),
                  (2, bytes(4) + encoded(4, 1), "out_of_range")]
        for subtype, body, status in cases:
            with self.subTest(subtype=subtype, size=len(body), status=status):
                frame = analyzer.classify_frame("S2C", 730, body.hex(), choco_subtype=subtype)
                self.assertEqual(frame["decode_status"], status, frame)
                self.assertNotIn("summary", frame)

    def test_wave_ae_guild_notice_checks_subcommands_and_skips_identifiers(self):
        scalar = encoded(54321, 4)
        strings = wire_string(b"label") + wire_string(b"notice")
        for command, suffix in ((1, scalar * 2), (2, scalar + strings),
                                (3, scalar * 2), (4, scalar * 2 + strings)):
            with self.subTest(command=command):
                body = encoded(command, 1) + suffix
                expected = {"subcommand": command}
                if command in (2, 4):
                    expected["string_lengths"] = [5, 6]
                self.assert_frame("C2S", 614, body, expected)
                self.assert_bad_frame("C2S", 614, body[:-1], "truncated")
                self.assert_bad_frame("C2S", 614, body + b"x", "error")
        self.assert_bad_frame("C2S", 614, encoded(5, 1), "out_of_range")
        self.assert_bad_frame("C2S", 614, encoded(2, 1) + scalar + encoded(4097, 2), "out_of_range")

    def test_wave_ae_messenger_system_ids_are_separate_from_choco_and_wire_opcodes(self):
        evidence_path = analyzer.ROOT / "docs/evidence/content/f5-choco-chat-friend-guild-commands-re.json"
        evidence = json.loads(evidence_path.read_bytes())
        commands = {row["decimal"]: f"friend_{name}" for name, row in evidence["friend"].items()
                    if isinstance(row, dict)}
        commands.update({int(value, 16): f"note_{name}" for name, value in evidence["note"].items()
                         if isinstance(value, str) and value.startswith("0x") and len(value) == 6})
        commands[evidence["guild"]["list"]["decimal"]] = "guild_list"
        self.assertEqual(len(commands), 13)
        for system_id, command in commands.items():
            with self.subTest(system_id=system_id):
                frame = analyzer.classify_messenger_command(system_id, "f00d")
                self.assertEqual(frame["summary"], {
                    "messenger_system_id": system_id, "command": command, "body_length": 2,
                })
                self.assertEqual(frame["decode_status"], "opaque_static_layout")
                self.assertEqual(frame["static_provenance"]["issue"], "#889")
                self.assertEqual(frame["static_provenance"]["idb_sha256"], evidence["source_artifact"]["sha256"])
                self.assertNotIn("wire_opcode", frame)
                self.assertIsNone(analyzer.classify_frame("C2S", system_id, "f00d"))
        for system_id, body, status in (
            (0x4006, "00", "out_of_range"), (0x6007, "", "out_of_range"),
            (True, "", "out_of_range"), (0x6002, "g0", "error"),
            (0x6002, "00" * (analyzer.MAX_CANDIDATE_BODY + 1), "out_of_range"),
        ):
            frame = analyzer.classify_messenger_command(system_id, body)
            self.assertEqual(frame["decode_status"], status)
            self.assertNotIn("summary", frame)

    def test_wave_ae_normalized_report_keeps_social_and_event_payload_private(self):
        markers = ("/" + "home/" + "admin/sample", ".".join(("203", "0", "113", "17")),
                   "2001" + ":db8::17")
        private = " ".join(markers)
        choco = wire_string(private.encode()) + wire_string(b"hidden message")
        messenger = private.encode("utf-16le")
        result = fields((1, 1), (1, 2), (42, 4), (17, 4)) + wire_string(private.encode())
        records = (
            event(730, "S2C", "server", payload_hex=choco.hex(), choco_subtype=6),
            event(1234, messenger_system_id=0x6003, payload_hex=messenger.hex(), note=private),
            event(419, "S2C", "server", payload_hex=result.hex()),
        )
        report = self.report(capture(*records))
        rows = {row["opcode"]: row for row in report["opcodes"]}
        self.assertEqual(rows[730]["frame_annotations"][0]["summary"]["string_lengths"], [len(private), 14])
        self.assertEqual(rows[419]["frame_annotations"][0]["summary"]["string_length"], len(private))
        self.assertNotIn("frame_candidate", rows[1234])
        self.assertEqual(rows[1234]["frame_annotations"][0]["summary"]["command"], "note_process_read_or_delete")
        rendered = analyzer.render_report(report)
        for marker in (*markers, "hidden message", choco.hex(), messenger.hex(), result.hex()):
            self.assertNotIn(marker, rendered)
        for marker in markers:
            with self.assertRaisesRegex(ValueError, "^report contains private data$"):
                analyzer.render_report(self.report(capture(event(1, map_name=marker))))
        for record, error in (
            (event(730, "S2C", choco_subtype=True), "choco_subtype must be an integer"),
            (event(730, choco_subtype=6), "choco_subtype requires a CHOCO selector frame"),
            (event(730, "S2C", choco_subtype=6, messenger_system_id=0x6003), "choco_subtype requires"),
            (event(1234, messenger_system_id="0x6003"), "messenger_system_id must be an integer"),
        ):
            with self.assertRaisesRegex(ValueError, error):
                capture(record)

    def test_wave_ae_messenger_samples_share_the_per_opcode_report_limit(self):
        limit = analyzer.MAX_FRAME_SAMPLES
        bare = event(1234, map_name="First")
        cnm = event(1234, map_name="First", messenger_system_id=0x4001, payload_hex="00")
        more = event(1234, map_name="Second", messenger_system_id=0x6001, payload_hex="00")
        report = self.report(capture(*([bare] * limit), cnm, *([more] * limit)),
                             capture(*([more] * limit)))
        frames = report["opcodes"][0]["frame_annotations"]
        self.assertEqual(len(frames), limit)
        self.assertEqual([frame["summary"]["command"] for frame in frames],
                         ["friend_list"] + ["note_box"] * (limit - 1))
        self.assertTrue(all(frame["capture"] == "host_a" for frame in frames))

    def test_wave_aa_ab_provenance_is_direction_specific_and_unmeasured(self):
        groups = {
            "#875": (("S2C", 175), ("S2C", 180)),
            "#880": (("C2S", 519), ("S2C", 235), ("S2C", 428)),
            "#881": (("C2S", 132), ("C2S", 180), ("S2C", 132), ("S2C", 203),
                     ("S2C", 204), ("S2C", 205), ("S2C", 306)),
            "#884": (("S2C", 110), ("S2C", 182), ("S2C", 185), ("S2C", 186),
                     ("S2C", 212), ("S2C", 351), ("S2C", 353), ("S2C", 357),
                     ("S2C", 659), ("C2S", 159), ("C2S", 182), ("C2S", 229),
                     ("C2S", 231), ("C2S", 236), ("C2S", 256)),
            "#885": (("C2S", 524), ("C2S", 535), ("S2C", 229), ("S2C", 135)),
        }
        report = self.report(capture(*(event(op, direction, payload_hex="")
                                       for keys in groups.values() for direction, op in keys)))
        rows = {(row["direction"], row["opcode"]): row for row in report["opcodes"]}
        for issue, keys in groups.items():
            for key in keys:
                with self.subTest(issue=issue, key=key):
                    row = rows[key]
                    provenance = row["frame_candidate"]["static_provenance"]
                    frame = row["frame_annotations"][0]
                    self.assertEqual(frame["static_provenance"], provenance)
                    self.assertEqual(frame["status"], "candidate_unmeasured")
                    self.assertEqual(row["authority_status"], "unknown")
                    ref = next(ref for ref in [provenance, *provenance.get("references", [])]
                               if ref["issue"] == issue)
                    self.assertTrue((analyzer.ROOT / ref["evidence"]).is_file())
                    self.assertTrue((analyzer.ROOT / ref["protocol"]).is_file())
                    self.assertIn("0x", provenance["locator"])
                    if issue == "#881":
                        self.assertEqual(ref["idb_identity_status"], "mismatch_expected_pin")
                        self.assertNotEqual(ref["idb_sha256_observed"], ref["idb_sha256_expected"])
        for direction, opcode in (("C2S", 204), ("C2S", 175), ("C2S", 428),
                                  ("S2C", 231), ("S2C", 256)):
            self.assertIsNone(analyzer.classify_frame(direction, opcode, ""))
        analyzer.render_report(report)

    def test_wave_aa_result_blob_and_return_control(self):
        blob = encoded_blob(b"opaque result")
        control = fields((0, 1), (1, 1), (0, 1))
        mode = fields((0, 1), (1, 1), (1, 1), (19, 4))
        self.assert_frame("S2C", 175, blob, {"result_blob_bytes": 13})
        self.assert_frame("S2C", 180, control, {"control": 0, "policy": 1, "has_mode": False})
        self.assert_frame("S2C", 180, mode, {"control": 0, "policy": 1, "has_mode": True, "mode": 19})
        self.assert_frame("S2C", 180, control + b"x",
                          {"control": 0, "policy": 1, "has_mode": False, "trailing_bytes": 1},
                          "opaque_static_layout")
        for opcode, body in ((175, blob), (180, mode)):
            for cut in range(len(body)):
                with self.subTest(opcode=opcode, cut=cut):
                    self.assert_bad_frame("S2C", opcode, body[:cut], "truncated")
        self.assert_bad_frame("S2C", 175, blob + b"x", "error")
        self.assert_bad_frame("S2C", 175, encoded(0, 4), "truncated")
        self.assert_bad_frame("S2C", 175, encoded(0xffffffff, 4), "out_of_range")

    def test_wave_aa_mypage_records_guards_and_pet(self):
        equip = fields((7, 1), (2, 1), (0, 4)) + wire_string(b"sample-name")
        self.assert_frame("C2S", 519, equip + fields((3, 1), (4, 1)), {
            "index": 7, "slot": 2, "token": 0, "string_length": 11, "trailing_bytes": 2,
        })
        base = bytes(21) + wire_string(b"sample-one") + wire_string()
        record = encoded(1, 1) + bytes(4) + wire_string(b"sample-two") + wire_string() + base
        projection = fields((2, 1), (1, 1)) + record + encoded(0, 1) + encoded(1, 1)
        self.assert_frame("S2C", 235, projection, {
            "group_count": 2, "record_counts": [1, 0], "extended_record_count": 1, "tail": 1,
        })
        plain = fields((1, 1), (1, 1), (0, 1)) + base
        self.assert_frame("S2C", 235, plain + b"xy" + encoded(0, 1), {
            "group_count": 1, "record_counts": [1], "extended_record_count": 0, "trailing_bytes": 3,
        }, "opaque_static_layout")
        pet = fields((3, 2), (2, 1)) + encoded_blob(b"sample-pet")
        self.assert_frame("S2C", 428, pet, {"room_slot": 3, "present": True, "pet_blob_bytes": 10})
        for direction, opcode, body, status in (
            ("C2S", 519, equip[:-1], "truncated"),
            ("C2S", 519, equip + b"x", "truncated"),
            ("C2S", 519, equip + b"xyz", "out_of_range"),
            ("C2S", 519, equip[:6] + encoded(4097, 2), "out_of_range"),
            ("S2C", 235, projection[:-1], "truncated"),
            ("S2C", 235, projection[:10], "truncated"),
            ("S2C", 235, encoded(65, 1), "out_of_range"),
            ("S2C", 428, pet[:-1], "truncated"),
            ("S2C", 428, fields((26, 2), (0, 1)), "out_of_range"),
            ("S2C", 428, pet[:3] + encoded(0xffffffff, 4), "out_of_range"),
        ):
            with self.subTest(opcode=opcode, status=status):
                self.assert_bad_frame(direction, opcode, body, status)

    def test_wave_aa_pve_known_monaction_tails(self):
        prefix = fields((17, 4), (7, 2))
        tails = {
            0: (wire_string(b"target"), {"target_length": 6}),
            1: (encoded(7, 1), {"value": 7}),
            9: (fields((12, 2), (13, 2)), {"u16_fields": [12, 13]}),
            10: (fields((12, 2), (14, 2)), {"u16_fields": [12, 14]}),
            11: (fields((12, 2), (15, 2)), {"u16_fields": [12, 15]}),
            12: (fields((2, 1), (3, 1)), {"selector": 2, "value": 3}),
            14: (b"", {}),
            27: (fields((1, 2), (2, 2)), {"u16_fields": [1, 2]}),
            32: (encoded(3, 1), {"value": 3}),
            35: (encoded(11, 4), {"value": 11}),
            37: (encoded_blob(b"opaque"), {"blob_bytes": 6}),
        }
        for kind, (tail, summary) in tails.items():
            with self.subTest(kind=kind):
                body = prefix + encoded(kind, 2) + tail
                self.assert_frame("C2S", 132, body, {
                    "owner_or_session": 17, "object_id": 7, "kind": kind, **summary,
                })
                self.assert_bad_frame("C2S", 132, body[:-1], "truncated")
                self.assert_bad_frame("C2S", 132, body + b"x", "error")
        self.assert_bad_frame("C2S", 132, prefix + fields((12, 2), (4, 1), (1, 1)), "out_of_range")
        self.assert_bad_frame("C2S", 132, prefix + fields((35, 2), (0xffffffff, 4)), "out_of_range")
        self.assert_frame("S2C", 132, encoded(3, 1) + b"xyz",
                          {"subtype": 3, "trailing_bytes": 3}, "opaque_static_layout")
        for kind, tail, summary in (
            (0, encoded(5, 1), {"value": 5}),
            (6, fields((16, 1), (3, 1)), {"selector": 16, "value": 3}),
            (8, b"", {}),
            (9, wire_string(b"id"), {"target_length": 2}),
            (10, wire_string(b"id") + fields((1, 4), (2, 4)), {"target_length": 2, "u32_fields": [1, 2]}),
        ):
            with self.subTest(kind=kind):
                body = fields((7, 2), (kind, 2)) + tail
                self.assert_frame("C2S", 180, body, {"object_id": 7, "kind": kind, **summary})
                self.assert_bad_frame("C2S", 180, body[:-1], "truncated")
                self.assert_bad_frame("C2S", 180, body + b"x", "error")

    def test_wave_aa_pve_object_routes_keep_spawn_and_remove_separate(self):
        spawn = fields((1, 1), (512, 2), (4, 1), (65534, 2)) + bytes(28)
        delegation = fields((512, 2), (4, 1))
        remove = fields((512, 2), (9, 4), (10, 4))
        box = fields((12, 1), (2, 2), (3, 2), (65535, 2), (4, 2)) + spawn
        tile = fields((9, 1), (2, 2), (3, 2)) + encoded(5, 1) * 5 + encoded(11, 4)
        spawn_summary = {"stage": 1, "object_id": 512, "owner_slot": 4,
                         "class_selector": -2, "object_data_bytes": 28}
        for opcode, body, summary in (
            (203, spawn, spawn_summary),
            (204, delegation, {"object_id": 512, "owner_slot": 4}),
            (205, remove, {"object_id": 512}),
            (306, box, {"subopcode": 12, "a": 2, "b": 3, "row": -1, "column": 4, **spawn_summary}),
            (306, tile, {"subopcode": 9, "a": 2, "b": 3, "fields": [5] * 5, "value": 11}),
        ):
            with self.subTest(opcode=opcode, size=len(body)):
                self.assert_frame("S2C", opcode, body, summary)
                self.assert_bad_frame("S2C", opcode, body[:-1], "truncated")
                self.assert_bad_frame("S2C", opcode, body + b"x", "error")
        self.assert_bad_frame("S2C", 204, fields((0, 2), (0, 1)), "out_of_range")

    def test_wave_ab_zombie_and_gumiho_component_layouts(self):
        for opcode in (212, 357):
            for sub, tail, expected in (
                (0, fields((3, 1)), {"slot": 3}),
                (2, fields((2, 1), (3, 1)), {"slots": [2, 3]}),
                (3, fields((3, 1), (7, 1)), {"slot": 3, "flag": True}),
                (4, fields((9, 4), (2, 1), (3, 1)), {"value": 9, "field_a": 2, "field_b": 3}),
                (5, fields((9, 4), (2, 1), (3, 1)), {"value": 9, "field_a": 2, "field_b": 3}),
                (6, fields((3, 1), (1, 1), (4, 1), (5, 1), (8, 4)), {"slot": 3, "entry_count": 1}),
                (7, fields((3, 1)), {"slot": 3}),
            ):
                with self.subTest(opcode=opcode, sub=sub):
                    body = encoded(sub, 1) + tail
                    self.assert_frame("S2C", opcode, body, {"subtype": sub, **expected})
                    self.assert_bad_frame("S2C", opcode, body[:-1], "truncated")
                    self.assert_bad_frame("S2C", opcode, body + b"x", "error")
            bonus = fields((8, 1), (1, 1), (42, 4))
            self.assert_frame("S2C", opcode, bonus + b"opaque", {
                "subtype": 8, "slot": 1, "value": 42, "bonus_bytes": 6,
            }, "opaque_static_layout")
            self.assert_bad_frame("S2C", opcode, bonus, "truncated")
        self.assert_frame("S2C", 212, fields((1, 1), (4, 1)), {"subtype": 1, "slot": 4})
        self.assert_frame("S2C", 357, fields((1, 1), (4, 1), (1, 1), (5, 1)), {
            "subtype": 1, "slot": 4, "flag": True, "secondary_slot": 5,
        })
        self.assert_bad_frame("S2C", 357, fields((1, 1), (4, 1), (1, 1)), "truncated")
        self.assert_frame("S2C", 357, fields((9, 1), (4, 1)), {"subtype": 9, "slot": 4})
        self.assert_bad_frame("S2C", 212, fields((9, 1), (4, 1)), "out_of_range")
        self.assert_bad_frame("S2C", 212, fields((0, 1), (26, 1)), "out_of_range")
        for opcode in (182, 236):
            for kind, tail, expected in (
                (0, fields((2, 1), (3, 1)), {"fields": [2, 3]}),
                (2, fields((2, 1), (3, 1), (4, 1)), {"slot": 2, "table_fields": [3, 4]}),
                (3, fields((2, 1), (3, 1), (4, 1)), {"slot": 2, "table_fields": [3, 4]}),
                (4, fields((2, 1), (1, 1)) + bytes(8), {"slot": 2, "entry_count": 1, "entry_bytes": 8}),
                (5, fields((2, 1)), {"slot": 2}),
            ):
                with self.subTest(opcode=opcode, kind=kind):
                    body = encoded(kind, 1) + tail
                    self.assert_frame("C2S", opcode, body, {"kind": kind, **expected})
                    self.assert_bad_frame("C2S", opcode, body[:-1], "truncated")
            self.assert_bad_frame("C2S", opcode, encoded(1, 1), "out_of_range")
            self.assert_bad_frame("C2S", opcode, fields((4, 1), (2, 1), (65, 1)), "out_of_range")

    def test_wave_ab_coloring_and_capong_layouts(self):
        for opcode, subtype, tail, expected in (
            (351, 1, fields((4, 2)), {"token": 4}),
            (351, 2, fields((1, 2), (2, 2), (3, 2), (4, 1), (5, 1), (6, 4), (7, 4)),
             {"key": 1, "x": 2, "y": 3, "color_a": 4, "color_b": 5, "value_a": 6, "value_b": 7}),
            (351, 3, fields((3, 4), (4, 4), (1, 4)) + bytes(8), {"a": 3, "b": 4, "tile_count": 1}),
            (351, 4, fields((5, 4), (6, 4)), {"count_a": 5, "count_b": 6}),
            (351, 5, encoded(1, 2) + bytes(8), {"tile_count": 1}),
            (351, 6, fields((1, 1), (2, 4)), {"slot": 1, "value": 2}),
            (351, 7, fields((1, 1), (2, 4), (3, 4)), {"slot": 1, "stamp": 2, "duration": 3}),
            (353, 0, fields((2, 2), (4, 2), (5, 2)), {"entry_count": 2}),
            (353, 1, fields((4, 4), (5, 4)), {"score_0": 4, "score_1": 5}),
            (353, 2, fields((2, 4)), {"value": 2}),
            (353, 4, fields((1, 2), (2, 2), (3, 4), (4, 4)),
             {"coord_a": 1, "coord_b": 2, "value_a": 3, "value_b": 4}),
            (353, 5, fields((1, 4), (2, 4)), {"object_index": 1, "value": 2}),
            (353, 6, fields((1, 4), (2, 4), (0, 1)), {"value_a": 1, "value_b": 2, "flag": False}),
            (353, 7, fields((1, 4), (2, 4), (3, 4), (1, 1)),
             {"object_index": 1, "coord_a": 2, "coord_b": 3, "flag": True}),
            (353, 8, fields((1, 4), (2, 4)), {"x": 1, "y": 2}),
            (353, 9, fields((1, 4)), {"value": 1}),
        ):
            with self.subTest(opcode=opcode, subtype=subtype):
                body = encoded(subtype, 2) + tail
                self.assert_frame("S2C", opcode, body, {"subtype": subtype, **expected})
                self.assert_bad_frame("S2C", opcode, body[:-1], "truncated")
                self.assert_bad_frame("S2C", opcode, body + b"x", "error")
        for opcode, body in ((351, fields((3, 2), (0, 4), (0, 4), (257, 4))),
                             (351, fields((5, 2), (257, 2))), (353, fields((0, 2), (257, 2))),
                             (351, encoded(0, 2)), (353, encoded(3, 2))):
            self.assert_bad_frame("S2C", opcode, body, "out_of_range")

        for opcode, kind, tail, expected in (
            (229, 1, fields((9, 2), (1, 2), (2, 2)), {"token": 9, "x": 1, "y": 2}),
            (229, 2, fields((1, 4), (2, 4), (3, 4), (4, 4)), {"values": [1, 2, 3, 4]}),
            (231, 2, fields((9, 4), (1, 2), (2, 2)), {"value": 9, "x": 1, "y": 2}),
            (231, 3, fields((9, 4), (8, 4), (1, 2), (2, 2), (0, 1)),
             {"value_a": 9, "value_b": 8, "x": 1, "y": 2, "flag": False}),
        ):
            with self.subTest(opcode=opcode, kind=kind):
                body = encoded(kind, 2) + tail
                self.assert_frame("C2S", opcode, body, {"kind": kind, **expected})
                self.assert_bad_frame("C2S", opcode, body[:-1], "truncated")
                self.assert_bad_frame("C2S", opcode, body + b"x", "error")
                self.assert_bad_frame("C2S", opcode, encoded(0, 2), "out_of_range")

    def test_wave_ab_hamster_rabbit_superfighter_and_shared_frames(self):
        hamster = fields((2, 2), (3, 2), (4, 2), (5, 2), (6, 2))
        shared = fields((2, 1), (3, 1), (12, 4))
        action = fields((2, 1), (7, 1), (8, 4)) + bytes(16)
        roster = {"slot": 2, "a": 3, "b": 4, "key": 5, "value": 6}
        cases = [
            ("S2C", 182, hamster, {**roster, "layout": "hamster"}),
            ("S2C", 182, hamster + encoded(1, 1), {**roster, "layout": "rabbit", "flag": 1}),
            ("S2C", 185, encoded(2, 1), {"selector": 2}),
            ("S2C", 186, shared, {"field_a": 2, "field_b": 3, "value": 12}),
            ("C2S", 159, encoded(2, 1), {"slot": 2}),
            ("C2S", 256, action, {"kind": 2, "token_low_byte": 7, "list_value": 8, "pair_count": 2}),
            ("S2C", 659, fields((21400, 4), (9, 4)) + bytes(10),
             {"command": 21400, "token": 9, "entry_count": 5}),
            ("S2C", 659, fields((21500, 4), (9, 4)), {"command": 21500, "token": 9}),
        ]
        cases += [("S2C", 659, fields((command, 4), (2, 4)), {"command": command, "entity": 2})
                  for command in (2, 21100, 21200)]
        for direction, opcode, body, expected in cases:
            with self.subTest(direction=direction, opcode=opcode, expected=expected):
                self.assert_frame(direction, opcode, body, expected)
                self.assert_bad_frame(direction, opcode, b"", "truncated")
                if opcode != 182 or len(body) == 10:
                    self.assert_bad_frame(direction, opcode, body[:-1], "truncated")
                if opcode not in (182, 256):
                    self.assert_bad_frame(direction, opcode, body + b"x", "error")
        self.assert_bad_frame("S2C", 182, hamster + bytes(2), "error")
        self.assert_bad_frame("S2C", 185, encoded(26, 1), "out_of_range")
        self.assert_bad_frame("C2S", 159, encoded(26, 1), "out_of_range")
        self.assert_bad_frame("C2S", 256, fields((0, 1), (7, 1), (8, 4)), "out_of_range")
        self.assert_bad_frame("C2S", 256, action[:6] + bytes(65 * 8), "out_of_range")
        self.assert_bad_frame("S2C", 659, encoded(3, 4), "out_of_range")

    def test_wave_ab_shop_purchases_and_guarded_gifts(self):
        recipient, message = b"recipient-text", b"message-text"
        private_fields = wire_string(message) + wire_string(b"sample-pass") + wire_string() * 2
        gift_prefix = encoded(3, 4) + wire_string(recipient)
        direct = gift_prefix + private_fields + fields((0, 1), (5, 1), (6, 1))
        retry = gift_prefix + encoded(9, 1) + private_fields + fields((1, 1), (0, 1), (6, 1))
        lengths = [len(recipient), len(message), 11, 0, 0]
        purchase_prefix = fields((99, 4), (1, 4))
        purchase = purchase_prefix + bytes(34) + wire_string(message) + wire_string()
        for body, has_guard in ((direct, False), (retry, True)):
            with self.subTest(has_guard=has_guard):
                self.assert_frame("C2S", 524, body, {
                    "item_key": 3, "string_lengths": lengths, "retry": has_guard,
                    "has_guard_byte": has_guard,
                })
        self.assert_frame("C2S", 535, purchase, {
            "stage_context": 99, "record_count": 1, "record_string_lengths": [[len(message), 0]],
        })
        self.assert_frame("C2S", 535, fields((99, 4), (0, 4)), {
            "stage_context": 99, "record_count": 0, "record_string_lengths": [],
        })
        self.assert_frame("S2C", 135, bytes.fromhex("5a96ca53f1"), {"local_index": 0, "remain_lucci": 100})
        for direction, opcode, body, status in (
            ("C2S", 524, direct[:-1], "truncated"),
            ("C2S", 524, direct + b"x", "error"),
            ("C2S", 524, direct[:-3] + fields((2, 1), (0, 1), (0, 1)), "out_of_range"),
            ("C2S", 524, direct[:4] + encoded(4097, 2), "out_of_range"),
            ("C2S", 535, purchase_prefix, "truncated"),
            ("C2S", 535, purchase[:-1], "truncated"),
            ("C2S", 535, purchase[:42] + encoded(4097, 2), "out_of_range"),
            ("C2S", 535, fields((0, 4), (257, 4)), "out_of_range"),
            ("S2C", 135, fields((0, 1)), "truncated"),
            ("S2C", 135, fields((0, 1), (100, 4), (0, 1)), "error"),
        ):
            with self.subTest(opcode=opcode, status=status):
                self.assert_bad_frame(direction, opcode, body, status)
        report = self.report(capture(event(524, payload_hex=direct.hex()),
                                     event(524, payload_hex=retry.hex()),
                                     event(535, payload_hex=purchase.hex())))
        rendered = analyzer.render_report(report)
        for private in (recipient.decode(), message.decode(), "sample-pass", direct.hex(), purchase.hex()):
            self.assertNotIn(private, rendered)

    def test_wave_ab_shop_result_branches(self):
        period = encoded(10, 2) * 8
        item = fields((1, 1), (17, 4))
        vector = encoded(1, 4) + fields((8, 4), (9, 8))
        for code, tail, has_item, extra in (
            (0, period, False, {}), (2, item + period, True, {}),
            (37, period + vector, False, {"entry_count": 1}), (47, item + period, True, {}),
            (48, item + period + vector, True, {"entry_count": 1}),
        ):
            with self.subTest(code=code):
                self.assert_frame("S2C", 229, encoded(code, 1) + tail, {
                    "result": code, "period_word_count": 8, "has_item_prefix": has_item, **extra,
                })
                # The shortened optional-item form can also look like the
                # list-only header with an oversized count. Both reject it.
                status = "out_of_range" if code == 2 else "truncated"
                self.assert_bad_frame("S2C", 229, encoded(code, 1) + tail[:-1], status)
        confirmation = fields((4, 1), (22, 4)) + wire_string(b"confirm") + wire_string() * 4
        self.assert_frame("S2C", 229, confirmation, {"result": 4, "string_lengths": [7, 0, 0, 0, 0]})
        self.assert_frame("S2C", 229, encoded(4, 1), {"result": 4}, "opaque_static_layout")
        self.assert_bad_frame("S2C", 229, confirmation[:-1], "truncated")
        self.assert_bad_frame("S2C", 229, encoded(47, 1) + b"xy", "truncated")
        self.assert_bad_frame("S2C", 229, encoded(47, 1) + period + vector, "error")
        self.assert_bad_frame("S2C", 229, encoded(48, 1) + period + encoded(257, 4), "out_of_range")
        for code in (6, 9, 15, 24):
            self.assert_frame("S2C", 229, fields((code, 1), (18, 4)), {"result": code, "value": 18})
            self.assert_bad_frame("S2C", 229, encoded(code, 1), "truncated")
        self.assert_frame("S2C", 229, fields((60, 1), (1, 1)), {"result": 60, "multi_buy_ok": True})
        self.assert_bad_frame("S2C", 229, encoded(60, 1), "truncated")
        self.assert_frame("S2C", 229, encoded(70, 1), {"result": 70})
        self.assert_bad_frame("S2C", 229, encoded(70, 1) + b"x", "error")
        self.assert_bad_frame("S2C", 229, encoded(72, 1), "out_of_range")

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
