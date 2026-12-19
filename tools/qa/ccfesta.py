"""Play one Festa round at the 100-point promotion boundary on a private S1."""

import time

from .custom_map import _has_event, _wait_event
from .report import save


def _profile(batch, pid):
    rows = batch.sql(
        "SELECT grade,points,wins,play_count,play_time_sec,vote_tickets,i.quantity "
        "FROM f6_ccfesta_profiles f LEFT JOIN player_inventory i "
        "ON i.player_id=f.player_id AND i.sku_id='kr-item-991020' WHERE f.player_id=?", pid)
    if len(rows) != 1:
        raise AssertionError("missing Festa profile")
    return rows[0]


def _enter(batch, who):
    who.screen("lobby")
    start = batch.mark(who.name, "enter-festa")
    who.click(85, 226)
    stream = batch.event(start, "native_tls_festa_auto_create_15", 84)["stream_id"]
    _wait_event(batch, start, "native_tls_room_setup_written", stream_id=stream)
    who.screen("bot_host")
    who.state = "room"
    return stream


def _timeline(rows, stream):
    steps = []
    for e in rows:
        if e.get("stream_id") != stream:
            continue
        name, op = e["event"], e.get("opcode")
        if name == "native_tls_room_start_written" and op == 121:
            steps.append(op)
        elif name == "native_tls_room_s2c" and op in (196, 159, 175, 180):
            if op != 159 or not steps or steps[-1] != op:
                steps.append(op)
        elif name == "native_tls_room_return_refreshed":
            steps.append("refresh")
    if steps != [121, 196, 159, 175, 180, "refresh"]:
        raise AssertionError(f"Festa stream {stream}: {steps}")
    return steps


def _settlement(before, after, matches, elapsed):
    if len(matches) != 1 or matches[0][1:4] != ("CustomMap15x13", "complete", "present"):
        raise AssertionError(f"expected one completed Festa match: {matches}")
    outcome = matches[0][4]
    if outcome not in ("win", "loss"):
        raise AssertionError(f"unexpected outcome: {outcome}")
    win = int(outcome == "win")
    grade, points, wins, plays, seconds, tickets, inventory = after
    if (grade, points, wins, plays, tickets, inventory) != (
            4, before[1] + 15 + 15 * win, before[2] + win, before[3] + 1, 2, 2):
        raise AssertionError(f"wrong Festa promotion or award for {outcome}: {before} -> {after}")
    if seconds <= before[4] or abs(seconds - before[4] - elapsed) >= 6:
        raise AssertionError("Festa play time disagrees with 196 -> 175")


def play(batch, who):
    pid = batch.cfg["players"][0]
    high = batch.sql("SELECT COALESCE(MAX(id),0) FROM matches")[0][0]
    stream = _enter(batch, who)
    before = _profile(batch, pid)
    if before[1] != 85 or before[5:] != (1, 1):
        raise FileNotFoundError("need private Festa fixture: 85 points, one vote ticket")
    save(batch.dest / "festa-before.json", before)
    summon = who.bot_command("add")
    _wait_event(batch, summon, "native_tls_room_ready_written", stream_id=stream, opcode=110)
    who.screen("festa_ready")
    time.sleep(5)
    streams = {e["stream_id"] for e in batch.events()[summon:]
               if e["event"] == "native_tls_room_ready_written"}
    if len(streams) != 2:
        raise AssertionError("expected host and one bot")
    start = batch.mark(who.name, "start-festa")
    who.click(608, 520)
    packet = dict(stream_id=stream)
    _wait_event(batch, start, "native_tls_room_s2c", 24, opcode=196, **packet)
    active = time.monotonic()
    time.sleep(4)
    for key, seconds in (("Control_L", .3), ("Down", .58), ("Right", .48), ("space", .3)):
        who.hold(key, seconds)
    who.snap("festa-play")
    for i in range(140):
        if _has_event(batch, start, "native_tls_room_s2c", opcode=175, **packet):
            break
        if i in (5, 11, 17, 25):
            who.hold("space", .22)
        if i == 6:
            who.snap("festa-play-late")
        time.sleep(1)
    else:
        raise TimeoutError("Festa gameplay never produced result 175")
    elapsed = time.monotonic() - active
    time.sleep(2)
    who.snap("festa-result")
    time.sleep(2)
    who.click(285, 340)
    for seat in streams:
        _wait_event(batch, start, "native_tls_room_return_refreshed", 30, stream_id=seat)
    time.sleep(2)
    who.snap("festa-return")
    rows = batch.events()[start:]
    matches = batch.sql(
        "SELECT id,map_name,state,exit_kind,outcome FROM matches JOIN match_players "
        "ON id=match_id WHERE player_id=? AND id>?", pid, high)
    after = _profile(batch, pid)
    result = dict(before=before, after=after, elapsed=elapsed, matches=matches,
                  packets={seat: _timeline(rows, seat) for seat in streams})
    save(batch.dest / "festa.json", result)
    who.leave()
    lo = batch.mark(who.name, "festa-logout")
    batch.logout_for_reopen(who)
    hi = batch.mark(who.name, "festa-relogin")
    second = batch.client(who.name, reopen=True)
    if _enter(batch, second) == stream:
        raise AssertionError("expected new Festa session")
    time.sleep(2)
    second.snap("festa-reopen")
    second.leave()
    result["relogin"] = _profile(batch, pid)
    save(batch.dest / "festa.json", result)
    if result["relogin"] != after:
        raise AssertionError("Festa profile or ticket changed on relogin")
    _settlement(before, after, matches, elapsed)
    if before[0] != 3:
        raise AssertionError(f"expected KR grade 3 at 85 points, received {before[0]}")
    return ("PASS", "Festa 121/196/159/175/180 on host and bot, grade 3→4, +1 ticket, relogin"), (lo, hi, stream)
