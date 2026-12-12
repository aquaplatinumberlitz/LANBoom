"""MonGolem01: catch large visual divergence and sustained loss, not exact NPC identity."""

from collections import Counter
from statistics import median

from .report import save


def compare(pairs, events, dest):
    from PIL import ImageChops

    samples = [r["relay"] for r in events if r["event"] == "health_sample" and r.get("relay")]
    if len(samples) < 2 or len(pairs) < 3:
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
    motion = [[changed(a, b) for a, b in zip(view, view[1:])] for view in zip(*pairs)]
    apart = [changed(a, b) for a, b in pairs]
    save(dest / "golem.json", {"relay": delta, "delegates": delegates, "motion": motion, "apart": apart})
    if sorted(delegates.values()) != [22, 22]:
        raise AssertionError("expected 22 authority messages per client")
    if delta["received"] < 100 or min(delta.values()) < 0:
        raise FileNotFoundError("missing sustained relay traffic")
    if delta["rejected"] + delta["expired_in_pump"] > delta["received"] * 0.05:
        raise AssertionError("more than 5% relay loss during co-op")
    if median(apart) > 15000:
        raise AssertionError("Golem views diverge; inspect paired frames")
    if min(map(median, motion)) < 10000 or median(apart) > 10000:
        raise FileNotFoundError("insufficient shared motion; inspect paired frames")
