"""Reconcile consecutive four-seat matches in one saved Wine session."""

import argparse
import json
from collections import Counter
from pathlib import Path

from .cases import FOUR_SEATS, PVP_MAPS


def reconcile(run):
    # A resume can replace the test database. Don't concatenate attempts or
    # skip failed cases just because the surrounding balances happen to match.
    report = json.loads((run / "qa_report.json").read_bytes())
    cases = []
    for key, row in report["cases"].items():
        if key == "CATALOG":
            continue
        if row["recipe"] not in FOUR_SEATS or row["status"] != "PASS" or len(row["attempts"]) != 1:
            raise ValueError(f"{key}: need a single successful four-seat attempt")
        attempt, = row["attempts"]
        cases.append((attempt["start"], row["recipe"], run / attempt["evidence"]))
    if not cases:
        raise ValueError("no four-seat cases")

    totals = Counter()
    matches = set()
    previous = None
    for _, recipe, folder in sorted(cases):
        before = json.loads((folder / "before.json").read_bytes())
        if previous is None:
            initial = {p: (xp, gold) for p, xp, gold, _ in before["players"]}
        elif before != previous:
            raise ValueError(f"{recipe}: balance or items changed between cases; check session boundary")
        files = ["settlement.json"]
        if recipe in ("captain-transfer", "captain-transfer-four-drop"):
            files.insert(0, "first.json")
        for name in files:
            receipt = json.loads((folder / name).read_bytes())
            (mid, arena, status, _), = receipt["matches"]
            if mid in matches or arena != PVP_MAPS[recipe] or status != "complete":
                raise ValueError(f"{recipe}: duplicate or unexpected match {mid}")
            matches.add(mid)
            ledger = receipt["ledger"]
            ids = {row[2] for row in receipt["players"]}
            if (len(receipt["players"]) != 4 or len(ids) != 4 or len(ledger) != 4
                    or {p for _, p, _, _ in ledger} != ids):
                raise ValueError(f"{mid}: missing or duplicate participant or entry")
            for match, pid, xp, gold in ledger:
                if match != mid or xp != gold or xp not in (0, 30, 100):
                    raise ValueError(f"{mid}: invalid payment for player {pid}")
                totals[pid] += xp
        previous = json.loads((folder / "after.json").read_bytes())
        if any(before[k] != previous[k] for k in ("cash", "inventory", "equipped")):
            raise ValueError(f"{recipe}: unrelated changes to cash, items or equipment")
        # Guests may have no player row before their first match.
        actual = {p: (xp, gold) for p, xp, gold, _ in previous["players"]}
        expected = {p: tuple(n + totals[p] for n in initial.get(p, (0, 0))) for p in initial.keys() | totals.keys()}
        if actual != expected:
            raise ValueError(f"{recipe}: cumulative EXP or gold disagrees with receipts")
    return {"rounds": len(matches), "entries": len(matches) * 4, "exp_and_gold_by_player": dict(totals)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", type=Path)
    for path in parser.parse_args().runs:
        print(path.name, json.dumps(reconcile(path), sort_keys=True))
