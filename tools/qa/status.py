"""Refresh the build-specific counts in docs/qa/STATUS.md from reviewed run IDs."""

import argparse
import json
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

from .cases import registry

STATES = ("PASS", "FAIL", "FLAKY", "BLOCKED", "NOT TESTED")


def verdict(values):
    if "FLAKY" in values or {"PASS", "FAIL"} <= values:
        return "FLAKY"
    if "BLOCKED" in values and "FAIL" not in values:
        return "BLOCKED"
    return next((s for s in STATES if s in values), "NOT TESTED")


def counts(reports, failures):
    cases = {c.id: c for c in registry()}
    seen = defaultdict(set)
    build = None
    language = None
    for report in reports:
        current_language = report["identity"].get("language", "vi")
        if language and language != current_language:
            raise ValueError("mixed QA languages")
        language = current_language
        pins = report["identity"]["inputs"]
        current = pins["server"], pins["player"]
        if not all(current) or (build and current != build):
            raise ValueError("missing or mixed server/player hashes")
        build = current
        for key, row in report["cases"].items():
            if key not in cases:
                continue
            case = cases[key]
            if (row["recipe"], row["steps"], row["expect"]) != (case.recipe, case.steps, case.expect):
                raise ValueError(f"{key}: stale scenario; rerun")
            if row["status"] not in STATES:
                raise ValueError(f"{key}: unfinished run")
            seen[key].add(row["status"])
    for key in failures:
        if key not in cases:
            raise ValueError(key)
        seen[key].add("FAIL")

    lines = []
    for level in ("P0", "P1", "P2", "Tổng"):
        group = [c for c in cases.values() if level in (c.priority, "Tổng")]
        stats = Counter(verdict(seen[c.id]) for c in group)
        done = sum(stats[s] for s in STATES[:3])
        cells = [len(group), sum(bool(c.recipe) for c in group), done, *(stats[s] for s in STATES)]
        lines.append(f"| {level} | " + " | ".join(map(str, cells)) + " |")
    return build, lines



def reviewed(root, selector):
    # A new oracle can invalidate one case without invalidating the
    # other cases in the same client session. Keep selections visible.
    run, sep, key = selector.partition(":")
    if not run or Path(run).name != run or run in (".", ".."):
        raise ValueError("expected local run ID")
    report = json.loads((root / run / "qa_report.json").read_bytes())
    # A diagnostic can modify the extracted CA.exe without changing either
    # input archive. Only stock runs belong in the release counts.
    build_path = root / run / "build.json"
    build = json.loads(build_path.read_bytes()) if build_path.exists() else {}
    if build.get("language", "vi") != report["identity"].get("language", "vi"):
        raise ValueError(f"{run}: unverified runtime language")
    if "experiment" in report["identity"] or (
        "original" in build and build.get("client") != build["original"]
    ):
        raise ValueError(f"{run}: diagnostic client; keep outside the release table")
    if sep:
        if key not in report["cases"] or not any(c.id == key for c in registry()):
            raise ValueError(f"unknown case in {run}: {key}")
        report["cases"] = {key: report["cases"][key]}
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", help="reviewed runs on the same build (run or run:case)")
    parser.add_argument("--fail", action="append", default=[], help="observed failure documented below table")
    args = parser.parse_args()
    common = subprocess.check_output(
        ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], text=True
    )
    root = Path(common.strip()).parent / "local/runs"
    runs = list(dict.fromkeys(args.runs))
    try:
        reports = [reviewed(root, run) for run in runs]
        build, rows = counts(reports, args.fail)
        language = reports[0]["identity"].get("language", "vi").upper()
    except ValueError as exc:
        parser.error(str(exc))
    path = Path("docs/qa/STATUS.md")
    first, rest = path.read_text().split("<!-- counts -->")
    _, last = rest.split("<!-- end counts -->")
    table = [
        f"S1 `{build[0][:12]}` · LANBoom `{build[1][:12]}` · {language} (SHA-256 gói Linux).",
        "",
        "| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
        *rows,
        "",
        "<details><summary>Lô đã đối chiếu</summary>",
        "",
        "Lô: " + ", ".join(f"`{run}`" for run in runs) + ".",
        "FAIL bổ sung: " + (", ".join(sorted(set(args.fail))) or "không") + ".",
        "",
        "</details>",
    ]
    path.write_text(first + "<!-- counts -->\n\n" + "\n".join(table) + "\n\n<!-- end counts -->" + last)


if __name__ == "__main__":
    main()
