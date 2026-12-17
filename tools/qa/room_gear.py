"""Two-view room evidence with a same-level control and reversible gear changes."""

import time
import hashlib

from .report import save

# Independent KR runtime reference: the badge-217 slot crop is pixel-identical
# in the older peer533 run and the current candidate host view.
BADGE_217_SLOT_SHA256 = "b4762ebc637dc9da2b1382d500201475d7f658fab3f586e28f052bb5bbe625c8"


def compare(dest):
    import numpy as np
    from PIL import Image

    def change(samples, left, right):
        a, mask_a = samples[left]
        b, mask_b = samples[right]
        stable = (mask_a & mask_b)[:, :96]
        delta = np.abs(a[:, :96] - b[:, :96]).max(2)
        return [int(stable.sum()), int(((delta > 30) & stable).sum())]

    phases = ("both", "level", "neither", "badge", "restored")
    deltas = {}
    for who in "AB":
        samples = {}
        for name in phases:
            frames = []
            for i in range(4):
                files = list(dest.glob(f"*-{who}-{name}{i}.png"))
                if len(files) != 1:
                    raise FileNotFoundError(f"incomplete peer capture {who}/{name}/{i}")
                with Image.open(files[0]) as frame:
                    frames.append(np.asarray(frame.convert("RGB").crop((28, 96, 228, 216)), dtype=int))
            stack = np.asarray(frames)
            median_frame = np.median(stack, axis=0)
            # A room tile can blink once when the cursor/selection settles.
            # Require three of four captures to agree with the median instead
            # of rejecting the whole phase because of that transient frame.
            stable = (np.max(np.abs(stack - median_frame), axis=3) <= 10).sum(axis=0) >= 3
            samples[name] = median_frame, stable

        deltas[who] = [change(samples, x, y) for x, y in zip(phases, (*phases[1:], "both"), strict=True)]
        for name, (frame, stable) in samples.items():
            # Host and guest start at level 1; the guest never changes gear.
            left, right = (frame[58:72, x:x+16] for x in (71, 177))
            if not all(stable[58:72, x:x+16].all() for x in (71, 177)):
                raise FileNotFoundError(f"obscured medal: {who}/{name}")
            different = int((np.abs(left - right).max(2) > 30).sum())
            expect_plus = name in ("both", "level", "restored")
            if not (different >= 50 if expect_plus else different == 0):
                raise AssertionError(f"wrong +15 medal: {who}/{name}/{different}")
    save(dest / "room-gear.json", deltas)
    return deltas


def check_peer_gear(batch, host, guest, before):
    pid, observer = batch.cfg["players"][:2]
    slots = {217: (pid, "kr-slot-t5-217", "kr-item-1600033"), 218: (pid, "kr-slot-t6-218", "kr-item-1600040")}
    if (not set(slots.values()) <= set(before["equipped"])
            or not {pid, observer} <= {p for p, _, _, level in before["players"] if level == 1}
            or any(p == observer and slot in {e[1] for e in slots.values()} for p, slot, _ in before["equipped"])):
        raise FileNotFoundError("need level-1 peer fixture with only host wearing 217 and +15")
    worn = set(slots)
    for phase, toggle in (("both", None), ("level", 217), ("neither", 218), ("badge", 217), ("restored", 218)):
        host.profile()
        host.bag()
        host.click(641, 106)
        for slot in slots:
            host.screen(("on" if slot in worn else "off") + str(slot))
        if toggle in worn:
            host.equip((586 if toggle == 218 else 522, 294), f"off{toggle}", remove=True, clear_cursor=True)
            worn.remove(toggle)
        elif toggle:
            dx, dy = host.bag_item(f"stored{toggle}")
            host.equip((475 + dx, 410 + dy), f"on{toggle}", clear_cursor=True)
            worn.add(toggle)
        start = batch.mark(host.name, phase)
        host.close_bag()
        if toggle:
            batch.event(start, "native_tls_live_fullgame_dispatched", 512)
        state = batch.snapshot()
        save(batch.dest / f"{phase}.json", state)
        absent = {slots[k] for k in slots.keys() - worn}
        if state != dict(before, equipped=[e for e in before["equipped"] if e not in absent]):
            raise AssertionError(f"unrelated change or wrong equipment after {phase}")
        host.create()
        guest.join()
        for who in (host, guest):
            who.hover(420, 370)
        time.sleep(1)
        for i in range(4):
            for who in (host, guest):
                who.snap(phase + str(i))
            time.sleep(.2)
        guest.leave()
        host.leave()

    changes = compare(batch.dest)
    # A reversible difference does not prove the correct badge art. Never
    # substitute the level medal for an independent 217 reference.
    unseen = all(rows[i][1] == 0 for rows in changes.values() for i in (0, 2))
    badge = next(batch.dest.glob("*-A-badge0.png"), None)
    if badge is not None:
        from PIL import Image

        with Image.open(badge) as frame:
            slot_hash = hashlib.sha256(frame.convert("RGB").crop((99, 154, 115, 168)).tobytes()).hexdigest()
        if slot_hash == BADGE_217_SLOT_SHA256:
            return "PASS", "+15 toggle and peer badge projection match independent KR slot golden"
    reason = "no stable badge change" if unseen else "review possible badge change"
    return "BLOCKED", "+15 toggle verified; " + reason + "; need independent 217 reference"
