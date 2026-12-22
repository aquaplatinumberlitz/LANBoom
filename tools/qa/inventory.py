"""Inventory all registered QA IDs and de-duplicate historical qa_report evidence."""
import argparse, json
from collections import defaultdict
from pathlib import Path
from .cases import registry

STATES=("PASS","FAIL","BLOCKED","FLAKY","NOT TESTED")
def classify(values):
    values=set(values)
    if "PASS" in values: return "PASS"
    if "FAIL" in values and "BLOCKED" in values: return "FAIL"
    if "FAIL" in values: return "FAIL"
    if "FLAKY" in values: return "FLAKY"
    if "BLOCKED" in values: return "BLOCKED"
    return "NOT TESTED"
def inventory(root, external=None):
    cases={c.id:c for c in registry()}
    statuses=defaultdict(set); evidence=defaultdict(list); reports=0
    for path in sorted(root.glob("*/qa_report.json")):
        try: data=json.loads(path.read_bytes())
        except (OSError,ValueError): continue
        reports+=1
        for key,row in data.get("cases",{}).items():
            if key not in cases or row.get("status") not in STATES: continue
            statuses[key].add(row["status"]); evidence[key].append({"run":path.parent.name,"status":row["status"],"mtime":path.stat().st_mtime,"server":data.get("identity",{}).get("inputs",{}).get("server")})
    rows=[]
    for case in cases.values():
        hist=classify(statuses[case.id]); latest=max(evidence[case.id],key=lambda x:x["mtime"],default=None)
        rows.append({"id":case.id,"priority":case.priority,"recipe":bool(case.recipe),"history":hist,"statuses":sorted(statuses[case.id]),"latest":latest,"runs":len(evidence[case.id])})
    for item in (external or []):
        row=next((r for r in rows if r["id"]==item["id"]),None)
        if row is None: raise ValueError(f"external evidence references unknown ID: {item['id']}")
        row["statuses"].append(item["status"])
        row["history"]=classify(row["statuses"])
        row.setdefault("external",[]).append(item)
    return {"registered":len(rows),"reports":reports,"recipe":sum(r["recipe"] for r in rows),"rows":rows}
def main():
    ap=argparse.ArgumentParser(); ap.add_argument("root",type=Path); ap.add_argument("--json",type=Path); ap.add_argument("--external",type=Path)
    args=ap.parse_args(); external=json.loads(args.external.read_bytes()) if args.external else []
    out=inventory(args.root, external)
    if args.json: args.json.write_text(json.dumps(out,ensure_ascii=False,indent=2)+"\n")
    print(f"reports={out['reports']} registered={out['registered']} recipe={out['recipe']}")
    for level in ("P0","P1","P2"):
        rs=[r for r in out["rows"] if r["priority"]==level]; counts={s:sum(r["history"]==s for r in rs) for s in STATES}
        print(level,len(rs),sum(r["recipe"] for r in rs),counts)
    print("history",{s:sum(r["history"]==s for r in out["rows"]) for s in STATES})
    print("open", ",".join(r["id"] for r in out["rows"] if r["history"]!="PASS"))
if __name__=="__main__": main()
