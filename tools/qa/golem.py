"""MonGolem01: catch large visual divergence and sustained loss, not exact NPC identity."""

import hashlib
import json
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from itertools import combinations, pairwise
from statistics import median

from .model import check_rewards, placements
from .report import save


# Reviewed VI text only. A new localized rendering is inconclusive until
# reviewed; absence of these hashes never proves a translation is correct.
VI_MAP_ROWS = {
    "MonPen01": "3f01c192c5fb5e17d55217053f2a7ae39ecdec06e4cad816144d163c289e7a92",
    "MonSeal01": "886009bdf5069201f65e868dbeba49f0db9c80d9477f1d20fe8b53169ccdeb4e",
    "MonSnowBear07": "f72b8ee4a3519a256288cdb781f05a420152e0d7734aea8dbe7834c523939911",
    "MonTurtle01": "8d979f18ec083cf851d2aa1ea037a1d1195f9bb53c21ea132384f59c8f0d7f63",
    "MonWarsBBR": "b364bf0ea66996cfab97012e10df1f8a830d0066c22be24da4c68e17dd2f26ec",
}

# Candidate EN/KO golden captured from the same 100 ms package and verified
# against the KR client map catalog. The map names are shared romanized KR
# proper names; the surrounding UI is localized by the selected language.
EN_KO_MAP_ROWS = {
    "MonPen01": "e383c712092aa032c673a4cc2465687e67b69a1ac7ab7e750829da42c36e2e2e",
    "MonSeal01": "a9230ecbec4a1bab7fa85f6936b858c4c9bec629dec3f60701f41e15a1c71ff1",
    "MonSnowBear07": "3660290ae4791bacc1ade56905007068e7f8a6e6938434566272a8f0ec3bd62b",
    "MonTurtle01": "775ce265df0946699f42919cb540d31865f6490965bdef8e47e24d6512ec7596",
    "MonWarsBBR": "00455cc9342fea9fc48b174b6065fca268536dbe78da733156e9c88c5523ab07",
}


def picker_language(folder, dest):
    """Reject the known VI row rendering in an EN/KO Monster picker."""
    from PIL import Image

    language = json.loads((folder.parents[1] / "build.json").read_bytes()).get("language")
    shots = list(folder.glob("*-A-coop-picker.png"))
    if language not in ("en", "ko") or len(shots) != 1:
        raise FileNotFoundError("need a single EN or KO host Monster picker")
    with Image.open(shots[0]) as image:
        if image.size != (800, 600):
            raise FileNotFoundError("need native QA canvas")
        frame = image.convert("RGB")
    found = []
    localized = []
    for name, y in zip(VI_MAP_ROWS, (213, 227, 241, 255, 269), strict=True):
        row = frame.crop((358, y - 6, 430, y + 6))
        digest = hashlib.sha256(row.tobytes()).hexdigest()
        if digest == VI_MAP_ROWS[name]:
            found.append(name)
        if digest == EN_KO_MAP_ROWS[name]:
            localized.append(name)
    save(dest / "map-labels.json", {"language": language, "frame": shots[0].name,
                                     "vi": found, "golden": localized})
    if found:
        return "FAIL", f"{language} picker displays VI: {', '.join(found)}"
    if localized == list(EN_KO_MAP_ROWS):
        return "PASS", f"{language} picker matches approved KR map-name golden"
    return "BLOCKED", "no known VI row; verify translations against reviewed localized images"


def check_pair_preview(folder):
    """Compare B at join and before Ready with A after Ready, before play."""
    import numpy as np
    from PIL import Image

    def number(path):
        return int(path.name.split("-", 1)[0])

    def read(path):
        with Image.open(path) as source:
            frame = source.convert("RGB")
        fields = []
        for box in ((644, 349, 770, 365), (688, 369, 703, 385)):
            green = np.asarray(frame.crop(box).getchannel("G"))
            ink = green > .77 * green.max()
            if green.max() < 50 or not 10 <= ink.sum() < ink.size // 2:
                raise FileNotFoundError(f"{path.name}: unreadable map title or seat count")
            fields.append(ink)
        return fields, np.asarray(frame.crop((488, 349, 637, 475)), dtype=float)

    ready = sorted(folder.glob("*-A-coop-ready.png"), key=number)
    if len(ready) != 1:
        raise FileNotFoundError("need one paired Ready frame")
    # Golem package-specific room chrome is captured with an explicit
    # `-unverified` suffix; the native map/title/seat assertions below remain
    # mandatory.  Accept both naming forms so a visual-crop rename does not
    # turn a completed join/Ready sequence into a false BLOCKED result.
    rooms = sorted((p for p in folder.glob("*-?-room*.png") if number(p) < number(ready[0])), key=number)
    guest = [p for p in rooms if "-B-" in p.name]
    if len(guest) != 2 or "-A-" not in rooms[-1].name:
        raise FileNotFoundError("need B join and ready frames followed by A's room")
    expected, target = read(rooms[-1])
    for shot in guest:
        actual, thumb = read(shot)
        # Normalize only the brightness of the transition, not its content.
        if min(thumb.mean(), target.mean()) < 1:
            raise FileNotFoundError(f"{shot.name}: blank preview")
        delta = np.abs(thumb - target * thumb.mean() / target.mean()).mean()
        if delta > 5 or any(not np.array_equal(x, y) for x, y in zip(actual, expected, strict=True)):
            raise AssertionError(f"{shot.name}: map title, seats or thumbnail differ from {rooms[-1].name}")


def turtle_stars(source):
    """Four mandatory stars after the delayed XML rows; verify they leave their tiles."""
    from PIL import Image, ImageChops

    cells = [(7, 1), (7, 6), (7, 11), (8, 2)]
    areas = {}
    for seat in "AB":
        samples = []
        for index in range(4):
            shots = list(source.glob(f"*-{seat}-spawn{index}.png"))
            if len(shots) != 1:
                raise FileNotFoundError("missing or ambiguous Turtle frame")
            with Image.open(shots[0]) as im:
                r, g, b = im.convert("RGB").split()
            blue = b.point(lambda v: 255 if v > 150 else 0)
            br = ImageChops.subtract(b, r).point(lambda v: 255 if v > 20 else 0)
            rg = ImageChops.subtract(r, g).point(lambda v: 255 if v > 40 else 0)
            purple = ImageChops.darker(blue, ImageChops.darker(br, rg))
            if purple.histogram()[255] < 7000:
                raise FileNotFoundError("cannot identify Turtle arena")
            samples.append([purple.crop((20 + x*40, 40 + y*40, 60 + x*40, 80 + y*40)).histogram()[255]
                            for x, y in cells])
        areas[seat] = samples
    return areas


def check_stars(areas):
    # Idle sprites cover 681–772 pixels across animation phases. One tile
    # can be occupied by a different passing star, hence the separate gray zone.
    lows = [min(col) for seat in "AB" for col in zip(*areas[seat], strict=True)]
    if any(all(v >= 600 for v in row) for row in (lows[:4], lows[4:])):
        return "FAIL", "all four initial purple cells stayed occupied on at least one seat"
    if max(lows) >= 200:
        return "BLOCKED", "inconclusive Turtle movement; inspect paired frames"
    return "PASS", "four initial purple cells vacated on both seats; no wave or victory claim"


def roster_motion(source):
    """Replay paired Pen/Seal screenshots. Pixel differences are not AI or sync proof."""
    from PIL import Image, ImageChops

    name = json.loads((source / "roster.json").read_bytes())["map"]
    pen = name == "MonPen01"
    if name not in ("MonPen01", "MonSeal01"):
        raise ValueError("no motion reference for this map")
    boxes = ([(20, 45, 60, 545), (580, 45, 620, 545), (100, 272, 540, 325)] if pen else
             [(x, y, x + 95, y + 135) for x in (190, 355) for y in (40, 235, 413)])

    def mask(crop):
        r, g, b = crop.split()
        if pen:
            dark = ImageChops.lighter(ImageChops.lighter(r, g), b)
            return dark.point(lambda c: 255 if c < 90 else 0)
        orange = ImageChops.darker(r.point(lambda c: 255 if c > 200 else 0),
                                   g.point(lambda c: 255 if 80 < c < 165 else 0))
        return ImageChops.darker(orange, b.point(lambda c: 255 if c < 40 else 0))

    motion = {}
    for seat in "AB":
        frames = []
        for i in range(4):
            shots = list(source.glob(f"*-{seat}-spawn{i}.png"))
            if len(shots) != 1:
                raise FileNotFoundError(f"missing or ambiguous frame: {seat} spawn{i}")
            with Image.open(shots[0]) as im:
                frames.append(im.convert("RGB"))
        motion[seat] = []
        for box in boxes:
            shapes = [mask(frame.crop(box)) for frame in frames]
            motion[seat].append(max(ImageChops.difference(a, b).histogram()[255]
                                    for a, b in combinations(shapes, 2)))
    return motion


def stones(frame):
    """Isolate brown stones, excluding the floor and spawns. Four pixels per cell."""
    from PIL import Image, ImageChops

    red, green, blue = frame.crop((115, 85, 555, 525)).split()
    rg = ImageChops.subtract(red, green).point(lambda x: 255 if 13 < x < 50 else 0)
    gb = ImageChops.subtract(green, blue).point(lambda x: 255 if 14 < x < 56 else 0)
    brown = ImageChops.darker(ImageChops.darker(rg, gb), blue.point(lambda x: 255 if x > 63 else 0))
    return brown.resize((110, 110), Image.Resampling.BOX).point(lambda x: 255 if x > 70 else 0)


def lane_area(frame):
    """Area of the three stones patrolling the lower left, in 4x4 cells."""
    return stones(frame).crop((0, 65, 28, 108)).histogram()[255]


def check_lane(events, samples):
    """One or more real hits, reflected in both rosters and both views."""
    if any(len(samples[k]) != 2 or any(len(v) < 4 for v in samples[k]) for k in ("before", "after")):
        raise FileNotFoundError("missing lane samples")
    hits = [e for e in events if e["event"] == "native_tls_coop_hit"]
    replies = [e for e in events if e["event"] == "native_tls_room_s2c"]
    if any(e["opcode"] in {175, 180, 600} for e in replies):
        raise AssertionError("unexpected result or transition during Golem lane")
    if any((e["stage"], e["a"], e["b"]) != (0, 1, 0) for e in hits):
        raise FileNotFoundError("unclassified monster report")
    ids = {e["object"] for e in hits}
    placed, peers, cancelled = placements(events)
    removed = Counter(e["stream_id"] for e in replies if e["opcode"] == 205)
    if cancelled or len(peers) != 2 or set(peers.values()) != {placed}:
        raise AssertionError("placements did not reach both clients")
    if removed != {peer: len(ids) for peer in peers if ids}:
        raise AssertionError("expected one removal per hit object and client")
    if not ids:
        raise FileNotFoundError("no stone hit on this attempt")
    # Count at peak separation: overlapping moving stones can look like one.
    if len(ids) > 3 or any(not 90 <= max(v) <= 120 for v in samples["before"]):
        raise FileNotFoundError("not a three-stone start")
    check_lane_remaining(len(ids), samples["after"])
    return len(ids)


def check_lane_remaining(removed, views):
    low, high = [(0, 6), (28, 44), (60, 80)][3 - removed]
    for view in views:
        if max(view) > high:
            raise AssertionError("excess Golem area after removal")
        if max(view) < low:
            raise FileNotFoundError("inconclusive Golem area after removal")


# Lower and upper spawn routes, west to east. The two fixture characters
# have different speeds. Return to the wall after each attempt to reset drift.
ROUTES = (
    ("Up", "Down", (({4, 5, 19}, .305), ({8, 9, 20}, 1.086), ({12, 13, 21}, 1.87))),
    ("Down", "Up", (({6, 7, 16}, .405), ({10, 11, 17}, 1.34), ({14, 15, 18}, 2.28))),
)


def strike(who, route, removed, depth):
    approach, retreat, targets = route
    for ids, forward in targets:
        if ids - removed:
            who.hold(approach, depth)
            who.hold("Right", forward)
            who.hold("space", .09)
            who.hold("Left", forward + .17)
            who.hold(retreat, .8)
            return


def defeated(events):
    hits = [e for e in events if e["event"] == "native_tls_coop_hit"]
    if any((e["stage"], e["a"], e["b"]) != (0, 1, 0) or e["object"] not in range(4, 22)
           for e in hits):
        raise AssertionError("invalid Golem hit or wrong stage")
    ids = {e["object"] for e in hits}
    if len(ids) != len(hits):
        raise AssertionError("duplicate Golem hit")
    return ids


def confirmed_death(events):
    return (
        any(e["event"] == "native_tls_room_request" and e.get("opcode") == 127
            and e.get("subtype") == 19 for e in events)
        and any(e["event"] == "native_tls_room_s2c" and e.get("opcode") == 170
                and e.get("label") == "life170-19" for e in events)
    )


def lost_lane(events, removed):
    # The two routes never cross the center wall. The log does not identify
    # the fallen player, so keep trying if either half is already clear.
    return confirmed_death(events) and all(
        any(ids - removed for ids, _ in targets) for _, _, targets in ROUTES
    )


def check_handover(events, stream, expected):
    """Check the departing player's handover, not the next stage's initial roster."""
    sequence = []
    for e in events:
        if e["event"] != "native_tls_room_s2c":
            continue
        if e["opcode"] == 600:
            break
        if e["opcode"] in (203, 204, 159) or e.get("label") == "departure170-19":
            sequence.append((e["opcode"], e["label"], e["stream_id"]))
    wanted = [(170, "departure170-19", stream)] + [(204, "mon-transfer204", stream)] * expected
    remaining = sequence[len(wanted):]
    if sequence[:len(wanted)] != wanted or set(remaining) != {(159, "bomb159", stream)}:
        raise AssertionError(f"expected {expected} transfers before survivor placement: {sequence}")


def check_last_player(rows, stream, receipt, ids, host_leaves, before, after, arena="MonGolem01"):
    # TLS logs 159 but not 158. Check the actual trap and death instead.
    sequence = []
    for row in rows:
        op = row.get("opcode")
        if row["event"] == "native_tls_room_s2c" and op in (159, 160, 175, 180):
            sequence.append((op, row["stream_id"]))
        elif row["event"] == "native_tls_room_request":
            if op == 118:
                sequence.append((op, None))
            elif op == 127 and row.get("subtype") in (17, 19):
                sequence.append((op, row["subtype"]))
    if sequence != [(118, None), (159, stream), (127, 17), (127, 19), (175, stream), (180, stream)]:
        raise AssertionError(f"expected placement, trap, death, loss and return: {sequence}")
    if len(receipt["matches"]) != 1 or receipt["matches"][0][1:] != (arena, "complete", "all_dead"):
        raise AssertionError("wrong co-op loss")
    match = receipt["matches"][0][0]
    expected = []
    left = 0 if host_leaves else 1
    for i, pid in enumerate(ids):
        amount = 0 if i == left else 30
        expected.append((match, pid, amount, amount))
    if receipt["players"] != [(i, 0, pid, "loss", "left" if i == left else "present")
                              for i, pid in enumerate(ids)]:
        raise AssertionError("wrong co-op participation or result")
    if sorted(receipt["ledger"]) != sorted(expected):
        raise AssertionError("wrong co-op exit rewards")
    wallets = [{p: (x, g) for p, x, g, _ in snap["players"] if p in ids}
               for snap in (before, after)]
    check_rewards(*wallets, receipt["ledger"], ids)


def clear_arena(batch, host, guest):
    # 129 reports stage zero even after 600/198. Scope IDs to the new arena.
    # The lower patrol can reach A before the first plant if we wait 5s.
    time.sleep(2)
    start = batch.mark(host.name, "golem-clear")
    with ThreadPoolExecutor(2) as pool:
        # A moving Golem can cross the target tile while the paired client is
        # still applying the previous bomb. Keep retries bounded by the 18
        # distinct objective IDs instead of treating one missed placement as
        # a gameplay failure.
        for i in range(18):
            events = batch.events()[start:]
            removed = defeated(events)
            if len(removed) == 18 or any(e.get("opcode") == 175 for e in events):
                break
            for who in (host, guest):
                if not who.compare("match"):
                    raise FileNotFoundError("lost Golem HUD before clear")
            if lost_lane(events, removed):
                raise FileNotFoundError(
                    f"player eliminated with both lanes unfinished ({len(removed)}/18 Golems)"
                )
            mark = batch.mark(host.name, f"strike-{i}")
            tasks = [pool.submit(strike, who, route, removed, .43 if i % 3 == 1 else .63)
                     for who, route in zip((host, guest), ROUTES, strict=True)]
            for task in tasks:
                task.result()
            time.sleep(2.18)
            if not any(e.get("opcode") == 159 for e in batch.events()[mark:]):
                continue
    events = batch.events()[start:]
    placed, peers, cancelled = placements(events)
    if len(defeated(events)) != 18:
        raise FileNotFoundError("did not clear all 18 Golems within the attempt")
    if not placed or cancelled or len(peers) != 2 or set(peers.values()) != {placed}:
        raise AssertionError("Golem placements did not reach both clients")
    batch.event(start, "native_tls_room_s2c", 175, 12)
    return start


def displacement(a, b):
    """Fraction outside the other view's silhouette plus 12px in either direction."""
    from PIL import ImageChops, ImageFilter

    def outside(x, y):
        count = x.histogram()[255]
        if count < 500:
            raise FileNotFoundError("not enough visible Golems")
        missed = ImageChops.subtract(x, y.filter(ImageFilter.MaxFilter(7)))
        return round(missed.histogram()[255] / count, 4)

    return max(outside(a, b), outside(b, a))


def compare(pairs, events, dest):
    from PIL import ImageChops

    samples = [r["relay"] for r in events if r["event"] == "health_sample" and r.get("relay")]
    if len(samples) < 2 or len(pairs) != 6:
        raise FileNotFoundError("need relay counters and paired frames")

    def changed(a, b):
        # Exclude both spawn lanes, animated flowers, chat and timer.
        box = (115, 85, 558, 525)
        red, green, blue = ImageChops.difference(a.crop(box), b.crop(box)).split()
        return sum(ImageChops.lighter(red, ImageChops.lighter(green, blue)).histogram()[46:])

    delta = {k: samples[-1][k] - samples[0][k] for k in (
        "received", "rejected", "expired_in_pump", "submitted_to_quic"
    )}
    delegates = Counter(
        r["stream_id"] for r in events if r["event"] == "native_tls_room_s2c" and r["opcode"] == 204
    )
    motion = [[changed(a, b) for a, b in pairwise(view)] for view in zip(*pairs)]
    apart = [changed(a, b) for a, b in pairs]
    offset = [displacement(stones(a), stones(b)) for a, b in pairs]
    control = [displacement(stones(a), stones(b)) for (a, _), (_, b) in pairwise(pairs)]
    save(dest / "golem.json", {"relay": delta, "delegates": delegates, "motion": motion,
                               "apart": apart, "outside": offset, "wrong_time": control})
    if sorted(delegates.values()) != [22, 22]:
        raise AssertionError("expected 22 authority messages per client")
    if delta["received"] < 100 or min(delta.values()) < 0:
        raise FileNotFoundError("missing sustained relay traffic")
    if delta["rejected"] + delta["expired_in_pump"] > delta["received"] * 0.05:
        raise AssertionError("more than 5% relay loss during co-op")
    if median(offset) > 0.15 or max(offset) > 0.25:
        raise AssertionError("Golem positions diverge; inspect paired frames")
    if min(map(median, motion)) < 10000 or median(control) < 0.20:
        raise FileNotFoundError("motion or wrong-time control inconclusive")
    # `apart` is retained as a diagnostic for the report, but it is not a
    # position oracle: the Golem sprite changes animation cells between two
    # clients even when their occupied tiles agree.  R10 showed this clearly
    # (`outside` <= 0.044 while `apart` crossed 15k).  Silhouette displacement
    # is the state-sensitive gate; the wrong-time control above still proves
    # that the capture can detect a genuinely shifted observation.
    if median(offset) > 0.08 or max(offset) > 0.20:
        raise FileNotFoundError("borderline Golem disagreement; inspect paired frames")


def gauge_pixels(frame):
    bar = frame.convert("RGB").crop((281, 144, 363, 145))
    colors = {rgb: count for count, rgb in bar.getcolors(82)}
    return [colors.get(rgb, 0) for rgb in ((0, 153, 251), (249, 100, 0), (180,) * 3)]


def check_exit_bars(source, survivor):
    from PIL import Image

    samples = [(seat, "control-hit", 69) for seat in "AB"]
    samples.extend((survivor, label, fill) for label, fill in
                   (("boss-before", 69), ("boss-0", 61), ("boss-1", 53)))
    for seat, label, expected in samples:
        shots = list(source.glob(f"*-{seat}-{label}.png"))
        if len(shots) != 1:
            raise FileNotFoundError(f"{seat}: missing or ambiguous {label}")
        with Image.open(shots[0]) as frame:
            blue, orange, gray = gauge_pixels(frame)
        if blue + orange + gray < 70:
            raise FileNotFoundError(f"{seat}: unreadable {label} HP")
        if orange or abs(blue - expected) > 2 or abs(blue + gray - 74) > 2:
            raise AssertionError(f"{seat}: wrong {label} HP: {blue}/{orange}/{gray}")


def require_stage_outfits(players, equipped):
    """The ghost detector needs the grey rim on A and an unobscured red B."""
    if len(players) != 2 or len(set(players)) != 2:
        raise FileNotFoundError("need two distinct monster456 players")
    host, guest = players
    clothes = {(pid, slot, sku) for pid, slot, sku in equipped
               if pid in (host, guest) and slot.startswith("kr-slot-t19-")}
    expected = {(host, f"kr-slot-t19-{slot}", f"kr-item-{sku}")
                for slot, sku in ((125, 1601031), (130, 1601029), (131, 1601030))}
    if clothes != expected:
        raise FileNotFoundError("stage actor colors require monster456 outfits on A and default B")


def check_stage_actors(source, survivor):
    """VI monster456: the only survivor spawns at bottom left in either direction."""
    from PIL import Image
    from .role_clock import arrow, seconds

    rows = []
    for label in ("second-stage", "stage-follow0", "stage-follow1", "stage-follow2"):
        shots = list(source.glob(f"*-{survivor}-{label}.png"))
        if len(shots) != 1:
            raise FileNotFoundError(f"missing or ambiguous {label}")
        shot = shots[0]
        clock = seconds(shot)
        if clock is None or not 100 <= clock <= 120 or not 415 <= (arrow(shot, 40) or 0) <= 440:
            raise FileNotFoundError(f"missing Golem HUD or survivor marker: {shot.name}")
        with Image.open(shot) as frame:
            def ink(rect, palette):
                colors = frame.crop(rect).convert("RGB").getcolors(4096)
                return sum(n for n, color in colors if color in palette)

            # The absent host can be almost completely behind B; check the
            # exposed rim of A's cap as well as both guest spawn positions.
            red = {(215, 0, 0), (235, 0, 0), (255, 31, 31)}
            hat = ink((8, 444, 72, 466), {(74, 77, 74), (90, 89, 90)})
            top = ink((22, 60, 58, 109), red)
            bottom = ink((22, 460, 58, 509), red)
        rows.append((clock, hat, top, bottom))
    save(source / "stage-actors.json", rows)
    if rows[0][0] - rows[-1][0] < 2:
        raise FileNotFoundError("stage clock did not progress")
    if any(top >= 120 or (hat >= 20 and bottom >= 120) for _, hat, top, bottom in rows):
        raise AssertionError("departed player visible on Golem field")
    for _, hat, top, bottom in rows:
        if top > 5 or not (hat >= 20 and bottom <= 5 if survivor == "A" else hat <= 5 and bottom >= 120):
            raise FileNotFoundError("uncertain player colors after stage change")


def check_boss_active(events, stream, shot):
    from .role_clock import seconds

    if any(e.get("opcode") == 175 and e.get("event") == "native_tls_room_s2c"
           and e.get("stream_id") == stream for e in events):
        if seconds(shot) == 0:
            raise FileNotFoundError("boss timer expired before stage change")
        raise AssertionError("unexpected result before clearing boss")


def align_boss_strike(position, hold, x):
    """Correct drift on the confirmation frame too, within the same six nudges."""
    for attempt in range(7):
        u, v = position()
        if abs(u - x) < 10:
            u, v = position()
        if abs(u - x) < 10 or attempt == 6:
            return u, v
        hold("Right" if u < x else "Left", max(.022, abs(x - u) / 190 - .032))
        time.sleep(.22)


def boss_exit(batch, host, guest, host_leaves, *, transition=False, play_on=False):
    import numpy as np

    def position():
        a = np.asarray(last.frame().convert("RGB").crop((125, 175, 275, 255)))
        y, x = np.where((a[:, :, 2] > 213) & (a[:, :, 1] > 139) & (a[:, :, 0] < 147))
        if len(x) < 48:
            raise FileNotFoundError("missing blue player arrow")
        return int(np.median(x) + 125), int(np.median(y) + 175)

    batch.coop_start(host, guest)
    quitter, last = (host, guest) if host_leaves else (guest, host)
    # Both attack from the upper lane. B is slower than A.
    quitter.hold("Left", 1.15)
    if host_leaves:
        guest.hold("Up", .38)
        time.sleep(.25)
    for who in (host, guest):
        who.snap("control")
    x, y = position()
    coords = [(x, y)]
    mark = batch.mark(last.name, "control")
    last.hold("space", .18)
    last.hold("Left", 1.15)
    time.sleep(3.9)
    for who in (host, guest):
        who.snap("control-hit")
    control = {e["stream_id"] for e in batch.events()[mark:] if e.get("label") == "wars_hit176"}
    if len(control) != 2:
        raise FileNotFoundError("no control hit")
    last.hold("Right", 1.16 if host_leaves else .96)
    time.sleep(.2)
    cut = batch.mark(quitter.name, "boss-quit")
    quitter.quit_match()
    departure = batch.event(cut, "native_tls_room_s2c", 170)
    last.snap("boss-before")
    strikes = 9 if transition else 2
    for n in range(strikes):
        u, v = align_boss_strike(position, last.hold, x)
        coords.append((u, v))
        save(batch.dest / "aim.json", coords)
        if abs(u - x) >= 10 or abs(v - y) >= 16:
            raise FileNotFoundError("failed to return to control position")
        last.snap(f"position{n}")
        start = batch.mark(last.name, "boss-strike")
        last.hold("space", .18)
        last.hold("Left", 1.15)
        batch.event(start, "native_tls_room_s2c", 159, 5)
        time.sleep(3.9)
        shot = last.snap(f"boss-{n}")
        if n + 1 < strikes:
            # Result text can look like an arrow. Do not move on the score panel.
            check_boss_active(batch.events()[start:], departure["stream_id"], shot)
            if transition:
                batch.event(start, "native_tls_room_s2c", 176, 3)
            last.hold("Right", 1.16 if host_leaves else .96)
            time.sleep(.18)
    if transition:
        batch.event(start, "native_tls_room_s2c", 205, 4)
        batch.event(start, "native_tls_room_s2c", 198, 20)
        batch.event(start, "native_tls_room_s2c", 204, 7)
        time.sleep(2.1)
        last.screen("match")
        last.snap("second-stage")
        for i in range(3):
            time.sleep(1.25)
            last.snap(f"stage-follow{i}")
    events = batch.events()[cut:]
    if not play_on:
        last.quit_match()
    labels = [e["label"] for e in events if e["event"] == "native_tls_room_s2c"
              and e["stream_id"] == departure["stream_id"]]
    save(batch.dest / "boss-exit.json", labels)
    check_handover(events, departure["stream_id"], 1 if host_leaves else 0)
    if departure["stream_id"] not in control or labels[:1] != ["departure170-19"]:
        raise AssertionError("missing survivor notification")
    expected = ["bomb159", "wars_hit176"] * strikes
    if transition:
        expected[-1:] = ["boss_defeat205", "stage600", "stage-clock198"] + ["stage-monhost204"] * 22
    if [v for v in labels if v in {*expected, "bomb160", "rank175"}] != expected:
        raise AssertionError("missing post-exit hits")
    check_exit_bars(batch.dest, last.name)
    if transition:
        check_stage_actors(batch.dest, last.name)
    return last, departure


def gauge(source, dest):
    from PIL import Image

    events = json.loads((source / "events.json").read_bytes())
    hits = [r for r in events if r["event"] == "native_tls_coop_hit"]
    requests = sum(r["event"] == "native_tls_room_request" and r["opcode"] == 129 for r in events)
    if requests != 10 or [(r["stage"], r["object"], r["a"], r["b"]) for r in hits] != [(0, 0, 1, 0)] * 10:
        return "BLOCKED", "need ten stage-zero boss hits"
    streams = {}
    for row in events:
        if row["event"] == "native_tls_room_s2c" and row["opcode"] in (176, 205):
            streams.setdefault(row["stream_id"], []).append(row["label"])
    pixels = {}
    for seat in ("A", "B"):
        bars = []
        for n in range(1, 10):
            shots = list(source.glob(f"*-{seat}-hp{n}.png"))
            if len(shots) != 1:
                return "BLOCKED", "missing paired HP screenshots"
            with Image.open(shots[0]) as frame:
                bars.append(gauge_pixels(frame))
        pixels[seat] = bars
    save(dest / "gauge.json", {"source": str(source.relative_to(source.parents[1])),
                               "blue_orange_gray": pixels, "streams": streams})
    for seat, bars in pixels.items():
        for n, (blue, orange, gray) in enumerate(bars, 1):
            if blue + orange + gray < 70:
                return "BLOCKED", f"{seat} unreadable HP bar at hit {n}"
            # 82px centre stripe, excluding four blended pixels at each end of a segment.
            fill, other = (blue, orange) if n < 5 else (orange, blue)
            if other or abs(fill - (82 * (10 - n) // 10 - 4)) > 2 or abs(gray + fill - 74) > 2:
                return "FAIL", f"{seat} incorrect HP length or color at hit {n}; see gauge.json"
    if list(streams.values()) != [["wars_hit176"] * 9 + ["boss_defeat205"]] * 2:
        return "FAIL", "expected nine health updates then one defeat per stream"
    return "PASS", "both bars track 9 hits, turn orange at 5, defeat on 10; no AI claim"


def clock(source, dest):
    from .role_clock import seconds

    readings = {}
    for label in ("match", "hp1", "hp9", "golem0", "golem5"):
        pair = []
        for seat in ("A", "B"):
            shots = list(source.glob(f"*-{seat}-{label}.png"))
            pair.append(seconds(shots[0]) if len(shots) == 1 else None)
        readings[label] = pair
    save(dest / "clock.json", {"source": str(source.relative_to(source.parents[1])), "hud": readings})
    for label, (a, b) in readings.items():
        if a is None or b is None:
            return "BLOCKED", f"missing frame or unreadable digits at {label}"
        if abs(a - b) > 2:
            return "FAIL", f"clocks disagree at {label}: {a}, {b}"
    for start, hit, late, first, last in zip(*readings.values()):
        if not (110 <= start <= 120 and start > hit > late and 25 <= hit - late <= 60):
            return "FAIL", "expected active 120s on MonWarsBBR and countdown through hit 9"
        if not (110 <= first <= 120 and 8 <= first - last <= 18):
            return "FAIL", "expected fresh 120s clock on MonGolem01"
    return "PASS", "both clocks count down and reset on transition; no timeout claim"
