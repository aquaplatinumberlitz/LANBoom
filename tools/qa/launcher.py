"""Linux packaged GUI checks on a private session bus and network."""

import json
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

import dbus
from PIL import ImageChops, ImageGrab, ImageStat

from .actions import Client, wait
from .model import advance, audit
from .wine import Batch, save


class Desktop(Batch):
    def start(self, local, server):
        if not os.getenv("DBUS_SESSION_BUS_ADDRESS"):
            raise FileNotFoundError("need private dbus-run-session")
        started = time.monotonic()
        self.prepare(local, server)
        self.dest = self.desktop_dir = self.root / ("desktop-" + self.stage.name)
        self.dest.mkdir()
        self.results = {}
        self.after_account = False
        if "server_start" not in self.refs:
            raise FileNotFoundError("need native desktop anchors")
        for args in (
            "link add qa0 type dummy",
            "address add 10.80.0.5/24 dev qa0",
            "link set qa0 multicast on",
            "link set qa0 up",
            "route add 224.0.0.0/4 dev qa0",
        ):
            subprocess.run(["ip", *args.split()], check=True)
        self.stack.callback(subprocess.run, ["ip", "link", "del", "qa0"], check=False)
        self.screen = self.display()
        self.env = dict(
            os.environ,
            # This lane uses VI anchors, game/vi and wine-vi. The host's
            # locale can otherwise select the English or Korean Run button.
            LC_ALL="",
            LC_MESSAGES="vi_VN.UTF-8",
            DISPLAY=self.screen,
            BOOM_STATE=str(self.state),
            BOOM_BIND="0.0.0.0:41799",
            BOOM_OFFLINE="1",
            WINEDEBUG="-all",
            XDG_CONFIG_HOME=str(self.state / "config"),
            XDG_CACHE_HOME=str(self.state / "cache"),
            XDG_DATA_HOME=str(self.state / "data"),
            XDG_RUNTIME_DIR=str(self.state),
        )
        wm = shutil.which("fluxbox")
        if not wm:
            raise FileNotFoundError("need fluxbox on PATH")
        share = Path(wm).resolve().parents[1] / "share/fluxbox"
        init = self.state / "fluxrc"
        init.write_text(
            f"session.styleFile: {share}/styles/sage\nsession.menuFile: {share}/menu\n"
            f"session.keyFile: {share}/keys\nsession.screen0.toolbar.visible: true\n"
        )
        self.spawn([wm, "-rc", init, "-no-slit"], env=self.env)
        self.registry = self.state / "registry"
        self.spawn(
            [sys.executable, Path(__file__).with_name("sni.py"), self.registry],
            env=self.env,
        )
        self.until(self.registry.exists, "watcher")
        self.until(
            lambda: self.cmd("wmctrl", "-m").startswith("Name: Fluxbox"),
            "window manager",
        )
        pkg = self.stage / "s1/BoomServer"
        self.server = self.spawn([pkg / "BoomServer"], cwd=pkg, env=self.env)
        self.s1 = self.window("BoomServer|Boom Server")
        self.anchor(self.s1, "server_start")
        self.click(self.s1, 70, 325)
        self.log = self.until(
            self.startup_log,
            "S1 startup",
            45,
        )
        self.event(0, "ready", seconds=30)
        self.anchor(self.s1, "server_online")
        invite = subprocess.check_output(
            [pkg / "bin/boom-server", "invite"], cwd=pkg, env=self.env, text=True
        ).strip()
        root = self.stage / "player"
        config = self.data / "launcher.json"
        self.player_state = self.data / json.loads(config.read_bytes())["state"]
        self.traces = self.player_state / "prelogin-logs"
        self.launcher = self.spawn([root / "LANBoom", config, invite], cwd=root, env=self.env)
        self.ui = self.window("^LANBoom$")
        try:
            self.anchor(self.ui, "play_ready", 75)
        finally:
            log = self.traces / "launcher.log"
            if log.is_file():
                shutil.copyfile(log, self.desktop_dir / log.name)
        save(self.desktop_dir / "startup.json", {"seconds": time.monotonic() - started})

    def until(self, predicate, name, seconds=14):
        return wait(predicate, min(self.deadline, time.monotonic() + seconds), name)

    def cmd(self, *args):
        return subprocess.run(
            args, check=False, capture_output=True, env=self.env, text=True, timeout=5
        ).stdout.strip()

    def window(self, title):
        return self.until(
            lambda: self.cmd("xdotool", "search", "--onlyvisible", "--name", title).splitlines(),
            title,
        )[-1]

    def frame(self, win):
        info = self.cmd("xdotool", "getwindowgeometry", "--shell", win)
        g = dict(x.split("=") for x in info.splitlines() if "=" in x)
        if "HEIGHT" not in g:
            raise RuntimeError("window is gone")
        x, y, w, h = (int(g[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))
        img = ImageGrab.grab((x, y, x + w, y + h), xdisplay=self.screen)
        return img

    def record(self, win, img, name):
        top, bottom = (248, 312) if win == self.s1 else (210, 270)
        img.paste((0, 0, 0), (0, top, img.width, bottom))
        img.save(self.dest / (name + ".png"))

    def anchor(self, win, name, seconds=10):
        if name not in self.refs:
            raise FileNotFoundError(f"missing desktop anchor: {name}")
        expected, roi, limit = self.refs[name]
        img = None

        def match():
            nonlocal img
            img = self.frame(win)
            # The connection status can push the error down by one line.
            x, y, right, bottom = roi
            for dy in (0, 24) if name == "game_error" else (0,):
                region = img.crop((x, y + dy, right, bottom + dy)).convert("RGB")
                diff = ImageChops.difference(region, expected)
                if sum(ImageStat.Stat(diff).mean) / 3 < limit:
                    return (dy,)
            return False

        try:
            return self.until(match, name, seconds)[0]
        finally:
            if img is not None:
                self.record(win, img, name)

    def click(self, win, x, y):
        self.cmd(
            "xdotool",
            "windowactivate",
            "--sync",
            win,
            "mousemove",
            "--window",
            win,
            str(x),
            str(y),
        )
        time.sleep(0.15)
        self.cmd("xdotool", "click", "1")

    def mapped(self, win, visible):
        state = self.cmd("xwininfo", "-id", win)
        listed = {int(x.split()[0], 16) for x in self.cmd("wmctrl", "-l").splitlines()}
        return ("IsViewable" if visible else "IsUnMapped") in state and (int(win) in listed) == visible

    def tray(self, win, ident):
        self.until(lambda: self.mapped(win, True), "visible before minimize")
        self.cmd("xdotool", "windowminimize", win)
        self.until(lambda: self.mapped(win, False), "hide and remove from taskbar")
        bus = dbus.SessionBus()
        for line in self.registry.read_text().splitlines():
            it = bus.get_object(*line.split())
            iface = "org.kde.StatusNotifierItem"
            if it.Get(iface, "Id", dbus_interface="org.freedesktop.DBus.Properties") == ident:
                it.Activate(0, 0, dbus_interface=iface)
                self.until(lambda: self.mapped(win, True), "tray activate")
                self.mark(ident, "SNI hide and restore")
                return
        raise AssertionError("missing tray registration")

    def heartbeat(self, who):
        beat = self.until(lambda: next(self.player_state.glob("run-*/beat"), None), "heartbeat")
        start = last = now = time.monotonic()
        prev = int(beat.read_text().strip() or 0)
        gaps = []
        while now - start < 20:
            if time.monotonic() >= self.deadline:
                raise TimeoutError("heartbeat budget")
            time.sleep(0.1)
            n = int(beat.read_text().strip() or prev)
            now = time.monotonic()
            if n > prev:
                gaps.append(now - last)
                prev, last = n, now
            if not self.mapped(self.ui, False):
                raise AssertionError("launcher no longer hidden")
        worst = max([now - last, *gaps])
        save(
            self.dest / "heartbeat.json",
            {
                "updates": len(gaps),
                "max_gap_ms": round(worst * 1000),
                "duration": now - start,
            },
        )
        if worst >= 2:
            raise AssertionError("heartbeat stalled")
        who.screen("lobby")
        who.shop()
        who.leave_shop()

    def heartbeat_loss(self):
        who, start = self.enter(False)
        who.shop()
        who.leave_shop()
        audit(self.events()[start:])
        beat = self.until(lambda: next(self.player_state.glob("run-*/beat"), None), "heartbeat")
        first = int(beat.read_text().strip() or 0)
        self.until(lambda: int(beat.read_text().strip() or 0) > first, "live heartbeat", 3)
        self.mark("O1", "suspend launcher only")
        if self.deadline - time.monotonic() < 20:
            raise FileNotFoundError("insufficient time for heartbeat control")
        client_log = self.data / "game/vi/CALog.log"
        marker = b"NoticeDisconnected. errorcode=10"
        count = client_log.read_bytes().count(marker)
        at = time.monotonic()
        try:
            self.launcher.send_signal(signal.SIGSTOP)
            time.sleep(11.5)
            paused = time.monotonic() - at
            who.snap("paused")
        finally:
            self.launcher.send_signal(signal.SIGCONT)
        self.until(lambda: self.mapped(self.ui, True), "launcher after stale beat", 22)
        shift = self.anchor(self.ui, "game_error")
        trace = self.exit_trace()
        shutil.copyfile(trace, self.dest / "paused.log")
        self.check_exit("companion", 0)
        if "event=stop_requested reason=heartbeat" not in trace.read_text():
            raise AssertionError("missing explicit heartbeat expiry")
        if client_log.read_bytes().count(marker) <= count:
            raise AssertionError("missing client error 10")
        save(self.dest / "loss.json", {"pause_seconds": paused, "reason": "heartbeat", "client_error": 10})
        self.mark("O1", "heartbeat expiry; retry")
        self.click(self.ui, 66, 430 + shift)
        who, start = self.enter(False)
        who.shop()
        who.leave_shop()
        self.exit_game(who, start, "recovered")

    def launch(self):
        self.cmd("xdotool", "windowactivate", "--sync", self.ui)
        self.anchor(self.ui, "play_ready")
        offset = self.mark("O1", "play")
        last = self.sql("SELECT coalesce(max(id),0) FROM sessions")[0][0]
        self.prior = {p: p.stat().st_mtime_ns for p in self.traces.glob("prelogin-*.log")}
        self.active = None
        self.click(self.ui, 202, 318)
        who = Client(self, "A", self.screen, self.launcher, process_name="launcher")
        self.active = who
        return who, offset, last

    def enter(self, guest, remember=False):
        who, offset, last = self.launch()
        if guest:
            who.screen("login", 50)
            who.click(676, 108)
            who.screen("lobby", 24)
            who.state = advance("login", "login")
        else:
            who.login(self.cfg["accounts"]["A"], remember=remember)
            who.screen("account_name")
        self.event(offset, "native_local_lobby_ready")
        self.until(lambda: self.mapped(self.ui, False), "launcher hidden")
        rows = self.sql(
            """SELECT g.account_id IS NOT NULL, a.login = ? AND a.login != p.display_name
                         FROM sessions s JOIN accounts a ON a.id=s.account_id
                         JOIN players p ON p.account_id=a.id
                         LEFT JOIN guest_accounts g ON g.account_id=a.id
                         WHERE s.id > ? AND s.revoked_at IS NULL""",
            self.cfg["accounts"]["A"][0],
            last,
        )
        if rows != [(guest, not guest)]:
            raise AssertionError("wrong active identity")
        self.mark("A", "guest verified" if guest else "account verified")
        return who, offset

    def exit_game(self, who, offset, tag):
        audit(self.events()[offset:])
        try:
            if tag == "login":
                who.screen("login", 50)
                self.mark("A", "exit login")
                who.click(505, 573)
            else:
                who.confirm_logout(relogin=tag == "relogin", back=tag == "back")
            self.until(
                lambda: not self.cmd("xdotool", "search", "--name", "Crazy Arcade"),
                "game exit",
                20,
            )
        except TimeoutError:
            if "attendance_missing" in self.refs and who.compare("attendance_missing"):
                raise AssertionError("AttendanceKing.luc on exit") from None
            raise
        self.until(lambda: self.mapped(self.ui, True), "launcher restored", 16)
        self.anchor(self.ui, "play_ready")
        self.check_exit("game", 0)
        audit([e for e in self.events()[offset:] if e.get("guard") != "native_stream_eof"])
        self.record(self.ui, self.frame(self.ui), tag + "-restored")
        self.mark("O1", tag + " exit and ready")
        self.after_account = tag not in ("guest", "login")

    def exit_trace(self):
        logs = [p for p in self.traces.glob("prelogin-*.log") if p.stat().st_mtime_ns != self.prior.get(p)]
        if len(logs) != 1:
            raise AssertionError("expected one new launcher exit log")
        return logs[0]

    def check_exit(self, source, code):
        expected = f"event=launcher_end first={source} exit_code=Some({code})"
        if expected not in self.exit_trace().read_text().splitlines():
            raise AssertionError("unexpected launcher exit attribution")

    def server_close(self, confirm):
        self.cmd("xdotool", "windowactivate", "--sync", self.s1)
        self.cmd("xdotool", "windowraise", self.s1)
        if not confirm:
            self.anchor(self.s1, "server_online")
        self.cmd("wmctrl", "-ic", hex(int(self.s1)))
        self.anchor(self.s1, "server_confirm")
        self.click(self.s1, 440 if confirm else 550, 331)
        if not confirm:
            time.sleep(0.5)
            self.anchor(self.s1, "server_online")

    def modal_hover(self):
        # Native Fluxbox fixture. The opaque panel is rgb(15, 33, 67);
        # locate its top from the left padding, independent of form height.
        samples = {}
        for name, x, y, width in (
            ("register", 74, 388, 480),
            ("settings", 1395, 36, 540),
            ("help", 369, 173, 820),
        ):
            self.anchor(self.ui, "play_ready")
            if self.frame(self.ui).size != (1456, 819):
                raise FileNotFoundError("need the 1456x819 VI launcher")
            self.click(self.ui, x, y)
            left = (1456 - width) // 2

            def panel(left=left, width=width):
                img = self.frame(self.ui)
                pixels = img.load()
                rows = [i for i in range(410) if pixels[left + 12, i] == (15, 33, 67)]
                if len(rows) >= 60 and pixels[left + width - 12, rows[0] + 12] == (15, 33, 67):
                    return img, rows[0] - 4

            base, top = self.until(panel, name + " panel", 5)
            right = left + width
            button = (right - 78, top + 28, right - 29, top + 52)
            # Exclude text fields (caret), sample the static header and the
            # dimmed background across both rounded upper corners.
            header = (left - 16, top - 12, right + 16, top + 62)
            samples[name] = []
            for inside in (True, False, True, False):
                self.cmd("xdotool", "mousemove", "--window", self.ui,
                         str(right - 50 if inside else left - 40), str(top + 39))
                for i in range(5):
                    time.sleep(0.06)
                    img = self.frame(self.ui)
                    diff = ImageChops.difference(img.crop(header), base.crop(header))
                    diff.paste((0, 0, 0), (width - 80, 22, width + 16, 74))
                    changed = sum(diff.convert("L").histogram()[12:])
                    delta = ImageChops.difference(img.crop(button), base.crop(button))
                    hover = round(sum(ImageStat.Stat(delta).mean) / 3, 2)
                    samples[name].append([inside, changed, hover])
                    if changed > 80 or i == 4:
                        self.record(self.ui, img, name + ("-on" if inside else "-off"))
                        save(self.dest / "hover.json", samples)
                    if changed > 80:
                        raise AssertionError(name + ": unexpected repaint outside Close")
                if (inside and hover < 6) or (not inside and hover > 2):
                    raise FileNotFoundError(name + ": hover transition not verified")
            self.cmd("xdotool", "key", "Escape")
        self.anchor(self.ui, "play_ready")

    def run(self, case, dest, seed):
        self.dest = dest
        if case.recipe in self.results:
            save(dest / "shared.json", {"evidence": self.results[case.recipe]})
            return "PASS", "shared Guest and account journey: " + self.results[case.recipe]
        offset = len(self.events())
        try:
            if case.recipe == "invite":
                self.anchor(self.ui, "play_ready")
                self.mark("O1", "S1 ready on first launch")
                return "PASS", "S1 GUI ready, invite and active Play"
            if case.recipe == "modal-hover":
                self.modal_hover()
                return "PASS", "VI modal headers stable over two Close hover cycles; sampled frames only"
            if case.recipe == "tray":
                self.tray(self.s1, "lanboom-boomserver")
                self.server_close(False)
                self.tray(self.ui, "lanboom-launcher")
                self.anchor(self.ui, "play_ready")
                return "PASS", "Fluxbox client list, X11, SNI Activate, cancel close"
            if case.recipe == "cycle":
                who, at = self.enter(True)
                who.shop()
                who.leave_shop()
                who.create()
                who.leave()
                self.exit_game(who, at, "guest")
                who, at = self.enter(False)
                self.exit_game(who, at, "account")
                self.results["cycle"] = str(dest.relative_to(self.root))
                return (
                    "PASS",
                    "Guest Shop and room, two clean exits, account verified on same S1",
                )
            if case.recipe == "back":
                who, at = self.enter(False)
                self.exit_game(who, at, "back")
                return "PASS", "lobby Back, confirm re-login, clean launcher return"
            if case.recipe == "relogin":
                who, at = self.enter(False)
                self.exit_game(who, at, "relogin")
                who, at = self.enter(False, remember=True)
                self.exit_game(who, at, "account")
                return "PASS", "green re-login, manual Play and same account"
            if case.recipe == "login-exit":
                who, at, _ = self.launch()
                self.exit_game(who, at, "login")
                who, at = self.enter(False)
                self.exit_game(who, at, "account")
                return "PASS", "login Exit and account login on same server"
            if case.recipe == "remember":
                if not self.after_account:
                    who, at = self.enter(False)
                    self.exit_game(who, at, "first")
                reg = self.player_state / "wine-vi/system.reg"
                entry = '"LastSelectedId00"="' + self.cfg["accounts"]["A"][0] + '"'
                if entry not in reg.read_text(errors="replace").splitlines():
                    raise AssertionError("wrong LastSelectedId00")
                self.mark("A", "full login ID in registry")
                who, at = self.enter(False, remember=True)
                self.exit_game(who, at, "remembered")
                return "PASS", "registry, full form ID and password-only relogin"
            if case.recipe == "heartbeat":
                who, at = self.enter(False)
                self.heartbeat(who)
                self.exit_game(who, at, "hidden")
                return "PASS", "20s hidden, beat and final Shop action"
            if case.recipe == "beat-loss":
                self.heartbeat_loss()
                return "PASS", "heartbeat expiry then relogin and Shop on same S1"
            if case.recipe == "stop-server":
                who, at = self.enter(False)
                who.screen("lobby")
                audit(self.events()[at:])
                self.mark("S1", "stop server during play")
                self.server_close(True)
                self.server.wait(timeout=12)
                self.until(
                    lambda: self.mapped(self.ui, True),
                    "launcher returned after network loss",
                    35,
                )
                self.anchor(self.ui, "game_error")
                self.check_exit("companion", 1)
                trace = self.exit_trace().read_text()
                if "reason=heartbeat" in trace or "event=tls_close reason=timeout" not in trace:
                    raise AssertionError("unexpected transport close after S1 stop")
                return "PASS", "S1 stop during play: visible launcher error"
            raise ValueError("unknown desktop recipe")
        except (AssertionError, TimeoutError, RuntimeError):
            if getattr(self, "active", None):
                try:
                    frame = self.active.frame()
                    frame.paste((0, 0, 0), (300, 475, 520, 540))
                    self.active.snap("interrupted", frame)
                except (OSError, RuntimeError, KeyError):
                    pass
            raise
        except dbus.DBusException as exc:
            raise RuntimeError("SNI failure") from exc
        finally:
            save(dest / "events.json", self.events()[offset:])
            for log in self.traces.glob("*.log"):
                shutil.copyfile(log, dest / log.name)

    def close(self):
        try:
            if hasattr(self, "ui"):
                self.cmd("wmctrl", "-ic", hex(int(self.ui)))
            if hasattr(self, "s1") and hasattr(self, "log") and self.server.poll() is None:
                self.dest = self.desktop_dir
                self.server_close(True)
                self.server.wait(timeout=5)
        except (OSError, ValueError, RuntimeError, KeyError, subprocess.TimeoutExpired):
            pass
        finally:
            super().close()
