"""Offline semantic checks for a fresh 1000/1000 two-client Ranked probe.

Run with python3 -m qa.ranked RUN/runtime MAP. UI/result images need separate review.
"""
import argparse
import json
from pathlib import Path


def require(ok, reason):
    if not ok:
        raise AssertionError(reason)


def check_pair(events, before, after, relogin, expected_map):
    def rows(key):
        return [e for e in events if e["event"] == "native_tls_" + key]

    def delta(key):
        require(after[key][:len(before[key])] == before[key], f"{key}: prior rows changed")
        return after[key][len(before[key]):]

    targets = rows("f6_target519_delivery")
    joins = rows("room_selected")
    require(len(targets) == len(joins) == 2, "need both targets and joins")
    require(all(j["opcode"] == 82 for j in joins), "expected native join82")
    streams = {j["stream_id"] for j in joins}
    require(len(streams) == 2, "two distinct transports required")
    for event in ("room_setup_written", "room_return_refreshed"):
        require({e["stream_id"] for e in rows(event)} == streams, event)
    for stream in streams:
        trace = [e["opcode"] for e in rows("room_s2c")
                 if e["stream_id"] == stream and e["opcode"] in (196, 175, 180)]
        require(trace == [196, 175, 180], f"stream {stream}: {trace}")
    last_return = max(i for i, e in enumerate(events) if e["event"] == "native_tls_room_return_refreshed")
    require(sum(e["event"] == "native_local_lobby_ready" for e in events[last_return + 1:]) >= 2,
            "both relogins required after return")
    match, = delta("matches")
    mid, session, room, name, state, reason = match
    require((name, state, reason) == (expected_map, "complete", "elimination"), "match or map")
    require(all((e["room_session"], e["room_id"]) == (session, room) for e in targets + joins),
            "room mismatch")
    players = delta("players")
    require(len(players) == 2 and {p[4] for p in players} == {"win", "loss"}, "outcomes")
    require({p[3] for p in players} == {0, 5}, "opposing teams")
    require({p[1] for p in players} == {e["recipient"] for e in targets}
            and len({p[1] for p in players}) == 2, "target recipients")
    history = after["rated"]["f6_ranked_history"]
    require(not before["rated"]["f6_ranked_history"] and len(history) == 2
            and history[0][1] == history[1][1], "expected one rating per player for one match")
    ledger = delta("ledger")
    require(len(ledger) == 4, "expected two battle and two ranked payments")
    for match_id, pid, _, _, outcome, exit_kind, _ in players:
        require(match_id == mid and exit_kind == "present", "incomplete roster")
        won = outcome == "win"
        change, battle, bonus = (16, 100, 500) if won else (-16, 30, 150)
        row, = [r for r in history if r[3] == pid]
        require(row[2] == "cajjang_672" and row[5:8] == [int(won), change, 1000 + change], "history")
        require([pid, "match_reward", battle, battle, mid] in ledger
                and [pid, "admin_grant", 0, bonus, None] in ledger, "payment")
        def profile(data):
            return next(r for r in data["rated"]["f6_ranked_ratings"] if r[0] == pid)
        def balance(data):
            return next(r[1:3] for r in data["snapshot"]["players"] if r[0] == pid)
        old, new = profile(before), profile(after)
        require(old[4] == 1000 and new[4] == 1000 + change, "ELO")
        require(new[7:10] == [old[7] + won, old[8] + (not won), old[9]], "win/loss counters")
        exp, gold = balance(before)
        require(balance(after) == [exp + battle, gold + battle + bonus], "balance delta")
        require(balance(relogin) == balance(after) and profile(relogin)[:16] == new[:16],
                "balance or rating changed after relogin")
    require(relogin["rated"]["f6_ranked_history"] == history
            and relogin["ledger"] == after["ledger"], "relogin replayed settlement")
    return {p[1]: p[4] for p in players}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("expected_map")
    args = parser.parse_args()
    folder = args.folder
    evidence = [json.loads((folder / (stage + ".json")).read_bytes())
                for stage in ("events-closed", "joined", "settlement", "relogin")]
    print("Ranked semantic checks:", check_pair(*evidence, expected_map=args.expected_map))
