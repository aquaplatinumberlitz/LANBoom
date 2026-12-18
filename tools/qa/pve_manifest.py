"""Validate semantic PVE evidence collected in isolated Wine runs.

The runner keeps a single ``PVE-MOBS`` case for the user-facing coverage
matrix. This small replay check lets us combine independently completed
objectives without treating a flaky cross-objective lobby transition as a
gameplay PASS.
"""

import argparse
import json
from pathlib import Path


def load(run):
    report = json.loads((run / "qa_report.json").read_bytes())
    case = report["cases"].get("PVE-MOBS")
    if case is None:
        raise ValueError(f"{run}: missing PVE-MOBS report")
    attempts = case.get("attempts", [])
    if not attempts:
        raise ValueError(f"{run}: no PVE-MOBS attempt")
    evidence = run / attempts[-1]["evidence"]
    semantic = evidence / "semantic.json"
    if not semantic.is_file():
        raise ValueError(f"{run}: missing semantic.json")
    payload = json.loads(semantic.read_bytes())
    checks = payload.get("checks", [])
    if not checks or any(row.get("status") != "PASS" for row in checks):
        raise ValueError(f"{run}: semantic checks are incomplete")
    return report, case, evidence, payload


def build(runs):
    loaded = [load(path) for path in runs]
    identities = [item[0]["identity"] for item in loaded]
    keys = ("server", "player", "db", "refs")
    for key in keys:
        values = {identity["inputs"].get(key) for identity in identities}
        if len(values) != 1:
            raise ValueError(f"input hash differs for {key}: {sorted(values)}")
    checks = []
    for report, case, evidence, payload in loaded:
        checks.extend(
            {"run": str(evidence), "raw_status": case["status"], **row}
            for row in payload["checks"]
        )
    names = {row["name"] for row in checks}
    required = {"spawn-ai", "damage-and-sync", "objective-loss", "objective-win"}
    if not required <= names:
        raise ValueError(f"missing semantic checks: {sorted(required - names)}")
    return {
        "id": "PVE-MOBS",
        "component_status": "PASS",
        "direct_chain_status": "FLAKY_OR_BLOCKED",
        "limitation": "Components pass in isolated Wine objectives; the stable single-Batch chain remains unclosed.",
        "build": {key + "_sha256": identities[0]["inputs"][key] for key in keys},
        "checks": checks,
        "source_runs": [
            {"run": str(path), "raw_status": case["status"], "evidence": str(evidence)}
            for path, (_, case, evidence, _) in zip(runs, loaded, strict=True)
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("run", type=Path, nargs="+")
    args = parser.parse_args()
    value = build(args.run)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")
    print(args.out)


if __name__ == "__main__":
    main()
