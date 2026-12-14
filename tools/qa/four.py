"""Two registered players and two guests, one real Wine client per seat."""

import time

from .actions import wait
from .model import advance, audit, check_rewards
from .report import save


def check_round(events, receipt, before, after, captain):
    audit(events)
    streams = {}
    seeds = {}
    for e in events:
        if e["event"] == "native_tls_room_s2c" and e["opcode"] in (196, 159, 175, 180):
            streams.setdefault(e["stream_id"], []).append(e["opcode"])
        if e.get("label") in ("captain204-init", "captain205-init"):
            seeds.setdefault(e["stream_id"], []).append(e["opcode"])
    if len(streams) != 4 or any(seq != [196, 159, 159, 175, 180] for seq in streams.values()):
        raise AssertionError(f"unexpected start, placements or settlement: {streams}")
    if seeds != (dict.fromkeys(streams, [204, 205] * 2) if captain else {}):
        raise AssertionError(f"wrong mode or missing Captain initialization: {seeds}")
    matches, players, ledger = receipt["matches"], receipt["players"], receipt["ledger"]
    if len(matches) != 1 or matches[0][1:] != ("Forest07", "complete", "elimination"):
        raise AssertionError("expected one Forest07 elimination")
    if [(slot, team) for slot, team, *_ in players] != list(enumerate((5, 0, 5, 0))):
        raise AssertionError("unexpected teams or seat order")
    winner = 0 if captain else 5
    for slot, team, pid, outcome, state in players:
        win = team == winner
        amount = 100 if win else 30
        if (state != "present" or outcome != ("win" if win else "loss")
                or (matches[0][0], pid, amount, amount) not in ledger):
            raise AssertionError(f"wrong outcome or payment on seat {slot}")
    ids = {row[2] for row in players}
    if len(ids) != 4:
        raise AssertionError("expected distinct players")
    balances = [{p: (x, g) for p, x, g, _ in snap["players"]} for snap in (before, after)]
    # First-time guests have no profile until their first settlement.
    for _, _, pid, _, _ in players[2:]:
        balances[0].setdefault(pid, (0, 0))
    check_rewards(*balances, ledger, ids)
    if any(before[k] != after[k] for k in ("cash", "equipped", "inventory")):
        raise AssertionError("unexpected inventory, gear or cash delta")


def play(batch, before, *, captain):
    a, b, c, d = seats = tuple(batch.clients[k] for k in "ABCD")
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    opened = b.create(captain=captain)
    if batch.event(opened, "native_tls_room_map_selected")["map_name"] != "Forest07":
        raise FileNotFoundError("need default Forest07")
    b.team()
    for who in (a, c, d):
        who.join()
    c.team()
    for who in (c, d, a):
        who.ready(b, coop=True)
    start = batch.mark("B", "start-four")
    b.start_match(a, direct_clock=True)
    for who in (c, d):
        who.screen("match")
        who.state = advance(who.state, "play")
    for who in seats:
        who.screen("captain_hud" if captain else "normal_hud", 2)

    def death(marker):
        return any(e["event"] == "native_tls_room_request" and e.get("opcode") == 127
                   and e.get("subtype") == 19 for e in batch.events()[marker:])

    # Losing B ends Captain despite C surviving. In normal PvP, A (first
    # red slot) must die first without ending the round while D lives.
    for index, who in enumerate((d, b) if captain else (a, d)):
        marker = batch.mark(who.name, "self-trap")
        who.hold("space", .16)
        wait(lambda: death(marker), who.until(20), f"missing death: {who.name}")
        if index == 0:
            time.sleep(2)
            for seat in seats:
                seat.screen("match")
            if any(e.get("opcode") == 175 for e in batch.events()[start:]):
                raise AssertionError("first elimination ended the round too soon")
    batch.event(marker, "native_tls_room_s2c", 175, 12)
    time.sleep(2)
    for who in seats:
        who.screen("result", 5)
        who.state = advance(who.state, "result")
    wait(lambda: len({e["stream_id"] for e in batch.events()[start:]
                      if e["event"] == "native_tls_room_return_refreshed"}) == 4,
         b.until(22), "four room returns")
    time.sleep(1.6)
    for who in (d, c, a, b):
        who.screen("room")
        who.state = advance(who.state, "return_room")
        who.leave()
    receipt = dict(
        matches=batch.sql("SELECT id,map_name,state,reason FROM matches WHERE id>?", high),
        players=batch.sql("SELECT slot,team,player_id,outcome,exit_kind FROM match_players "
                          "WHERE match_id>? ORDER BY slot", high),
        ledger=batch.sql("SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries "
                         "WHERE kind='match_reward' AND match_id>?", high),
    )
    save(batch.dest / "settlement.json", receipt)
    check_round(batch.events()[start:], receipt, before, batch.snapshot(), captain)
