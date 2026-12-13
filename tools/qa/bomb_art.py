"""GE-BUG-012: two owned skins in a clean bag, no shop/purchase claims."""

import time

from .actions import wait
from .catalog import digest
from .report import save

SKINS = {295: (153457, "kr-item-4100342"), 310: (153552, "kr-item-5310033")}


def icons(kr):
    import numpy as np
    from content_census import Pack
    from kr_f4_catalog_export import F4_PACK_SHA256
    from player_package import oneclick_codec

    for name in ("CharTE.idx", "CharTE.idd"):
        if digest(kr / name) != F4_PACK_SHA256[name]:
            raise FileNotFoundError("need original KR 00967 " + name)
    pack = Pack(kr, "CharTE")
    codec, _ = oneclick_codec(None)
    result = {}
    for n in SKINS:
        data = codec.parse(pack.read(f"Icon/Bomb{n}icon"))
        h, w = data["sizes"][0]
        pixels = codec.decode_image(data["images"][0], w, h)[0]
        rgba = np.frombuffer(pixels, np.uint8).reshape(h, w, 4)
        y, x = np.where(rgba[:, :, 3] > 230)
        result[n] = y - y.min(), x - x.min(), rgba[y, x, :3].astype(np.int16)
    return result


def score(crop, icon):
    """Best fraction of opaque pixels within tolerance at the native scale."""
    import numpy as np

    y, x, rgb = icon
    pixels = np.asarray(crop.convert("RGB"), dtype=np.int16)
    dy, dx = np.indices((crop.height - y.max(), crop.width - x.max())).reshape(2, -1, 1)
    diff = np.abs(pixels[dy + y, dx + x] - rgb)
    return round(float((diff.max(axis=-1) < 22).mean(axis=1).max()), 3)


def play(batch, who, before, kr):
    player = batch.cfg["players"][0]
    if before["equipped"] or before["inventory"] != sorted(
        (player, sku, 1, None) for _, sku in SKINS.values()
    ):
        raise FileNotFoundError("need only two permanent boom skins; see bomb562 fixture")
    art = icons(kr)
    measured = {}

    def locate(n, label, points):
        who.hover(397, 301)

        def find():
            frame = who.frame()
            scores = [score(frame.crop((x - 30, y - 26, x + 30, y + 26)), art[n]) for x, y in points]
            if sum(v > .65 for v in scores) == 1:
                return frame, scores

        key = f"{label}{n}"
        frame, scores = wait(find, who.until(4), f"no unique KR icon: {key}")
        measured[key] = scores
        who.snap(key, frame)
        return scores.index(max(scores))

    free = [(135, 347), (201, 347)]
    active = [(122, 218)]
    for n, (item, sku) in SKINS.items():
        who.profile()
        who.bag()
        j = locate(n, "bag", [(477, 411), (549, 411)])
        for _ in range(2):
            who.click(477 + 72 * j, 411)
        who.screen("register")
        who.change_boom(item, False, locate(n, "available", free))
        locate(n, "registered", active)
        who.click(400, 501)
        who.close_bag()
        who.screen("lobby")
        if batch.snapshot() != dict(before, equipped=[(player, "kr-slot-t14-0", sku)]):
            raise AssertionError(f"wrong gear or balance for {item}")

        batch.golem_room(who)
        who.start_match(direct_clock=True)
        start = batch.mark(who.name, "place")
        who.hold("space", .16)
        who.hold("Up", .61)
        batch.event(start, "native_tls_room_s2c", 159)
        # The animated sprite can be partly hidden behind the block.
        # Compare both skins on the very same frame and keep the raw crop.
        for i in range(3):
            frame = who.frame()
            key = f"placed{n}-{i}"
            who.snap(key, frame)
            crop = frame.crop((8, 465, 72, 528))
            scores = {k: score(crop, icon) for k, icon in art.items()}
            measured[key] = scores
            save(batch.dest / "icons.json", measured)
            if scores[n] > .25 and max(v for k, v in scores.items() if k != n) < .1:
                break
        else:
            raise FileNotFoundError("review animated boom at spawn")
        time.sleep(3.2)
        who.quit_match()

        # A registered skin is no longer in the bag. Open the character tab.
        who.profile()
        who.bag()
        who.click(530, 106)
        locate(n, "worn", [(473, 318)])
        for _ in range(2):
            who.click(477, 315)
        who.screen("register")
        locate(n, "reopened", active)
        who.change_boom(item, True)
        locate(n, "removed", free)
        who.click(400, 501)
        who.close_bag()
        who.screen("lobby")
        save(batch.dest / "icons.json", measured)
        if batch.snapshot() != before:
            raise AssertionError(f"failed to restore gear or balance after {item}")
