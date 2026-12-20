"""State-based paths. Sequences consist of semantic actions, never raw random clicks."""

import random
from collections import Counter
from itertools import combinations, product

EDGES = {
    "login": ("login", "lobby"),
    "logout": ("lobby", "login"),
    "shop": ("lobby", "shop"),
    "browse": ("shop", "shop"),
    "offer": ("shop", "offer"),
    "cancel": ("offer", "shop"),
    "buy": ("offer", "shop"),
    "gift": ("offer", "shop"),
    "leave_shop": ("shop", "lobby"),
    "profile": ("lobby", "profile"),
    "bag": ("profile", "bag"),
    "equip": ("bag", "bag"),
    "unequip": ("bag", "bag"),
    "sell": ("bag", "bag"),
    "delete": ("bag", "bag"),
    "cancel_delete": ("bag", "bag"),
    "expire": ("bag", "bag"),
    "info": ("bag", "profile"),
    "close_bag": ("bag", "lobby"),
    "close_profile": ("profile", "lobby"),
    "create": ("lobby", "room"),
    "solo_start": ("room", "match"),
    "start": ("room", "match"),
    "quit_match": ("match", "lobby"),
    "join": ("lobby", "room"),
    "team": ("room", "room"),
    "map": ("room", "room"),
    "ready": ("room", "ready"),
    "reset_ready": ("ready", "room"),
    "play": ("ready", "match"),
    "result": ("match", "result"),
    "return_room": ("result", "room"),
    "leave": ("room", "lobby"),
    "drop_host": ("room", "login"),
    "drop_battle": ("match", "login"),
    "leave_ready": ("ready", "lobby"),
}
WRITES = {"buy", "gift", "delete", "sell"}
SAFE = ("shop", "browse", "leave_shop", "profile", "bag", "close_profile", "close_bag")


def advance(state, action):
    expected, target = EDGES[action]
    if state != expected:
        raise ValueError(f"{action}: expected {expected}, got {state}")
    return target


def monkey(seed, limit=8):
    """Bounded, replayable read-only walk, finishing at the lobby within the budget."""
    if not 2 <= limit <= 30:
        raise ValueError("monkey budget must be 2..30")
    rng, state, path = random.Random(seed), "lobby", []
    cost = {"lobby": 0, "shop": 1, "profile": 1, "bag": 1}
    for remaining in range(limit - 1, -1, -1):
        options = [a for a in SAFE if EDGES[a][0] == state and cost[EDGES[a][1]] <= remaining]
        if not options:
            break
        action = rng.choice(options)
        state = advance(state, action)
        path.append(action)
    return path


def pairs(row):
    return set(combinations(sorted(row.items()), 2))


def pairwise(dimensions, valid=lambda row: True):
    """Small fixture domains only. Compute pairs AFTER applying compatibility constraints."""
    rows = [dict(zip(dimensions, v)) for v in product(*dimensions.values())]
    remaining = [(r, pairs(r)) for r in rows if valid(r)]
    uncovered = set().union(*(p for _, p in remaining))
    chosen = []
    while uncovered:
        row, covered = max(remaining, key=lambda x: len(x[1] & uncovered))
        uncovered -= covered
        chosen.append(row)
    return chosen


def matrix():
    domains = {
        "account": ["guest", "account"],
        "unlock": [False, True],
        "mode": ["normal", "coop"],
        "map": ["Forest07", "Forest12", "MonGolem01"],
        "character": ["default", "owned"],
        "gear": ["none", "boom", "hat"],
    }
    return pairwise(
        domains,
        lambda r: (
            (r["mode"] == "coop") == (r["map"] == "MonGolem01")
            and not (r["account"] == "guest" and r["character"] == "owned" and not r["unlock"])
        ),
    )


def wave_hits(events):
    """129 logs a report, not a removal. The server ignores hits after both deaths."""
    deaths = 0
    confirmed = set()
    live, late = [], []
    for row in events:
        if row["event"] == "native_tls_room_request" and row.get("opcode") == 127 and row.get("subtype") == 19:
            deaths += 1
        if row["event"] == "native_tls_room_s2c" and row.get("label") == "life170-19":
            confirmed.add(row["stream_id"])
        if row["event"] == "native_tls_coop_hit":
            (late if deaths == 2 and len(confirmed) == 2 else live).append(row)
    return live, late


def audit(events, opcodes=(), stream=None):
    """Only pass the slice since the action began; unattributed soft guards are not proof."""
    for event in events:
        name = event.get("event", "")
        if stream is not None and event.get("stream_id") != stream:
            continue
        if name == "native_tls_owned_stream_ended" and not event.get("ok", False):
            raise AssertionError(f"connection closed: {event.get('guard')} op={event.get('opcode')}")
        if (
            name == "native_tls_soft_guard_ignored"
            and event.get("opcode") in opcodes
            and stream is not None
        ):
            raise AssertionError(f"ignored request {event['opcode']}")


def audit_host_drop(events, start, end, host):
    """Only the deliberately stopped game may close during this window."""
    if host is None or not 0 <= start < end <= len(events):
        raise AssertionError("missing host-drop window")
    expected = [
        i for i in range(start, end)
        if events[i].get("event") == "native_tls_owned_stream_ended"
        and events[i].get("stream_id") == host
        and events[i].get("guard") == "native_stream_eof"
        and events[i].get("opcode") is None
    ]
    if len(expected) != 1:
        raise AssertionError("expected one deliberate host EOF")
    audit(row for i, row in enumerate(events) if i != expected[0])


def placements(events):
    audit(events)
    requests = sum(e.get("opcode") == 118 and e["event"] == "native_tls_room_request" for e in events)
    replies = [e for e in events if e["event"] == "native_tls_room_s2c"]
    return (
        requests,
        Counter(e["stream_id"] for e in replies if e["opcode"] == 159),
        [e["stream_id"] for e in replies if e["opcode"] == 160],
    )


def snow_strikes(events, *, final=True):
    """One host planting at a time. A 205 logs its stream, not the object ID."""
    placed, peers, cancelled = placements(events)
    windows = {}
    removed = Counter()
    planted = lethal = 0
    third = None
    trapped = False
    for event in events:
        kind, op = event["event"], event.get("opcode")
        if kind == "native_tls_room_request":
            if op == 118:
                planted += 1
            elif op == 127 and event.get("subtype") in (17, 19):
                trapped = True
        elif kind == "native_tls_coop_hit":
            obj = event["object"]
            if (not planted or not 0 <= obj < 21 or obj % 7 >= 5
                    or (event["a"], event["b"]) != (1, 0)):
                raise AssertionError("unexpected SnowBear hit")
            strikes = windows.setdefault(obj, [])
            strikes.append(planted)
            if len(strikes) == 3:
                lethal += 1
                third = third or planted
        elif kind == "native_tls_room_s2c":
            if op in (175, 180, 600):
                raise AssertionError("unexpected SnowBear result")
            if op == 205:
                peer = event["stream_id"]
                removed[peer] += 1
                if removed[peer] > lethal:
                    raise AssertionError("early or duplicate SnowBear removal")
    if cancelled or not placed or len(peers) != 2 or set(peers.values()) != {placed}:
        raise AssertionError("SnowBear placement mismatch")
    # While playing, the log can end between the two peer writes.
    if final and removed != {peer: lethal for peer in peers if lethal}:
        raise AssertionError("missing SnowBear removal on either stream")
    ambiguous = any(len(set(v)) != len(v) for v in windows.values())
    if any(len(set(v)) > 3 for v in windows.values()):
        raise AssertionError("SnowBear hit again after removal")
    return {"placed": placed, "peers": peers, "windows": windows, "removed": removed,
            "lethal": lethal, "followup": third is not None and planted > third,
            "blocked": trapped or ambiguous}


def check_separate_traps(events):
    """Only for two stationary players on separate tiles with no rescue."""
    placed, peers, cancelled = placements(events)
    if placed < 2 or len(peers) != 2 or set(peers.values()) != {placed} or cancelled:
        raise AssertionError("missing shared placement before co-op defeat")
    life = Counter(e.get("subtype") for e in events
                   if e["event"] == "native_tls_room_request" and e.get("opcode") == 127)
    if not life[19] and not any(e.get("opcode") == 175 for e in events):
        if placed >= 4 and life[17] >= 4:
            raise AssertionError("repeated traps without death on separate tiles")
        raise FileNotFoundError("both players survived; review trap and peer views")
    if life[17] < 2 or life[19] != 2:
        raise AssertionError("expected two trapped players and two deaths")


def check_bomb_hold(held, retry, *, seats=2):
    requested, spawned, cancelled = placements(held)
    if len(spawned) != seats:
        raise AssertionError("missing recipient during held placement")
    if set(spawned.values()) != {requested - len(cancelled)}:
        raise AssertionError("unanswered placement or missing peer update")
    if placements(retry) != (1, Counter({peer: 1 for peer in spawned}), []):
        raise AssertionError("cannot replant after releasing Space")
    # KR records one placement while Space is held; holding the key is not an
    # auto-repeat contract. The invariant is that both peers receive the
    # shared placement and a fresh placement works after release.


def check_bomb_collision(contest, retry):
    """Two requests in the same cell; after separation BOTH must work."""
    requested, spawned, cancelled = placements(contest)
    if requested < 2:
        raise FileNotFoundError("missed simultaneous placement window")
    if requested != 2 or len(spawned) != 2 or sum(spawned.values()) != 2:
        raise AssertionError("expected one shared bomb on both clients")
    if len(cancelled) != 1 or cancelled[0] not in spawned:
        raise AssertionError("expected one prediction cancellation")
    requested, spawned_again, cancelled_again = placements(retry)
    if requested != 2 or spawned_again != spawned + spawned or cancelled_again:
        raise AssertionError("both clients must replant after separation")


def check_golem_room(events, *, preview):
    """A request for the default map need not change the room's map."""
    audit(events)
    maps = [e["map_name"] for e in events if e["event"] == "native_tls_room_map_selected"]
    if any(name != "MonGolem01" for name in maps):
        raise AssertionError("unexpected map change before Golem")
    if not preview and not maps:
        raise FileNotFoundError("no map change; need preview_MonGolem01 in fixture")


def check_golem_misses(events):
    """Replay just the action window, excluding room setup and quit."""
    audit(events)
    requests = [e["opcode"] for e in events if e["event"] == "native_tls_room_request"]
    replies = [e["opcode"] for e in events if e["event"] == "native_tls_room_s2c"]
    if requests.count(118) != 2 or replies.count(159) != 2:
        raise AssertionError("expected two accepted placements")
    if {129, 130} & set(requests):
        raise FileNotFoundError("monster crossed blast path; no clean pair of misses")
    if {205, 600, 175, 180} & set(replies):
        raise AssertionError("missed bombs removed an object or ended the stage")


def setup_window(events, opcode):
    """A late success is not a regression test for an early room action."""
    audit(events)
    started = chosen = False
    for e in events:
        if e["event"] == "native_tls_room_request":
            if e["opcode"] == 585:
                started, chosen = True, False
            if started and e["opcode"] == opcode:
                chosen = True
        if e["event"] == "native_tls_room_setup_written":
            return chosen
    return False


def check_rewards(before, after, ledger, slots):
    if set(before) != set(after) or len(ledger) != len(slots):
        raise AssertionError("missing player or duplicate payment")
    if len({match for match, *_ in ledger}) != 1 or {p for _, p, *_ in ledger} != set(slots):
        raise AssertionError("wrong match or player")
    for _, player, xp, gold in ledger:
        x, g = before[player]
        if min(xp, gold) < 0 or after[player] != (x + xp, g + gold):
            raise AssertionError("profile delta differs from transaction")


def check_single_grant(before, after, sender, recipient, sku, price):
    """A permanent, previously unowned Shop item must be the only grant."""
    cash = dict(before["cash"])
    cash[sender] -= price
    if sorted(cash.items()) != [tuple(row) for row in after["cash"]]:
        raise AssertionError("unexpected wallet delta outside Shop receipt")
    inventory = [tuple(row) for row in before["inventory"]]
    inventory.append((recipient, sku, 1, None))
    if sorted(inventory) != [tuple(row) for row in after["inventory"]]:
        raise AssertionError("unexpected inventory delta outside Shop receipt")
    for key in ("players", "equipped"):
        if before[key] != after[key]:
            raise AssertionError(f"{key} changed during Shop cycle")


def check_purchase(before, after, price, quantity=1):
    balance, owned = before
    if price < 0 or balance < price or after != (balance - price, owned + quantity):
        raise AssertionError("purchase must debit and grant exactly once")


def browse_pairs():
    """Executable covering array within a single read-only S1 session."""
    for row in pairwise({"first": ["shop", "profile"], "tab": [False, True], "inventory": [False, True]}):
        shop = ["shop"] + ["browse"] * row["tab"] + ["leave_shop"]
        profile = ["profile"] + (["bag", "close_bag"] if row["inventory"] else ["close_profile"])
        yield row, shop + profile if row["first"] == "shop" else profile + shop


def walk(path, state="lobby"):
    for action in path:
        state = advance(state, action)
    return state
