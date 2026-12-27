#!/usr/bin/env python3
"""Deterministic 1v1 PvP Smoke Recipe (`PVP-SMOKE-1V1`) contract & fast trace evaluator.

Lifecycle:
  login -> room -> ready -> countdown -> GO -> movement -> bomb ->
  combat interaction -> trap/death -> result -> return room -> round 2 -> relogin

Designed to stay separate from the immutable 207-case historical registry in
`tools/qa/cases.py` (which `test_run_qa.py` pins at 207) and evaluate any
`rust-events.jsonl` trace in <1s without booting Wine.
"""

from __future__ import annotations

import argparse
import json
from dataclasses import dataclass
from pathlib import Path

SMOKE_CASE_ID = "PVP-SMOKE-1V1"
COUNTDOWN_FREEZE_MS = 3000

LIFECYCLE_STEPS = (
    "login",
    "room",
    "ready",
    "countdown",
    "go",
    "move",
    "bomb",
    "combat_interaction",
    "trap_or_death",
    "result_once",
    "return_room",
    "round_2",
    "relogin",
)

VISUAL_ORACLE_SLOTS = {
    "countdown_go": "manual_review",
    "lucci_popup": "manual_review",
    "item_icon": "manual_review",
    "trap_bubble": "manual_review",
    "water_splash": "manual_review",
    "result_banner_win_lose_draw_perfect": "manual_review (client presentation; do not infer PERFECT from rank packet)",
    "result_panel": "manual_review",
    "map_objects": "manual_review",
    "return_to_room": "manual_review",
}


@dataclass(frozen=True)
class SmokeSpec:
    id: str = SMOKE_CASE_ID
    map_name: str = "Forest07"
    players: str = "1v1 (human vs bot or 2 clients)"
    seed: int = 967
    max_seconds: int = 90
    steps: tuple[str, ...] = LIFECYCLE_STEPS


def evaluate_events(events: list[dict], *, countdown_freeze_ms: int = COUNTDOWN_FREEZE_MS) -> dict:
    """Score a `rust-events.jsonl` event stream against PVP-SMOKE-1V1 invariants."""
    go_ts: int | None = None
    timing_available = False
    bombs_before_go = 0
    bombs_total = 0
    combat_events = 0
    trap_or_death = 0
    per_stream_rounds: dict[str, int] = {}
    per_stream_cur_results: dict[str, int] = {}
    per_stream_results_history: dict[str, list[int]] = {}
    disconnects = 0
    packet_errors = 0
    soft_guards = 0
    saw_return_room = False
    saw_lucci_rate_300 = False
    logins = 0

    for ev in events:
        name = str(ev.get("event", ""))
        op = ev.get("opcode")
        ts = ev.get("ts_ms") or ev.get("time_ms")
        sid = str(ev.get("stream_id", "default"))
        if isinstance(ts, (int, float)):
            timing_available = True

        if name in ("native_tls_login_ok", "native_tls_economy_lucci_135_sent") and ev.get("stage", "lobby_enter") == "lobby_enter":
            logins += 1
        if name == "native_tls_lucci_rate_300_sent":
            saw_lucci_rate_300 = True
        if name == "native_tls_room_s2c" and op == 196:
            if per_stream_rounds.get(sid, 0) > 0:
                per_stream_results_history.setdefault(sid, []).append(per_stream_cur_results.get(sid, 0))
                per_stream_cur_results[sid] = 0
            per_stream_rounds[sid] = per_stream_rounds.get(sid, 0) + 1
            go_ts = int(ts) if isinstance(ts, (int, float)) else None
        elif name == "native_tls_room_request" and op == 118:
            bombs_total += 1
            if go_ts is not None and isinstance(ts, (int, float)) and int(ts) - go_ts < countdown_freeze_ms:
                bombs_before_go += 1
        elif name == "native_tls_room_request" and op in (124, 126, 138, 139):
            combat_events += 1
        elif name == "native_tls_room_s2c" and op == 170:
            trap_or_death += 1
            combat_events += 1
        elif name == "native_tls_room_s2c" and op == 175:
            per_stream_cur_results[sid] = per_stream_cur_results.get(sid, 0) + 1
        elif name == "native_tls_room_s2c" and op == 180:
            saw_return_room = True
        elif name == "native_tls_room_soft_guard_ignored":
            soft_guards += 1
        elif "packet_error" in name or name in ("native_tls_room_error", "account_worker_queue_expired"):
            packet_errors += 1
        elif name in ("native_tls_disconnect", "native_tls_stream_closed_error"):
            disconnects += 1

    for sid, cnt in per_stream_rounds.items():
        if cnt > 0:
            per_stream_results_history.setdefault(sid, []).append(per_stream_cur_results.get(sid, 0))

    max_rounds = max(per_stream_rounds.values(), default=0)
    all_result_counts = [c for lst in per_stream_results_history.values() for c in lst]
    saw_any_result = any(c >= 1 for c in all_result_counts)
    no_duplicate_result = bool(all_result_counts) and all(c <= 1 for c in all_result_counts) and saw_any_result

    checks = {
        "has_round_1": max_rounds >= 1,
        "no_bomb_before_go": (bombs_before_go == 0) if timing_available else None,
        "has_bomb": bombs_total >= 1,
        "has_combat_interaction": combat_events >= 1,
        "has_trap_or_death": trap_or_death >= 1,
        "result_once_per_round": no_duplicate_result,
        "zero_packet_errors": packet_errors == 0,
        "zero_soft_guards": soft_guards == 0,
        "zero_disconnects": disconnects == 0,
        "returned_to_room": saw_return_room,
        "round_2_started": max_rounds >= 2,
        "relogin_observed": logins >= 2,
        "lucci_rate_300_sent": saw_lucci_rate_300,
    }
    return {
        "schema": "lanboom-pvp-smoke-eval-v1",
        "case_id": SMOKE_CASE_ID,
        "pass_all_trace_checks": all(v is True for v in checks.values()),
        "timing_available": timing_available,
        "verdict_note": "Trace PASS alone is NOT gameplay PASS; visual_oracle slots must be verified on client frames. When timing_available is false, no_bomb_before_go is null and must be checked via Wine countdown frames.",
        "checks": checks,
        "metrics": {
            "rounds_max_per_stream": max_rounds,
            "streams_seen": len(per_stream_rounds),
            "bombs_total": bombs_total,
            "bombs_before_go": bombs_before_go,
            "combat_events": combat_events,
            "trap_or_death": trap_or_death,
            "results_per_stream": per_stream_results_history,
            "packet_errors": packet_errors,
            "soft_guards": soft_guards,
            "disconnects": disconnects,
            "logins": logins,
        },
        "visual_oracle": VISUAL_ORACLE_SLOTS,
    }


def load_jsonl(path: Path) -> list[dict]:
    out = []
    for line in path.read_text(encoding="utf-8", errors="ignore").splitlines():
        line = line.strip()
        if not line:
            continue
        try:
            obj = json.loads(line)
            if isinstance(obj, dict):
                out.append(obj)
        except ValueError:
            continue
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--eval-events", type=Path, help="path to rust-events.jsonl to evaluate")
    ap.add_argument("--out", type=Path, help="optional JSON output path")
    ap.add_argument("--print-spec", action="store_true", help="print canonical PVP-SMOKE-1V1 spec")
    args = ap.parse_args()

    if args.print_spec or not args.eval_events:
        spec = SmokeSpec()
        print(json.dumps({
            "id": spec.id,
            "map": spec.map_name,
            "players": spec.players,
            "seed": spec.seed,
            "max_seconds": spec.max_seconds,
            "steps": list(spec.steps),
            "visual_oracle": VISUAL_ORACLE_SLOTS,
        }, indent=2, ensure_ascii=False))
        return 0

    report = evaluate_events(load_jsonl(args.eval_events))
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["pass_all_trace_checks"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
