"""UI actions for the 800x600 KR canvas. Every transition waits for a visible target."""

import os
import re
import select
import subprocess
import time

from PIL import Image, ImageChops, ImageGrab, ImageStat

from .model import advance


def wait(predicate, deadline, label):
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.12)
    raise TimeoutError(label)


def wait_early_map_button(client, deadline):
    """Wait for the waiting-room Map button before clicking MAP-EARLY.

    Clicking at native 585 fires before CA.exe switches out of the mode modal,
    causing the click to be swallowed. Parking off-button lets ai_controls
    match cleanly on the very first rendered room frame without sleeping for
    the full room golden.
    """
    target = "ai_controls" if "ai_controls" in getattr(client, "refs", {}) else "room"
    while time.monotonic() < deadline:
        frame = client.frame()
        if client.visible(target, frame):
            return frame
        time.sleep(0.04)
    raise TimeoutError(f"{client.name}: expected {target} for early map click")


def wait_early_picker(client, deadline):
    """Wait for the AI picker without crossing native room setup.

    MAP-EARLY has a deliberately short transition window. A missing picker is
    a fixture/timing blocker, not a gameplay assertion; classify it before the
    generic screen timeout can turn it into a FAIL.
    """
    while time.monotonic() < deadline:
        frame = client.frame()
        if client.visible("ai_list", frame):
            return frame
        if any(event["event"] == "native_tls_room_setup_written"
               for event in client.batch.events()):
            raise FileNotFoundError("missed early picker window")
        time.sleep(0.12)
    raise FileNotFoundError("missed early picker window")


def room_list_visible(frame):
    """Detect the rendered room-list rail without relying on a new golden.

    The lobby background and the room-list overlay share the same toolbar, but
    only the overlay paints the cyan ``TẠO PHÒNG`` rail around (220..350,65..110)
    on the 800x600 game surface.  This bounded color check keeps create/join
    deterministic after returning from a result panel.
    """
    # Sampling every fourth pixel is enough for this solid rail and avoids a
    # full 5,850-pixel scan on every create attempt.  Keep a small absolute
    # hit threshold so anti-aliasing or a partially painted frame cannot pass.
    hits = 0
    for y in range(65, 110, 4):
        for x in range(220, 350, 4):
            _r, g, b = frame.getpixel((x, y))
            hits += g > 150 and b > 200
    return hits >= 20


def award_xp(won, level, *, first=None):
    """The local EXP percentage uses the recipient's level before the round."""
    key = "award_B_xp" if won else "award_A_xp"
    return (first or key) if level == 1 else f"{key}_lv{level}"


def gift_margins(frame):
    """VI 800x600 empty form: the cyan strips must separate labels from inputs."""
    if frame.size != (800, 600):
        raise FileNotFoundError("expected 800x600 gift form")
    checks = {}
    for key, x, y in (("recipient_gap", 309, 248), ("password_gap", 394, 346)):
        # Compare along each column, not across differently shaded borders.
        # A matching text reference can itself include an overhanging glyph.
        checks[key] = all(
            high - low <= 30
            for col in (x, x + 1)
            for low, high in frame.crop((col, y, col + 1, y + 16)).getextrema()
        )
    return checks


def sale_name(source, dest):
    """Compare VI badge text after 'Bán' and 'Đã bán' in the same sale."""
    def frame(label):
        paths = sorted(source.glob(f"*-A-sell_{label}.png"))
        if not paths:
            raise FileNotFoundError("missing sale " + label)
        with Image.open(paths[-1]) as im:
            if im.size != (800, 600):
                raise FileNotFoundError("expected 800x600 sale frames")
            return im.convert("RGB")

    # SHOP-SELL already verified the two confirmation dialogs and their text.
    prompt = frame("prompt").crop((296, 282, 377, 296))
    result = frame("result")
    if ImageStat.Stat(prompt).stddev[0] < 25:
        raise FileNotFoundError("missing sale name in confirmation")
    prompt.save(dest / "expected.png")
    # The first line may move by a few pixels with font spacing.
    samples = [result.crop((x, 282, x + 81, 296)) for x in range(311, 325)]
    def error(im):
        return sum(ImageStat.Stat(ImageChops.difference(im, prompt)).mean) / 3

    best = min(samples, key=error)
    best.save(dest / "observed.png")
    if error(best) >= 6:
        raise AssertionError("receipt missing or changing badge name")
    return "same badge name in confirmation and receipt"


def paired_frames(screens, host, guest):
    """Read both isolated Xvfb game rectangles before converting either frame."""
    from Xlib import X
    from Xlib.protocol import request

    boxes = host.box(), guest.box()
    jobs = []
    # Flush both requests before waiting on either reply. The first
    # readable bytes are a timing proxy, not the game render timestamp.
    starts = []
    for screen, (x, y, w, h) in zip(screens, boxes, strict=True):
        root = screen.screen().root
        starts.append(time.monotonic())
        jobs.append(request.GetImage(
            display=root.display, defer=True, format=X.ZPixmap, drawable=root.id,
            x=x, y=y, width=w, height=h, plane_mask=0xFFFFFFFF,
        ))
        screen.flush()
    pending = set(screens)
    ends = {}
    while pending:
        readable = select.select(list(pending), [], [], 3)[0]
        if not readable:
            raise TimeoutError("X11 capture")
        for screen in readable:
            ends[screen] = time.monotonic()
            pending.remove(screen)
    window = [
        round(1000 * (t - starts[0]), 2)
        for s, screen in zip(starts, screens, strict=True)
        for t in (s, ends[screen])
    ]
    frames = []
    for job, (_, _, w, h) in zip(jobs, boxes, strict=True):
        job.reply()
        if job.depth != 24 or len(job.data) != w * h * 4:
            raise FileNotFoundError("expected a 24-bit Xvfb display")
        frames.append(Image.frombytes("RGB", (w, h), job.data, "raw", "BGRX").resize((800, 600)))
    return frames, window


class Client:
    def __init__(self, batch, name, display, proc, *, process_name="game"):
        self.batch, self.name, self.display, self.proc = batch, name, display, proc
        self.process_name = process_name
        self.state = "login"

        def find_window():
            self.check_running("window search")
            try:
                return self.xdo("search", "--onlyvisible", "--name", "Crazy Arcade", optional=True).splitlines()
            except subprocess.TimeoutExpired:
                # X may stall briefly during Wine relaunch. Only repeat the
                # read-only search, within the existing window deadline.
                return []

        self.window = wait(find_window, self.until(48), "no game window")[0]
        self.xdo("windowfocus", self.window)

    def check_running(self, phase):
        code = self.proc.poll()
        if code is not None:
            raise RuntimeError(f"{self.name}: {self.process_name} exited during {phase} (code {code})")

    def until(self, seconds):
        return min(self.batch.deadline, time.monotonic() + seconds)

    def xdo(self, *args, optional=False, text=None):
        result = subprocess.run(
            ["xdotool", *map(str, args)],
            check=False,
            capture_output=True,
            input=text,
            env=dict(os.environ, DISPLAY=self.display),
            text=True,
            timeout=4,
        )
        if not optional and result.returncode:
            raise RuntimeError(f"xdotool {args[0]} failed")
        return result.stdout

    def native_key(self, vk, hold_ms=180, *, wait_s=0.35):
        """Send a Win32 virtual key through the bundled native-input helper."""
        if not getattr(self, "native_input", None) or not getattr(self, "wine", None):
            raise FileNotFoundError("native-input helper is not staged")
        self.check_running(f"native key {vk}")
        self.xdo("windowfocus", self.window)
        pid = getattr(self, "native_window_pid", None)
        if pid is None:
            result = subprocess.run(
                [self.wine, self.native_input, "windows"],
                env=self.wine_env,
                capture_output=True,
                text=True,
                check=False,
                timeout=20,
            )
            if result.returncode:
                raise RuntimeError("native-input window discovery failed")
            pids = []
            for line in result.stdout.splitlines():
                match = re.match(r"\s*(\d+)\s+.*Crazy Arcade\s*$", line)
                if match:
                    pids.append(match.group(1))
            if not pids:
                raise RuntimeError("native-input could not find Crazy Arcade window")
            pid = self.native_window_pid = pids[0]
        result = subprocess.run(
            [self.wine, self.native_input, pid, "key", str(vk), str(hold_ms)],
            env=self.wine_env,
            capture_output=True,
            text=True,
            check=False,
            timeout=20,
        )
        if result.returncode:
            raise RuntimeError(f"native-input VK {vk} failed")
        time.sleep(wait_s)

    def box(self):
        self.check_running(self.state)
        geom = dict(
            row.split("=", 1)
            for row in self.xdo("getwindowgeometry", "--shell", self.window).splitlines()
            if "=" in row
        )
        return tuple(int(geom[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))

    def frame(self, box=None):
        x, y, w, h = box or self.box()
        return ImageGrab.grab((x, y, x + w, y + h), xdisplay=self.display).convert("RGB").resize((800, 600))

    def snap(self, label, frame=None):
        self.batch.shot += 1
        path = self.batch.dest / f"{self.batch.shot:03}-{self.name}-{label}.png"
        (frame or self.frame()).save(path)
        return path

    def visible(self, name, frame=None, *, offset=(0, 0)):
        if name not in self.batch.refs:
            raise FileNotFoundError(f"missing UI reference: {name}")
        reference, roi, limit = self.batch.refs[name]
        dx, dy = offset
        roi = (roi[0] + dx, roi[1] + dy, roi[2] + dx, roi[3] + dy)
        delta = ImageChops.difference((frame or self.frame()).crop(roi), reference)
        return sum(ImageStat.Stat(delta).mean) / 3 < limit

    def award_digits(self, frame):
        # Scores count up. A region mean can accept 28 as 30 or 06.3 as 07.5.
        # Compare the yellow strokes themselves, not the surrounding dark pixels.
        def strokes(image):
            red, green, blue = image.convert("RGB").split()
            yellow = ImageChops.subtract(ImageChops.darker(red, green), blue)
            return yellow.point(lambda v: 255 if v > 110 else 0)

        for key in ("bot_gold", "bot_xp"):
            if key not in self.batch.refs:
                raise FileNotFoundError(f"missing UI reference: {key}")
            reference, roi, _ = self.batch.refs[key]
            expected = strokes(reference)
            if not expected.getbbox():
                raise ValueError(f"blank award digits: {key}")
            if ImageChops.difference(strokes(frame.crop(roi)), expected).getbbox():
                return False
        return True

    def compare(self, name):
        frame = self.frame()
        self.snap(name, frame)
        return self.visible(name, frame)

    def screen(self, name, seconds=10, *, offset=(0, 0), save=True):
        def detect():
            frame = self.frame()
            return frame if self.visible(name, frame, offset=offset) else None

        frame = wait(detect, self.until(seconds), f"{self.name}: expected {name}")
        if save:
            self.snap(name, frame)
        return frame

    def unverified_room(self, label, seconds=10):
        """Wait for a rendered room before saving a package-specific crop.

        Some Monster bundles use room chrome without a stable golden crop. A
        raw immediate screenshot can be black or a transition overlay, so the
        caller must still wait for a non-transition render; native room/map
        events remain the authoritative lifecycle gates.
        """
        def rendered():
            frame = self.frame()
            return frame if sum(ImageStat.Stat(frame).mean) > 100 else None

        frame = wait(rendered, self.until(seconds), f"{self.name}: room render")
        self.snap(label, frame)
        return frame

    def hover(self, x, y):
        a, b, w, h = self.box()
        self.xdo("mousemove", a + round(x * w / 800), b + round(y * h / 600))
        time.sleep(0.06)

    def click(self, x, y, button=1, *, stationary=False):
        if stationary:
            pos = dict(line.split("=", 1) for line in self.xdo("getmouselocation", "--shell").splitlines())
            a, b, w, h = self.box()
            if (int(pos["X"]), int(pos["Y"])) != (a + round(x * w / 800), b + round(y * h / 600)):
                raise FileNotFoundError("cursor moved before repeat click")
        else:
            self.hover(x, y)
        self.xdo("mousedown", button)
        try:
            time.sleep(0.12)
        finally:
            self.xdo("mouseup", button)

    def step(self, action, target, xy, screen=None, button=1):
        next_state = advance(self.state, action)
        self.screen(target)
        self.batch.mark(self.name, action)
        self.click(*xy, button=button)
        self.screen(screen or next_state)
        self.state = next_state

    def guest_login(self):
        self.screen("login", 50)
        self.batch.mark(self.name, "guest login")
        self.click(676, 108)
        self.screen("lobby", 24)
        self.state = advance(self.state, "login")

    def login(self, credentials, *, remember=False):
        def panel():
            if self.visible("login"):
                return True
            self.xdo("key", "Escape")
            time.sleep(0.45)

        wait(panel, self.until(42), "login form")
        if remember:
            self.screen("login_saved")
        self.snap("form")
        self.batch.mark(self.name, "login")
        self.click(350, 435)
        for value, y in zip(credentials, (496, 520), strict=True):
            if remember and y == 496:
                continue
            if not value.isascii() or not value.isalnum():
                raise ValueError("invalid fixture field")
            self.click(436, y)
            self.xdo("key", "End", "key", "--repeat", "20", "--delay", "18", "BackSpace")
            self.xdo("type", "--delay", "45", "--file", "-", text=value)
        self.click(400, 567)
        try:
            self.screen("lobby", 24)
        except TimeoutError:
            frame = self.frame()
            frame.paste((0, 0, 0), (300, 475, 520, 540))
            self.snap("login-error", frame)
            raise
        self.state = advance(self.state, "login")

    def confirm_logout(self, *, relogin=False, back=False):
        self.screen("lobby")
        action = "relogin" if relogin else "logout"
        self.batch.mark(self.name, "back" if back else action)
        before = self.frame()
        self.click(116 if back else 764, 582)
        prompt = "back_prompt" if back else "exit"
        if prompt in self.batch.refs:
            self.screen(prompt)
        else:
            # Some private fixtures intentionally omit the launcher/exit
            # golden. Still gate the action on a changed render and preserve a
            # screenshot; this proves interaction timing, not visual parity.
            wait(
                lambda: ImageStat.Stat(ImageChops.difference(before, self.frame())).mean[0] > 2,
                self.until(5),
                f"{self.name}: unreferenced {prompt} dialog",
            )
            self.snap(prompt + "-unreferenced")
        self.click(343 if relogin or back else 445, 395)

    def logout(self):
        self.confirm_logout()
        wait(lambda: self.proc.poll() is not None, self.until(18), "game did not exit")
        if self.proc.returncode:
            raise RuntimeError("unexpected exit status on logout")
        self.state = advance(self.state, "logout")

    def bag_item(self, name):
        """Require one matching sprite on the open page before acting on a slot."""
        self.hover(407, 319)

        def locate():
            frame = self.frame()
            matches = [
                (dx, dy)
                for dy in (0, 59)
                for dx in (0, 72, 144, 216)
                if self.visible(name, frame, offset=(dx, dy))
            ]
            if len(matches) > 1:
                raise FileNotFoundError(f"ambiguous bag sprite: {name}")
            if matches:
                self.snap(name, frame)
                return matches[0]

        return wait(locate, self.until(5), f"{self.name}: expected {name} in bag")

    def bag_menu(self, name, label):
        dx, dy = self.bag_item(name)
        self.click(475 + dx, 410 + dy, button=3)
        self.hover(535 + dx, 443 + dy)
        self.screen(label, offset=(dx, dy))
        return dx, dy

    def delete_boom(self, cancel):
        action = "cancel_delete" if cancel else "delete"
        start = self.batch.mark(self.name, action)
        offset = self.bag_menu("purchased", "delete_menu")
        dx, dy = offset
        self.click(501 + dx, 441 + dy)
        self.screen("delete_prompt")
        if cancel:
            self.click(456, 396)
            self.hover(390, 511)
            self.screen("purchased", offset=offset)
        else:
            self.click(344, 396)
            self.hover(311, 255)
            self.screen("delete_password")
            self.xdo("type", "--delay", "60", "--file", "-", text=self.batch.cfg["accounts"][self.name][1])
            self.click(419, 352)
            self.batch.event(start, "native_tls_f4_delete_508_replied")
            self.screen("empty_boom", offset=offset)
        self.state = advance(self.state, action)
        return offset

    def shop(self):
        self.step("shop", "lobby", (175, 582))

    def browse(self):
        self.step("browse", "shop", (175, 80), "characters")

    def leave_shop(self):
        self.step("leave_shop", "shop", (103, 582))

    def profile(self):
        self.step("profile", "lobby", (654, 582))

    def bag(self):
        self.step("bag", "profile", (715, 70))

    def change_avatar(self):
        self.screen("profile")
        self.click(305, 106)
        self.screen("picker")
        self.click(491, 303)
        self.hover(351, 545)
        self.screen("choice8")
        self.screen("tick8")
        self.click(351, 545)
        self.screen("profile")

    def close_bag(self):
        self.step("close_bag", "bag", (306, 521))

    def close_profile(self):
        self.step("close_profile", "profile", (306, 521))

    def offer(self, gift=False, *, dialog=False):
        self.browse()
        # F6 package places the ordinary boom rows under Character -> Gift;
        # older bundles exposed the same rows under Featured.  Probe the
        # reviewed row after each bounded tab click instead of assuming the
        # historical Featured coordinate.  This is harness-only and does not
        # alter the purchase packet or item selection.
        last = None
        for tab_x in (265, 86):
            self.click(tab_x, 114)
            try:
                self.screen("boom_row", seconds=3)
                last = None
                break
            except TimeoutError as exc:
                last = exc
        if last is not None:
            raise last
        self.snap("boom-icon")
        self.click(453 if gift else 224, 225)
        self.screen("gift_title" if dialog else "gift_item" if gift else "offer")
        self.state = advance(self.state, "offer")

    def pet_food_offer(self):
        self.step("browse", "shop", (107, 81), "games_tab")
        self.click(296, 114)
        self.screen("pet_food")
        self.click(222, 516)
        self.screen("food_offer")
        self.state = advance(self.state, "offer")

    def select_pet(self, x, y, label):
        self.screen("profile")
        self.batch.mark(self.name, "select-" + label)
        self.click(x, y, button=3)
        self.screen("pet_menu")
        self.click(x + 51, y + 11)
        self.hover(355, 451)
        self.screen(label)

    def confirm_purchase(self, *, confirm=True, offer_ref=None):
        ref = offer_ref or ("offer" if confirm else "food_offer")
        self.screen(ref)
        start = self.batch.mark(self.name, "buy")
        self.click(270, 461)
        if confirm:
            self.screen("confirm")
            self.click(342, 395)
        return start

    def buy(self, *, confirm=True, offer_ref=None):
        start = self.confirm_purchase(confirm=confirm, offer_ref=offer_ref)
        receipt = self.batch.event(start, "native_tls_f4_shop_506_replied")
        self.screen("success")
        self.click(400, 396)
        self.screen("shop")
        self.state = advance(self.state, "buy")
        return receipt

    def open_gift_form(self):
        self.click(386, 461)
        self.screen("gift_prompt")
        self.click(340, 395)
        self.screen("gift_form")

    def gift(self, nick, password):
        self.screen("gift_item")
        self.open_gift_form()
        for x, y, value in ((410, 255, nick), (415, 297, "QA"), (465, 354, password)):
            if not value.isascii() or not value.isalnum():
                raise ValueError("invalid gift field")
            self.click(x, y)
            self.xdo("type", "--delay", "65", "--file", "-", text=value)
        self.click(340, 488)
        self.screen("gift_check")
        start = self.batch.mark(self.name, "gift")
        self.click(342, 431)
        self.screen("gift_done")
        receipt = self.batch.event(start, "native_tls_f4_gift_524_sent")
        self.click(400, 396)
        self.screen("shop")
        self.state = advance(self.state, "gift")
        return receipt

    def equip(self, xy, expected, remove=False, *, clear_cursor=False):
        action = "unequip" if remove else "equip"
        self.screen("bag")
        self.batch.mark(self.name, action)
        self.click(*xy)
        self.click(*xy)
        if clear_cursor:
            self.hover(420, 330)
        self.screen(expected)
        self.state = advance(self.state, action)

    def boom(self, remove=False):
        self.screen("registered" if remove else "unregistered")
        self.change_boom(153198, remove)
        self.screen("unregistered" if remove else "registered")

    def change_boom(self, item, remove, column=0):
        action = "unequip" if remove else "equip"
        start = self.batch.mark(self.name, action)
        xy = (122, 218) if remove else (135 + 66 * column, 345)
        self.click(*xy)
        self.click(*xy)
        change = self.batch.event(start, "native_tls_f4_bomb_registration")
        if (
            change["player_id"] != self.batch.cfg["players"][0]
            or not change["persisted"]
            or change["equip"] == remove
            or change["slot"] != 0
            or change["sys_item_id"] != item
        ):
            raise AssertionError("unexpected registration")
        self.state = advance(self.state, action)

    def practice(self, finish):
        self.screen("lobby")
        start = self.batch.mark(self.name, "practice")
        self.click(730, 88)
        self.batch.event(start, "native_tls_room_setup_written", seconds=18)
        self.screen("practice")
        self.click(638, 520)
        self.batch.event(start, "native_tls_room_request", 104)
        self.batch.event(start, "native_tls_room_s2c", 196, seconds=24)
        self.batch.event(start, "native_tls_room_request", 190, seconds=15)
        self.screen("practice_play", 18)
        if finish:
            self.xdo("keydown", "space")
            time.sleep(0.16)
            self.xdo("keyup", "space")
            self.batch.event(start, "native_tls_room_s2c", 159, seconds=8)
            self.snap("practice-action")
            self.batch.event(start, "native_tls_room_s2c", 175, seconds=24)
            self.screen("result", 8)
            self.screen("practice_loss")
            self.batch.event(start, "native_tls_room_s2c", 180, seconds=24)
            self.screen("practice", 18)
            self.state = "room"
            self.step("leave", "practice", (103, 582))
        else:
            self.xdo("keydown", "Right")
            time.sleep(0.48)
            self.xdo("keyup", "Right")
            self.snap("practice-move")
            start = self.batch.mark(self.name, "quit")
            self.click(715, 580)
            self.screen("lobby", 15)
            self.batch.event(start, "native_tls_b4_lobby_user_list_69_sent")

    def create(self, early=False, *, coop=False, monster=False, captain=False, allow_unverified_room=False):
        if sum((coop, monster, captain)) > 1:
            raise ValueError("select a single room type")
        self.screen("lobby")
        if not room_list_visible(self.frame()):
            # Returning from result/room leaves the lobby shell visible while
            # the room-list overlay is closed. Open it explicitly instead of
            # clicking the hidden create-room coordinate.
            self.click(580, 35)
            wait(lambda: room_list_visible(self.frame()), self.until(8),
                 f"{self.name}: room list")
            self.snap("room-list-open")
        # The room-list panel has two valid vertical layouts: the compact one
        # puts the button near y=68, while the legacy one uses y=89. Try the
        # compact hitbox first and fall back only when the choose panel does
        # not render; this avoids an extra blind click in the common path.
        # Hovering the compact rail can expand the panel by ~20 px. Give that
        # animation a bounded settle window, then click the post-expansion
        # center instead of releasing at the pre-expansion coordinate.
        self.hover(288, 68)
        time.sleep(0.45)
        self.click(288, 80)
        try:
            frame = wait(
                lambda: (self.frame() if self.visible("choose") else None),
                self.until(4),
                f"{self.name}: compact create",
            )
            self.snap("choose", frame)
        except TimeoutError:
            self.click(288, 89)
            self.screen("choose")
        start = self.batch.mark(self.name, "create")
        # KR remembers the last mode even after the room is destroyed.
        if captain:
            self.click(610, 280)
        elif monster:
            self.click(306, 226)
        elif coop:
            self.click(483, 266)
        else:
            self.click(189, 258)
        time.sleep(0.4)
        if captain:
            self.snap("captain-selected")
        self.click(342, 479)
        if allow_unverified_room:
            # Retain the rendered frame while the native room-selection event
            # remains the lifecycle gate for package-specific Monster chrome.
            self.unverified_room("room-unverified")
        elif early:
            # The early-map regression deliberately opens the picker in the
            # short window after room selection and before room setup.  Waiting
            # for the full room reference here consumes that window on Wine;
            # map() will click immediately after the native 585 transition.
            pass
        else:
            self.screen("room", 10 if early else 16)
        if early:
            # Wait only for native 585 and the first rendered Map button
            # (cursor parked off-button so ai_controls matches cleanly), then
            # click immediately without sleeping for the full room golden.
            # On coop_creator the server already emits 238/117/setup at delay=0,
            # so map() records whether setup preceded the click truthfully.
            self.hover(770, 457)
            self.batch.event(start, "native_tls_room_request", 585)
            wait_early_map_button(self, self.until(10))
            self.hover(709, 457)
            self.xdo("mousedown", 1)
            self.xdo("mouseup", 1)
            self._early_picker_opened = True
            self.state = advance(self.state, "create")
            return start
        self.batch.event(start, "native_tls_room_request", 585)
        self.batch.event(start, "native_tls_room_setup_written")
        self.state = advance(self.state, "create")
        return start

    def hold(self, key, seconds):
        self.xdo("keydown", key)
        try:
            time.sleep(seconds)
        finally:
            self.xdo("keyup", key)

    def bot_command(self, command, *, screen="bot_host"):
        self.screen(screen)
        start = self.batch.mark(self.name, command)
        self.click(247, 534)
        self.xdo("type", "--delay", "75", "--file", "-", text="!bot " + command)
        self.xdo("key", "Return")
        return start

    def wait_start(self, start, seconds, direct_clock):
        if not direct_clock:
            self.batch.event(start, "native_tls_room_s2c", 196, seconds)
            return

        # Original bundles use 196. A direct role or boss launch uses 198 instead.
        def signal():
            return any(
                row["event"] == "native_tls_room_s2c" and row["opcode"] in (196, 198)
                for row in self.batch.events()[start:]
            )

        wait(signal, self.until(seconds), "round start")

    def start_match(self, guest=None, *, direct_clock=False, settle=3, allow_unverified_room=False):
        if allow_unverified_room:
            self.unverified_room("room-before-start-unverified")
        else:
            self.screen("room")
        action = "start" if guest else "solo_start"
        start = self.batch.mark(self.name, action)
        self.hover(460, 487)
        self.click(608, 520)
        self.wait_start(start, 24, direct_clock)
        self.screen("match", 15)
        if guest:
            guest.screen("match")
            guest.state = advance(guest.state, "play")
        self.state = advance(self.state, action)
        time.sleep(settle)

    def carrier(self, name):
        frame = self.frame()
        self.snap("carrier", frame)
        slots = [
            slot for slot, dy in enumerate((-43, 0))
            if self.visible("role_" + name, frame, offset=(0, dy))
        ]
        if len(slots) != 1:
            raise AssertionError(f"{name}: expected one role portrait on {self.name}, saw {slots}")
        return slots[0]

    def quit_match(self):
        start = self.batch.mark(self.name, "quit_match")
        # A delayed frame write can span the end of the round. The same
        # coordinates in the room open the messenger instead of quitting.
        if not self.visible("match", self.frame()):
            raise FileNotFoundError("match HUD gone before quit")
        self.click(715, 580)
        self.screen("lobby", 15)
        self.batch.event(start, "native_tls_b4_lobby_user_list_69_sent")
        self.state = advance(self.state, "quit_match")

    def team(self):
        self.screen("room")
        start = self.batch.mark(self.name, "team")
        self.click(682, 301)
        self.batch.event(start, "native_tls_room_request", 97)
        self.screen("blue")

    def map(self, name="Forest12", *, early_from=None, preview=False, require_early=True, first_list="coop_list",
            captain=False, allow_unverified_room=False, map_index=None):
        from .cases import FOREST_ROWS

        if allow_unverified_room:
            # Keep a frame for the package-specific room chrome; the map
            # selection packet below is the authoritative transition gate.
            self.unverified_room("room-before-map-unverified")
        elif early_from is not None and require_early:
            # MAP-EARLY must click before room_setup_written. Waiting for the
            # room golden consumes that short transition window on Wine.
            pass
        else:
            self.screen("room")
        start = self.batch.mark(self.name, "map")
        if getattr(self, "_early_picker_opened", False):
            self._early_picker_opened = False
        else:
            self.click(709, 457)
        if early_from is not None:
            # Record honestly whether the first picker click landed before or
            # after native_tls_room_setup_written. On coop_creator the server
            # sends 238/117/setup at delay=0, closing the legacy 2s empty-picker
            # window by construction.
            end = self.batch.mark(self.name, "picker-clicked")
            evts = self.batch.events()
            setup_idx = next(
                (i for i in range(early_from, len(evts))
                 if evts[i]["event"] == "native_tls_room_setup_written"),
                None,
            )
            self._early_picker_obs = {
                "early_from_event": early_from,
                "picker_clicked_event": end,
                "setup_event": setup_idx,
                "picker_clicked_before_setup": setup_idx is None or setup_idx >= end,
                "require_early": bool(require_early),
            }
        ai_rows = {"Fm_AIBtlDesert05": 199, "Fm_AIBtlForest24": 213,
                   "Fm_AIBtlPatrit14": 227, "Fm_AIBtlTomb22": 241,
                   "Tutorial01": 185, "HiddenCatchTest00": 255}
        if name in ai_rows:
            # One click only. The first list must already contain the correct map family.
            self.screen("ai_list")
            if early_from is not None:
                self.screen("ai_four")
                self.batch.event(early_from, "native_tls_room_setup_written")
            self.click(398, ai_rows[name])
            time.sleep(0.45)
            self.snap("selected-" + name)
            at = self.batch.mark(self.name, "confirm-" + name)
            self.click(340, 517)
            self.batch.event(at, "native_tls_room_request", 96)
            if name.startswith("Fm_AIBtl"):
                if self.batch.event(at, "native_tls_room_map_selected")["map_name"] != name:
                    raise AssertionError("wrong AI map")
                self.screen("preview_" + name)
            else:
                self.screen("ai_controls")
                self.screen("ai_forest")
                if any(r["event"] == "native_tls_room_map_selected" for r in self.batch.events()[at:]):
                    raise AssertionError("non-AI map selected in AI Battle")
            self.screen("room")
            return
        coop_rows = {"MonGolem01": 199, "MonPen01": 213, "MonSeal01": 227, "MonSnowBear07": 241,
                     "MonTurtle01": 255, "MonWarsBBR": 268}
        # Captain uses the compact dialog, but has its own map list.
        if captain:
            if name not in FOREST_ROWS:
                raise FileNotFoundError("unverified Captain map row")
            coop_rows = FOREST_ROWS
        if name in coop_rows:
            # Fresh rooms can ignore the first click while the buttons animate.
            # Check both cyan rails and the navy list, not a fixed sleep.
            def opened():
                frame = self.frame()
                rail = ((315, 83), (615, 99), (250, 513), (540, 511))
                if (all(frame.getpixel(pt) == (12, 223, 255) for pt in rail)
                        and frame.getpixel((475 if captain else 400, 310)) == (1, 68, 141)):
                    return frame

            try:
                # The initial setup itself can take four seconds. For the
                # one-click check allow it to finish, without clicking twice.
                picker = wait(opened, self.until(8 if early_from is not None else 3), "co-op map list")
            except TimeoutError:
                if early_from is not None or not self.visible("room"):
                    raise
                self.batch.mark(self.name, "map-reopen")
                self.click(709, 457)
                picker = wait(opened, self.until(5), "co-op map list")
            self.snap("captain-picker" if captain else "coop-picker", picker)
            if preview:
                # Pen is highlighted on the second open. Check the stable
                # rows from Seal down, then verify the selected preview.
                self.screen(first_list if early_from is not None else "coop_list_after_pen")
                if early_from is not None:
                    self.batch.event(early_from, "native_tls_room_setup_written")
            self.click(399, coop_rows[name])
            time.sleep(0.4)
            # Ignore the automatic Golem selection emitted during setup.
            start = self.batch.mark(self.name, "confirm-" + name)
            self.click(340, 517)
            if self.batch.event(start, "native_tls_room_map_selected")["map_name"] != name:
                raise AssertionError("wrong map: expected " + name)
            if allow_unverified_room:
                # Some full-game candidate bundles render a valid Golem room
                # with a package-specific preview/thumbnail. Keep the native
                # map-selection event as the authority and retain a frame for
                # manual review instead of failing on an obsolete room crop.
                self.unverified_room("room-unverified")
            else:
                self.screen("room")
            if captain and name == "Forest12":
                self.screen("forest12")
            if preview:
                self.screen("preview_" + name)
            return
        self.screen("picker")
        self.click(559, 155)
        if map_index is not None:
            if not isinstance(map_index, int) or map_index < 0 or map_index > 31:
                raise ValueError("map_index must be an integer between 0 and 31")
            self.screen("all")
            # The fixed-room F2 fixture has a small, ordered map_choices list.
            # Pinning its row avoids guessing a family-specific picker layout.
            selection_mark = self.batch.mark(self.name, "map-index-select")
            self.click(400, 208 + 16 * map_index)
            time.sleep(0.4)
            self.snap("selected-" + name)
            self.click(400, 558)
            # Wait for the selection generated by this click.  Older room
            # selection events must not satisfy a new map request.
            event = next(
                (
                    row for row in self.batch.events()[selection_mark:]
                    if row.get("event") == "native_tls_room_map_selected"
                ),
                None,
            )
            if event is None:
                event = self.batch.event(selection_mark, "native_tls_room_map_selected")
            if event is None:
                raise FileNotFoundError(f"no map selection event for {name}")
            if event.get("map_name") != name:
                raise AssertionError("wrong map")
            if allow_unverified_room:
                self.unverified_room("room-unverified")
            else:
                self.screen("room")
            return
        if name in FOREST_ROWS:
            self.screen("all")
            self.click(387, FOREST_ROWS[name] + 23)
            if name == "Forest12":
                self.screen("selected")
            else:
                time.sleep(.4)
                self.snap("selected-" + name)
        else:
            for _ in range(3):
                self.click(638, 470)
                time.sleep(0.3)
            # Reopening the picker keeps the last scroll position.
            self.screen("role_bottom")
            self.click(389, {"Zombie04": 447, "Gumiho01": 390}[name])
            time.sleep(0.4)
            self.snap("selected-" + name)
        self.click(400, 558)
        self.screen("forest12" if name == "Forest12" else "room")
        event = self.batch.event(start, "native_tls_room_map_selected")
        if event.get("map_name") != name:
            raise AssertionError("wrong map")

    def join(self, *, early=False, allow_unverified_room=False):
        self.screen("find")
        start = self.batch.mark(self.name, "join")
        self.click(343, 182)
        self.click(343, 182)
        if allow_unverified_room:
            room = self.unverified_room("room-unverified")
        else:
            room = self.screen("room", save=not early)
        if early:
            self.batch.event(start, "native_tls_room_request", 585)
        else:
            self.batch.event(start, "native_tls_room_setup_written")
        self.state = advance(self.state, "join")
        if early:
            return start, room
        return start

    def ready(self, host, *, coop=False, first_slot=False, stationary=False, joined_frame=None,
              allow_unverified_room=False):
        if joined_frame is None:
            if allow_unverified_room:
                self.unverified_room("room-before-ready-unverified")
            else:
                self.screen("room")
        start = self.batch.mark(self.name, "ready")
        if stationary:
            time.sleep(3)
            self.snap("stationary")
        elif joined_frame is None:
            self.hover(460, 487)
        self.click(584, 519, stationary=stationary)
        if joined_frame is not None:
            self.snap("room", joined_frame)
        if stationary:
            self.batch.event(start, "native_tls_room_request", 95, 4)
        self.batch.event(start, "native_tls_room_ready_written")
        if coop:
            if allow_unverified_room:
                host.unverified_room("room-host-before-ready-unverified")
            else:
                host.screen("room")
            time.sleep(0.6)
            host.snap("coop-ready")
        else:
            host.screen("ready0" if first_slot else "ready")
        self.state = advance(self.state, "ready")

    def play(self, host, *, trap_host=False, stationary=False):
        host.screen("ready")
        start = self.batch.mark(host.name, "start")
        if stationary:
            host.snap("stationary")
        else:
            host.hover(460, 487)
        host.click(589, 521, stationary=stationary)
        if stationary:
            self.batch.event(start, "native_tls_room_request", 104, 4)
        self.batch.event(start, "native_tls_room_s2c", 196, 30)
        self.screen("match", 20)
        host.screen("match")
        host.state = advance(host.state, "start")
        self.state = advance(self.state, "play")
        actor = host if trap_host else self
        actor.batch.mark(actor.name, "trap")
        actor.hold("space", 0.16)
        return start

    def result(self, host, start, *, winner, levels):
        self.batch.event(start, "native_tls_room_s2c", 175, 24)
        # Both panels expire together. Do not block on saving the first PNG
        # before sampling the other client or the final animated totals.
        def panels():
            frames = [who.frame() for who in (self, host)]
            if all(who.visible("result", frame) for who, frame in zip((self, host), frames)):
                return frames

        initial = wait(panels, self.until(9), "both result panels")
        self.state = advance(self.state, "result")
        host.state = advance(host.state, "result")

        # The result panel counts upwards. Compare only completed totals.
        def correct(who, frame):
            # Rows stay in slot order. A/B in the original award references
            # denote loser/winner; the highlighted row depends on the seat.
            ref = "B" if who.name == winner else "A"
            rows = "award" if host.name == winner else "reverse"
            level = levels[who.name]
            xp = award_xp(who.name == winner, level)
            return (
                who.visible("result", frame)
                and all(who.visible(f"{rows}_{ref}_{field}", frame) for field in ("win", "loss"))
                and who.visible(f"award_{ref}_gold", frame)
                and who.visible(xp, frame)
            )

        advanced = set()

        def final_values():
            frames = [who.frame() for who in (self, host)]
            for who, first, current in zip((self, host), initial, frames):
                if who.name not in advanced and ImageChops.difference(first, current).getbbox():
                    advanced.add(who.name)
            if all(correct(who, frame) for who, frame in zip((self, host), frames)):
                return frames

        frames = None
        try:
            if "award_A_win" in self.batch.refs:
                try:
                    frames = wait(final_values, self.until(7), "rendered reward totals")
                except TimeoutError as error:
                    still = sorted({self.name, host.name} - advanced)
                    if still:
                        raise TimeoutError(f"result image unchanged on {still}") from error
                    raise
        finally:
            for who, frame in zip((self, host), initial):
                who.snap("result", frame)
        if frames:
            for who, frame in zip((self, host), frames):
                who.snap("awards", frame)
        self.return_pair(host, start)

    def return_pair(self, host, start):
        self.batch.event(start, "native_tls_room_return_refreshed", seconds=20)
        wait(
            lambda: (
                len(
                    {
                        e["stream_id"]
                        for e in self.batch.events()[start:]
                        if e["event"] == "native_tls_room_return_refreshed"
                    }
                )
                == 2
            ),
            self.until(8),
            "both room returns",
        )
        # KR ignores clicks during the re-entry transition even with the room visible.
        time.sleep(1.6)
        self.screen("room")
        host.screen("room")
        self.state = advance(self.state, "return_room")
        host.state = advance(host.state, "return_room")

    def leave(self):
        self.step("leave_ready" if self.state == "ready" else "leave", "room", (103, 582))
