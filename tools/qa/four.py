"""Two registered players and two or four guests, one real Wine client per seat."""

import time

from .actions import wait
from .model import advance, audit, check_rewards
from .report import save


def check_rescue_order(events):
    # Requests don't carry a seat ID. The action windows in play() establish
    # the order D, C, B; check what actually reached the server before rank.
    steps = []
    for e in events:
        if e["event"] == "native_tls_room_request":
            if e.get("opcode") == 118:
                steps.append(118)
            if e.get("opcode") == 127 and e.get("subtype") in (17, 18, 19):
                steps.append(e["subtype"])
        elif e["event"] == "native_tls_room_s2c" and e.get("opcode") == 175:
            steps.append(175)
            break
    if steps != [118, 118, 118, 17, 18, 118, 17, 19, 118, 17, 19, 175]:
        raise AssertionError(f"unexpected rescue or settlement order: {steps}")


def check_round(events, receipt, before, after, captain, transfer_round=0, map_name="Forest07", *, colors=False,
                lucky_lucci=None):
    audit(events)
    if transfer_round == 3:
        check_rescue_order(events)
    streams = {}
    seeds = {}
    for e in events:
        if e["event"] == "native_tls_room_s2c" and e["opcode"] in (196, 159, 175, 180):
            streams.setdefault(e["stream_id"], []).append(e["opcode"])
        if e.get("label") in ("captain204-init", "captain205-init"):
            seeds.setdefault(e["stream_id"], []).append(e["opcode"])
    placements = {0: 2, 1: 3 if captain else 4, 2: 1, 3: 5}[transfer_round]
    if colors:
        placements = 3
        # Request logs have no seat ID. The action windows enforce one
        # elimination at a time; the final roster identifies the winner.
        deaths = sum(e["event"] == "native_tls_room_request" and e.get("opcode") == 127
                     and e.get("subtype") == 19 for e in events)
        if deaths != 3:
            raise AssertionError(f"four teams settled after {deaths} death reports")
    expected = [196, *([159] * placements), 175, 180]
    if len(streams) != 4 or any(seq != expected for seq in streams.values()):
        raise AssertionError(f"unexpected start, placements or settlement: {streams}")
    if seeds != (dict.fromkeys(streams, [204, 205] * (4 if colors else 2)) if captain else {}):
        raise AssertionError(f"wrong mode or missing Captain initialization: {seeds}")
    teams = (5, 0, 0, 5) if transfer_round in (1, 2) else (5, 0, 5, 0)
    if colors:
        teams = (5, 0, 1, 3)
    winner = 0 if (captain and transfer_round != 1) or transfer_round == 3 else 5
    if colors:
        winner = 3
    check_payments(receipt, before, after, map_name, teams, winner, lucky_lucci=lucky_lucci)


def check_payments(receipt, before, after, map_name, teams, winner, *, lucky_lucci=None):
    # JSON evidence stores tuples as arrays; runtime callers may keep tuples.
    matches = [tuple(row) for row in receipt["matches"]]
    players = [tuple(row) for row in receipt["players"]]
    ledger = [tuple(row) for row in receipt["ledger"]]
    if len(matches) != 1 or matches[0][1:] != (map_name, "complete", "elimination"):
        raise AssertionError(f"expected one {map_name} elimination")
    if [(slot, team) for slot, team, *_ in players] != list(enumerate(teams)):
        raise AssertionError("unexpected teams or seat order")
    for slot, team, pid, outcome, state in players:
        win = team == winner
        amount = 100 if win else 30
        if (state != "present" or outcome != ("win" if win else "loss")
                or (matches[0][0], pid, amount, amount) not in ledger):
            raise AssertionError(f"wrong outcome or payment on seat {slot}")
    ids = {row[2] for row in players}
    if len(ids) != len(teams):
        raise AssertionError("expected distinct players")
    check_balances(before, after, players, ledger, ids, lucky_lucci=lucky_lucci)


def check_balances(before, after, players, ledger, ids, *, lucky_lucci=None):
    balances = [{p: (x, g) for p, x, g, _ in snap["players"]} for snap in (before, after)]
    # First-time guests have no profile until their first settlement.
    for _, _, pid, _, _ in players[2:]:
        balances[0].setdefault(pid, (0, 0))
    for player_id, delta in (lucky_lucci or {}).items():
        if player_id not in balances[1]:
            raise AssertionError(f"LuckyCard grant for unknown player {player_id}")
        exp, lucci = balances[1][player_id]
        balances[1][player_id] = (exp, lucci - delta)
    check_rewards(*balances, ledger, ids)
    if any(before[k] != after[k] for k in ("cash", "equipped", "inventory")):
        raise AssertionError("unexpected inventory, gear or cash delta")


def play(batch, before, *, captain, transfer=False, rescue=False, quit_host=False, drop_host=False,
         map_name="Forest07", colors=False, exit_last=False, reteam=False):
    a, b, c, d = seats = tuple(batch.clients[k] for k in "ABCD")
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    opened = b.create(captain=captain)
    if batch.event(opened, "native_tls_room_map_selected")["map_name"] != "Forest07":
        raise FileNotFoundError("need default Forest07")
    if map_name != "Forest07":
        b.map(map_name, captain=captain)
    b.team()
    for who in (a, c, d):
        who.join()
    if colors:
        for who, x in ((c, 540), (d, 612)):
            who.screen("room")
            marker = batch.mark(who.name, "team")
            who.click(x, 301)
            batch.event(marker, "native_tls_room_request", 97)
            time.sleep(.4)
            who.snap("color")
    else:
        (d if transfer else c).team()
    if reteam:
        reset_ready(batch, seats)
    stages = (0,)
    if transfer:
        stages = (1, 2) if captain else (1,)
    elif rescue:
        stages = (3,)
    for stage in stages:
        lucky_before = {row[0] for row in batch.sql(
            "SELECT id FROM ledger_entries WHERE kind='admin_grant' "
            "AND idempotency_key LIKE 'f6-lc-%'"
        )}
        start = start_round(batch, seats, captain)
        if reteam:
            check_reteam(batch.events()[opened:])
        if quit_host or (drop_host and stage != 1):
            if transfer:
                check_scores(batch.dest, (1,))
            room = batch.event(opened, "native_tls_room_selected", 81) if drop_host else None
            return host_exit(batch, seats, start, high, captain, before, room, initial if transfer else None,
                             colors=colors, exit_last=exit_last)
        if stage == 1:
            touch_bubble(batch, a, d)
            if not captain:
                # C still lives: A's death must not settle a normal round.
                for seat in seats:
                    seat.screen("match", 3)
                mark = batch.mark("C", "last-red")
                c.hold("space", .16)
                wait(lambda: death(batch, mark), c.until(20), "missing last red death")
        elif stage == 2:
            mark = batch.mark("D", "test-transfer")
            d.hold("space", .16)
            wait(lambda: death(batch, mark), d.until(20), "missing guest death")
            try:
                batch.event(mark, "native_tls_room_s2c", 175, 5)
            except TimeoutError as exc:
                for who in seats:
                    who.snap("late-result")
                raise AssertionError("new captain eliminated without ending rematch") from exc
        elif stage == 3:
            touch_bubble(batch, a, d, rescue=True)
            for who in (c, b):
                mark = batch.mark(who.name, "self-trap")
                who.hold("space", .16)
                wait(lambda: death(batch, mark), who.until(20), "missing blue death")
        else:
            eliminate_teams(batch, seats, start, captain, colors)
        batch.event(start, "native_tls_room_s2c", 175, 12)
        visual_missing = return_to_room(batch, seats, start)
        receipt = settlement(batch, high)
        save(batch.dest / ("first.json" if captain and stage == 1 else "settlement.json"), receipt)
        after = batch.snapshot()
        lucky_rows = [row for row in batch.sql(
            "SELECT id,player_id,lucci_delta,sku_id,idempotency_key FROM ledger_entries "
            "WHERE kind='admin_grant' AND idempotency_key LIKE 'f6-lc-%'"
        ) if row[0] not in lucky_before]
        lucky_lucci = {}
        for _, player_id, delta, sku_id, _ in lucky_rows:
            if sku_id is not None or delta < 0:
                raise AssertionError("unsupported LuckyCard item/correction side effect in PvP invariant")
            lucky_lucci[player_id] = lucky_lucci.get(player_id, 0) + delta
        if lucky_rows and not any(
            e.get("event") == "native_tls_live_fullgame_dispatched" and e.get("opcode") == 216
            for e in batch.events()[start:]
        ):
            raise AssertionError("LuckyCard ledger grant without C->S 216 pick")
        save(batch.dest / "f6-lucky-card-pvp.json", {
            "ledger_rows": lucky_rows,
            "match_reward_checked_without_lucci": lucky_lucci,
        })
        check_round(batch.events()[start:], receipt, before, after, captain, stage, map_name,
                    colors=colors, lucky_lucci=lucky_lucci)
        save(batch.dest / "visual-status.json", {
            "result_golden_missing": visual_missing,
            "result_labels_checked": not visual_missing,
        })
        if visual_missing:
            raise FileNotFoundError(
                "semantic settlement passed but result visual unavailable: "
                + ", ".join(visual_missing)
            )
        check_labels(batch.dest, receipt, "ABCD", stages.index(stage))
        if stage == 1:
            initial = [p[:3] for p in receipt["players"]]
        elif stage == 2 and initial != [p[:3] for p in receipt["players"]]:
            raise AssertionError("roster changed between Captain matches")
        high, before = receipt["matches"][0][0], after
    for who in (d, c, a, b):
        who.leave()
    check_scores(batch.dest, stages)
    if map_name != "Forest07":
        check_map_panels(batch.dest)


def yellow(batch, who):
    who.screen("room")
    mark = batch.mark(who.name, "team")
    who.click(540, 301)
    batch.event(mark, "native_tls_room_request", 97)
    time.sleep(.4)
    who.snap("yellow")


def uneven(batch, before, *, captain):
    import numpy as np

    a, b, c, d = (batch.clients[k] for k in "ABCD")
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    b.create(captain=captain)
    b.team()
    for who in (a, c, d):
        who.join()
    yellow(batch, c)
    for who in (c, d, a):
        who.ready(b, coop=True)
    start = batch.mark("B", "try-uneven")
    b.click(608, 520)
    b.screen("uneven_dialog", 5)
    frame = b.frame()
    b.snap("warning", frame)
    ink = np.asarray(frame.crop((260, 260, 526, 333))).min(axis=2) > 155
    y, x = ink.nonzero()
    b.click(401, 394)
    b.screen("room")
    for who in (d, c, a, b):
        who.leave()
    if any(e.get("opcode") in (104, 196, 175) for e in batch.events()[start:]):
        raise AssertionError("unexpected start or settlement for uneven teams")
    if before != batch.snapshot() or any(settlement(batch, high).values()):
        raise AssertionError("uneven attempt changed match or player state")
    if len(x) < 230:
        raise FileNotFoundError("uneven message missing or unreadable")
    if int(y.max() - y.min()) >= 16 or int(x.max() - x.min()) >= 230:
        raise AssertionError("uneven message wraps or overflows")


def three_teams(batch, before, *, captain, idle=False, contact=False):
    seats = tuple(batch.clients[k] for k in "ABCDEF")
    a, b, c, d, e, f = seats
    high = batch.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
    opened = b.create(captain=captain)
    if batch.event(opened, "native_tls_room_map_selected")["map_name"] != "Forest07":
        raise FileNotFoundError("need default Forest07")
    b.team()
    for who in (a, c, d, e, f):
        who.join()
    # Slot 3 is next to A on Forest07. Put D on blue for an enemy
    # capture, leaving E on red to probe the defeated team's controls.
    (d if contact else e).team()
    for who in (c, f):
        yellow(batch, who)
    start = start_round(batch, seats, captain)
    probes = []
    rejected_post_captain = False
    teammate = e if contact else d
    # The regular Captain-six oracle is about the two captain eliminations.
    # A teammate's post-captain placement is a separate contact regression:
    # the server cancels it with 160, so trying it here only creates a false
    # failure before the yellow captain can be eliminated.  Keep that probe
    # exclusively in CAPTAIN-SIX-CONTACT.
    order = (a, c) if captain and not contact else (a, d, c) if captain else (a, d, c, f)
    if contact:
        touch_bubble(batch, a, d)
        time.sleep(2)
        if any(r.get("opcode") == 175 for r in batch.events()[start:]):
            raise AssertionError("settled with two surviving captains")
        for peer in seats:
            peer.screen("match")
        order = (e, c)
    if idle:
        order = (a, c)
    for who in order:
        marker = batch.mark(who.name, "self-trap")
        who.hold("space", .16)
        if who is teammate:
            time.sleep(1)
            for peer in seats:
                peer.snap("red-after-captain")
            red_rows = [r for r in batch.events()[marker:] if r.get("opcode") in (118, 159, 160)]
            probes = [r for r in red_rows if r.get("opcode") in (118, 159)]
            save(batch.dest / "red-action.json", red_rows)
            # Once the red captain is eliminated, a connected teammate may
            # still send the client placement request. The server must reject
            # it and publish the normal 160 cancellation, without broadcasting
            # a 159 placement to the six seats.
            rejected_post_captain = (
                captain and contact and any(r.get("opcode") == 160 for r in red_rows)
                and not any(r.get("opcode") == 159 for r in red_rows)
            )
            if rejected_post_captain:
                continue
            if captain and not probes:
                continue
            delivered = {r["stream_id"] for r in probes if r["event"] == "native_tls_room_s2c"
                         and r["opcode"] == 159}
            if len(probes) != 7 or probes[0]["opcode"] != 118 or len(delivered) != 6:
                raise AssertionError("expected one red placement followed by six deliveries")
        wait(lambda: death(batch, marker), who.until(20), f"missing death: {who.name}")
        time.sleep(2)
        if any(r.get("opcode") == 175 for r in batch.events()[start:]):
            break
    batch.event(start, "native_tls_room_s2c", 175, 12)
    return_to_room(batch, seats, start)
    receipt = settlement(batch, high)
    save(batch.dest / "settlement.json", receipt)
    for who in (f, e, d, c, a, b):
        who.leave()
    check_three_teams(batch.events()[start:], receipt, before, batch.snapshot(), captain,
                      bool(probes) and not rejected_post_captain,
                      contact=contact)
    check_labels(batch.dest, receipt, "ABCDEF", 0)
    if idle:
        return "PASS", "only two captains eliminated; six labels per screen and all payments checked"
    if captain:
        if contact and rejected_post_captain:
            return "PASS", "defeated captain team's placement was cancelled; two captain eliminations settled once"
        # The client lets D plant even after A has died. A valid receipt
        # cannot tell us whether that action was legal in the original mode.
        return "BLOCKED", f"verify KR rule after captain death; red action observed: {bool(probes)}"
    return "PASS", "three teams, six results, matching labels and payments"


def check_three_teams(events, receipt, before, after, captain, planted, *, contact=False):
    streams, roles = {}, {}
    for row in events:
        if row["event"] != "native_tls_room_s2c":
            continue
        key, op = row["stream_id"], row["opcode"]
        if op in (196, 159, 175, 180):
            streams.setdefault(key, []).append(op)
        if row.get("label") in ("captain204-init", "captain205-init"):
            roles.setdefault(key, []).append(op)
    # With a rejected post-captain placement, the defeated teammate no longer
    # needs a self-trap before the second captain falls. Keep the legacy count
    # for the old diagnostic path, but require only the two captain eliminations
    # for the corrected contact case.
    plants = (2 if contact else 2 + int(planted)) if captain else 4
    # Totals alone cannot detect a premature rank followed by a late death.
    steps = []
    for index, row in enumerate(events):
        op = row.get("opcode")
        if row["event"] == "native_tls_room_request":
            if op == 118:
                # A Captain teammate can still submit the local placement
                # after its captain died. Count only accepted placements;
                # the server's immediate 160 cancellation is diagnostic and
                # must not look like another successful bomb in the sequence.
                cancelled = (
                    contact
                    and index + 1 < len(events)
                    and events[index + 1].get("event") == "native_tls_room_s2c"
                    and events[index + 1].get("opcode") == 160
                )
                if not cancelled:
                    steps.append(op)
            elif op == 127 and row.get("subtype") in (17, 19):
                steps.append(row["subtype"])
        elif row["event"] == "native_tls_room_s2c" and op == 175:
            steps.append(op)
    prefix = [118, 118] if contact else []
    if steps != prefix + [118, 17, 19] * plants + [175] * 6:
        raise AssertionError(f"unexpected three-team elimination or settlement order: {steps}")
    expected = [196, *([159] * (plants + len(prefix))), 175, 180]
    if len(streams) != 6 or any(seq != expected for seq in streams.values()):
        raise AssertionError(f"unexpected deliveries: {streams}")
    if roles != (dict.fromkeys(streams, [204, 205] * 3) if captain else {}):
        raise AssertionError("wrong captain initialization for three teams")
    teams = (5, 0, 1, 5, 0, 1) if contact else (5, 0, 1, 0, 5, 1)
    check_payments(receipt, before, after, "Forest07", teams, 5)


def check_map_panels(folder):
    """Check guest entry separately from the settled lobby and rematch."""
    import numpy as np
    from PIL import Image, ImageChops, ImageStat

    def read(path):
        with Image.open(path) as frame:
            return frame.crop((644, 350, 770, 366)), frame.crop((488, 349, 637, 475))

    def delta(a, b):
        return sum(ImageStat.Stat(ImageChops.difference(a, b)).mean) / 3

    def lettering(image):
        # A region mean can accept Forest07 in place of Forest02. Isolate
        # the bright strokes even while the room is still fading in.
        green = np.asarray(image.getchannel("G"))
        ink = green > .77 * green.max()
        if not 100 <= ink.sum() <= 170:
            raise FileNotFoundError("unreadable Forest room label")
        return ink

    def number(path):
        return int(path.name.split("-", 1)[0])

    anchor = next(folder.glob("*-B-*_hud.png"), None)
    rooms = sorted(folder.glob("*-?-room.png"), key=number)
    if anchor is None:
        raise FileNotFoundError("missing battle HUD")
    pre = [f for f in rooms if number(f) < number(anchor)]
    post = [f for f in rooms if number(f) > number(anchor)]
    host = [f for f in pre if "-B-" in f.name]
    if len(host) < 2:
        raise FileNotFoundError("missing map change frames")
    title, preview = read(host[-1])
    expected = lettering(title)
    if delta(preview, read(host[0])[1]) < 30:
        raise AssertionError("host still shows the opening map")
    stale = []
    for seat in "ABCD":
        if seat != "B":
            entries = [f for f in pre if f"-{seat}-" in f.name]
            if len(entries) < 2:
                raise FileNotFoundError(f"{seat}: missing distinct join and ready frames")
            label, thumb = read(entries[0])
            # Normalize brightness for entry only. Keep the absolute check
            # on the stable images both before and after the match.
            source, target = (np.asarray(im, dtype=float) for im in (thumb, preview))
            diff = np.abs(source - target * source.mean() / max(1, target.mean())).mean()
            if source.mean() < 1 or diff > 5 or not np.array_equal(lettering(label), expected):
                stale.append(entries[0].name)
        for group in (reversed(pre), iter(post)):
            path = next((p for p in group if f"-{seat}-" in p.name), None)
            if not path:
                raise FileNotFoundError(f"{seat}: missing room frame")
            name, thumb = read(path)
            if (delta(title, name) > 1 or delta(preview, thumb) > 5
                    or not np.array_equal(lettering(name), expected)):
                raise AssertionError(f"{path.name}: map differs from the host")
    if stale:
        raise AssertionError(f"wrong map on entry: {', '.join(stale)}")


def check_labels(folder, receipt, viewers, index):
    """Compare ordered VI rows and each viewer's total with the checked receipt."""
    from PIL import Image
    from .role_clock import result_label

    players = receipt["players"]
    expected = [row[3] for row in players]
    gold = {pid: str(value) for _, pid, _, value in receipt["ledger"]}
    awards = [gold[row[2]] for row in players]
    for seat in viewers:
        shots = sorted(folder.glob(f"*-{seat}-result.png"))
        if len(shots) <= index:
            raise FileNotFoundError(f"missing result for {seat} in round {index + 1}")
        with Image.open(shots[index]) as im:
            frame = im.convert("RGB")
        actual = [result_label(frame, slot) for slot in range(len(players))]
        if any(label and label != wanted for label, wanted in zip(actual, expected, strict=True)):
            raise AssertionError(f"{shots[index].name}: labels {actual} expected {expected}")
        if None in actual:
            raise FileNotFoundError(f"{shots[index].name}: unreadable labels {actual}")
        # B creates the room; A joins first. A departed host keeps row 0.
        wanted = awards + [awards["BACDEF".index(seat)]]
        amounts = [gold_text(frame, 493, 154 + 25 * i) for i in range(len(players))]
        amounts.append(gold_text(frame, 486, 365))
        if any(text.isdecimal() and text != value for text, value in zip(amounts, wanted, strict=True)):
            raise AssertionError(f"{shots[index].name}: gold {amounts} expected {wanted}")
        if amounts != wanted:
            raise FileNotFoundError(f"{shots[index].name}: unreadable gold {amounts}")


def digit(frame, x, y):
    """VI 800×600. White peer rows and yellow local digits share segment centers."""
    points = ((2, 0), (0, 2), (5, 2), (2, 4), (0, 6), (5, 6), (2, 8))
    bits = "".join("1" if min(frame.getpixel((x + i, y + j))[:2]) > 123 else "0"
                   for i, j in points)
    return {
        "0000000": " ",
        "1110111": "0",
        "0010010": "1",
        "1011101": "2",
        "1011011": "3",
        "0111010": "4",
        "1101011": "5",
        "1101111": "6",
        "1010010": "7",
        "1111111": "8",
        "1111011": "9",
    }.get(bits, "?")


def gold_text(frame, units, y):
    return "".join(digit(frame, units - i * 8, y) for i in range(5, -1, -1)).lstrip()


def scores(frame):
    return [[(digit(frame, x, y) + digit(frame, x + 9, y)).replace(" ", "?") for x in (269, 330)]
            for y in range(154, 250, 25)]


def check_scores(folder, stages):
    from PIL import Image

    rows = {}
    errors = []
    for seat in "ABCD":
        shots = sorted(folder.glob(f"*-{seat}-result.png"))
        if len(shots) != len(stages):
            raise FileNotFoundError("incomplete result frames")
        for stage, shot in zip(stages, shots, strict=True):
            with Image.open(shot) as im:
                actual = scores(im.convert("RGB"))
            rows[shot.name] = actual
            expected = [["00", "00"] for _ in range(4)]
            if stage == 1:
                expected[3][0] = "01"
            if stage == 3:
                expected[3][1] = "01"
            if actual != expected:
                errors.append(f"{shot.name}: KILL/SAVE {actual} expected {expected}")
    save(folder / "scores.json", rows)
    if any("?" in value for shot in rows.values() for pair in shot for value in pair):
        raise FileNotFoundError("unreadable KILL/SAVE digits; inspect result frames")
    if errors:
        raise AssertionError(errors[0])


def check_reteam(events):
    requests = [e["opcode"] for e in events
                if e["event"] == "native_tls_room_request" and e["opcode"] in (95, 97, 104)]
    if requests != [97] * 3 + [95] * 3 + [97] * 2 + [95] * 3 + [104]:
        raise AssertionError(f"unexpected team/Ready/Start sequence: {requests}")


def team_panel(frame):
    import numpy as np

    # B occupies the first slot in four606. Check the sprite itself on
    # each client, not just the checkmark on the host's color picker.
    r, g, blue = np.asarray(frame.crop((31, 120, 85, 178))).T
    cyan = ((r < 60) & (g > 75) & (g < 177) & (blue > 190)).sum()
    pink = ((r > 170) & (g < 96) & (blue > 80)).sum()
    color = None
    if cyan > 500 and pink < 100:
        color = "blue"
    if pink > 500 and cyan < 100:
        color = "pink"
    counts = []
    for x in (127, 233, 339):
        r, g, blue = np.asarray(frame.crop((x, 217, x + 80, 234))).T
        counts.append(int(((r > 200) & (g > 110) & (blue < 90)).sum()))
    return color, counts


def reset_ready(batch, seats):
    a, b, c, d = seats
    for who in (c, d, a):
        who.ready(b, coop=True)

    def sample(label):
        counts = {}
        for who in seats:
            frame = who.frame()
            who.snap(label, frame)
            color, counts[who.name] = team_panel(frame)
            if not color:
                raise FileNotFoundError(f"{who.name}: unreadable team sprite at {label}")
            if color != ("pink" if label == "reteam" else "blue"):
                raise AssertionError(f"{who.name}: wrong team sprite at {label}")
        save(batch.dest / f"{label}.json", counts)
        return [v for row in counts.values() for v in row]

    if min(sample("armed")) < 50:
        raise FileNotFoundError("missing initial ready labels")
    marker = batch.mark("B", "reteam")
    b.click(754, 301)
    batch.event(marker, "native_tls_room_request", 97, 5)
    time.sleep(1)
    if max(sample("reteam")) > 25:
        raise AssertionError("ready labels retained after host changed team")
    b.team()
    time.sleep(.6)
    if max(sample("restored")) > 25:
        raise AssertionError("old ready labels returned with team")
    for who in (a, c, d):
        who.state = advance(who.state, "reset_ready")


def start_round(batch, seats, captain):
    a, b, *others = seats
    for who in (*others, a):
        who.ready(b, coop=True)
    start = batch.mark("B", "start-four" if len(seats) == 4 else "start-six")
    b.start_match(a, direct_clock=True)
    for who in others:
        who.screen("match")
        who.state = advance(who.state, "play")
    for who in seats:
        who.screen("captain_hud" if captain else "normal_hud", 2)

    return start


def death(batch, marker):
    return any(e["event"] == "native_tls_room_request" and e.get("opcode") == 127
               and e.get("subtype") == 19 for e in batch.events()[marker:])


def touch_bubble(batch, a, d, rescue=False):
    # Forest07 lower left. Clear the horizontal lane before opening
    # the route to A: the stone to the right of A blocks a short escape.
    def blast(turn, step, escape):
        marker = batch.mark("D", "open-lane")
        d.hold("space", .14)
        d.hold(turn, step)
        d.hold(escape, .32)
        batch.event(marker, "native_tls_room_s2c", 159, 5)
        time.sleep(3.25)
        d.screen("match")
        if any(e.get("opcode") == 127 and e.get("subtype") in (17, 19)
               for e in batch.events()[marker:]):
            raise FileNotFoundError("trapped before reaching the opposing captain")

    d.hold("Right", .34)
    blast("Left", .31, "Up")
    d.hold("Down", .30)
    blast("Right", .49, "Right")
    d.hold("Left", .89)
    d.hold("Down", .31)
    d.snap("opponent")
    mark = batch.mark("D", "trap-captain")
    d.hold("space", .15)
    d.hold("Up", 1.55)
    batch.event(mark, "native_tls_room_s2c", 159, 4)
    wait(lambda: any(e.get("opcode") == 127 and e.get("subtype") == 17
                     for e in batch.events()[mark:]), d.until(6), "captain trap")
    deadline = d.until(3)
    for who in (a, d):
        who.snap("trap")
    # The last tile of the water jet can still trap D after A reports
    # HELP. Stay outside it, keeping the original contact deadline.
    time.sleep(.75)
    touch = batch.mark("D", "touch")
    if death(batch, mark) or sum(e.get("opcode") == 127 and e.get("subtype") == 17
                                 for e in batch.events()[mark:]) != 1:
        raise FileNotFoundError("missed touch window")
    d.hold("Down", 1.04)
    d.snap("touch")
    if rescue:
        if time.monotonic() >= deadline:
            raise FileNotFoundError("missed friendly contact window")
        time.sleep(3)
        for who in (a, d):
            who.snap("rescue")
        if death(batch, mark) or not any(e.get("opcode") == 127 and e.get("subtype") == 18
                                        for e in batch.events()[touch:]):
            raise AssertionError("missing friendly rescue or death after contact")
        return
    # Expiry also wins this round but must never nominate the last planter.
    if time.monotonic() >= deadline or not death(batch, touch) or any(
            e.get("opcode") == 127 and e.get("subtype") == 17 for e in batch.events()[touch:]):
        raise FileNotFoundError("no prompt contact death; expiry cannot test transfer")


def eliminate_teams(batch, seats, start, captain, colors):
    a, b, c, d = seats
    # Losing B ends Captain despite C surviving. In normal PvP, A (first
    # red slot) must die first without ending the round while D lives.
    order = (d, b) if captain else (a, d)
    if colors:
        order = (a, b, c)
    for who in order:
        marker = batch.mark(who.name, "self-trap")
        who.hold("space", .16)
        wait(lambda: death(batch, marker), who.until(20), f"missing death: {who.name}")
        if who is not order[-1]:
            time.sleep(2)
            if any(e.get("opcode") == 175 for e in batch.events()[start:]):
                # Collect all four receipts and pictures before failing check_round.
                return
            for seat in seats:
                seat.screen("match")


def return_to_room(batch, seats, start):
    # The native result banner can be shorter than two seconds, especially
    # when another seat receives the LuckyCard dialog. Capture immediately
    # after S->C 175 and retry only unreadable frames; an initial sleep here
    # loses valid result panels before the harness can inspect them.
    obscured = []
    for who in seats:
        frame = who.frame()
        if lucky_card_overlay(frame):
            who.snap("lucky-card", frame)
            who.click(200, 350)
            time.sleep(.8)
            who.click(324, 420)
            time.sleep(1.0)
            frame = who.frame()
        # Result digits animate upward. Keep the immediate frame as evidence,
        # then let the counter settle before saving the authoritative result
        # image used by label/payment checks. This bounded delay is shorter
        # than the result window and avoids reading 3 while 30 is still rising.
        if readable_result(who, frame):
            who.snap("result-early", frame)
            frame = settle_result_digits(who, frame)
        if readable_result(who, frame):
            who.snap("result", frame)
        else:
            who.snap("overlay", frame)
            obscured.append(who)
    deadline = seats[0].until(2.6)
    while obscured and time.monotonic() < deadline:
        time.sleep(.15)
        for who in obscured.copy():
            frame = who.frame()
            if lucky_card_overlay(frame):
                who.snap("lucky-card", frame)
                who.click(200, 350)
                time.sleep(.8)
                who.click(324, 420)
                time.sleep(1.0)
                frame = who.frame()
            if readable_result(who, frame):
                who.snap("result", frame)
                obscured.remove(who)
    missing = [who.name for who in obscured]
    for who in seats:
        who.state = advance(who.state, "result")
    wait(lambda: len({e["stream_id"] for e in batch.events()[start:]
                      if e["event"] == "native_tls_room_return_refreshed"}) == len(seats),
         seats[0].until(22), "all remaining players return")
    time.sleep(1.6)
    for who in seats:
        who.screen("room")
        who.state = advance(who.state, "return_room")
    return missing


def readable_result(who, frame):
    return who.visible("result", frame) and all(
        "?" not in value for pair in scores(frame) for value in pair
    )


def settle_result_digits(who, frame, *, timeout=1.8):
    """Wait for the native reward counter to stop animating before capture."""
    started = time.monotonic()
    previous = result_signature(who, frame)
    stable = 0
    latest = frame
    while time.monotonic() - started < timeout:
        time.sleep(.12)
        latest = who.frame()
        if lucky_card_overlay(latest):
            who.snap("lucky-card", latest)
            who.click(200, 350)
            time.sleep(.8)
            who.click(324, 420)
            time.sleep(.25)
            latest = who.frame()
        current = result_signature(who, latest)
        if current is not None and current == previous:
            stable += 1
            if stable >= 3:
                return latest
        else:
            previous = current
            stable = 0
    return latest


def result_signature(who, frame):
    if not readable_result(who, frame):
        return None
    amounts = [gold_text(frame, 493, 154 + 25 * i) for i in range(4)]
    amounts.append(gold_text(frame, 486, 365))
    if any("?" in value for value in amounts):
        return None
    return tuple(tuple(row) for row in scores(frame)), tuple(amounts)


def lucky_card_overlay(frame):
    """Bounded pixel gate for the F6 LuckyCard dialog, before any click."""
    pixels = list(frame.crop((100, 150, 550, 450)).getdata())
    if not pixels:
        return False
    green = sum(
        g > 30 and g < 130 and g > r * 1.2 and g > b * 1.1
        for r, g, b in pixels
    ) / len(pixels)
    red = sum(
        r > 120 and r > g * 1.5 and r > b * 1.3
        for r, g, b in pixels
    ) / len(pixels)
    return green > 0.45 and red > 0.04


def settlement(batch, high):
    return dict(
        matches=batch.sql("SELECT id,map_name,state,reason FROM matches WHERE id>?", high),
        players=batch.sql("SELECT slot,team,player_id,outcome,exit_kind FROM match_players "
                          "WHERE match_id>? ORDER BY slot", high),
        ledger=batch.sql("SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries "
                         "WHERE kind='match_reward' AND match_id>?", high),
    )


def host_exit(batch, seats, start, high, captain, before, dropped_room, prior_roster,
              *, colors=False, exit_last=False):
    a, b, c, d = seats
    remaining = (a, c, d)
    def clear_colors():
        for who in (d, c):
            time.sleep(2)
            if any(e.get("opcode") == 175 for e in batch.events()[start:]):
                raise AssertionError("settled with multiple colors alive")
            who.screen("match", 2)
            marker = batch.mark(who.name, "self-trap")
            who.hold("space", .16)
            wait(lambda: death(batch, marker), who.until(20), "color death")
        if exit_last:
            time.sleep(2)
            b.screen("match", 2)

    if colors and exit_last:
        clear_colors()
    mark = batch.mark("B", "drop_battle" if dropped_room else "host-exit")
    if dropped_room:
        cutoff = mark
        batch.stop_host(b, "drop_battle")
    else:
        b.quit_match()
    wait(lambda: sum(e.get("label") == "departure170-19" for e in batch.events()[mark:]) >= 3,
         a.until(5), "three departure notices")
    if colors and not exit_last:
        clear_colors()
    elif not colors and (not captain or prior_roster):
        time.sleep(10)
        if any(e.get("opcode") == 175 for e in batch.events()[mark:]):
            raise AssertionError("early result despite surviving teammate or new captain")
        for who in remaining:
            who.screen("match", 2)
        last = d if prior_roster else c
        mark = batch.mark(last.name, "last-blue")
        last.hold("space", .16)
        wait(lambda: death(batch, mark), last.until(20), "missing last blue death")
    try:
        # Batch.event audits every EOF immediately, including the deliberately
        # disconnected host. Check all three recipients here; audit_host_drop
        # verifies exactly one EOF for that host and audits every other event.
        wait(lambda: len({e["stream_id"] for e in batch.events()[mark:]
                          if e["event"] == "native_tls_room_s2c" and e["opcode"] == 175}) == 3,
             a.until(15), "three result packets after host exit")
    except TimeoutError as exc:
        save(batch.dest / "unsettled.json", settlement(batch, high))
        for who in remaining:
            who.snap("unsettled")
        raise AssertionError("no settlement after losing the captain or last teammate") from exc
    return_to_room(batch, remaining, start)
    receipt = settlement(batch, high)
    save(batch.dest / "settlement.json", receipt)
    starts, streams, seeds = set(), {}, {}
    for e in batch.events()[start:]:
        if e["event"] != "native_tls_room_s2c":
            continue
        key = e["stream_id"]
        if e["opcode"] == 196:
            starts.add(key)
        if e["label"] in ("captain204-init", "captain205-init"):
            seeds.setdefault(key, []).append(e["opcode"])
        if e["label"] == "departure170-19" or e["opcode"] in (175, 180):
            streams.setdefault(key, []).append(e["opcode"])
    if len(starts) != 4 or seeds != (dict.fromkeys(starts, [204, 205] * (4 if colors else 2)) if captain else {}):
        raise AssertionError("incorrect mode or start after host exit")
    if len(streams) != 3 or not streams.keys() < starts or any(seq != [170, 175, 180] for seq in streams.values()):
        raise AssertionError(f"wrong departure or result delivery: {streams}")
    if dropped_room:
        if starts - streams.keys() != {dropped_room["stream_id"]}:
            raise AssertionError("wrong recipient after host disconnect")
        b, end = batch.reopen_host(b)
        batch.rejoin_host(b, a, dropped_room, True)
    for who in (d, c, a):
        who.leave()
    if len(receipt["matches"]) != 1 or receipt["matches"][0][1:] != ("Forest07", "complete", "forfeit"):
        raise AssertionError("expected one completed Forest07 forfeit")
    if prior_roster and [p[:3] for p in receipt["players"]] != prior_roster:
        raise AssertionError("roster changed between Captain matches")
    teams = (5, 0, 0, 5) if prior_roster else (5, 0, 5, 0)
    if colors:
        teams = (5, 0, 1, 3)
    exit_kind = "disconnected" if dropped_room else "left"
    expected_rows = [(i, team, "win" if team == 0 else "loss", exit_kind if i == 0 else "present")
                     for i, team in enumerate(teams)]
    if [(slot, team, outcome, state) for slot, team, _, outcome, state in receipt["players"]] != expected_rows:
        raise AssertionError("unexpected outcome after host exit")
    match = receipt["matches"][0][0]
    awards = (0, 100, 100, 30) if prior_roster else (0, 100, 30, 100)
    if colors:
        awards = (0, 100, 30, 30)
    expected = [(match, p[2], amount, amount)
                for p, amount in zip(receipt["players"], awards, strict=True)]
    if sorted(receipt["ledger"]) != sorted(expected):
        raise AssertionError("wrong payments after host exit")
    check_labels(batch.dest, receipt, "ACD", int(bool(prior_roster)))
    check_balances(before, batch.snapshot(), receipt["players"], receipt["ledger"],
                   {p[2] for p in receipt["players"]})
    if dropped_room:
        return cutoff, end, dropped_room["stream_id"]
