#!/usr/bin/env python3
"""LANBoom bounded test batches. See docs/qa/README.md."""

import argparse
import hashlib
import json
import os
import re
import signal
import subprocess
import sys
import time
import traceback
from pathlib import Path

from qa.cases import RUST, Case, registry
from qa.catalog import digest, inspect, require_maps
from qa.model import matrix, monkey, pairs
from qa.report import Report, save

ROOT = Path(__file__).resolve().parents[1]


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def options():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("tier", choices=["T1", "T2", "T3"])
    p.add_argument("--run", required=True, help="unique directory name under common local/runs/")
    p.add_argument("--resume", action="store_true")
    p.add_argument("--retry-failed", action="store_true")
    p.add_argument("--case", action="append", default=[], help="explicit stable ID, repeatable")
    p.add_argument("--lane", choices=["A", "B", "C"])
    p.add_argument("--server", type=Path, help="BoomServer-Linux.tar.gz")
    p.add_argument("--kr", type=Path, default=Path("/home/admin/boom/clients/kr-00967"))
    p.add_argument("--fixture", type=Path, help="private local Wine fixture JSON")
    p.add_argument("--language", choices=("vi", "en", "ko"), default=None,
                   help="runtime language (defaults to fixture language or vi)")
    p.add_argument("--seed", type=int, default=967)
    p.add_argument("--seconds", type=int)
    p.add_argument("--plan", action="store_true", help="write test plan only")
    p.add_argument("--preflight", action="store_true",
                   help="validate fixture UI anchors before starting Wine")
    args = p.parse_args()
    if not re.fullmatch(r"[A-Za-z0-9][\w.-]{0,79}", args.run):
        p.error("invalid run ID")
    if args.tier == "T3" and (args.case or args.lane):
        p.error("T3 cannot exclude mandatory checks; use T2")
    if args.tier == "T1" and args.lane:
        p.error("T1 has no Wine lanes")
    if args.seconds is not None and args.seconds <= 0:
        p.error("budget must be positive")
    return args


def select(args):
    core = [Case("CATALOG", "P0", "data", "", "Compare S1 map and stock inputs")]
    if args.tier != "T2":
        core += [
            Case("L10N", "P1", "data", "", "Check UI text limits"),
            Case("RUST", "P0", "data", "", "Run named regressions; zero matches is an error"),
        ]
    if args.tier != "T1":
        core += [c for c in registry() if not args.lane or c.lane == args.lane]
    unknown = set(args.case) - {c.id for c in core}
    if unknown:
        raise ValueError("unknown case for tier/lane: " + str(sorted(unknown)))
    if args.case:
        selected = {"CATALOG", *args.case}
        if {"BOSS-GAUGE", "BOSS-CLOCK"}.intersection(selected):
            selected.add("BOSS-GOLEM")
        if "SHOP-SELL-NAME" in selected:
            selected.add("SHOP-SELL")
        if "GE-BUG-003" in selected:
            selected.update(("ZOMBIE-CLOCK", "ROLE-MARKER"))
        if {"ZOMBIE-CLOCK", "ROLE-MARKER"} & selected:
            selected.add("ROLE-TIMEOUT")
        core = [c for c in core if c.id in selected]
    # Check the clean Unlock All bag before the first purchase (RC3-14).
    # Preserve registry order for dependent Shop and multiplayer sequences.
    return sorted(core, key=lambda c: (c.lane in ("B", "C"), c.recipe != "empty-bag"))


def static(case, dest, deadline):
    if case.id == "L10N":
        cmd = [sys.executable, "tools/l10n_ui_linter.py"]
    else:
        cmd = [
            "cargo",
            "test",
            "--manifest-path",
            "rust/Cargo.toml",
            "--locked",
            "-p",
            "kr-service",
            "-p",
            "kr-wire",
            "-p",
            "kr-tunnel",
            "--lib",
            "--",
            *RUST.values(),
        ]
    # Cargo may exit on timeout while its test binaries keep running.
    # Give this check its own group so a resume cannot overlap orphans.
    with (
        (dest / "check.log").open("w") as log,
        subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT, start_new_session=True) as proc,
    ):
        try:
            proc.wait(timeout=max(1, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            raise
    if proc.returncode:
        raise AssertionError(f"exit {proc.returncode}; see check.log")
    if case.id == "RUST":
        output = (dest / "check.log").read_text()
        passed = re.findall(r"^test (\S+) \.\.\. ok$", output, re.MULTILINE)
        missing = [k for k, v in RUST.items() if not any(v in name for name in passed)]
        if missing:
            raise AssertionError("no passing test for " + str(missing))
        return f"{len(passed)} Rust tests; server only"
    return "UI limits; no runtime claim"


def main():
    def interrupt(signum, frame):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, interrupt)
    os.umask(0o077)
    os.chdir(ROOT)
    args = options()
    common = Path(git("rev-parse", "--path-format=absolute", "--git-common-dir")).parent
    local = common / "local"
    cases = select(args)
    run = local / "runs" / args.run
    fixture = json.loads(args.fixture.read_bytes()) if args.fixture else {}
    if args.fixture and args.fixture.stat().st_mode & 0o077:
        raise ValueError("private fixture must use chmod 600")
    if args.language and fixture:
        fixture["language"] = args.language
    if args.preflight:
        if not fixture.get("refs"):
            print(json.dumps({"ok": False, "missing": [{"key": "refs", "reason": "fixture has no refs"}]},
                             ensure_ascii=False))
            return 2
        from qa.preflight import required_reference_keys, validate_references

        missing = validate_references(fixture["refs"], cases)
        print(json.dumps({"ok": not missing, "refs": fixture["refs"],
                          "required": list(required_reference_keys(cases)),
                          "missing": missing}, ensure_ascii=False))
        if missing:
            return 2
        if args.tier != "T1":
            from qa.preflight import validate_runtime_environment

            environment_missing = validate_runtime_environment()
            print(json.dumps({"ok": not environment_missing,
                              "environment": environment_missing}, ensure_ascii=False))
            if environment_missing:
                return 2
    language = fixture.get("language", args.language or "vi")
    if language not in ("vi", "en", "ko"):
        raise ValueError("unsupported QA language")
    sources = sorted((ROOT / "tools/qa").glob("*.py")) + [Path(__file__)]
    pins = {
        "server": args.server,
        **{k: Path(fixture[k]) for k in ("player", "db", "refs") if k in fixture},
    }
    pins.update({f"kr{i}": args.kr / f"fxstock{i}.ini" for i in range(4)})
    if fixture and any(case.recipe in {"boom-art", "gear-cycle", "chardeco-layers"} for case in cases):
        fixture["kr"] = args.kr
        pins.update({name: args.kr / name for name in ("CharTE.idx", "CharTE.idd")})
    if fixture.get("refs"):
        pins.update(
            {"image:" + key: Path(ref[0]) for key, ref in json.loads(pins["refs"].read_bytes()).items()}
        )
    hashes = {k: digest(v) if v and v.is_file() else None for k, v in pins.items()}
    identity = {
        "head": git("rev-parse", "HEAD"),
        "tier": args.tier,
        "language": language,
        "seed": args.seed,
        "dirty": hashlib.sha256(git("diff", "HEAD", "--", "rust", "server", "tools").encode()).hexdigest(),
        "runner": hashlib.sha256("".join(map(digest, sources)).encode()).hexdigest(),
        "inputs": hashes,
        "fixture": digest(args.fixture) if args.fixture else None,
        "cases": [c.id for c in cases],
    }
    report = Report(run, identity, args.resume, cases)
    design = matrix()
    save(
        run / "plan.json",
        {
            "pairwise": design,
            "pairs": len(set().union(*(pairs(r) for r in design))),
            "monkey": monkey(args.seed),
            "registry": [vars(c) for c in registry()],
        },
    )
    if args.plan:
        if not args.resume:
            report.coverage({})
        print(run / "plan.json")
        return 0
    limit = {"T1": 180, "T2": 900, "T3": 3600}[args.tier]
    deadline = time.monotonic() + min(args.seconds or limit, limit)
    catalog = json.loads((run / "catalog.json").read_bytes()) if (run / "catalog.json").exists() else {}
    live = None
    unavailable = {}
    # --preflight has already executed the same bounded host probe.
    runtime_environment_checked = bool(args.preflight and args.tier != "T1")
    try:
        for case in cases:
            if time.monotonic() >= deadline:
                break
            row = report.data["cases"][case.id]
            if row["status"] in ("PASS", "FLAKY") or (row["status"] == "FAIL" and not args.retry_failed):
                continue
            dest = report.begin(case)
            returned = False
            try:
                status = "PASS"
                if case.id == "CATALOG":
                    if not hashes["server"]:
                        raise FileNotFoundError("missing --server archive")
                    catalog = inspect(args.server, args.kr)
                    save(run / "catalog.json", catalog)
                    checks = [r["geometry"] for r in catalog["maps"].values()] + [
                        r["data"] for r in catalog["shop"].values()
                    ]
                    if catalog["errors"] or "FAIL" in checks:
                        raise AssertionError("catalog mismatch; see catalog.json")
                    if "BLOCKED" in checks:
                        raise FileNotFoundError("missing KR oracle; see catalog.json")
                    reason = f"{len(catalog['maps'])} map geometries, {len(catalog['shop'])} stock rows"
                elif case.lane == "data":
                    reason = static(case, dest, deadline)
                elif case.recipe in {"boss-gauge", "boss-clock"}:
                    from qa.golem import clock, gauge

                    attempts = report.data["cases"]["BOSS-GOLEM"]["attempts"]
                    if not attempts:
                        raise FileNotFoundError("missing boss round")
                    check = clock if case.recipe == "boss-clock" else gauge
                    status, reason = check(run / attempts[-1]["evidence"], dest)
                    returned = True
                elif case.recipe == "sell-name":
                    from qa.actions import sale_name

                    source = report.data["cases"]["SHOP-SELL"]
                    if source["status"] != "PASS":
                        raise FileNotFoundError("need completed SHOP-SELL evidence")
                    reason = sale_name(run / source["attempts"][-1]["evidence"], dest)
                    returned = True
                elif case.recipe in {"role-clock", "role-marker"}:
                    from qa.role_clock import replay

                    source = report.data["cases"]["ROLE-TIMEOUT"]
                    if source["status"] != "PASS":
                        raise FileNotFoundError("need completed ROLE-TIMEOUT evidence")
                    status, reason = replay(
                        run / source["attempts"][-1]["evidence"], dest, markers=case.recipe == "role-marker"
                    )
                    returned = True
                elif not case.recipe:
                    raise FileNotFoundError(f"manual {case.lane}: {case.expect}; see plan.json")
                else:
                    if not fixture or not hashes["server"]:
                        raise FileNotFoundError("need --fixture and --server")
                    # Do this once, before Batch starts Wine.  The explicit
                    # preflight flag already reports the same diagnostics; this
                    # guard protects callers that omit it and prevents repeated
                    # client boots on a host where namespaces are unavailable.
                    if not runtime_environment_checked:
                        from qa.preflight import validate_runtime_environment

                        environment_missing = validate_runtime_environment()
                        if environment_missing:
                            raise FileNotFoundError(
                                "runtime environment: "
                                + "; ".join(f"{row['key']}: {row['reason']}" for row in environment_missing)
                            )
                        runtime_environment_checked = True
                    # A catalog BLOCKED result is just as decisive as FAIL for
                    # dependent runtime cases: without a pinned package
                    # manifest we cannot safely open Wine or interpret a
                    # gameplay result.  Stop before allocating clients and
                    # preserve the precise catalog blocker in the report.
                    if report.data["cases"]["CATALOG"]["status"] in {"FAIL", "BLOCKED"}:
                        raise FileNotFoundError("package failed preflight")
                    require_maps(case.recipe, catalog)
                    if (dest.parent / "pending").exists():
                        raise FileNotFoundError("reconcile pending transaction before retry")
                    from qa.wine import Batch

                    runtime = Batch
                    if case.lane == "A" and case.recipe != "language-smoke":
                        if language != "vi":
                            raise FileNotFoundError("desktop lane requires VI launcher references")
                        from qa.launcher import Desktop

                        runtime = Desktop
                    if live is not None and type(live) is not runtime:
                        live.close()
                        live = None
                    if live is None:
                        if runtime in unavailable:
                            raise FileNotFoundError("setup failed in " + unavailable[runtime])
                        unavailable[runtime] = case.id
                        try:
                            live = runtime(local, args.server, fixture, run, deadline)
                        except TimeoutError as exc:
                            if case.lane == "A" and case.recipe != "invite":
                                raise FileNotFoundError(f"desktop setup: {exc}") from exc
                            raise
                        del unavailable[runtime]
                    status, reason = live.run(case, dest, args.seed)
                    returned = True
                    if case.recipe == "role-contact" and status == "PASS":
                        required = ("ROLE-TIMEOUT", "ZOMBIE-CLOCK", "ROLE-MARKER")
                        missing = [k for k in required if report.data["cases"][k]["status"] != "PASS"]
                        if missing:
                            status, reason = "BLOCKED", "contact OK; also need " + ", ".join(missing)
            except (FileNotFoundError, ImportError, BlockingIOError) as exc:
                (dest / "exception.txt").write_text(traceback.format_exc(), encoding="utf-8")
                status, reason = "BLOCKED", str(exc)
            except subprocess.TimeoutExpired as exc:
                status, reason = "NOT TESTED", "budget expired"
                if time.monotonic() < deadline:
                    # Do not include arguments: inputs may be private.
                    reason = f"{Path(exc.cmd[0]).name} timed out after {exc.timeout:g}s"
            except TimeoutError as exc:
                if time.monotonic() >= deadline:
                    status, reason = "NOT TESTED", "budget expired"
                else:
                    status, reason = "FAIL", str(exc)
            except (
                AssertionError,
                ValueError,
                OSError,
                RuntimeError,
                subprocess.CalledProcessError,
            ) as exc:
                status, reason = "FAIL", str(exc)
            if live and (
                (not returned and status in ("FAIL", "NOT TESTED"))
                or any(who.state != "lobby" for who in live.clients.values())
            ):
                live.close()
                live = None
            report.end(case, status, reason)
            print(case.id, status, reason, flush=True)
    finally:
        if live:
            live.close()
        report.coverage(catalog)
        report.proof()
        report.flush()
    print(report.file)
    return 1 if any(r["status"] != "PASS" for r in report.data["cases"].values()) else 0


if __name__ == "__main__":
    sys.exit(main())
