"""Inventory all registered QA IDs and de-duplicate historical qa_report evidence."""
import argparse, json
from collections import defaultdict
from pathlib import Path
try:
    from .cases import registry
except ImportError:  # Allow the documented direct-script invocation as well.
    import sys

    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    from qa.cases import registry

STATES=("PASS","FAIL","BLOCKED","FLAKY","NOT TESTED")
DEFAULT_EXTERNAL = Path(__file__).resolve().parents[2] / "docs" / "qa" / "external-evidence.json"
DEFAULT_OVERRIDES = Path(__file__).resolve().parents[2] / "docs" / "qa" / "current-verdict-overrides.json"


def _next_action(row):
    """Give an actionable disposition without changing the verdict."""
    statuses = set(row["statuses"])
    if "FAIL" in statuses:
        return "triage the reproducible failure, then rerun the original and related cases"
    if "BLOCKED" in statuses:
        return "resolve the recorded fixture/oracle/environment blocker, then rerun the original"
    if not row["recipe"]:
        return "add a bounded recipe/fixture or record a manual probe"
    if not statuses:
        return "schedule the first runtime attempt"
    return "schedule the next runtime attempt"


def audit_rows(rows):
    """Return a compact work queue for IDs without a historical PASS.

    This is deliberately derived from the registry and reports.  It never
    changes a verdict and keeps retry rows collapsed to one ID, so the queue
    can be used to select the next efficient batch without inflating coverage.
    """
    out=[]
    for row in rows:
        if row["history"] == "PASS":
            continue
        statuses=sorted(set(row["statuses"]))
        if not statuses:
            disposition="unseen"
        elif "FAIL" in statuses:
            disposition="attempted-fail"
        elif "BLOCKED" in statuses:
            disposition="attempted-blocked"
        else:
            disposition="planned-only"
        out.append({
            "id": row["id"],
            "priority": row["priority"],
            "recipe": row["recipe"],
            "history": row["history"],
            "statuses": statuses,
            "runs": row["runs"],
            "disposition": disposition,
            "next": _next_action({**row, "statuses": statuses}),
        })
    priority_order = {"P0": 0, "P1": 1, "P2": 2}
    disposition_order = {
        "attempted-fail": 0,
        "attempted-blocked": 1,
        "unseen": 2,
        "planned-only": 3,
    }
    return sorted(
        out,
        key=lambda row: (
            priority_order.get(row["priority"], 99),
            disposition_order.get(row["disposition"], 99),
            row["recipe"] is False,
            row["id"],
        ),
    )
def classify(values):
    values=set(values)
    if "PASS" in values: return "PASS"
    if "FAIL" in values and "BLOCKED" in values: return "FAIL"
    if "FAIL" in values: return "FAIL"
    if "FLAKY" in values: return "FLAKY"
    if "BLOCKED" in values: return "BLOCKED"
    return "NOT TESTED"

def _summary(rows):
    """Return one verdict per registered ID and enforce the denominator invariant."""
    levels = {}
    for level in ("P0", "P1", "P2"):
        selected = [row for row in rows if row["priority"] == level]
        counts = {state: sum(row["history"] == state for row in selected) for state in STATES}
        if sum(counts.values()) != len(selected):
            raise AssertionError(f"{level} verdicts do not cover all registered IDs")
        tested = counts["PASS"] + counts["FAIL"] + counts["FLAKY"]
        levels[level] = {"registered": len(selected), "recipe": sum(row["recipe"] for row in selected),
                         "tested": tested, **counts}
    total = {state: sum(row["history"] == state for row in rows) for state in STATES}
    if sum(total.values()) != len(rows):
        raise AssertionError("verdicts do not cover all registered IDs")
    if sum(levels[level]["registered"] for level in levels) != len(rows):
        raise AssertionError("priority partition does not cover all registered IDs")
    tested = total["PASS"] + total["FAIL"] + total["FLAKY"]
    return {"levels": levels, "total": {"registered": len(rows), "tested": tested, **total}}


def _metrics(rows):
    """Expose ID-level progress without counting retries as extra cases."""
    first_tested = sorted(
        row["id"] for row in rows if row.get("first_tested_run") is not None
    )
    pass_ids = sorted(row["id"] for row in rows if row["history"] == "PASS")
    return {
        "first_tested_ids": first_tested,
        "first_tested": len(first_tested),
        "pass_ids": pass_ids,
        "pass_ids_count": len(pass_ids),
        "open_ids": sorted(row["id"] for row in rows if row["history"] != "PASS"),
    }

def _candidate_value(data, key):
    """Read a stable build identity from the slightly different report schemas."""
    identity = data.get("identity", {})
    inputs = identity.get("inputs", {}) if isinstance(identity, dict) else {}
    if key == "server":
        return inputs.get("server") or inputs.get("server_archive")
    if key == "client":
        return inputs.get("client") or inputs.get("player")
    if key == "fixture":
        return identity.get("fixture") or data.get("fixture") or inputs.get("fixture")
    return inputs.get(key) or data.get(key)


def _matches_candidate(data, candidate):
    if not candidate:
        return True
    return all(_candidate_value(data, key) == value for key, value in candidate.items())


def _registered_cases():
    """Load the registry without silently collapsing duplicate IDs."""
    rows = list(registry())
    seen = set()
    duplicates = set()
    for case in rows:
        if case.id in seen:
            duplicates.add(case.id)
        seen.add(case.id)
    duplicates = sorted(duplicates)
    if duplicates:
        raise AssertionError("duplicate registered QA ID(s): " + ", ".join(duplicates))
    return rows


def inventory(root, external=None, candidate=None, overrides=None):
    cases={c.id:c for c in _registered_cases()}
    statuses=defaultdict(set); evidence=defaultdict(list); reports=0
    candidate_reports = 0
    for path in sorted(root.glob("*/qa_report.json")):
        try: data=json.loads(path.read_bytes())
        except (OSError,ValueError): continue
        reports+=1
        if not _matches_candidate(data, candidate):
            continue
        candidate_reports += 1
        for key,row in data.get("cases",{}).items():
            if key not in cases or row.get("status") not in STATES: continue
            statuses[key].add(row["status"]); evidence[key].append({"run":path.parent.name,"status":row["status"],"mtime":path.stat().st_mtime,"server":data.get("identity",{}).get("inputs",{}).get("server")})
    rows=[]
    for case in cases.values():
        latest=max(evidence[case.id],key=lambda x:x["mtime"],default=None)
        # Candidate verdicts describe the latest attempt on that exact build.
        # Keep cumulative status sets for audit/history, but let a later
        # harness BLOCKED disposition supersede an earlier raw FAIL in the
        # current-candidate table.  Historical inventory remains cumulative.
        hist=classify([latest["status"]]) if candidate and latest else classify(statuses[case.id])
        tested_evidence = [e for e in evidence[case.id] if e["status"] in {"PASS", "FAIL", "FLAKY"}]
        first_tested = min(tested_evidence, key=lambda x:x["mtime"], default=None)
        rows.append({"id":case.id,"priority":case.priority,"recipe":bool(case.recipe),"history":hist,"statuses":sorted(statuses[case.id]),"latest":latest,"first_tested_run": first_tested["run"] if first_tested else None,"runs":len(evidence[case.id])})
    # External evidence is cumulative by design. It has no report identity and
    # therefore must never leak into an exact candidate verdict.
    for item in (() if candidate else (external or [])):
        if item.get("status") not in STATES:
            raise ValueError(f"external evidence has invalid status for {item.get('id')}: {item.get('status')}")
        row=next((r for r in rows if r["id"]==item["id"]),None)
        if row is None: raise ValueError(f"external evidence references unknown ID: {item['id']}")
        row["statuses"].append(item["status"])
        row["history"]=classify(row["statuses"])
        row.setdefault("external",[]).append(item)
        if item["status"] in {"PASS", "FAIL", "FLAKY"} and row.get("first_tested_run") is None:
            row["first_tested_run"] = item.get("scope", "external")
    # A semantic audit may supersede a raw PASS without deleting its evidence.
    # Overrides are deliberately ignored for exact-candidate views: those views
    # must continue to describe the latest report on the selected build.
    if not candidate and overrides:
        for item in overrides:
            if item.get("status") not in STATES:
                raise ValueError(f"verdict override has invalid status for {item.get('id')}: {item.get('status')}")
            row = next((r for r in rows if r["id"] == item.get("id")), None)
            if row is None:
                raise ValueError(f"verdict override references unknown ID: {item.get('id')}")
            row["history"] = item["status"]
            row["override"] = item
    for row in rows:
        # A retry is evidence, not another verdict cell.  Keep the raw run
        # count while making the status list deterministic and duplicate-free.
        row["statuses"] = sorted(set(row["statuses"]))
    summary = _summary(rows)
    return {"registered":len(rows),"reports":reports,"candidate_reports":candidate_reports,
            "candidate":candidate or {},"recipe":sum(r["recipe"] for r in rows),"rows":rows,
            "summary":summary,"metrics":_metrics(rows),"audit":audit_rows(rows)}
def main():
    ap=argparse.ArgumentParser(); ap.add_argument("root",type=Path); ap.add_argument("--json",type=Path); ap.add_argument("--external",type=Path); ap.add_argument("--overrides",type=Path)
    ap.add_argument("--candidate",type=Path, help="JSON identity filter; only exact matching reports form the current verdict")
    ap.add_argument("--focus", action="append", default=[], help="print an audit row for this registered ID (repeatable)")
    ap.add_argument("--audit", action="store_true", help="print the open-ID work queue with next actions")
    args=ap.parse_args()
    external_path = args.external or (DEFAULT_EXTERNAL if DEFAULT_EXTERNAL.is_file() else None)
    external=json.loads(external_path.read_bytes()) if external_path else []
    overrides_path = args.overrides or (DEFAULT_OVERRIDES if DEFAULT_OVERRIDES.is_file() else None)
    overrides=json.loads(overrides_path.read_bytes()) if overrides_path else []
    candidate=json.loads(args.candidate.read_bytes()) if args.candidate else None
    out=inventory(args.root, external, candidate, overrides)
    if args.json: args.json.write_text(json.dumps(out,ensure_ascii=False,indent=2)+"\n")
    print(f"reports={out['reports']} candidate_reports={out['candidate_reports']} registered={out['registered']} recipe={out['recipe']}")
    for level in ("P0","P1","P2"):
        row = out["summary"]["levels"][level]
        print(level,row["registered"],row["recipe"],"tested",row["tested"],{s:row[s] for s in STATES})
    print("history",out["summary"]["total"] | {"recipe":out["recipe"]})
    print("metrics", {k: out["metrics"][k] for k in ("first_tested", "pass_ids_count")})
    print("open", ",".join(r["id"] for r in out["rows"] if r["history"]!="PASS"))
    if args.audit or args.focus:
        selected = out["audit"] if not args.focus else [r for r in out["audit"] if r["id"] in set(args.focus)]
        known = {r["id"] for r in out["rows"]}
        missing = sorted(set(args.focus) - known)
        for row in selected:
            print("audit", row["id"], row["priority"],
                  "recipe=" + ("yes" if row["recipe"] else "no"),
                  "history=" + row["history"],
                  "statuses=" + (",".join(row["statuses"]) or "none"),
                  "runs=" + str(row["runs"]), row["next"])
        if missing:
            raise SystemExit("unknown focus ID(s): " + ", ".join(missing))
if __name__=="__main__": main()
