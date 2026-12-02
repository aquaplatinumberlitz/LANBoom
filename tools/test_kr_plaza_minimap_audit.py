import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

from tools import kr_plaza_minimap_audit as audit


def write_fixture(root, pack, name, payload, size=None):
    # Versioned IDX with one row, encrypted by the running XOR used in KR.
    label = name.encode("ascii")
    plain = struct.pack("<4I", 0, 1, 1, len(label)) + label
    plain += struct.pack("<4I", 0, len(payload) if size is None else size, 0, 0)
    previous = 0
    cipher = bytearray()
    for offset in range(0, len(plain), 4):
        block = plain[offset:offset + 4]
        word = int.from_bytes(block, "little")
        mask = (1 << (8 * len(block))) - 1
        cipher.extend(((word ^ previous) & mask).to_bytes(len(block), "little"))
        previous = word
    (root / f"{pack}.idx").write_bytes(cipher)
    (root / f"{pack}.idd").write_bytes(payload)


class PlazaMinimapAuditTests(unittest.TestCase):
    def test_pack_fixture_distinguishes_map_and_missing_sprite(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            data = b"map fixture"
            write_fixture(root, "FxMap", "map/square01", data)
            report = audit.scan_packs(root, ("Map/Square01", "Square/SQ_MiniMapIconMy"))
            found, missing = report["assets"]
            self.assertEqual(report["packs"][0]["entries"], 1)
            self.assertEqual(found["matches"], [{
                "pack": "FxMap", "entry": "map/square01", "bytes": len(data),
                "decoded_sha256": hashlib.sha256(data).hexdigest(),
            }])
            self.assertEqual(missing["matches"], [])
            self.assertEqual(json.loads(audit.render(report)), report)

    def test_rejects_truncated_or_unpaired_pack(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write_fixture(root, "FxMap", "Map/Square01", b"x", size=2)
            with self.assertRaisesRegex(ValueError, "vượt giới hạn"):
                audit.scan_packs(root)
            (root / "FxMap.idd").unlink()
            with self.assertRaisesRegex(ValueError, "Thiếu cặp"):
                audit.scan_packs(root)

    def test_write_cannot_target_an_input_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            output = root / "report.json"
            with patch.object(audit, "REPORT", output), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as failure:
                    audit.main(["--client", str(root), "--unpacked-pe", str(root / "ca.exe"), "--write"])
            self.assertEqual(failure.exception.code, 2)
            self.assertFalse(output.exists())

    def test_sourced_kr_pack_scan_is_read_only_when_available(self):
        default = Path(__file__).resolve().parents[3] / "clients" / "kr-00967"
        root = Path(os.environ.get("BOOM_KR00967_CLIENT", default))
        if not root.is_dir():
            self.skipTest("Không có thư mục client KR 00967.")

        def input_state():
            return {p.name: (p.stat().st_mtime_ns, p.stat().st_size)
                    for p in [root / "CA.exe", *root.glob("*.idx"), *root.glob("*.idd")]}

        before = input_state()
        result = audit.audit(root)
        self.assertEqual(input_state(), before)
        checked = json.loads(audit.REPORT.read_text(encoding="utf-8"))
        self.assertEqual(result["packs"], checked["packs"])
        self.assertEqual(result["assets"], checked["assets"])
        hits = {row["name"]: row["matches"] for row in result["assets"]}
        self.assertFalse(any(hits[name] for name in audit.SPRITES))
        self.assertEqual(hits["Map/Square01"][0]["pack"], "FxMap")
        self.assertEqual(hits["Etc/Square01_mm"][0]["pack"], "FxMap")


if __name__ == "__main__":
    unittest.main()
