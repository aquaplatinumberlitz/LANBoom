"""Distinguish a PvP tie on time from two actual deaths. UI text is reviewed separately."""

import time
from concurrent.futures import ThreadPoolExecutor

from .model import advance, check_rewards, placements
from .report import save


def check_draw(batch, guest, host, before, *, timed):
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    opened = host.create()
    if batch.event(opened, "native_tls_room_map_selected")["map_name"] != "Forest07":
        raise FileNotFoundError("need standard Forest07")
    host.team()
    guest.join()
    guest.ready(host)
    start = batch.mark(host.name, "stalemate" if timed else "double-elimination")
    host.start_match(guest)
    pair = (guest, host)
    if timed:
        # Retain the actual map clocks: not every variant uses three minutes.
        for who in pair:
            who.snap("clock-start")
        try:
            batch.event(start, "native_tls_room_s2c", 175, 124)
        except TimeoutError:
            for who in pair:
                who.snap("clock-after-two")
    else:
        batch.mark("AB", "simultaneous-self-trap")
        with ThreadPoolExecutor(2) as pool:
            jobs = [pool.submit(who.hold, "space", 0.16) for who in pair]
            for job in jobs:
                job.result()
    batch.event(start, "native_tls_room_s2c", 175, 72 if timed else 27)
    time.sleep(2)
    frames = [who.frame() for who in pair]
    for who, frame in zip(pair, frames, strict=True):
        who.snap("draw", frame)
        who.state = advance(who.state, "result")
    guest.return_pair(host, start)
    events = batch.events()[start:]
    streams = {}
    for e in events:
        if e["event"] == "native_tls_room_s2c" and e["opcode"] in (196, 175, 180):
            streams.setdefault(e["stream_id"], []).append(e["opcode"])
    info = batch.sql("SELECT id,map_name,state,reason,ended_at-started_at FROM matches WHERE id>?", high)
    players = batch.sql("SELECT player_id,outcome,exit_kind FROM match_players WHERE match_id>?", high)
    ledger = batch.sql(
        "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries WHERE match_id>? AND kind='match_reward'",
        high,
    )
    save(batch.dest / "settlement.json", {"match": info, "players": players, "ledger": ledger, "streams": streams})
    guest.leave()
    host.leave()
    if list(streams.values()) != [[196, 175, 180]] * 2:
        raise AssertionError("missing or repeated start, rank or return")
    expected = 0 if timed else 2
    count, peers, rejected = placements(events)
    deaths = sum(e["event"] == "native_tls_room_request" and e.get("opcode") == 127
                 and e.get("subtype") == 19 for e in events)
    if not timed and count == 2 and not rejected and deaths == 1 and any(
        e.get("opcode") == 127 and e.get("subtype") == 21 for e in events
    ):
        raise FileNotFoundError("one player survived; no simultaneous elimination to score")
    if (count != expected or deaths != expected or rejected
            or peers != (dict.fromkeys(streams, 2) if expected else {})):
        raise AssertionError(f"unexpected placements or deaths: {count}, {peers}, {deaths}")
    ids = batch.cfg["players"]
    if sorted(players) != sorted((p, "draw", "present") for p in ids):
        raise AssertionError("both players must finish with a draw")
    if len(info) != 1 or info[0][1:3] != ("Forest07", "complete"):
        raise AssertionError("expected one completed Forest07 match")

    def balances(state):
        return {p: (xp, gold) for p, xp, gold, _ in state["players"]}

    check_rewards(balances(before), balances(batch.snapshot()), ledger, ids)
    if any((match, xp, gold) != (info[0][0], 50, 50) for match, _, xp, gold in ledger):
        raise AssertionError("wrong draw reward")
    if info[0][3] != ("timeout" if timed else "all_dead"):
        raise AssertionError(f"wrong reason for draw: {info[0][3]}")
    if timed and not 184 <= info[0][4] <= 205:
        raise AssertionError("unexpected stalemate duration")
