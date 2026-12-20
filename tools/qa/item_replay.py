"""Verify pinned in-game item evidence without re-running Wine.

This is an evidence-integrity check, not a gameplay oracle.  In particular,
Scanner evidence can prove that a client sent an item-use packet, but cannot
prove hidden-item reveal, range, duration, peer visibility, or round reset.
Those claims remain BLOCKED until a runtime recipe observes them.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
from typing import Any


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _resolve(root: Path, relative: str) -> Path:
    """Resolve a run path from a checkout, or an external evidence root."""
    candidate = root / relative
    if candidate.exists():
        return candidate
    external = Path("/home/admin/boom/repos/boom-kr-server") / relative
    return external


def replay(evidence: Path, root: Path | None = None) -> dict[str, Any]:
    """Return a structured integrity verdict for a pinned item evidence file."""
    root = root or Path(__file__).resolve().parents[2]
    record = json.loads(evidence.read_text(encoding="utf-8"))
    result: dict[str, Any] = {
        "case": record.get("case"),
        "evidence_status": "PASS",
        "gameplay_status": record.get("status", "BLOCKED"),
        "status": "BLOCKED",
        "runs": [],
        "observed_packets": 0,
        "verified_crc_packets": 0,
        "errors": [],
    }
    for source in record.get("source_runs", []):
        run = _resolve(root, source["path"])
        run_result = {"path": source["path"], "files": {}, "packets": 0}
        if not run.is_dir():
            result["evidence_status"] = "BLOCKED"
            result["errors"].append(f"missing source run: {source['path']}")
            result["runs"].append(run_result)
            continue
        for name, expected in source.get("files", {}).items():
            path = run / name
            row = {"path": name, "expected": expected}
            if not path.is_file():
                row["status"] = "BLOCKED"
                result["evidence_status"] = "BLOCKED"
                result["errors"].append(f"missing evidence file: {source['path']}/{name}")
            else:
                actual = _sha256(path)
                row["actual"] = actual
                row["status"] = "PASS" if actual == expected else "FAIL"
                if actual != expected:
                    result["evidence_status"] = "FAIL"
                    result["errors"].append(f"hash mismatch: {source['path']}/{name}")
                if name == "wire.jsonl" and actual == expected:
                    for line_no, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                        try:
                            packet = json.loads(line)
                        except json.JSONDecodeError as exc:
                            result["evidence_status"] = "FAIL"
                            result["errors"].append(f"invalid wire JSON at line {line_no}: {exc}")
                            continue
                        if packet.get("opcode") == 127 and packet.get("dir") == "c2s":
                            result["observed_packets"] += 1
                            run_result["packets"] += 1
                            if packet.get("crc") == "verified":
                                result["verified_crc_packets"] += 1
            run_result["files"][name] = row
        result["runs"].append(run_result)
    if result["evidence_status"] == "PASS" and result["observed_packets"] == 0:
        result["evidence_status"] = "FAIL"
        result["errors"].append("no verified Scanner opcode=127 c2s packet")
    # Never promote this evidence to gameplay PASS; the source record explicitly
    # lists the missing visual/peer/lifecycle observations.
    result["gameplay_status"] = "BLOCKED"
    result["status"] = "BLOCKED" if result["evidence_status"] == "PASS" else result["evidence_status"]
    result["unresolved"] = record.get("unresolved", [])
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence", type=Path,
                        default=Path("docs/qa/golden/item-runtime-evidence.json"))
    parser.add_argument("--root", type=Path, default=None,
                        help="checkout containing local/runs (defaults to this checkout)")
    args = parser.parse_args()
    print(json.dumps(replay(args.evidence, args.root), ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
