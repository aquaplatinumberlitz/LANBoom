"""Build a small, deterministic report for an F2/F3 Wine Co-op/PvE probe.

The probe is deliberately treated as evidence, rather than as an oracle for
server authority.  A run can therefore be useful even when it stopped before
the game loaded a map.  ``--check`` is a hygiene check: every run must have a
cleanup receipt with ``scratch_removed`` set to true.
"""

from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import re
import sys
from typing import Any, Iterable


SCHEMA = "kre.f3_coop_probe_report.v1"
GATE = (104, 121, 99, 153)
PVE_OPCODES = (203, 204, 205, 306, 132, 180)
_PRIVATE_PATH = re.compile(r"/home/admin/[^\s\"']*")


def _load(path: Path) -> Any:
    with path.open(encoding="utf-8") as stream:
        return json.load(stream)


def _safe_text(value: Any) -> str:
    text = str(value)
    return _PRIVATE_PATH.sub("<redacted>", text).replace("/home/admin/", "<redacted>/")


def _sanitize(value: Any) -> Any:
    if isinstance(value, dict):
        return {str(k): _sanitize(v) for k, v in value.items()}
    if isinstance(value, list):
        return [_sanitize(v) for v in value]
    if isinstance(value, str):
        return _safe_text(value)
    return value


def _int(value: Any) -> int | None:
    if isinstance(value, bool):
        return None
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def _opcode(value: Any) -> int | None:
    if isinstance(value, int):
        return value
    if isinstance(value, str):
        match = re.search(r"(?:^|[_: ])(\d+)$", value)
        return int(match.group(1)) if match else _int(value)
    return None


def _direction(value: Any) -> str | None:
    if not isinstance(value, str):
        return None
    upper = value.upper().replace("->", "").replace("-", "")
    if "C2S" in upper or upper in {"C", "CLIENT"}:
        return "C2S"
    if "S2C" in upper or upper in {"S", "SERVER"}:
        return "S2C"
    return None


def _iter_run_rows(batch: dict[str, Any]) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    batches = batch.get("batches")
    if isinstance(batches, dict):
        for batch_name in sorted(batches):
            item = batches[batch_name]
            if isinstance(item, dict) and isinstance(item.get("runs"), list):
                for row in item["runs"]:
                    if isinstance(row, dict):
                        rows.append({**row, "_batch": batch_name})
    for key in ("runs", "results"):
        if isinstance(batch.get(key), list):
            rows.extend(row for row in batch[key] if isinstance(row, dict))
    maps = batch.get("maps")
    if isinstance(maps, list):
        rows.extend(row for row in maps if isinstance(row, dict))
    elif isinstance(maps, dict):
        for name in sorted(maps):
            item = maps[name]
            rows.append({"map": name, **item} if isinstance(item, dict) else {"map": name})
    return rows


def _relative_run(row: dict[str, Any]) -> str:
    value = row.get("run") or row.get("path") or row.get("subrun") or row.get("map") or ""
    return _safe_text(str(value).strip("/"))


def _find_file(root: Path, run: str, name: str, map_name: str) -> Path | None:
    candidates = []
    if run:
        candidates.extend((root / run / name, root / Path(run).name / name))
    candidates.append(root / name)
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    # A run name can be absent from a compact synthetic batch.  Keep the
    # fallback deterministic and only accept an unambiguous map-name match.
    matches = sorted(path for path in root.rglob(name) if map_name and map_name in str(path.parent))
    return matches[0] if len(matches) == 1 else None


def _event_records(value: Any) -> list[dict[str, Any]]:
    """Collect explicit event/frame records without treating arbitrary metadata as frames."""
    found: list[dict[str, Any]] = []
    if isinstance(value, dict):
        for key in ("events", "frames", "records", "normalized_events"):
            item = value.get(key)
            if isinstance(item, list):
                found.extend(x for x in item if isinstance(x, dict))
        # Analyzer output stores frame annotations below opcode rows.
        rows = value.get("opcodes")
        if isinstance(rows, list):
            for row in rows:
                if not isinstance(row, dict):
                    continue
                for annotation in row.get("frame_annotations", []):
                    if isinstance(annotation, dict):
                        found.append({**row, **annotation})
        for key, item in value.items():
            if key not in {"events", "frames", "records", "normalized_events", "opcodes"}:
                if isinstance(item, (dict, list)):
                    found.extend(_event_records(item))
    elif isinstance(value, list):
        for item in value:
            if isinstance(item, dict):
                found.extend(_event_records(item))
    return found


def _has_explicit_stream(value: Any) -> bool:
    """Whether a capture contains a complete normalized event stream.

    Analyzer reports also contain bounded ``frame_annotations`` samples. Those
    samples are useful for gate ordering, but must not replace full opcode
    totals from ``batch-summary.json``.
    """
    if isinstance(value, dict):
        for key in ("events", "frames", "records", "normalized_events"):
            if isinstance(value.get(key), list):
                return True
        return False
    return isinstance(value, list)


def _counts_from_value(value: Any, map_name: str) -> tuple[Counter[str], Counter[int], list[dict[str, Any]]]:
    """Return direction/opcode counts, numeric opcode counts, and ordered events."""
    directed: Counter[str] = Counter()
    numeric: Counter[int] = Counter()
    events = _event_records(value)

    def add(direction: str | None, number: int | None, count: int = 1) -> None:
        if number is None:
            return
        count = max(0, count)
        numeric[number] += count
        directed[f"{direction}_{number}" if direction else str(number)] += count

    for event in events:
        event_map = event.get("map_name", event.get("map"))
        if event_map is not None and map_name and str(event_map) != map_name:
            continue
        number = _opcode(event.get("opcode", event.get("wire_opcode", event.get("packet_opcode"))))
        direction = _direction(event.get("direction"))
        add(direction, number)

    # ``kr_f2_f3_capture_analyzer.py`` normally emits opcode rows rather than
    # a flat event list.  Its observations contain one row per map and sender
    # role, so recover counts without inventing timestamps or authority.
    if isinstance(value, dict) and not events and isinstance(value.get("opcodes"), list):
        for row in value["opcodes"]:
            if not isinstance(row, dict):
                continue
            number = _opcode(row.get("opcode", row.get("wire_opcode")))
            direction = _direction(row.get("direction"))
            observations = row.get("observations")
            if number is None or not isinstance(observations, dict):
                continue
            for observation in observations.values():
                if isinstance(observation, list):
                    for item in observation:
                        if not isinstance(item, dict):
                            continue
                        item_map = item.get("map_name", item.get("map"))
                        if item_map is not None and map_name and str(item_map) != map_name:
                            continue
                        role_counts = item.get("sender_role_counts")
                        if isinstance(role_counts, dict):
                            add(direction, number, sum(_int(n) or 0 for n in role_counts.values()))
                elif isinstance(observation, dict):
                    item_map = observation.get("map_name", observation.get("map"))
                    if item_map is not None and map_name and str(item_map) != map_name:
                        continue
                    role_counts = observation.get("sender_role_counts")
                    if isinstance(role_counts, dict):
                        add(direction, number, sum(_int(n) or 0 for n in role_counts.values()))

    # Batch summaries carry counts but usually no timestamps or frame list.
    def walk_counts(item: Any) -> None:
        if not isinstance(item, dict):
            return
        counts = item.get("opcode_counts")
        if isinstance(counts, dict):
            for key, raw in counts.items():
                n = _opcode(key)
                count = _int(raw)
                if n is not None and count is not None:
                    add(_direction(str(key)), n, count)
        for key in ("normalized_event_counts", "event_counts"):
            nested = item.get(key)
            if isinstance(nested, dict):
                for opcode_key, raw in nested.items():
                    n, count = _opcode(opcode_key), _int(raw)
                    if n is not None and count is not None:
                        add(_direction(str(opcode_key)), n, count)
    walk_counts(value if isinstance(value, dict) else {})
    return directed, numeric, events


def _rust_events(path: Path | None, map_name: str) -> tuple[Counter[str], Counter[int], list[dict[str, Any]]]:
    if path is None or not path.is_file():
        return Counter(), Counter(), []
    directed: Counter[str] = Counter()
    numeric: Counter[int] = Counter()
    events: list[dict[str, Any]] = []
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        try:
            item = json.loads(line)
        except json.JSONDecodeError:
            continue
        if not isinstance(item, dict):
            continue
        event_map = item.get("map_name", item.get("map"))
        if event_map is not None and map_name and str(event_map) != map_name:
            continue
        number = _opcode(item.get("opcode", item.get("wire_opcode")))
        if number is None:
            continue
        direction = _direction(item.get("direction"))
        directed[f"{direction}_{number}" if direction else str(number)] += 1
        numeric[number] += 1
        events.append(item)
    return directed, numeric, events


def _gate(observed_counts: Counter[int], events: Iterable[dict[str, Any]]) -> dict[str, Any]:
    ordered: list[int] = []
    event_list = list(events)
    if event_list and all(_int(event.get("ts_ms", event.get("timestamp_ms"))) is not None
                          for event in event_list):
        event_list.sort(key=lambda event: _int(event.get("ts_ms", event.get("timestamp_ms"))) or 0)
    for event in event_list:
        n = _opcode(event.get("opcode", event.get("wire_opcode")))
        if n in GATE and n not in ordered:
            ordered.append(n)
    # With only aggregate counts, presence is all that can be measured.  The
    # canonical order keeps the report useful while retaining the limitation.
    if not ordered:
        ordered = [n for n in GATE if observed_counts[n]]
    missing = [n for n in GATE if n not in ordered]
    return {
        "expected": list(GATE),
        "observed": ordered,
        "complete": not missing and ordered == list(GATE),
        "missing": missing,
    }


def _failure(row: dict[str, Any], gate: dict[str, Any]) -> tuple[str | None, str | None]:
    hold = row.get("server_gate")
    if hold:
        return "server-gate", _safe_text(hold)
    for key in ("failure_stage", "stage", "observed_phase"):
        value = row.get(key)
        if value:
            stage = str(value).lower().replace("_", "-")
            return stage, _safe_text(row.get("error") or value)
    if row.get("error"):
        return "probe", _safe_text(row["error"])
    if not gate["complete"]:
        return "start-gate", "start gate flow incomplete"
    return None, None


def build_report(probe_dir: Path) -> dict[str, Any]:
    batch_path = probe_dir / "batch-summary.json"
    if not batch_path.is_file():
        raise ValueError("missing batch-summary.json")
    batch = _load(batch_path)
    if not isinstance(batch, dict):
        raise ValueError("batch-summary.json must contain an object")
    rows = _iter_run_rows(batch)
    if not rows:
        raise ValueError("batch-summary.json contains no map runs")
    maps: list[dict[str, Any]] = []
    for row in rows:
        map_name = str(row.get("map") or row.get("map_name") or Path(_relative_run(row)).name or "unknown")
        run = _relative_run(row) or map_name
        run_dir = probe_dir / run
        cleanup_path = _find_file(probe_dir, run, "cleanup.json", map_name)
        cleanup = _load(cleanup_path) if cleanup_path else None
        capture_path = _find_file(probe_dir, run, "capture-analyzed.json", map_name)
        capture = _load(capture_path) if capture_path else None
        rust_path = run_dir / "service" / "rust-events.jsonl"
        if not rust_path.is_file() and run_dir.joinpath("rust-events.jsonl").is_file():
            rust_path = run_dir / "rust-events.jsonl"
        if not rust_path.is_file():
            rust_path = None

        directed, numeric, events = _counts_from_value(row, map_name)
        capture_has_explicit_events = False
        if isinstance(capture, (dict, list)):
            c_directed, c_numeric, c_events = _counts_from_value(capture, map_name)
            capture_has_explicit_events = _has_explicit_stream(capture)
            if capture_has_explicit_events:
                # An explicit normalized stream is more precise for opcodes
                # it contains. Keep batch aggregate rows for other opcodes.
                for number in c_numeric:
                    numeric[number] = c_numeric[number]
                    for key in list(directed):
                        if _opcode(key) == number:
                            del directed[key]
                    for key, count in c_directed.items():
                        if _opcode(key) == number:
                            directed[key] += count
                events = c_events
            elif c_events:
                # Bounded analyzer annotations are samples, not totals.
                events.extend(c_events)
            else:
                directed.update(c_directed)
                numeric.update(c_numeric)
        r_directed, r_numeric, r_events = _rust_events(rust_path, map_name)
        if not capture_has_explicit_events:
            directed.update(r_directed)
            numeric.update(r_numeric)
            events.extend(r_events)
        gate = _gate(numeric, events)
        stage, reason = _failure(row, gate)
        cleanup_ok = isinstance(cleanup, dict) and cleanup.get("scratch_removed") is True
        status = str(row.get("status", "")).lower()
        started = status in {"ok", "started-ok", "started_ok", "success"} and stage is None
        if stage == "start-gate" and status in {"ok", "started-ok", "started_ok", "success"}:
            started = False
        outcome = "started-ok" if started else "failed"
        pve = {str(n): numeric[n] for n in PVE_OPCODES if numeric[n]}
        map_report = {
            "run": run,
            "map": map_name,
            "map_code": row.get("map_code"),
            "outcome": outcome,
            "failure": {"stage": stage, "reason": reason} if stage else None,
            "cleanup": {
                "present": cleanup is not None,
                "scratch_removed": cleanup.get("scratch_removed") if isinstance(cleanup, dict) else None,
            },
            "start_gate": gate,
            "pve_coop": {
                "opcode_counts": pve,
                "observed_opcodes": [int(k) for k in pve],
            },
            "normalized_event_counts": {
                "total": sum(directed.values()),
                "by_opcode": dict(sorted(directed.items())),
            },
            "service_events": {
                "present": rust_path is not None,
                "total": sum(r_directed.values()),
                "by_opcode": dict(sorted(r_directed.items())),
            },
        }
        maps.append(map_report)
    maps.sort(key=lambda item: (item["map"], item["run"]))
    cleanup_failures = [item["map"] for item in maps if item["cleanup"]["scratch_removed"] is not True]
    return _sanitize({
        "schema": SCHEMA,
        "maps": maps,
        "summary": {
            "map_count": len(maps),
            "started_ok": sum(item["outcome"] == "started-ok" for item in maps),
            "failed": sum(item["outcome"] == "failed" for item in maps),
            "cleanup_all_scratch_removed": not cleanup_failures,
            "cleanup_failures": cleanup_failures,
        },
    })


def render_markdown(report: dict[str, Any]) -> str:
    lines = ["# F3 Co-op/PvE Wine probe report", "", f"Schema: `{report['schema']}`", ""]
    summary = report["summary"]
    lines.append(f"Maps: {summary['map_count']}; started-ok: {summary['started_ok']}; failed: {summary['failed']}.")
    lines.append("")
    lines.append("| Map | Outcome | Cleanup | Gate | PvE/Co-op opcodes | Failure |")
    lines.append("| --- | --- | --- | --- | --- | --- |")
    for item in report["maps"]:
        failure = item["failure"]
        failure_text = f"{failure['stage']}: {failure['reason']}" if failure else ""
        opcodes = ", ".join(f"{key}={value}" for key, value in item["pve_coop"]["opcode_counts"].items()) or "none"
        lines.append("| {map} | {outcome} | {cleanup} | {gate} | {opcodes} | {failure} |".format(
            map=_safe_text(item["map"]), outcome=item["outcome"],
            cleanup="yes" if item["cleanup"]["scratch_removed"] is True else "NO",
            gate="104 → 121 → 99 → 153" if item["start_gate"]["complete"] else "incomplete",
            opcodes=opcodes, failure=_safe_text(failure_text)))
    lines.extend(["", "Gate order and opcode counts are observations from the supplied evidence; they do not establish original-server authority.", ""])
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe-dir", required=True, type=Path)
    parser.add_argument("--out-json", type=Path)
    parser.add_argument("--out-md", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    try:
        report = build_report(args.probe_dir)
        json_text = json.dumps(report, ensure_ascii=True, indent=2, sort_keys=True) + "\n"
        markdown = render_markdown(report)
        if args.out_json:
            args.out_json.write_text(json_text, encoding="utf-8")
        elif not args.check:
            sys.stdout.write(json_text)
        if args.out_md:
            args.out_md.write_text(markdown, encoding="utf-8")
        if args.check:
            failures = report["summary"]["cleanup_failures"]
            if failures:
                print("cleanup check failed: " + ", ".join(failures), file=sys.stderr)
                return 1
        return 0
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"probe report failed: {_safe_text(exc)}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
