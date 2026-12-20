"""Bounded native CustomMap author-to-match recipe.

Coordinates are expressed in the 800x600 client canvas. The route is kept in
one reusable recipe because the same sequence is needed for every F7 retry.
It records packet and filesystem evidence separately from visual screenshots.
"""

import time

from .actions import wait
from .report import save


def _click(who, x, y, delay=0.8):
    who.click(x, y)
    time.sleep(delay)


def _has_event(batch, start, event, **fields):
    return any(
        row.get("event") == event and all(row.get(k) == v for k, v in fields.items())
        for row in batch.events()[start:]
    )


def _wait_event(batch, start, event, seconds=15, **fields):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if _has_event(batch, start, event, **fields):
            return
        time.sleep(0.12)
    raise TimeoutError(f"missing {event} {fields}")


def _wait_custom_map_dialog(host, seconds=10):
    """Wait for the native cyan CustomMap modal before sending card input.

    The KR client creates the CEF-backed child asynchronously after the lobby
    button click.  A fixed one-second sleep can leave the click on the lobby
    underneath (r7), producing a misleading missing-card result.  The modal's
    stable title rail is cyan at this point; this is only a readiness signal,
    not a visual golden verdict.
    """
    def ready():
        frame = host.frame()
        # The tab strip is dark blue at y=110; the stable cyan title rail is
        # above it.  Keep the sample away from the cursor and card thumbnails.
        r, g, b = frame.getpixel((400, 50))
        return frame if g > 180 and b > 180 and r < 100 else None

    return wait(ready, host.until(seconds), "CustomMap modal")


def _wait_result_or_return(batch, who, start):
    """Accept a fast 175→180 transition without losing result-packet proof.

    On some Wine runs the KR client paints the result overlay for less than one
    frame and is already back in the room when the screenshot poll begins. The
    authoritative result evidence is still the paired 175 deliveries; require
    those before accepting the room render as the fast-path transition.
    """
    try:
        who.screen("result", 8)
        return True
    except TimeoutError:
        rows = [
            event for event in batch.events()[start:]
            if event.get("event") == "native_tls_room_s2c"
            and event.get("opcode") == 175
        ]
        if len({event.get("stream_id") for event in rows}) < 2:
            raise
        who.screen("room", 8)
        return False


def _window_dump(host, path):
    """Persist visible X11 windows for diagnosing the Wine CEF child."""
    ids = host.xdo("search", "--onlyvisible", "--name", ".", optional=True).split()
    rows = []
    for wid in ids:
        name = host.xdo("getwindowname", wid, optional=True).strip().replace("\n", " ")
        geom = host.xdo("getwindowgeometry", "--shell", wid, optional=True).strip().replace("\n", " ")
        rows.append({"id": wid, "name": name, "geometry": geom, "main": wid == host.window})
    path.write_text("\n".join(f"{row}" for row in rows) + "\n", encoding="utf-8")


def play(batch, host, guest):
    """Create, upload, select and play one native CustomMap with two clients."""
    if guest is None:
        raise FileNotFoundError("CustomMap requires a second client")

    # An S1 with Festa enabled already has official maps before any upload.
    owner, peer = batch.cfg["players"][:2]
    store_dir = batch.db.with_name(batch.db.name + ".custom-maps")
    def publications():
        return {str(path.relative_to(store_dir)) for path in
                (store_dir / str(owner)).glob("wire-*.json") if path.is_file()}

    def festa_state():
        if not batch.sql("SELECT 1 FROM sqlite_master WHERE type='table' AND name='f6_ccfesta_profiles'"):
            return []
        return batch.sql(
            "SELECT player_id,grade,points,wins,play_count,play_time_sec,vote_tickets,"
            "(SELECT quantity FROM player_inventory i WHERE i.player_id=f.player_id "
            "AND sku_id='kr-item-991020') FROM f6_ccfesta_profiles f "
            "WHERE player_id IN (?,?) ORDER BY player_id", owner, peer)

    prior_maps, prior_festa = publications(), festa_state()
    host.screen("lobby")
    guest.screen("lobby")
    _click(host, 703, 35)                 # NHÀ SÁNG TẠO
    _click(host, 478, 99)                 # MÁY TÍNH
    host.snap("custommap-mypc-before")
    _click(host, 133, 247, 1.8)           # slot 0: TẠO BẢN ĐỒ MỚI
    host.snap("custommap-editor-guide")
    _click(host, 20, 582, 0.8)            # first-run guide close
    _click(host, 63, 21, 0.9)             # folder/template button
    host.snap("custommap-template-dialog")
    _click(host, 556, 372, 0.6)           # valid 15x13 template
    _click(host, 330, 472, 1.0)           # ÁP DỤNG
    _click(host, 674, 272, 0.3)           # palette block
    for x, y in ((320, 310), (360, 310), (400, 350), (440, 350)):
        _click(host, x, y, 0.2)
    host.snap("custommap-editor-drawn")

    upload_start = len(batch.events())
    _click(host, 713, 579, 1.0)           # LƯU BẢN ĐỒ
    host.snap("custommap-save-dialog")
    _click(host, 343, 518, 1.5)           # popup LƯU
    host.xdo("key", "Return")
    _wait_event(batch, upload_start, "native_tls_live_fullgame_dispatched", 18,
                opcode=268, subtype=2)
    host.snap("custommap-uploaded")

    game_root = batch.stage / "A"
    game_dir = game_root / "CustomMap"
    game_maps = [str(path.relative_to(game_root)) for path in game_dir.rglob("*")
                 if path.is_file()] if game_dir.is_dir() else []
    store_files = sorted(publications() - prior_maps)
    if not game_maps:
        raise AssertionError("Stage 23 save did not create a local CustomMap file")
    if not store_files:
        raise AssertionError("CustomMap upload did not persist a server store record")

    exit_start = len(batch.events())
    _click(host, 20, 15, 0.8)             # back arrow opens exit confirmation
    _click(host, 343, 395, 1.8)           # ĐỒNG Ý
    _wait_event(batch, exit_start, "native_tls_f4_stage_returned_to_lobby", 18)
    host.screen("lobby")

    # CEF's child window can remain focused after Stage 23 closes. Escape it,
    # then require the native list request before clicking the uploaded card.
    _window_dump(host, batch.dest / "custommap-windows-before-reopen.txt")
    host.xdo("key", "Escape")
    reopen = len(batch.events())
    _click(host, 703, 35, 0.4)
    # The first click creates the list shell; MÁY TÍNH is a second native tab
    # action (268 subtype 1) and is what makes the card grid render.
    _click(host, 478, 99, 1.0)
    host.snap("custommap-reopen-clicked")
    _window_dump(host, batch.dest / "custommap-windows-after-reopen.txt")
    host.snap("custommap-reopen-dialog", _wait_custom_map_dialog(host))
    # The list reopens on the last-used MÁY TÍNH tab on KR 00967. Try its
    # uploaded card first; only switch the tab when the first click did not
    # create a room request.
    _click(host, 90, 311, 1.2)
    if not _has_event(batch, reopen, "native_tls_live_fullgame_dispatched", opcode=268, subtype=1):
        host.xdo("key", "Escape")
        _click(host, 703, 35, 1.0)
        _click(host, 478, 99, 1.2)
        _click(host, 90, 311, 1.2)
    host.snap("custommap-uploaded-mypc")
    room_start = len(batch.events())
    _click(host, 90, 311, 1.6)            # CHƠI on slot 0 card
    _wait_event(batch, room_start, "native_tls_room_setup_written", 20)
    host.screen("room")

    guest.join()
    guest.screen("room")
    _click(guest, 701, 301, 0.5)           # team B
    # The host seat is already ready when the room is created; only the guest
    # sends the 110 Ready request.  Calling host.ready here toggles the owner
    # back to unready on the KR room UI.
    guest.ready(host)
    # The owner is auto-ready when a CustomMap room is created; synchronize
    # the reusable state model with that native UI state before starting.
    host.state = "room"
    # CustomMap 666/24 is asynchronous; give both clients a bounded native
    # map-load window before host start, matching KR transition timing.
    time.sleep(3.0)
    host.start_match(guest)
    # Fresh prefixes show the native first-match movement tutorial over the
    # HUD. Close it on both peers before the bounded gameplay actions.
    host.xdo("key", "Escape")
    guest.xdo("key", "Escape")
    time.sleep(0.5)
    host.snap("custommap-match-host")
    guest.snap("custommap-match-guest")
    guest.hold("space", 0.16)
    batch.event(room_start, "native_tls_room_s2c", 175, 30)
    # Require both streams before accepting a fast result-to-room transition.
    def paired_result():
        rows = [
            event for event in batch.events()[room_start:]
            if event.get("event") == "native_tls_room_s2c"
            and event.get("opcode") == 175
        ]
        return rows if len({event.get("stream_id") for event in rows}) >= 2 else None

    wait(paired_result, host.until(30), "paired CustomMap result 175")
    host_result = _wait_result_or_return(batch, host, room_start)
    guest_result = _wait_result_or_return(batch, guest, room_start)
    host.state = guest.state = "result"
    # A fresh prefix may keep the native result overlay until Return; close it
    # explicitly so the room refresh packet is observed within the batch.
    if host_result:
        host.xdo("key", "Return")
    if guest_result:
        guest.xdo("key", "Return")
    time.sleep(0.8)
    batch.event(room_start, "native_tls_room_return_refreshed", seconds=30)
    host.screen("room")
    guest.screen("room")
    host.state = guest.state = "room"
    host.leave()
    guest.leave()
    post_festa = festa_state()
    save(batch.dest / "custom-map-evidence.json", {
        "festa_before": prior_festa,
        "festa_after": post_festa,
        "upload_events": batch.events()[upload_start:],
        "local_custom_map_files": game_maps,
        "server_store_files": store_files,
        "lifecycle": "author -> upload -> room -> peer sync -> match -> result -> lobby",
    })
    if post_festa != prior_festa:
        raise AssertionError("ordinary CustomMap affected Festa profile or tickets")
    return "PASS", "native author/upload/store, two-client sync and match lifecycle"
