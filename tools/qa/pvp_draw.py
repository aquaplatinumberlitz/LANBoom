"""Distinguish a PvP tie on time from two actual deaths, including both panels."""

import time
from concurrent.futures import ThreadPoolExecutor

from .model import advance, check_rewards, placements
from .report import save


class MissedTie(FileNotFoundError):
    """A real winner was observed; the simultaneous-death trigger was missed."""


def check_draw(batch, guest, host, before, *, timed, captain=False, map_name="Forest07"):
    for attempt in range(3):
        try:
            return _play(batch, guest, host, before, timed=timed, captain=captain, attempt=attempt, map_name=map_name)
        except MissedTie:
            # Reuse the same lobby only after the previous round settled.
            if attempt == 2:
                raise
            before = batch.snapshot()
            save(batch.dest / f"before-retry-{attempt + 1}.json", before)


def _play(batch, guest, host, before, *, timed, captain, attempt, map_name):
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    opened = host.create(captain=True) if captain else host.create()
    if batch.event(opened, "native_tls_room_map_selected")["map_name"] != "Forest07":
        raise FileNotFoundError("need standard Forest07")
    if map_name != "Forest07":
        host.map(map_name, captain=captain)
    host.team()
    guest.join()
    guest.ready(host)
    start = batch.mark(host.name, "stalemate" if timed else "double-elimination")
    host.start_match(guest)
    pair = (guest, host)
    if timed:
        # Retain the actual map clocks: not every variant uses three minutes.
        for who in pair:
            who.screen("captain_hud" if captain else "normal_hud", 2)
            who.snap("clock-start")
        try:
            batch.event(start, "native_tls_room_s2c", 175, 105)
        except TimeoutError:
            for who in pair:
                who.snap("clock-final")
    else:
        batch.mark("AB", "simultaneous-self-trap")
        with ThreadPoolExecutor(2) as pool:
            jobs = [pool.submit(who.hold, "space", 0.16) for who in pair]
            for job in jobs:
                job.result()
    try:
        batch.event(start, "native_tls_room_s2c", 175, 18 if timed else 27)
    except TimeoutError:
        if not timed:
            raise
        # Preserve evidence if the default three-minute server deadline
        # outlasts a two-minute map. Still check the eventual settlement.
        for who in pair:
            who.snap("late-clock")
        batch.event(start, "native_tls_room_s2c", 175, 70)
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
    data = {"match": info, "players": players, "ledger": ledger, "streams": streams}
    save(batch.dest / "settlement.json", data)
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
        save(batch.dest / f"miss-{attempt}.json", data)
        ids = set(batch.cfg["players"])
        amounts = {p: 100 if outcome == "win" else 30 for p, outcome, _ in players}
        if (len(info) != 1 or info[0][1:4] != (map_name, "complete", "elimination")
                or sorted((out, state) for _, out, state in players) != [("loss", "present"), ("win", "present")]
                or set(amounts) != ids or peers != dict.fromkeys(streams, 2)
                or sorted(ledger) != sorted((info[0][0], p, n, n) for p, n in amounts.items())):
            raise AssertionError("unexpected outcome while attempting simultaneous elimination")
        check_rewards(balances(before), balances(batch.snapshot()), ledger, ids)
        raise MissedTie("one player survived; no simultaneous elimination to score")
    if (count != expected or deaths != expected or rejected
            or peers != (dict.fromkeys(streams, 2) if expected else {})):
        raise AssertionError(f"unexpected placements or deaths: {count}, {peers}, {deaths}")
    ids = batch.cfg["players"]
    if sorted(players) != sorted((p, "draw", "present") for p in ids):
        raise AssertionError("both players must finish with a draw")
    if len(info) != 1 or info[0][1:3] != (map_name, "complete"):
        raise AssertionError(f"expected one completed {map_name} match")

    check_rewards(balances(before), balances(batch.snapshot()), ledger, ids)
    if any((match, xp, gold) != (info[0][0], 50, 50) for match, _, xp, gold in ledger):
        raise AssertionError("wrong draw reward")
    if info[0][3] != ("timeout" if timed else "all_dead"):
        raise AssertionError(f"wrong reason for draw: {info[0][3]}")
    if timed and not 120 <= info[0][4] <= 126:
        raise AssertionError("unexpected stalemate duration")
    # Score only a confirmed draw. A missed simultaneous death can legitimately
    # show winner/loser rows and is classified above before looking at labels.
    labels = {
        f"{who.name}:{row}": draw_label(batch.refs, f"draw_{who.name}_{row}", frame)
        for who, frame in zip(pair, frames, strict=True)
        for row in range(2)
    }
    save(batch.dest / "draw-labels.json", labels)
    if not all(labels.values()):
        raise AssertionError(f"expected two HÒA labels per client: {labels}")
    if timed:
        check_clocks(batch.dest)


def draw_label(refs, name, frame):
    """Compare HÒA!! ink only: the translucent panel shows the map behind it."""
    import numpy as np

    if name not in refs:
        raise FileNotFoundError(f"missing UI reference: {name}")
    reference, roi, _ = refs[name]
    expected = np.asarray(reference.convert("RGB"), dtype=np.int16)
    r, g, b = expected.transpose(2, 0, 1)
    ink = (g > 160) & (g - r > 36) & (g - b > 25) & (b > 70) & (r > 40)
    # 120–122 stroke pixels in the four VI reference labels at 800×600.
    if reference.size != (37, 14) or not 120 <= ink.sum() <= 122:
        raise FileNotFoundError(f"invalid VI draw reference: {name}")
    actual = np.asarray(frame.crop(roi).convert("RGB"), dtype=np.int16)
    return bool(np.abs(actual[ink] - expected[ink]).max() <= 8)


def check_clocks(dest):
    from .role_clock import seconds

    for label, low, high in (("clock-start", 108, 120), ("clock-final", 1, 15), ("draw", 0, 0)):
        shots = [next(dest.glob(f"*-{seat}-{label}.png"), None) for seat in "AB"]
        if None in shots:
            raise FileNotFoundError(f"missing {label} pair")
        values = [seconds(path) for path in shots]
        if None in values:
            raise FileNotFoundError(f"unreadable {label} pair")
        if not all(low <= n <= high for n in values) or abs(values[0] - values[1]) > 2:
            raise AssertionError(f"expected synchronized 2-minute HUD, {label}: {values}")


def balances(state):
    return {p: (xp, gold) for p, xp, gold, _ in state["players"]}
