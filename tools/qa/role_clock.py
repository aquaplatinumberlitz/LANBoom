"""Replay HUD digits and the local spawn arrow of each idle role round (KR 00967 VI)."""

import json

from .report import save

# Row-major gold pixels, ten columns by eight. See docs/qa/runner.md.
DIGITS = (
    0x7FBFFC0F03C0F03FF800, 0x0C0300C0300C03008020, 0xFFBFF00DFFFFB00FFE00,
    0xFFBFF00FFFFFC03FFA00, 0xC0F03C0F03FFFFE00802, 0xFFBFEC03FEFFC03FFA00,
    0x7FBFEC03FEFFF03FF800, 0xFFFFF0381C0E06030100, 0x7FBFFC0FFFFFF03FF800,
    0x7FBFFC0FFF7FC037F900,
)


def help_outlines(frame, name):
    """Count dark red HELP! outline pixels at the two scripted blast sites."""
    import numpy as np

    sites = {
        "MonSnowBear07": ((200, 480), (440, 480)),
        "MonPen01": ((240, 120), (240, 360)),
        "MonSeal01": ((40, 0), (600, 0)),
        "MonTurtle01": ((40, 80), (40, 200)),
        "MonGolem01": ((40, 440), (40, 40)),
    }
    counts = []
    for x, y in sites[name]:
        roi = frame.crop((max(x - 85, 0), max(y - 40, 0), min(x + 85, 625), y + 40))
        rgb = np.asarray(roi.convert("RGB"), dtype=np.int16)
        counts.append(int((abs(rgb - [90, 23, 20]) <= 2).all(axis=2).sum()))
    return counts


# VI 800x600, white strokes of THUA!! and PERFECT!!, independent of
# the arena behind the panel and which row is highlighted.
RESULT_LABELS = {
    (435535871359998, 435535871359486, 435535871359024, 435660425410608,
     435626065786928, 435626065786928, 271000680496, 141872336896): "loss",
    # EN 949x uses LOSE!! in the same 50x8 result-row region. Keep the
    # language-specific mask alongside the KR/Vietnamese mask so the result
    # checker does not turn a completed multiplayer match into a fixture
    # blocker. This does not infer KO until a reviewed KO golden is available.
    (494746138050048, 494763183701760, 422332737521408, 422264034821888,
     457383948846848, 457388231231232, 57982846720, 140778291332608): "loss",
    (702571704742115, 870839183618102, 580542139465744, 17592186044416,
     0, 0, 0, 0): "win",
}


def result_label(frame, slot):
    pixels = frame.load()
    top = 154 + slot * 25
    mask = []
    for y in range(top, top + 8):
        bits = 0
        for i in range(50):
            color = pixels[86 + i, y]
            if min(color) > 145 and max(color) - min(color) < 45:
                bits |= 1 << i
        mask.append(bits)
    return RESULT_LABELS.get(tuple(mask))


def loss_rows(frame):
    return all(result_label(frame, slot) == "loss" for slot in (0, 1))


def seconds(path):
    from PIL import Image

    with Image.open(path) as frame:
        if frame.size != (800, 600):
            return None
        digits = []
        for x in (712, 726, 744, 758):
            tile = frame.crop((x, 79, x + 10, 87)).convert("RGB")
            mask = 0
            for y in range(8):
                for col in range(10):
                    r, g, b = tile.getpixel((col, y))
                    mask = mask * 2 + (r > 180 and g > 115 and b < 100)
            if mask not in DIGITS:
                return None
            digits.append(DIGITS.index(mask))
    m, n, s, t = digits
    return (10 * m + n) * 60 + 10 * s + t if s < 6 else None


def arrow(path, x):
    """Look for the cyan shaft at the expected seat, allowing vertical animation."""
    from PIL import Image

    colors = ((42, 176, 240), (109, 218, 251), (152, 242, 254), (217, 249, 255),
              (240, 253, 255), (197, 248, 255), (135, 232, 255))
    with Image.open(path) as frame:
        if frame.size != (800, 600):
            return None
        strip = frame.crop((x - 5, 20, x + 6, 553)).convert("RGB")
    for offset in range(5):
        streak = 0
        for y in range(strip.height):
            # The Zombie vignette dims the arrow; compare its shape and
            # color ratios against the bright center pixel of the shaft.
            light = strip.getpixel((offset + 4, y))[2]
            if light < 140:
                streak = 0
                continue
            delta = sum(
                abs(a * 255 - b * light) for i, color in enumerate(colors)
                for a, b in zip(strip.getpixel((offset + i, y)), color)
            )
            streak = streak + 1 if delta < 10 * 21 * light else 0
            if streak == 3:
                return y + 18
    return False


def replay(source, dest, *, markers=False):
    rows = {}
    for name in ("A", "B"):
        shots = sorted(
            (p for p in source.glob(f"*-{name}-*.png") if p.stem.split("-")[-1] in ("match", "result")),
            key=lambda p: int(p.name.split("-")[0]),
        )
        if [p.stem.split("-")[-1] for p in shots] != ["match", "match", "result"] * 2:
            return "BLOCKED", "need two samples and one result per map per client"
        if markers:
            centers = (160, 320) if name == "A" else (560, 80)
            rows[name] = {p.name: arrow(p, centers[i // 3]) for i, p in enumerate(shots) if i % 3 != 2}
        else:
            rows[name] = {p.name: seconds(p) for p in shots}
    save(dest / ("markers.json" if markers else "clock.json"), {"source": str(source.relative_to(source.parents[1])), "frames": rows})
    failures = []
    unknown = []
    for i, mode in enumerate(("Zombie04", "Gumiho01")):
        history = json.loads((source / f"history-{i}.json").read_bytes())
        if len(history) != 2 or any(
            row[:3] != [mode, "complete", "timeout"] or not 89 <= row[3] <= 105 or row[4] != "present"
            for row in history
        ):
            return "BLOCKED", f"missing idle deadline on {mode}"
        views = []
        for name, frames in rows.items():
            if markers:
                positions = list(frames.values())[2*i:2*i+2]
                if None in positions:
                    unknown.append(f"{mode}/{name}")
                elif positions == [False, False]:
                    failures.append(f"{mode}/{name}: no local arrow in either sample")
                elif False in positions:
                    unknown.append(f"{mode}/{name}")
                continue
            values = list(frames.values())[3*i:3*i+3]
            if None in values:
                unknown.append(f"{mode}/{name}")
                continue
            first, later, end = values
            if not (80 <= first <= 90 and 9 <= first - later <= 20 and end <= 3):
                failures.append(f"{mode}/{name}: {values}")
            views.append(values)
        if len(views) == 2 and any(abs(a - b) > 2 for a, b in zip(*views)):
            failures.append(f"{mode}: clients disagree")
    if failures:
        return "FAIL", "; ".join(failures)
    if unknown:
        return "BLOCKED", "incomplete HUD samples: " + ", ".join(unknown)
    if markers:
        return "PASS", "local arrows at both expected spawns; no role or sprite claim"
    return "PASS", "both HUD countdowns and deadline on Zombie04 and Gumiho01 only"
