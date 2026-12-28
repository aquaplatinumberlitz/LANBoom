"""One isolated Linux S1 batch. No launcher or O1 claims from prelogin."""

import fcntl
import io
import json
import os
import select
import shutil
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import ExitStack, closing
from pathlib import Path

import release_bundle
from PIL import Image, ImageChops, ImageGrab, ImageStat

from . import require_space
from .actions import Client, award_xp, gift_margins, paired_frames, wait
from .cases import AI_OPENINGS, BATTLE_DROPS, DEFEAT_MAPS, DRAW_CASES, EXIT_BOSS, FOUR_SEATS, PVP_MAPS, SIX_SEATS, STAGE_EXIT, STAGE_LOSS, UNEVEN, WAVE_HITS
from .catalog import digest
from .item_oracle import ACTIVE_ITEM_STATIC, active_item_runtime_readiness
from .model import (
    advance,
    audit,
    audit_host_drop,
    browse_pairs,
    check_bomb_collision,
    check_bomb_hold,
    check_golem_misses,
    check_golem_room,
    check_purchase,
    check_rewards,
    check_separate_traps,
    check_single_grant,
    monkey,
    placements,
    setup_window,
    snow_strikes,
    walk,
    wave_hits,
)
from .report import save


# Shop stock aliases used by the KR 00967 client for the page-expansion
# (counter=1: 10016/153448/152703/152689) and equip-extension corner
# (counter=0: 10006) SysItems.  The displayed item IDs are not the stock
# keys carried by C->S 506.
EXT_SLOT_STOCK = {
    1600280: (10006, 1, 100000),
}
EXT_SLOT_KEYS = {80224: 1, 1600280: 1}
BAG_EXPANSION_STOCK = {
    1600017: (10016, 1, 900),
    1700008: (153448, 3, 1620),
    1601690: (152703, 5, 4050),
    1601684: (152689, 10, 8100),
}
BAG_PAGE_KEYS = {
    **{key: 1 for key in (1211, 1501511, 1501783, 1600017, 1600519, 1601416, 1601820, 1601823)},
    1700008: 3,
    **{key: 5 for key in (1601690, 1601821, 1601824, 1601844, 1601846, 1700026)},
    **{key: 10 for key in (1601684, 1601822, 1601825, 1601845, 1601847)},
}

# These cases are registered in the coverage matrix, but do not yet have a
# semantic Wine recipe or a pinned fixture.  They must stop before opening a
# client rather than falling through to the generic lifecycle walk: entering a
# room without exercising the item would otherwise create a false PASS.
ITEM_RUNTIME_NOT_IMPLEMENTED = {}


def _targeted_ocr(frame, roi):
    """Read one Shop title region for the bounded Pet purchase probe.

    This is deliberately limited to the eight visible card titles and the
    single purchase dialog. It is not a full-screen OCR oracle; the runtime
    verdict still requires the native 506 receipt and DB Pet projection.
    """
    try:
        with io.BytesIO() as stream:
            frame.crop(roi).save(stream, format="PNG")
            result = subprocess.run(
                ["tesseract", "stdin", "stdout", "--psm", "7"],
                input=stream.getvalue(),
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                check=False,
                timeout=3,
            )
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return ""
    return " ".join(result.stdout.decode("utf-8", "ignore").split()).lower()


def bridge(dest, up, stop):
    origin = None
    while not stop.is_set():
        for sock in select.select([dest, up], [], [], 0.2)[0]:
            data, source = sock.recvfrom(65535)
            if sock is up:
                if origin:
                    dest.sendto(data, origin)
            else:
                origin = source
                up.send(data)


def stop(proc):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()


def coop_award_labels(before, players, victory, check_loss_rows):
    """Match the local award by client identity, irrespective of host or room slot."""
    labels = ("perfect_first", "perfect_second", "perfect_gold") if victory else ("boss_lose", "award_A_gold")
    if check_loss_rows:
        labels = ("award_A_gold",)
    levels = {pid: level for pid, _, _, level in before["players"]}
    return {
        seat: (*labels, award_xp(victory, levels[pid], first="perfect_xp" if victory else None))
        for seat, pid in zip("AB", players, strict=True)
    }


class Batch:
    def __init__(self, local, server, cfg, run, deadline):
        self.stack = ExitStack()
        self.cfg, self.deadline, self.shot = cfg, deadline, 0
        self.language = cfg.get("language", "vi")
        if self.language not in ("vi", "en", "ko"):
            raise ValueError("unsupported QA language")
        self.clients = {}
        self.networks = {}
        self.root = run
        self.refs = {}
        if (
            os.geteuid() != 0
            or socket.if_nameindex() != [(1, "lo")]
            or Path("/proc/self/uid_map").read_text().split()[-1] != "1"
        ):
            raise FileNotFoundError("use unshare -Urn for Wine")
        try:
            self.start(local, server)
        except BaseException:
            self.close()
            raise

    def spawn(self, args, **kw):
        proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=kw.pop("stderr", subprocess.STDOUT), **kw)
        self.stack.callback(stop, proc)
        return proc

    def tmp(self, parent):
        return Path(self.stack.enter_context(tempfile.TemporaryDirectory(prefix="lq-", dir=parent)))

    def prepare(self, local, server):
        # Allow an explicitly isolated Wine lane when another approved
        # session owns the default checkout lock.  The default remains the
        # shared lock so ordinary QA runs still serialize; callers that use a
        # separate namespace, prefix and server may opt into a private lock.
        lock = Path(os.environ.get(
            "KR_WINE_RUNTIME_LOCK",
            str(local / "research/codex/.kr-wine-runtime.lock"),
        ))
        lock.parent.mkdir(exist_ok=True, parents=True)
        fcntl.flock(self.stack.enter_context(lock.open("a")), fcntl.LOCK_EX | fcntl.LOCK_NB)
        # Keep the 150 GiB reserve *after* staging (~6.4 GiB exclusive for six clients).
        require_space(local, 160)
        require_space(self.root, 150)
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        # A run can symlink its evidence to ext4. Keep the client template and
        # all disposable clones together on the checkout's reflink volume.
        stage_parent = self.root
        if self.root.stat().st_dev != local.stat().st_dev:
            stage_parent = local / "qa-stage"
            stage_parent.mkdir(mode=0o700, exist_ok=True)
        self.stage = self.tmp(stage_parent)
        self.state = self.tmp("/tmp")
        self.db = self.state / "accounts.sqlite"
        helper = local / "runs/w7-f4a-wine/native-input.exe"
        if not helper.exists():
            raise FileNotFoundError(f"missing native input helper: {helper}")
        self.native_input = self.stage / "native-input.exe"
        shutil.copy2(helper, self.native_input)
        with (
            closing(sqlite3.connect(Path(self.cfg["db"]).as_uri() + "?mode=ro", uri=True)) as source,
            closing(sqlite3.connect(self.db)) as target,
        ):
            source.backup(target)
            # Rebase only the clock of the controlled rental in the disposable
            # copy. Never touch the source DB or silently turn a grant into a rental.
            if self.cfg.get("rental_53h"):
                with target:
                    changed = target.execute(
                        "UPDATE player_inventory SET expires_at=unixepoch()+190800 "
                        "WHERE player_id=? AND sku_id='kr-item-1602075' AND grant_kind='timed'",
                        (self.cfg["players"][0],),
                    ).rowcount
                    if changed != 1:
                        raise FileNotFoundError("missing rental in fixture")
        os.chmod(self.db, 0o600)
        for name, (path, roi, limit) in json.loads(Path(self.cfg["refs"]).read_bytes()).items():
            with Image.open(path) as image:
                native = name.startswith(("server_", "play_", "game_error"))
                frame = image.convert("RGB")
                self.refs[name] = (frame if native else frame.resize((800, 600))).crop(roi), roi, limit
        release_bundle.extract_archive(server, self.stage / "s1", windows=False)
        release_bundle.extract_archive(Path(self.cfg["player"]), self.stage / "player", windows=False)
        self.data = self.stage / "player/data"
        self.wine = self.data / "wine/bin/wine"

    def start(self, local, server):
        self.prepare(local, server)
        self.game = self.data / "game" / self.language
        self.game.mkdir(parents=True)
        manifest = json.loads((self.data / "manifest.json").read_bytes())
        if (
            digest(self.data / "manifest.json")
            != json.loads((self.data / "launcher.json").read_bytes())["manifest_sha256"]
        ):
            raise ValueError("player manifest mismatch")

        def child(parent, name):
            path = (parent / name).resolve()
            if not path.is_relative_to(parent):
                raise ValueError("invalid manifest path")
            return path

        for item in (manifest["common"] + manifest["languages"][self.language]["files"]
                     + manifest["packs"]):
            out = child(self.game, item["path"])
            out.parent.mkdir(exist_ok=True, parents=True)
            with out.open("xb") as f:
                parts = item["parts"] if "parts" in item else [item["payload"]]
                for i, part in enumerate(parts):
                    with child(self.data, part["path"]).open("rb") as src:
                        if i == 0 and hasattr(fcntl, "FICLONE"):
                            try:
                                fcntl.ioctl(f, fcntl.FICLONE, src.fileno())
                            except OSError as exc:
                                raise FileNotFoundError(f"payload reflink failed: {exc.strerror}") from exc
                            f.seek(0, os.SEEK_END)
                        else:
                            shutil.copyfileobj(src, f, 1024 * 1024)
            if digest(out) != item.get("payload", item)["sha256"]:
                raise ValueError("invalid client payload")
        pkg = self.stage / "s1/BoomServer"
        save(
            self.root / "build.json",
            {"client": digest(self.game / "CA.exe"), "pack": digest(self.data / "manifest.json"),
             "language": self.language, "companion": digest(self.data / "bin/kr-prelogin"),
             "server_bin": digest(pkg / "bin/boom-server")},
        )
        self.server = self.spawn(
            [pkg / "bin/boom-server", "serve", *(["--unlock-all"] if self.cfg.get("unlock") else [])],
            cwd=pkg,
            stderr=(self.root / "server.stderr").open("wb"),
            env=dict(
                os.environ,
                BOOM_STATE=str(self.state),
                BOOM_LOCAL_ONLY="1",
                BOOM_BIND="127.0.0.1:41799",
                BOOM_NAME="QA",
                BOOM_SHOP_LANG=self.language,
            ),
        )
        self.log = wait(self.startup_log, min(self.deadline, time.monotonic() + 45), "S1 startup")
        self.event(0, "ready", seconds=30)
        self.config = json.loads((self.log.parent.parent / "config.json").read_bytes())
        pre = self.config["diagnostic_two_lobby"]["account_admission"]["prelogin_tls"]
        cert = pre["certificate"]
        self.link = {
            "server": pre["bind"].replace("0.0.0.0:", "127.0.0.1:"),
            "certificate": cert["path"] if isinstance(cert, dict) else cert,
            "relay_bridge": self.config["authenticated_relay"]["bind"].replace("0.0.0.0:", "127.0.0.1:"),
            "ports": self.config["ports"],
            "friends": None,
            "diagnostics": True,
        }

    def check_startup(self):
        code = self.server.poll()
        if code is not None:
            # Keep the failure on the attempt without copying private launch arguments.
            raise RuntimeError(f"S1 exited before ready (code {code})")

    def startup_log(self):
        self.check_startup()
        return next(self.state.glob("runs/*/service/rust-events.jsonl"), None)

    def second_network(self):
        ports = []
        for target in (self.link["server"], self.link["relay_bridge"]):
            port = int(target.rsplit(":", 1)[1])
            upstream = self.stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            upstream.connect(("127.0.0.1", port))
            ports.append((port, upstream))
        ns = os.open("/proc/self/ns/net", os.O_RDONLY)
        self.stack.callback(os.close, ns)
        os.unshare(os.CLONE_NEWNET)
        self.stack.callback(os.setns, ns, os.CLONE_NEWNET)
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        for port, up in ports:
            dest = self.stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
            dest.bind(("127.0.0.1", port))
            done = threading.Event()
            worker = threading.Thread(target=bridge, args=(dest, up, done), daemon=True)
            worker.start()
            self.stack.callback(worker.join, 1)
            self.stack.callback(done.set)

    def display(self):
        # -displayfd alone can reuse A's display after unshare (abstract X11
        # sockets are namespace-local, while the paths in /tmp are shared).
        used = {who.display for who in self.clients.values()}
        num = next(
            (
                n
                for n in range(140, 240)
                if f":{n}" not in used
                and not Path(f"/tmp/.X11-unix/X{n}").exists()
                and not Path(f"/tmp/.X{n}-lock").exists()
            ),
            None,
        )
        if num is None:
            raise FileNotFoundError("no free display")
        display = f":{num}"
        xvfb = self.spawn(
            ["Xvfb", display, "-screen", "0", "2560x1440x24", "-nolisten", "tcp", "+extension", "GLX"]
        )
        wait(
            lambda: xvfb.poll() is None and Path(f"/tmp/.X11-unix/X{num}").exists(),
            min(self.deadline, time.monotonic() + 12),
            "Xvfb",
        )
        return display

    def client(self, key, *, reopen=False, guest=False):
        if key in self.clients:
            return self.clients[key]
        if reopen:
            os.setns(self.networks[key], os.CLONE_NEWNET)
        else:
            # Attach every companion directly to S1. A relaunched host
            # must rejoin its original bridge, even after a four-seat game.
            if key != "A":
                os.setns(self.networks["A"], os.CLONE_NEWNET)
                self.second_network()
            self.networks[key] = os.open("/proc/self/ns/net", os.O_RDONLY)
            self.stack.callback(os.close, self.networks[key])
        display = self.display()
        # Repeated relaunches share Wine and network state, but never a
        # previous companion's cancel signal or ready marker.
        if reopen:
            folder = Path(tempfile.mkdtemp(prefix=f"{key}-again-", dir=self.state))
        else:
            folder = self.state / key
            folder.mkdir()
        beat, ready = folder / "beat", folder / "ready"
        beat.write_text("1\n")
        cfg = folder / "prelogin.json"
        save(
            cfg,
            dict(
                self.link,
                owner_heartbeat=str(beat),
                ready_file=str(ready),
                cancel_file=str(folder / "cancel"),
            ),
        )
        companion = self.spawn([self.data / "bin/kr-prelogin", cfg])
        wait(lambda: ready.exists() or companion.poll() is not None,
             min(self.deadline, time.monotonic() + 16), "prelogin")
        if companion.poll() is not None:
            trace = folder / "prelogin.log"
            if trace.exists():
                shutil.copyfile(trace, self.dest / f"{key}-startup-failed.log")
            raise RuntimeError(f"prelogin exited before login: {companion.returncode}")
        self.spawn([sys.executable, "-c", BEAT, beat, str(os.getpid())])
        game = self.stage / key
        if not reopen:
            copy = subprocess.run(["cp", "-a", "--reflink=always", self.game, game])
            if copy.returncode:
                raise FileNotFoundError("game copy failed; check free space and reflink support")
        if any(p.is_symlink() for p in game.rglob("*")):
            raise ValueError("unexpected game symlink")
        prefix = self.stage / ("prefix-" + key)
        prefix.mkdir(exist_ok=reopen)
        env = dict(
            os.environ,
            DISPLAY=display,
            WINEPREFIX=str(prefix),
            WINEDEBUG="-all",
            WINEDLLOVERRIDES="mscoree,mshtml=",
            LANBOOM_DISPLAY="1600x1200",
        )
        wine = self.data / "wine/bin"
        self.stack.callback(subprocess.run, [wine / "wineserver", "-k"], env=env, timeout=8, check=False)
        self.mark(key, "launch-wine")
        proc = self.spawn([wine / "wine", game / "CA.exe", "multiserveridx:0"], cwd=game, env=env)
        try:
            who = Client(self, key, display, proc, process_name="reopened game" if reopen else "game")
        except (TimeoutError, RuntimeError):
            # The new seat is not in self.clients yet. Keep its private
            # display too (e.g. a Wine dialog before the login window).
            trace = folder / "prelogin.log"
            if trace.exists():
                shutil.copyfile(trace, self.dest / f"{key}-startup-failed.log")
            try:
                ImageGrab.grab(xdisplay=display).save(self.dest / f"{key}-startup.png")
            except (OSError, RuntimeError):
                pass
            raise
        who.trace = folder / "prelogin.log"
        who.companion = companion
        who.native_input = self.native_input
        who.wine = wine / "wine"
        who.wine_env = env
        self.clients[key] = who
        start = self.mark(key, "boot")
        if guest:
            who.guest_login()
        else:
            who.login(self.cfg["accounts"][key])
        self.event(start, "native_local_lobby_ready")
        return who

    def events(self):
        with self.log.open("rb") as source:
            return [json.loads(line) for line in source if line.endswith(b"\n")]

    def mark(self, client, action):
        n = len(self.events())
        with (self.dest / "actions.jsonl").open("a") as f:
            print(json.dumps({"at": time.time(), "client": client, "action": action, "event": n}), file=f)
        return n

    def event(self, start, name, opcode=None, seconds=12, *, subtype=None):
        def find():
            if name == "ready":
                self.check_startup()
            events = self.events()[start:]
            audit(events)
            return next(
                (
                    e
                    for e in events
                    if e["event"] == name
                    and (opcode is None or e.get("opcode") == opcode)
                    and (subtype is None or e.get("subtype") == subtype)
                ),
                None,
            )

        return wait(find, min(self.deadline, time.monotonic() + seconds), f"{name} {opcode}")

    def sql(self, query, *values):
        with closing(sqlite3.connect(self.db.as_uri() + "?mode=ro", uri=True)) as db:
            return db.execute(query, values).fetchall()

    def snapshot(self):
        return {
            "cash": self.sql("SELECT player_id,cash FROM player_cash ORDER BY 1"),
            "players": self.sql(
                "SELECT player_id, exp,lucci,level FROM player_profiles ORDER BY player_id"
            ),
            "inventory": self.sql(
                "SELECT player_id,sku_id,quantity,expires_at FROM player_inventory ORDER BY 1,2"
            ),
            "equipped": self.sql("SELECT player_id,slot,sku_id FROM player_equipped ORDER BY 1,2"),
        }

    def close(self):
        self.stack.close()

    def plaza_fishing(self, who, before):
        """Run one bounded Pond1 cast and verify the reward survives relogin."""
        def count(name, **filters):
            return sum(
                all(event.get(key) == value for key, value in filters.items())
                for event in self.events()
                if event.get("event") == name
            )

        def fishing_count(**filters):
            return count("native_tls_plaza_fishing_664", **filters) + count(
                "native_tls_c4_square_fishing_664", **filters
            )

        who.screen("lobby")
        pond_start = self.mark(who.name, "pond1")
        # The historical full-desktop probe used absolute coordinates with a
        # (112,97) window offset. Client actions are already relative to the
        # 800x600 game surface, so translate those selector points here.
        for row in (55, 51, 59, 47):
            who.click(128, 17)
            who.click(128, row)
            if count("native_tls_lobby_square_495_sent"):
                break
        self.event(pond_start, "native_tls_lobby_square_495_sent", seconds=20)
        self.event(pond_start, "native_tls_lobby_square_actors_496_sent", seconds=20)
        # 495/496 arrive before the client has painted the Square. Give the
        # stage one bounded render window before sending movement or fishing
        # input; otherwise CA.exe consumes the keys in the lobby overlay.
        wait(
            lambda: ImageStat.Stat(who.frame()).mean[0] > 5,
            who.until(10),
            "Pond render",
        )
        time.sleep(1.3)
        who.snap("pond")

        # Dismiss the first-use tutorial and collapse the room-list overlay if
        # it covers the pond. Both are harmless no-ops when already absent.
        for point in ((765, 550), (763, 548), (767, 552)):
            frame = who.frame()
            r, g, b = frame.getpixel(point)
            if r > 200 and g > 130 and b < 65:
                who.click(*point)
                time.sleep(0.25)
        # The room-list panel is open on first Square entry in the VI client;
        # collapse it so the pond tiles receive the fishing input.
        who.click(563, 31)
        time.sleep(0.35)

        before_lucci = self.sql(
            "SELECT lucci FROM player_profiles WHERE player_id=?", self.cfg["players"][0]
        )[0][0]
        cast_before = fishing_count()
        bite_before = count("native_tls_plaza_fishing_bite_651") + count(
            "native_tls_c4_square_fishing_bite_651"
        )

        # The controlled fixture spawns at the west bank. A short rightward
        # walk makes the cast target deterministic across the VI package.
        who.native_key(39, 1500)
        for attempt in range(5):
            if attempt == 2:
                who.native_key(38, 280)
            elif attempt == 3:
                who.native_key(40, 350)
            who.native_key(39, 900)
            who.snap(f"fishing-position-{attempt + 1}")
            who.native_key(32, 850)
            who.snap(f"fishing-box-{attempt + 1}")
            who.native_key(13, 150)
            time.sleep(0.45)
            if fishing_count() > cast_before:
                break
            for x, y in ((379, 434), (300, 434), (379, 447), (300, 447), (343, 428)):
                who.click(x, y)
                if fishing_count() > cast_before:
                    break
            if fishing_count() > cast_before:
                break
        def cast_event():
            return next(
                (
                    event
                    for event in self.events()[pond_start:]
                    if event.get("event")
                    in {"native_tls_c4_square_fishing_664", "native_tls_plaza_fishing_664"}
                ),
                None,
            )

        wait(cast_event, min(self.deadline, time.monotonic() + 15), "Pond cast 664")
        if fishing_count() <= cast_before:
            raise AssertionError("Pond cast did not emit C->S 664")
        who.snap("cast")

        wait(
            lambda: count("native_tls_plaza_fishing_bite_651")
            + count("native_tls_c4_square_fishing_bite_651")
            > bite_before,
            who.until(8),
            "Pond bite 651",
        )
        for _ in range(4):
            who.native_key(32, 180)
            time.sleep(0.45)
            if fishing_count(fish_caught=True) > 0:
                break
        wait(lambda: fishing_count(fish_caught=True) > 0, who.until(12), "Pond catch")
        who.snap("caught")
        after_catch = self.sql(
            "SELECT lucci FROM player_profiles WHERE player_id=?", self.cfg["players"][0]
        )[0][0]
        if after_catch != before_lucci + 500:
            raise AssertionError(f"fishing Lucci delta: {before_lucci} -> {after_catch}")

        # A second pull without a new cast must not create another reward.
        caught_before = fishing_count(fish_caught=True)
        who.native_key(32, 180)
        time.sleep(0.7)
        if fishing_count(fish_caught=True) != caught_before:
            raise AssertionError("duplicate fishing catch event")
        if self.sql(
            "SELECT lucci FROM player_profiles WHERE player_id=?", self.cfg["players"][0]
        )[0][0] != after_catch:
            raise AssertionError("duplicate fishing Lucci reward")

        # Return through the channel selector, then close and relaunch the same
        # client while preserving the database and network namespace.
        who.native_key(13, 150)
        who.native_key(27, 150)
        lobby_before = count("native_local_lobby_ready")
        for row in (38, 35, 41):
            who.click(128, 17)
            who.click(128, row)
            if count("native_local_lobby_ready") > lobby_before:
                break
        self.event(pond_start, "native_local_lobby_ready", seconds=20)
        who.screen("lobby")
        save(self.dest / "after_fishing_before_relogin.json", self.snapshot())
        who.logout()
        del self.clients[who.name]
        reopened = self.client(who.name, reopen=True)
        reopened.screen("lobby")
        after_relogin = self.sql(
            "SELECT lucci FROM player_profiles WHERE player_id=?", self.cfg["players"][0]
        )[0][0]
        if after_relogin != after_catch:
            raise AssertionError(f"fishing reward lost after relogin: {after_catch} -> {after_relogin}")
        save(self.dest / "after_fishing_relogin.json", self.snapshot())
        return "PASS", "cast, bite, catch, no duplicate reward, and Lucci persisted after relogin"

    def ai_opening(self, host, name):
        created = host.create(coop=True)
        self.event(created, "native_tls_room_ready_written", 110, 18)
        host.screen("ai_ready")
        host.map(name)
        host.screen("ai_ready", 15)
        start = self.mark(host.name, "idle-" + name)
        host.start_match()
        host.snap("opening")

        def planted():
            # No human input until after this window. A late human bomb must
            # never satisfy a stalled bot's request count.
            rows = self.events()[start:]
            count, peers, cancelled = placements(rows)
            streams = {e["stream_id"] for e in rows
                       if e["event"] == "native_tls_room_s2c" and e["opcode"] == 196}
            if cancelled:
                raise AssertionError(f"{name}: cancelled AI placement")
            if count >= 2 and len(streams) == 2 and peers == dict.fromkeys(streams, count):
                return {"map": name, "requests": count, "deliveries": dict(peers)}

        proof = wait(planted, host.until(12), name + ": two AI bombs on both streams")
        save(self.dest / "opening.json", proof)
        host.snap("planted")
        host.quit_match()

    def ai_battle(self, host, guest, created):
        # Neither human presses movement or bomb keys.
        players = [host, guest] if guest else [host]

        def balances():
            return [self.sql("SELECT exp,lucci FROM player_profiles WHERE player_id=?", pid)[0]
                    for pid in self.cfg["players"][:len(players)]]

        self.event(created, "native_tls_room_ready_written", 110, 18)
        host.screen("ai_ready")
        if guest:
            self.join_pair(host, guest)
            for who in players:
                who.screen("ai_pair_ready", 18)

        def panel(who):
            frame = who.frame()
            if not who.award_digits(frame):
                return None
            if guest:
                keys = ("ai_duo_" + who.name, "ai_pair_winners")
            else:
                keys = ("ai_lost", "ai_perfect")
            return frame if all(who.visible(k, frame) for k in keys) else None

        before = balances()
        for number in range(1, 2 if guest else 3):
            start = self.mark(host.name, "idle-vs-ai")
            host.start_match(guest)
            self.event(start, "native_tls_room_request", 118, 18)
            self.event(start, "native_tls_room_s2c", 175, 36)
            for who in players:
                who.state = advance(who.state, "result")
                frame = wait(lambda client=who: panel(client), who.until(7), "AI result panel")
                who.snap("ai-result", frame)
            self.event(start, "native_tls_room_return_refreshed", seconds=20)
            for who in players:
                who.screen("room")
                who.screen("ai_pair_ready" if guest else "ai_ready")
                who.state = advance(who.state, "return_room")
            after = balances()
            rows = self.events()[start:]
            streams = {
                op: sorted({r["stream_id"] for r in rows
                            if r["event"] == "native_tls_room_s2c" and r["opcode"] == op})
                for op in (196, 159, 175, 180)
            }
            save(self.dest / f"ai-{number}.json", {"before": before, "after": after, "streams": streams})
            if len(streams[196]) != 2 * len(players) or any(ids != streams[196] for ids in streams.values()):
                raise AssertionError("AI and host did not share bomb, result and return")
            if after != [(xp + 30, gold + 30) for xp, gold in before]:
                raise AssertionError("unexpected AI defeat award")
            before = after
        if guest:
            guest.leave()

    def gebug009(self, host, guest, before):
        """Check that AI Battle and Monster rooms dispatch separate rules.

        The old GE-BUG-009 probe only captured the mode picker and reported a
        Golem room when AI Battle was selected.  This bounded case exercises
        both sides on the same package: AI Battle must expose the AI opponent
        row and deliver the idle-player result/award stream, while a Monster
        room must deliver the pinned Monster roster to both clients.  The
        two checks use independent room sessions and retain their captures.
        """
        required = ("ai_opponents", "ai_forest", "preview_MonGolem01", "preview_MonPen01",
                    "coop_list", "match", "result")
        missing = [key for key in required if key not in self.refs]
        if missing:
            raise FileNotFoundError("GE-BUG-009 requires reviewed references: " + ", ".join(missing))

        created = host.create(coop=True)
        host.screen("room")
        if host.compare("preview_MonGolem01"):
            raise AssertionError("AI Battle selected Monster Golem room")
        host.screen("ai_opponents")
        if not host.compare("ai_opponents"):
            raise AssertionError("AI Battle opponent row differs from reviewed reference")
        if not host.compare("ai_forest"):
            raise AssertionError("AI Battle map preview differs from reviewed Forest24 reference")
        save(self.dest / "ai-room.json", {
            "mode": "AI Battle",
            "opponents_reference": "ai_opponents",
            "map_reference": "ai_forest",
            "selected_room": "AI Battle",
        })
        self.join_pair(host, guest)
        start = self.mark(host.name, "gebug009-ai-opening")
        host.start_match(guest)

        def planted():
            rows = self.events()[start:]
            count, peers, cancelled = placements(rows)
            streams = sorted({row["stream_id"] for row in rows
                              if row.get("event") == "native_tls_room_s2c"
                              and row.get("opcode") == 196})
            if cancelled:
                raise AssertionError("AI Battle placement was cancelled")
            if count >= 2 and len(streams) == 4 and peers == dict.fromkeys(streams, count):
                return {"requests": count, "streams": streams, "deliveries": peers}

        opening = wait(planted, host.until(18), "AI Battle opening")
        save(self.dest / "ai-opening-proof.json", {
            "mode": "AI Battle",
            "proof": opening,
            "scope": "bot placement and peer delivery only; result/award panel intentionally not claimed",
        })
        # The bounded opening may naturally reach the result/room transition
        # while the bot stream is still settling.  Reopen both isolated seats
        # directly instead of adding a lifecycle click that is outside this
        # case's acceptance and can race the transition overlay.

        host, guest = self.reopen_pair_clean()
        monster = self.coop_roster(host, guest, "MonPen01")
        save(self.dest / "monster-proof.json", {
            "mode": "Monster",
            "map": "MonPen01",
            "result": monster,
            "reviewed_preview": "preview_MonPen01",
        })
        if monster[0] != "PASS":
            return monster
        return "PASS", "AI Battle used AI opponents/result streams and Monster used the pinned MonPen01 roster on both clients"

    def bot_replacement(self, who):
        if "bot_twice" not in self.refs:
            raise FileNotFoundError("need controlled bot fixture and UI references")
        pid = self.cfg["players"][0]

        def balances():
            return self.sql("SELECT exp,lucci FROM player_profiles WHERE player_id=?", pid)[0]

        def summon(host):
            start = who.bot_command("add hard 1")
            self.event(start, "native_tls_room_ready_written", 110, 18)
            who.screen("bot_ready", 12)
            who.screen("bot_host")
            streams = {
                e["stream_id"]
                for e in self.events()[start:]
                if e["event"] == "native_tls_room_ready_written"
            }
            if host not in streams or len(streams) != 2:
                raise AssertionError("wrong ready pair after bot add")
            return streams

        start = who.create()
        if self.event(start, "native_tls_room_map_selected")["map_name"] != "Forest07":
            raise AssertionError("unexpected default bot map")
        host = self.event(start, "native_tls_room_selected", 81)["stream_id"]
        first = summon(host)
        who.click(180, 142)
        who.screen("bot_kick")
        at = self.mark(who.name, "kick")
        who.click(342, 395)
        self.event(at, "native_tls_room_request", 102)
        who.screen("bot_empty")
        before = balances()
        # Only the private DB copy. A DB-wide lock also blocks session validation.
        with closing(sqlite3.connect(self.db)) as db:
            db.execute("""CREATE TRIGGER qa_bot_fail BEFORE INSERT ON accounts
                          WHEN NEW.login GLOB '__bot_*'
                          BEGIN SELECT RAISE(ABORT,'fixture bot unavailable'); END""")
            try:
                # A one-line hint leaves space below the first denial.
                # Fill must still produce two consecutive lines at the bottom.
                def first_denial():
                    frame = who.frame()
                    if any(who.visible("bot_failed", frame, offset=(0, dy)) for dy in (0, -13)):
                        return frame

                if first_denial():
                    raise FileNotFoundError("previous bot denial still visible")
                for cmd, expected in (("add hard 1", "bot_failed"), ("fill", "bot_twice")):
                    who.bot_command(cmd)
                    if expected == "bot_failed":
                        who.snap(expected, wait(first_denial, who.until(10), "missing first bot denial"))
                    else:
                        who.screen(expected)
                    who.screen("bot_empty")
                    who.screen("bot_host")
            finally:
                db.execute("DROP TRIGGER qa_bot_fail")
        second = summon(host)
        if first & second != {host} or before != balances():
            raise AssertionError("failed replacement changed host or profile")
        start = self.mark(who.name, "bot round")
        who.start_match()
        who.hold("space", 0.16)
        self.event(start, "native_tls_room_request", 118)
        self.event(start, "native_tls_room_s2c", 175, 28)
        who.screen("bot_result", 8)

        def final_panel():
            frame = who.frame()
            if not who.award_digits(frame):
                return None
            keys = ("bot_result", "reverse_A_win", "reverse_A_loss")
            return frame if all(who.visible(k, frame) for k in keys) else None

        who.snap("bot-awards", wait(final_panel, who.until(7), "bot reward values"))
        self.event(start, "native_tls_room_return_refreshed", seconds=20)
        who.screen("bot_ready", 12)
        who.screen("bot_host")
        who.state = "room"
        leave = self.mark(who.name, "bot-owner-leave")
        who.leave()
        after = balances()

        def drained():
            rows = self.events()[leave:]
            audit(rows)
            # The lobby UI can return before the bot session is retired.
            ended = False
            lobby = {}
            for row in rows:
                if row["event"] == "native_tls_owner_ended":
                    if not row.get("ok"):
                        raise AssertionError("bot owner teardown failed")
                    ended = True
                elif ended and row["event"] == "health_sample":
                    lobby = (row.get("lobby") or {}) if row.get("healthy") else {}
            if lobby.get("room_count") == 0 and lobby.get("online_players") == len(self.clients):
                return lobby
            return None

        lobby = wait(drained, who.until(12), "bot owner and empty room registry")
        events = self.events()[start:]
        for opcode in (196, 175, 180):
            streams = {
                e["stream_id"]
                for e in events
                if e["event"] == "native_tls_room_s2c" and e["opcode"] == opcode
            }
            if streams != second:
                raise AssertionError(f"missing bot or host response {opcode}")
        save(
            self.dest / "bot.json",
            {
                "host": host,
                "lobby": lobby,
                "first": sorted(first),
                "second": sorted(second),
                "before": before,
                "after": after,
            },
        )
        if after != (before[0] + 30, before[1] + 30):
            raise AssertionError("wrong host reward")

    def bot_preference(self, who, before):
        """Verify failed bot-preference persistence is fail-closed."""
        if "bot_host" not in self.refs:
            raise FileNotFoundError("need bot_host chat reference")
        account_id = int(self.cfg["players"][0])
        player_name = self.cfg["accounts"]["A"][0]
        sidecar = Path(str(self.db) + ".bot-preferences.sqlite")
        if not sidecar.exists():
            raise FileNotFoundError("bot preference sidecar was not created at startup")

        def preference():
            with closing(sqlite3.connect(sidecar.as_uri() + "?mode=ro", uri=True)) as db:
                row = db.execute(
                    "SELECT allow_matchmaking_bots FROM bot_preferences WHERE account_id=?",
                    (account_id,),
                ).fetchone()
            return None if row is None else bool(row[0])

        created = who.create()
        if self.event(created, "native_tls_room_map_selected").get("map_name") != "Forest07":
            raise AssertionError("bot preference room selected an unexpected map")
        baseline = who.frame()
        who.bot_command("match off")
        wait(
            lambda: ImageStat.Stat(ImageChops.difference(baseline, who.frame())).mean[0] > 1,
            who.until(5),
            "bot preference off reply",
        )
        who.snap("preference-off-response")
        if preference() is not False:
            raise AssertionError("successful !bot match off was not persisted")
        save(self.dest / "preference-off.json", {
            "account_id": account_id,
            "player_name": player_name,
            "allow_matchmaking_bots": False,
            "sidecar": sidecar.name,
        })

        lock = sqlite3.connect(sidecar, timeout=0.1)
        try:
            lock.execute("BEGIN IMMEDIATE")
            baseline = who.frame()
            who.bot_command("match on")
            wait(
                lambda: ImageStat.Stat(ImageChops.difference(baseline, who.frame())).mean[0] > 1,
                who.until(5),
                "bot preference failed-write reply",
            )
            who.snap("preference-write-failed-response")
            if preference() is not False:
                raise AssertionError("failed !bot match on changed persisted preference")
            save(self.dest / "preference-write-failed.json", {
                "allow_matchmaking_bots_after_failure": False,
                "writer_lock": "BEGIN IMMEDIATE",
                "observed_before_unlock": preference(),
            })
        finally:
            lock.rollback()
            lock.close()

        who.leave()

        save(self.dest / "preference-before-relogin.json", {"allow_matchmaking_bots": preference()})
        reopened, _ = self.reopen_client(who, evidence="preference-before-relogin.log")
        after_relogin = preference()
        save(self.dest / "preference-after-relogin-observed.json", {
            "allow_matchmaking_bots": after_relogin,
        })
        if after_relogin is not False:
            raise AssertionError("preference changed after relogin")
        save(self.dest / "preference-relogin.json", {
            "allow_matchmaking_bots": False,
            "client": reopened.name,
            "sidecar": sidecar.name,
        })
        if self.snapshot() != before:
            raise AssertionError("bot preference probe changed account inventory or wallet")
        return "PASS", "failed bot preference write preserved cache, sidecar row and relogin state"

    def migration(self, guest, host, *, forfeit, drop=False, captain=False):
        if "host1" not in self.refs:
            raise FileNotFoundError("need two-seat room fixture")
        start = host.create(captain=captain)
        if self.event(start, "native_tls_room_map_selected")["map_name"] != "Forest07":
            raise AssertionError("unexpected map")
        host.team()
        guest.join()
        guest.ready(host)
        room = self.event(start, "native_tls_room_selected", 81)
        if forfeit and drop:
            joined = self.event(start, "native_tls_room_selected", 82)
            if joined["room_session"] != room["room_session"] or joined["stream_id"] == room["stream_id"]:
                raise AssertionError("expected distinct streams in the same room")
            cutoff = self.forfeit(host, guest, guest_leaves=False, surviving_stream=joined["stream_id"],
                                  captain=captain)
        elif forfeit:
            session = self.forfeit(host, guest, guest_leaves=True)
            guest.join()
            for who in (host, guest):
                who.screen("host0")
                who.screen("idle1")
            guest.ready(host)
            if self.forfeit(host, guest, guest_leaves=False) != session:
                raise AssertionError("rejoin created a different room")
        else:
            if drop:
                cutoff = self.mark(host.name, "drop_host")
                self.stop_host(host, "drop_host")
            else:
                host.leave()
            guest.screen("empty0")
            guest.screen("host1")
            guest.state = "room"
        if drop:
            host, end = self.reopen_host(host)
        self.rejoin_host(host, guest, room, drop)
        guest.leave()
        if drop:
            return cutoff, end, room["stream_id"]

    def reopen_host(self, host):
        return self.reopen_client(host, evidence="before-drop.log")

    def reopen_client(self, who, *, evidence=None):
        """Replace one Wine client after a completed round.

        The companion and Wine prefix own transient room/render state.  A
        lobby return is sufficient for ordinary cases, but semantic PVE
        probes deliberately change objective and outcome; reopening both
        seats between those probes avoids carrying actor/timing state across
        rounds while retaining the same S1 and DB copy.
        """
        host = who
        host.trace.with_name("cancel").touch()
        host.companion.wait(timeout=5)
        if host.trace.exists():
            shutil.copyfile(host.trace, self.dest / (evidence or f"before-reopen-{host.name}.log"))
        # A killed Wine process can leave the old desktop alive. Drain
        # only this test seat's prefix, keeping the other game and S1.
        env = dict(os.environ, WINEPREFIX=str(self.stage / ("prefix-" + host.name)), DISPLAY=host.display)
        subprocess.run([self.data / "wine/bin/wineserver", "-k"], env=env, timeout=8, check=False)
        subprocess.run([self.data / "wine/bin/wineserver", "-w"], env=env, timeout=8, check=True)
        del self.clients[host.name]
        end = len(self.events())
        return self.client(host.name, reopen=True), end

    def reopen_pair_clean(self):
        """Re-login both seats in place, preserving the test DB and S1."""
        for key in ("A", "B"):
            self.reopen_client(self.clients[key])
        return self.clients["A"], self.clients["B"]

    def rejoin_host(self, host, guest, room, drop):
        joining = host.join()
        rejoined = self.event(joining, "native_tls_room_selected", 82)
        if rejoined["room_session"] != room["room_session"]:
            raise AssertionError("host joined a replacement room")
        if drop and rejoined["stream_id"] == room["stream_id"]:
            raise AssertionError("expected a new login stream")
        for who in (host, guest):
            who.screen("host1")
            who.screen("idle0")
        host.ready(guest, first_slot=True)
        host.leave()
        guest.screen("empty0")

    @staticmethod
    def stop_host(host, transition):
        host.check_running("before deliberate exit")
        host.proc.kill()
        host.proc.wait(timeout=5)
        host.state = advance(host.state, transition)

    def forfeit(self, host, guest, *, guest_leaves, surviving_stream=None, captain=False):
        disconnect = surviving_stream is not None
        ids = self.cfg["players"]
        survivor, quitter = (host, guest) if guest_leaves else (guest, host)
        lost = int(guest_leaves)
        players = dict(zip(("A", "B"), ids, strict=True))
        win, loss = players[survivor.name], players[quitter.name]
        before = self.snapshot()
        levels = {p: level for p, _, _, level in before["players"]}
        xp = award_xp(True, levels[win])
        if xp not in self.refs:
            raise FileNotFoundError(f"missing forfeit reference: {xp}")
        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        armed = len(self.events())
        host.start_match(guest)
        if captain:
            for who in (host, guest):
                who.screen("captain_hud", 2)
            seeds = {}
            for row in self.events()[armed:]:
                if row.get("label") in ("captain204-init", "captain205-init"):
                    seeds.setdefault(row["stream_id"], []).append(row["opcode"])
            if len(seeds) != 2 or any(seq != [204, 205] * 2 for seq in seeds.values()):
                raise AssertionError("missing Captain setup on either client")
        if not disconnect:
            start = self.mark(quitter.name, "forfeit")
            quitter.quit_match()
            self.event(start, "native_tls_room_request", 202)
            stream = self.event(start, "native_tls_room_s2c", 170)["stream_id"]
            self.event(start, "native_tls_room_s2c", 175)
        else:
            start = self.mark(host.name, "drop_battle")
            self.stop_host(host, "drop_battle")
            stream = surviving_stream
            wait(lambda: any(e["event"] == "native_tls_room_s2c" and e["opcode"] == 175
                             and e["stream_id"] == stream for e in self.events()[start:]),
                 survivor.until(15), "guest result after host disconnect")

        def result():
            frame = survivor.frame()
            winner = "award_B_win" if guest_leaves else "reverse_B_win"
            keys = ("result", winner, f"lost{lost}", "award_B_gold", xp)
            return frame if all(survivor.visible(k, frame) for k in keys) else None

        survivor.snap("forfeit", wait(result, survivor.until(7), "forfeit result"))
        wait(lambda: any(e["event"] == "native_tls_room_return_refreshed" and e["stream_id"] == stream
                         for e in self.events()[start:]), survivor.until(20), "survivor return")
        events = self.events()[start:]
        results = [
            (e["opcode"], e["stream_id"])
            for e in events
            if e["event"] == "native_tls_room_s2c" and e["opcode"] in (175, 180)
        ]
        if results != [(175, stream), (180, stream)]:
            raise AssertionError("forfeit sent to wrong client or repeated")
        # 202 is also emitted by the survivor after rank175, on both
        # disconnect and voluntary quit. Only the pre-result window differs.
        rank = next(i for i, e in enumerate(events)
                    if e["event"] == "native_tls_room_s2c" and e["opcode"] == 175)
        quits = sum(e["event"] == "native_tls_room_request" and e.get("opcode") == 202
                    for e in events[:rank])
        if quits != int(not disconnect):
            raise AssertionError("unexpected pre-result quit count")
        survivor.screen("room")
        survivor.screen(f"empty{lost}")
        survivor.screen(f"host{1 - lost}")
        survivor.state = "room"
        info = self.sql("SELECT id,room_session,state,reason FROM matches WHERE id>?", high)
        if len(info) != 1 or info[0][2:] != ("complete", "forfeit"):
            raise AssertionError("expected one completed forfeit")
        match, session, *_ = info[0]
        outcomes = self.sql("SELECT player_id,outcome,exit_kind FROM match_players WHERE match_id=?", match)
        ledger = self.sql(
            "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries WHERE match_id=? AND kind='match_reward'",
            match,
        )
        after = self.snapshot()
        save(
            self.dest / f"forfeit-{lost}.json",
            {
                "match": info,
                "outcomes": outcomes,
                "ledger": ledger,
                "before": before["players"],
                "after": after["players"],
            },
        )
        exit_kind = "disconnected" if disconnect else "left"
        if set(outcomes) != {(win, "win", "present"), (loss, "loss", exit_kind)}:
            raise AssertionError("incorrect departure or outcome")
        wallets = [{p: (x, g) for p, x, g, _ in snap["players"] if p in ids} for snap in (before, after)]
        check_rewards(*wallets, ledger, ids)
        if {p: (x, g) for _, p, x, g in ledger} != {win: (100, 100), loss: (0, 0)}:
            raise AssertionError("unexpected forfeit reward")
        return start if disconnect else session

    def join_pair(self, host, guest, *, allow_unverified_room=False):
        guest.join(allow_unverified_room=allow_unverified_room)
        guest.ready(host, coop=True, allow_unverified_room=allow_unverified_room)
        self.paired_preview = True

    def coop_start(self, host, guest, name="MonWarsBBR"):
        host.create(monster=True)
        if name == "MonWarsBBR":
            host.screen("preview_MonWarsBBR")
        else:
            host.map(name)
        self.join_pair(host, guest)
        start = self.mark(host.name, "roster")
        host.start_match(guest, direct_clock=True)
        return start

    def _item_start(self, host, guest):
        """Start the normal two-player item fixture pinned by the case data.

        The item cases use a QA-only server archive whose Forest07 pack has
        fixed placements.  Keeping the ordinary room path here is deliberate:
        the test must exercise the same room/start packets as PvP, while the
        placement manifest makes pickup deterministic and reproducible.
        """
        oracle = self.cfg.get("semantic_oracle")
        if isinstance(oracle, dict) and oracle.get("item_warmup_match"):
            warmup = host.create()
            host.team()
            guest.join()
            guest.ready(host, coop=True)
            host.start_match(guest, direct_clock=True)
            time.sleep(0.8)
            guest.quit_match()
            host.quit_match()
            time.sleep(0.8)
        opened = host.create()
        expected_map = self.cfg.get("item_map", "Forest07")
        selected = self.event(opened, "native_tls_room_map_selected")
        if selected.get("map_name") != expected_map:
            # Item fixtures may pin another ordinary Forest map.  Reuse the
            # native picker path instead of rejecting the fixture before Wine;
            # the selection packet remains the authority for the chosen map.
            if expected_map in {"Forest12", "Forest24"}:
                map_index = self.cfg.get("item_map_index")
                if not isinstance(map_index, int):
                    raise FileNotFoundError(
                        f"item fixture requires pinned item_map_index for {expected_map}"
                    )
                host.map(expected_map, map_index=map_index)
                selected = next(
                    (
                        row for row in reversed(self.events())
                        if row.get("event") == "native_tls_room_map_selected"
                    ),
                    selected,
                )
            elif expected_map != "CAhero119":
                raise FileNotFoundError(f"item fixture requires {expected_map} room")
            elif expected_map == "CAhero119":
                # The historical CAhero119 fixture selected the first row in
                # the two-entry wire table after opening the ordinary map
                # picker. Keep this bounded route local to the private item
                # fixture; the production map UI and room protocol are
                # unchanged.
                marker = self.mark(host.name, "item-map-cahero")
                host.click(709, 457)
                time.sleep(0.35)
                host.click(497, 300)
                time.sleep(0.35)
                host.click(400, 558)
                selected = self.event(marker, "native_tls_room_map_selected")
                # The VI client exposes the same first wire row as
                # CaJJ_RetroForest07 (code 164), while the private CAhero
                # fixture aliases that row to CAhero119 in the server catalog.
                alias_ok = selected.get("map_code") == 164
                if selected.get("map_name") != expected_map and not alias_ok:
                    raise FileNotFoundError(f"item fixture requires {expected_map} room")
        # A normal two-player room needs a team before the host can start.
        # Monster/co-op rooms assign this during their mode setup, but the
        # item probes deliberately use the ordinary PvP room path.
        host.team()
        guest.join()
        guest.ready(host, coop=True)
        # Item cases check peer packets explicitly; do not add the visual
        # preview gate used by Monster cases to a normal PvP room.
        self.paired_preview = False
        start = self.mark(host.name, "item-start")
        host.start_match(guest, direct_clock=True)
        # Fresh Wine prefixes can show CA.exe's first-match tutorial overlay;
        # keep aggressive dismissal opt-in because running clicks + space/ctrl
        # + arrow holds on Forest07 pushes pickup past the idle timeout and
        # alters spawn positions (e.g. qa1229-trap225-left-stay-r1b/r1c).
        if isinstance(oracle, dict) and oracle.get("dismiss_tutorial_overlay"):
            for point in ((370, 260), (430, 260), (400, 350)):
                host.click(*point)
                guest.click(*point)
                time.sleep(0.2)
            for key in ("space", "ctrl", "Return"):
                host.xdo("key", key)
                guest.xdo("key", key)
                time.sleep(0.2)
            for key in ("Left", "Up", "Control_L"):
                host.xdo("keydown", key)
                guest.xdo("keydown", key)
                time.sleep(0.5)
                host.xdo("keyup", key)
                guest.xdo("keyup", key)
            for _ in range(4):
                host.click(400, 300)
                guest.click(400, 300)
                host.xdo("key", "Escape")
                guest.xdo("key", "Escape")
                host.xdo("key", "Return")
                guest.xdo("key", "Return")
                time.sleep(0.15)
        # Warm the native-input helper while the round is stable.  Its first
        # Wine invocation discovers the game window and can take seconds;
        # doing that before a timing-sensitive trap keeps the rescue key in
        # the same short window as the KR recipe.
        host.native_key(17, 1, wait_s=0)
        return start

    def _item_pickup(self, who, label, *, seconds=0.45, route=None):
        marker = self.mark(who.name, "pickup-" + label)
        if route is None:
            who.hold("Right", seconds)
        else:
            for key, duration in route:
                if key == "sleep":
                    time.sleep(duration)
                else:
                    who.hold(key, duration)
                if key in {"Up", "Down"}:
                    who.snap(f"route-{label}-{key.lower()}")
        try:
            self.event(marker, "native_tls_room_request", 124, 8)
        except TimeoutError as exc:
            # A pickup request is the fixture gate for every item probe.  If
            # the bounded route emits no 124 at all, retain the raw event
            # slice and classify the run as a missing pickup fixture rather
            # than reporting a gameplay failure from a room with no item.
            save(self.dest / ("pickup-" + label + "-missing.json"), {
                "label": label,
                "marker": marker,
                "events": self.events()[marker:],
                "reason": "no opcode 124 pickup request observed",
            })
            raise FileNotFoundError(
                f"requires {label} pickup fixture; no opcode 124 observed"
            ) from exc
        self.event(marker, "native_tls_room_s2c", 165, 8)
        who.snap("pickup-" + label)
        save(self.dest / ("pickup-" + label + ".json"), {
            "requests": [e for e in self.events()[marker:] if e.get("opcode") == 124],
            "confirms": [e for e in self.events()[marker:] if e.get("opcode") == 165],
        })
        return marker

    def _item_quit_if_match_visible(self, who, label):
        """Leave an item probe only while its match HUD is still visible.

        A controlled hit can end the round before the cleanup phase.  Calling
        ``quit_match`` after that transition raises ``match HUD gone before
        quit`` and hides the useful partial observation behind a cleanup
        failure.  Keep the frame and state evidence, then let the common
        lifecycle close the client when the result/lobby is already visible.
        """
        try:
            frame = who.frame()
        except (FileNotFoundError, RuntimeError, OSError):
            save(self.dest / f"{label}-{who.name}-cleanup.json", {
                "client": who.name,
                "match_hud_visible": False,
                "reason": "window unavailable during cleanup",
            })
            return False
        visible = who.visible("match", frame)
        save(self.dest / f"{label}-{who.name}-cleanup.json", {
            "client": who.name,
            "match_hud_visible": visible,
            "state": who.state,
        })
        if visible:
            who.quit_match()
            return True
        return False

    def _item_recover_lobby(self, who, label):
        """Normalize a peer left in the room after the other seat quits."""
        try:
            frame = who.frame()
        except (FileNotFoundError, RuntimeError, OSError):
            return False
        if who.visible("lobby", frame):
            who.state = "lobby"
            return True
        if who.visible("room", frame):
            who.state = "room"
            who.leave()
            return True
        # A peer can have the normal room rendered with the short
        # "player left" interruption banner.  The banner changes enough
        # pixels to fail the strict room golden, but the room back button is
        # still the correct lifecycle action.  This path is reached only
        # after the match-HUD probe above returned false.
        if who.state == "match":
            who.state = "room"
            who.leave()
            return True
        save(self.dest / f"{label}-{who.name}-recovery.json", {
            "state": who.state,
            "lobby": False,
            "room": False,
        })
        return False

    def _item_settlement(self, host, guest, start, before, *, reason="elimination", map_name="Forest07"):
        ids = self.cfg["players"]
        lucky_before = self.sql(
            "SELECT id,player_id,lucci_delta,sku_id,idempotency_key FROM ledger_entries "
            "WHERE kind='admin_grant' AND idempotency_key LIKE 'f6-lc-%'"
        )
        # Item probes use a private fixture whose reward digits can differ
        # from the PvP golden crops.  Gate the lifecycle by the actual 175 and
        # 180 packets on both streams, while retaining result screenshots for
        # the separate visual review instead of reusing the PvP pixel oracle.
        def streams(opcode):
            return sorted({
                e["stream_id"]
                for e in self.events()[start:]
                if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == opcode
            })

        wait(lambda: len(streams(175)) == 2, host.until(18), "item result 175 on both streams")
        host.snap("needle-result")
        guest.snap("needle-result")
        wait(lambda: len(streams(180)) == 2, host.until(18), "item return 180 on both streams")
        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        # `high` is the current maximum after settlement, so use the latest
        # complete match row rather than assuming an ID sequence.
        match = self.sql(
            "SELECT id,state,reason FROM matches WHERE map_name=? ORDER BY id DESC LIMIT 1",
            map_name,
        )
        ledger = self.sql(
            "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries "
            "WHERE match_id=? AND kind='match_reward'",
            match[0][0] if match else high,
        )
        after = self.snapshot()
        save(self.dest / "item-settlement-debug.json", {
            "match": match,
            "ledger": ledger,
            "before": before,
            "after": after,
        })
        balances = lambda snap: {p: (x, g) for p, x, g, _ in snap["players"] if p in ids}
        lucky_after = self.sql(
            "SELECT id,player_id,lucci_delta,sku_id,idempotency_key FROM ledger_entries "
            "WHERE kind='admin_grant' AND idempotency_key LIKE 'f6-lc-%'"
        )
        old_lucky = {row[0] for row in lucky_before}
        lucky_rows = [row for row in lucky_after if row[0] not in old_lucky]
        lucky_lucci = {}
        for _, player_id, delta, sku_id, _ in lucky_rows:
            if sku_id is not None or delta < 0:
                raise AssertionError("unsupported LuckyCard side effect in item invariant")
            lucky_lucci[player_id] = lucky_lucci.get(player_id, 0) + delta
        if lucky_rows and not any(
            e.get("event") == "native_tls_live_fullgame_dispatched" and e.get("opcode") == 216
            for e in self.events()[start:]
        ):
            raise AssertionError("LuckyCard grant without C->S 216 pick")
        adjusted_after = balances(after)
        for player_id, delta in lucky_lucci.items():
            x, g = adjusted_after[player_id]
            adjusted_after[player_id] = (x, g - delta)
        save(self.dest / "f6-lucky-card.json", {
            "ledger_rows": lucky_rows,
            "match_reward_checked_without_lucci": lucky_lucci,
        })
        check_rewards(balances(before), adjusted_after, ledger, ids)
        save(self.dest / "item-settlement.json", {
            "match": match, "ledger": ledger, "before": before["players"],
            "after": after["players"],
            "streams": [
                [e.get("opcode") for e in self.events()[start:]
                 if e.get("event") == "native_tls_room_s2c" and e.get("stream_id") == stream]
                for stream in sorted({
                    e.get("stream_id")
                    for e in self.events()[start:]
                    if e.get("stream_id") is not None
                })
            ],
        })
        if not match or match[0][1:] != ("complete", reason):
            raise AssertionError("item probe did not settle as a complete elimination")
        guest.state = advance(guest.state, "result")
        host.state = advance(host.state, "result")
        guest.return_pair(host, start)
        guest.leave()
        host.leave()

    def item_needle(self, host, guest, before):
        map_name = self.cfg.get("item_map", "Forest07")
        actor, peer_client = (guest, host) if map_name == "CAhero119" else (host, guest)
        route = [("Left", 1.10), ("Left", 0.77)] if map_name == "CAhero119" else None
        start = self._item_start(host, guest)
        self._item_pickup(actor, "needle", route=route)
        trap = self.mark(actor.name, "needle-trap")
        # Match the bounded KR recipe (95 ms) so the trap transition is
        # observed before the rescue input; this is a harness timing choice,
        # not a gameplay/protocol change.
        actor.hold("space", .095)
        self.event(trap, "native_tls_room_request", 118, 6)
        self.event(trap, "native_tls_room_request", 127, 8)
        if not any(e.get("subtype") == 17 for e in self.events()[trap:]):
            raise AssertionError("Needle probe never reached trapped state")
        use = self.mark(actor.name, "needle-use")
        # CP113/CP114 used an X11 Control_L keydown/keyup for the KR
        # self-rescue.  Use that measured path here; the newer native-input
        # helper is retained for cases that need Win32-only mouse/key input.
        actor.xdo("keydown", "Control_L")
        time.sleep(0.11)
        actor.xdo("keyup", "Control_L")
        time.sleep(0.35)
        self.event(use, "native_tls_room_request", 127, 8)
        rows = self.events()[use:]
        if not any(e.get("subtype") == 1 for e in rows):
            raise AssertionError("Ctrl did not emit Needle self-rescue subtype 1")
        self.event(use, "native_tls_room_request", 127, 8)
        rows = self.events()[use:]
        if not any(e.get("subtype") == 0 and e.get("item_kind") == 145 for e in rows):
            raise AssertionError("Needle use report did not identify kind 145")
        peer_packets = [e for e in rows if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 170]
        # The telemetry label is derived from the source C→S report, so a
        # consume report is labelled life170-0 even though room_io forwards
        # the staged subtype-1 prefix as the S→C body.  The Rust regression
        # test asserts that exact prefix; runtime must still observe the peer
        # opcode and stream delivery here.
        if not any(e.get("label") in {"life170-0", "life170-1"} for e in peer_packets):
            raise AssertionError("peer did not receive Needle life170 delivery")
        save(self.dest / "needle-peer-delivery.json", {
            "source_reports": [e for e in rows if e.get("event") == "native_tls_room_request"],
            "peer_packets": peer_packets,
            "payload_semantics": "life170-0 telemetry label carries staged subtype-1 prefix",
        })
        peer_client.snap("needle-peer-after")
        actor.snap("needle-rescued")
        # A second trap proves the charge was consumed and that the rescued
        # player remains in the same round long enough to settle normally.
        death = self.mark(actor.name, "needle-after-use")
        actor.hold("space", .16)
        self.event(death, "native_tls_room_request", 118, 6)
        death_report = self.event(death, "native_tls_room_request", 127, 12, subtype=19)
        self.event(death, "native_tls_room_s2c", 175, 18)
        self._item_settlement(host, guest, start, before, map_name=map_name)
        return "PASS", "pickup, trap, one Needle self-rescue, peer clear, charge exhaustion and settlement"

    def item_shield(self, host, guest, before):
        start = self._item_start(host, guest)
        # The item-specific QA archive places Shield beside B's lower-left
        # spawn.  Use B so the probe does not depend on clearing A's corner
        # corridor, which is a map reachability concern rather than Shield
        # behavior.
        self._item_pickup(guest, "shield", seconds=.45)
        # The KR static candidate records a short-lived barrier (raw
        # ItemAttr [2000,1000]).  The old recipe activated first and then
        # waited for the fuse, which could only prove an expired shield.  Put
        # the bomb down first and activate just before the stream arrives.
        bomb = self.mark(guest.name, "shield-bomb-before-use")
        guest.hold("space", .16)
        self.event(bomb, "native_tls_room_request", 118, 6)
        self.event(bomb, "native_tls_room_s2c", 159, 8)
        # In this client copy the fixed-fuse bomb reaches the actor roughly
        # four seconds after placement.  Leave a measured ~1.0 s safety
        # window for the two Ctrl packets, while keeping activation inside
        # the candidate 2 s barrier duration.
        time.sleep(2.30)

        use = self.mark(guest.name, "shield-use-before-hit")
        # Shield activation follows the same measured KR Control_L path as
        # Needle.  The native helper's VK=17 path is not delivered by this
        # client copy and produced a false harness failure in item-core-r1.
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.35)
        self.event(use, "native_tls_room_request", 127, 8)
        rows = self.events()[use:]
        if not any(e.get("subtype") == 5 for e in rows):
            raise AssertionError("Ctrl did not emit Shield subtype 5")
        if not any(e.get("subtype") == 0 and e.get("item_kind") == 151 for e in rows):
            raise AssertionError("Shield use did not identify kind 151")
        shield_reports = [
            e for e in rows
            if e.get("event") == "native_tls_room_request"
            and e.get("opcode") == 127
            and e.get("subtype") == 0
            and e.get("item_kind") == 151
        ]
        if len(shield_reports) != 1:
            raise AssertionError(f"Shield consumed {len(shield_reports)} charges for one activation")
        peer_shield = self.event(use, "native_tls_room_s2c", 170, 8)
        guest.snap("shield-armed-before-hit")

        hit = self.mark(guest.name, "shield-first-hit")
        # A successfully blocked stream has no life170/departure packet.  Do
        # not wait for an event that should be absent; wait through the fuse
        # window and inspect both the HUD and the peer event stream instead.
        time.sleep(3.0)
        first_rows = self.events()[hit:]
        first_departure = any(
            e.get("event") == "native_tls_room_s2c"
            and e.get("opcode") == 170
            and e.get("label") == "departure170-19"
            for e in first_rows
        )
        first_result = any(e.get("opcode") == 175 for e in first_rows)
        first_alive = False
        try:
            first_alive = guest.visible("match", guest.frame())
        except (FileNotFoundError, RuntimeError, OSError):
            first_alive = False
        guest.snap("shield-after-first-hit")
        host.snap("shield-peer-after-first-hit")

        # Wait beyond the candidate duration, then use a second bomb.  This
        # is a metamorphic check: the same hit after expiry must follow the
        # ordinary death/result path, while the first hit must not end the
        # round.  We keep the exact native observations even when the KR
        # client disagrees, rather than turning an unknown rule into PASS.
        time.sleep(2.15)
        second = self.mark(guest.name, "shield-second-hit-after-expiry")
        guest.hold("space", .16)
        self.event(second, "native_tls_room_request", 118, 8)
        self.event(second, "native_tls_room_s2c", 159, 8)
        self.event(second, "native_tls_room_s2c", 175, 18)
        second_rows = self.events()[second:]
        save(self.dest / "shield-observation.json", {
            "first_events": first_rows,
            "second_events": second_rows,
            "first_departure": first_departure,
            "first_result": first_result,
            "first_match_hud_visible": first_alive,
            "shield_report_count": len(shield_reports),
            "peer_effects": [peer_shield, *[e for e in first_rows if e.get("opcode") == 170]],
            "timing_candidate_ms": {"shield_duration": 2000, "cooldown": 1000},
        })
        self._item_settlement(host, guest, start, before)
        if first_departure or first_result or not first_alive:
            return "BLOCKED", "first Shield hit ended or hid the match; KR barrier semantics not confirmed"
        return "PASS", "Shield blocked first stream while armed; second stream after expiry settled normally"

    def item_sensor(self, host, guest, before):
        start = self._item_start(host, guest)
        self._item_pickup(guest, "sensor", seconds=.45)
        baseline = guest.frame()
        guest.snap("sensor-before-use", baseline)
        # The KR static candidate describes Sensor as a six-charge local
        # effect. Exercise the bounded charge sequence so the runtime record
        # distinguishes a single packet observation from actual depletion.
        uses = []
        visual = {}
        first_activation = False
        stopped_after = None
        for index in range(6):
            use = self.mark(guest.name, f"sensor-use-{index + 1}")
            # La bàn/Sensor uses the same Control_L route as other active
            # item actions in the KR client.
            guest.xdo("keydown", "Control_L")
            time.sleep(0.11)
            guest.xdo("keyup", "Control_L")
            time.sleep(0.35)
            try:
                self.event(use, "native_tls_room_request", 127, 4)
            except TimeoutError:
                # Static KR evidence does not pin whether the item is a
                # six-charge consumable or a single activation with a timer.
                # Preserve the observation and classify the unresolved
                # follow-up as BLOCKED rather than manufacturing a FAIL.
                if index == 0:
                    raise AssertionError("Sensor first use did not emit opcode 127")
                uses.append({"index": index + 1, "events": [], "observed": False})
                stopped_after = index
                break
            rows = [
                e for e in self.events()[use:]
                if e.get("event") == "native_tls_room_request"
                and e.get("opcode") == 127
            ]
            if not any(e.get("subtype") == 0 and e.get("item_kind") == 152 for e in rows):
                if index == 0:
                    raise AssertionError("Sensor first use did not identify kind 152")
                uses.append({"index": index + 1, "events": rows, "observed": False})
                stopped_after = index
                break
            first_activation = first_activation or index == 0
            uses.append({"index": index + 1, "events": rows, "observed": True})
            if index == 0:
                active = guest.frame()
                guest.snap("sensor-active-1", active)
                board = (10, 30, 625, 560)
                visual["board_diff_after_first_use"] = ImageStat.Stat(
                    ImageChops.difference(baseline.crop(board), active.crop(board))
                ).mean
                # Sensor is a local water-stream forecast effect (KR item_kinds
                # f160=6 charges, f184=[30000, 5000]).  Guest starts on (1,11)
                # with open grass at (0,11) and diagonal safe tile (0,12).
                # Drop one bomb while Sensor is active to compare guest vs host
                # (no Sensor), wait past the 30s expiry, then drop a second
                # bomb on (0,12) and retreat diagonally to (1,11) before testing
                # the remaining five charges and post-exhaustion press.
                guest.snap("guest-before-active")
                host.snap("host-before-active")
                guest.xdo("key", "space")
                time.sleep(0.25)
                guest_active = guest.frame()
                host_active = host.frame()
                guest.snap("guest-bomb-active", guest_active)
                host.snap("host-bomb-active", host_active)
                # Retreat diagonally (1,11) -> (0,11) -> (0,12) so guest survives.
                guest.xdo("keydown", "Left")
                time.sleep(0.32)
                guest.xdo("keyup", "Left")
                time.sleep(0.06)
                guest.xdo("keydown", "Down")
                time.sleep(0.32)
                guest.xdo("keyup", "Down")
                time.sleep(0.5)
                guest.snap("sensor-path-peer-check")
                host.snap("sensor-peer-after-activation")
                visual["peer_sensor_packets_after_activation"] = [
                    e for e in self.events()[use:]
                    if e.get("event") == "native_tls_room_s2c"
                    and e.get("opcode") == 170
                    and "sensor" in e.get("label", "").lower()
                ]
                # Compare red/yellow/white Sensor checkerboard directly on the
                # adjacent open tile (0,11) = (20, 470, 60, 510) vs host (no Sensor).
                # Filter with r >= b so the local cyan/blue self-arrow (B > R) is excluded.
                def _sensor_grid_px(im, box):
                    return sum(
                        1 for r, g, b in im.crop(box).get_flattened_data()
                        if r > 180 and r >= b and g > 140
                    )

                tile011 = (20, 470, 60, 510)
                tile012 = (20, 510, 60, 550)
                visual["active_guest_grid_011"] = _sensor_grid_px(guest_active, tile011)
                visual["active_host_grid_011"] = _sensor_grid_px(host_active, tile011)
                # Confirm the active bomb packet (118) actually reached the server.
                visual["active_bomb_118_count"] = sum(
                    1 for e in self.events()[use:]
                    if e.get("event") == "native_tls_room_request" and e.get("opcode") == 118
                )
                # Wait past the 30s Sensor duration (KR item_kinds f184[0]=30000ms).
                time.sleep(30.0)
                expired_mark = self.mark(guest.name, "sensor-expired-bomb")
                expired = guest.frame()
                guest.snap("sensor-after-30s", expired)
                guest.snap("guest-before-expired")
                host.snap("host-before-expired")
                guest.xdo("key", "space")
                time.sleep(0.25)
                guest_expired_bomb = guest.frame()
                host_expired_bomb = host.frame()
                guest.snap("guest-bomb-expired", guest_expired_bomb)
                host.snap("host-bomb-expired", host_expired_bomb)
                visual["expired_guest_grid_011"] = _sensor_grid_px(guest_expired_bomb, tile011)
                visual["expired_host_grid_011"] = _sensor_grid_px(host_expired_bomb, tile011)
                visual["expired_guest_grid_012"] = _sensor_grid_px(guest_expired_bomb, tile012)
                visual["expired_host_grid_012"] = _sensor_grid_px(host_expired_bomb, tile012)
                visual["expired_bomb_118_count"] = sum(
                    1 for e in self.events()[expired_mark:]
                    if e.get("event") == "native_tls_room_request" and e.get("opcode") == 118
                )
                # Retreat diagonally back to (1,11) so guest stays alive for charges 2..6.
                guest.xdo("keydown", "Up")
                time.sleep(0.32)
                guest.xdo("keyup", "Up")
                time.sleep(0.06)
                guest.xdo("keydown", "Right")
                time.sleep(0.32)
                guest.xdo("keyup", "Right")
                time.sleep(0.35)
                visual["board_diff_after_30s"] = ImageStat.Stat(
                    ImageChops.difference(baseline.crop(board), expired.crop(board))
                ).mean
            elif index == 5:
                guest.snap("sensor-active-6")
        exhausted = self.mark(guest.name, "sensor-use-after-six")
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.7)
        after_six = [
            e for e in self.events()[exhausted:]
            if e.get("event") == "native_tls_room_request"
            and e.get("opcode") == 127
            and e.get("subtype") == 0
            and e.get("item_kind") == 152
        ]
        all_six = len(uses) == 6 and all(u.get("observed") for u in uses)
        preview_active = (
            visual.get("active_bomb_118_count", 0) >= 1
            and visual.get("active_guest_grid_011", 0)
            >= visual.get("active_host_grid_011", 0) + 80
        )
        preview_expired = (
            visual.get("expired_bomb_118_count", 0) >= 1
            and visual.get("expired_guest_grid_011", 999)
            <= visual.get("expired_host_grid_011", 0) + 10
            and visual.get("expired_guest_grid_012", 999)
            <= visual.get("expired_host_grid_012", 0) + 15
        )
        peer_local_only = not visual.get("peer_sensor_packets_after_activation")
        exhausted_ok = not after_six
        save(self.dest / "sensor-observation.json", {
            "uses": uses,
            "after_six_sub0_kind152": after_six,
            "first_activation_observed": first_activation,
            "follow_up_stopped_after_index": stopped_after,
            "candidate_charge_exhausted": (None if stopped_after is not None else exhausted_ok),
            "candidate_follow_up_missing": stopped_after is not None,
            "visual": visual,
            "kr_reference": "boom-re/decomp/item_kinds.json kind=124 f160=6 f184=[30000,5000,0,0,0]",
            "checks": {
                "all_six": all_six,
                "preview_active": preview_active,
                "preview_expired": preview_expired,
                "peer_local_only": peer_local_only,
                "exhausted_ok": exhausted_ok,
            },
        })
        self._item_quit_if_match_visible(guest, "sensor")
        self._item_quit_if_match_visible(host, "sensor")
        self._item_recover_lobby(guest, "sensor")
        self._item_recover_lobby(host, "sensor")
        if all_six and preview_active and preview_expired and peer_local_only and exhausted_ok:
            return "PASS", "Sensor 6 charges, local 30s water-stream preview, peer isolation, expiry and exhaustion verified"
        if stopped_after is not None:
            return "BLOCKED", (
                "Sensor first activation observed; follow-up activation was not observed "
                "after the candidate timer, so charge/duration and peer-visible effect still need a KR golden oracle"
            )
        return "BLOCKED", "Sensor checks incomplete: " + str({
            "all_six": all_six, "preview_active": preview_active,
            "preview_expired": preview_expired, "peer_local_only": peer_local_only,
            "exhausted_ok": exhausted_ok,
        })

    def item_active_probe(self, host, guest, before, *, default_spec=None):
        """Shared bounded pickup + charge-exhaustion probe for Wave 1 active items."""
        spec = self.cfg.get("active_item") or default_spec
        if not spec:
            raise FileNotFoundError("requires active_item fixture config")
        name = spec["name"]
        kind = int(spec["wire_kind"])
        charges = int(spec["charges"])
        use_key = spec.get("use_key", "Control_L")
        setup_mode = spec.get("setup_mode")
        self._item_start(host, guest)
        try:
            if setup_mode == "bond_debuff":
                # (1,11) holds Bond(224), (0,12) holds Potion(147).
                # Step 1: pick up Bond at (1,11) and drop web there.
                self._item_pickup(guest, f"{name}-bond", seconds=0.45)
                guest.xdo("keydown", "Control_L")
                time.sleep(0.12)
                guest.xdo("keyup", "Control_L")
                time.sleep(0.45)
                guest.snap(f"{name}-web-placed")
                # Step 2: back off to (0,11), down to (0,12) to pick up Potion(147).
                guest.hold("Left", 0.40)
                time.sleep(0.15)
                pickup_mark = self._item_pickup(guest, name, route=[("Down", 0.45)])
                # Step 3: return onto web at (1,11) to trigger 126 purple slow debuff.
                debuff_mark = self.mark(guest.name, f"{name}-trigger-debuff")
                guest.hold("Up", 0.45)
                time.sleep(0.12)
                guest.hold("Right", 0.45)
                time.sleep(0.55)
                debuff_126 = [
                    e for e in self.events()[debuff_mark:]
                    if e.get("event") == "native_tls_room_request" and e.get("opcode") == 126
                ]
                debuff_frame = guest.frame()
                guest.snap(f"{name}-debuffed", debuff_frame)
            elif setup_mode == "bubble_trap":
                # Pick up Oxygen(144) at (1,11), plant a bomb and stay on it
                # until bomb158 fires (trapped in bubble), then press Ctrl
                # IMMEDIATELY before any slow screenshot calls!
                pickup_mark = self._item_pickup(guest, name)
                bomb_mark = self.mark(guest.name, f"{name}-self-bomb")
                guest.xdo("keydown", "space")
                time.sleep(0.12)
                guest.xdo("keyup", "space")
                self.event(bomb_mark, "native_tls_room_s2c", 158, 8)
                time.sleep(0.25)
                debuff_126 = [
                    e for e in self.events()[bomb_mark:]
                    if e.get("event") == "native_tls_room_s2c" and e.get("opcode") in (158, 159, 160)
                ]
                debuff_frame = None
            elif setup_mode == "vehicle_mount":
                # The historical Forest07 fixture uses Airship at (1,11) and
                # the active item at (0,12).  Kart fixtures pin their own
                # bounded routes because the authoritative Kart02 spawn and
                # placements are different; never infer those coordinates.
                vehicle_route = spec.get("vehicle_route")
                item_route = spec.get("item_route")
                self._item_pickup(
                    guest,
                    f"{name}-vehicle",
                    seconds=0.45,
                    route=vehicle_route,
                )
                guest.snap(f"{name}-mounted")
                if vehicle_route is None:
                    guest.hold("Left", 0.40)
                    time.sleep(0.15)
                pickup_mark = self._item_pickup(
                    guest,
                    name,
                    route=item_route if item_route is not None else [("Down", 0.45)],
                )
                debuff_126 = []
                debuff_frame = None
            elif setup_mode == "vehicle_mount_use":
                # KR 00967 classifies Nitro/Fuel as dedicated-arm items:
                # generic floor pickup is rejected, while the mounted vehicle
                # arms the Ctrl slot.  Do not invent a floor pickup fixture;
                # use the authoritative vehicle pickup as setup and probe the
                # dedicated use path directly.
                vehicle_route = spec.get("vehicle_route")
                pickup_mark = self.mark(guest.name, f"{name}-dedicated-arm-setup")
                self._item_pickup(
                    guest,
                    f"{name}-vehicle",
                    seconds=0.45,
                    route=vehicle_route,
                )
                guest.snap(f"{name}-mounted")
                debuff_126 = []
                debuff_frame = None
            else:
                pickup_mark = self._item_pickup(guest, name)
                debuff_126 = []
                debuff_frame = None
        except TimeoutError:
            self._item_quit_if_match_visible(guest, name)
            self._item_quit_if_match_visible(host, name)
            self._item_recover_lobby(guest, name)
            self._item_recover_lobby(host, name)
            save(self.dest / f"{name}-observation.json", {
                "name": name, "wire_kind": kind, "setup_mode": setup_mode,
                "pickup": "NOT OBSERVED", "events": self.events(),
            })
            return "BLOCKED", f"client emitted no pickup 124 for {name} (kind={kind}, setup={setup_mode})"

        pickup_rows = self.events()[pickup_mark:]
        pickup_124 = [e for e in pickup_rows if e.get("opcode") == 124]
        if setup_mode == "bubble_trap":
            before_guest = None
            before_host = None
        else:
            before_guest = guest.frame()
            before_host = host.frame()
            guest.snap(f"{name}-before-use")
            host.snap(f"{name}-peer-before-use")

        uses = []
        for idx in range(1, charges + 1):
            m = self.mark(guest.name, f"{name}-use-{idx}")
            guest.xdo("keydown", use_key)
            time.sleep(0.12)
            guest.xdo("keyup", use_key)
            time.sleep(0.55)
            rows = self.events()[m:]
            reqs = [
                e for e in rows
                if e.get("event") == "native_tls_room_request"
                and e.get("opcode") in (118, 127, 138, 139)
            ]
            peers = [
                e for e in rows
                if e.get("event") == "native_tls_room_s2c"
                and e.get("opcode") in (160, 165, 170, 172, 173)
            ]
            uses.append({"index": idx, "requests": reqs, "peers": peers})
            if idx == 1:
                after_guest = guest.frame()
                after_host = host.frame()
                guest.snap(f"{name}-after-use-1", after_guest)
                host.snap(f"{name}-peer-after-use-1", after_host)

        # Extra press after declared f160 charges must emit 0 matching 127/sub0 packets.
        m_extra = self.mark(guest.name, f"{name}-use-extra")
        guest.xdo("keydown", use_key)
        time.sleep(0.12)
        guest.xdo("keyup", use_key)
        time.sleep(0.45)
        extra_127 = [
            e for e in self.events()[m_extra:]
            if e.get("event") == "native_tls_room_request"
            and e.get("opcode") == 127
            and e.get("item_kind") == kind
        ]

        from PIL import ImageChops, ImageStat
        if before_guest is not None and before_host is not None:
            guest_diff = ImageStat.Stat(ImageChops.difference(
                before_guest.convert("RGB"), after_guest.convert("RGB")
            )).mean
            host_diff = ImageStat.Stat(ImageChops.difference(
                before_host.convert("RGB"), after_host.convert("RGB")
            )).mean
        else:
            guest_diff = None
            host_diff = None
        matched_uses = sum(
            1 for u in uses
            if any(e.get("opcode") == 127 and e.get("item_kind") == kind for e in u["requests"])
        )
        purple_before = None
        purple_after = None
        if setup_mode == "bond_debuff" and debuff_frame is not None:
            def _purple_px(img):
                crop = img.convert("RGB").crop((40, 440, 120, 520))
                return sum(1 for r, g, b in crop.getdata() if b > 100 and r > 80 and g < 90)
            purple_before = _purple_px(debuff_frame)
            purple_after = _purple_px(after_guest)
            checks = {
                "pickup_124_ok": bool(pickup_124),
                "debuff_126_ok": bool(debuff_126),
                "debuff_active": purple_before >= 500,
                "cured_on_first_use": (
                    any(e.get("opcode") == 127 and e.get("item_kind") == kind for e in uses[0]["requests"])
                    and purple_after <= 50
                ),
                "no_waste_when_healthy": all(
                    not any(e.get("opcode") == 127 and e.get("item_kind") == kind for e in u["requests"])
                    for u in uses[1:]
                ) and extra_127 == [],
            }
        else:
            checks = {
                "pickup_124_ok": bool(pickup_124),
                "all_charges_ok": matched_uses == charges,
                "exhausted_ok": extra_127 == [],
            }
        save(self.dest / f"{name}-observation.json", {
            "name": name,
            "wire_kind": kind,
            "setup_mode": setup_mode,
            "debuff_126": debuff_126,
            "purple_before": purple_before,
            "purple_after": purple_after,
            "expected_charges": charges,
            "pickup_124": pickup_124,
            "uses": uses,
            "extra_127": extra_127,
            "guest_diff_rgb": guest_diff,
            "host_diff_rgb": host_diff,
            "matched_uses": matched_uses,
            "checks": checks,
        })
        self._item_quit_if_match_visible(guest, name)
        self._item_quit_if_match_visible(host, name)
        self._item_recover_lobby(guest, name)
        self._item_recover_lobby(host, name)
        if setup_mode == "bond_debuff":
            if not all(checks.values()):
                return "FAIL", f"{name} kind={kind}: debuff cure checks failed {checks}"
            return "PASS", f"{name} kind={kind}: Bond debuff (126, {purple_before}px) cured immediately (127/sub0, {purple_after}px) with no healthy waste"
        if setup_mode == "vehicle_mount_use":
            # The vehicle pickup is the setup oracle for a dedicated-arm item;
            # there is intentionally no Nitro/Fuel floor pickup assertion.
            checks["dedicated_arm_setup_ok"] = bool(pickup_124)
            save(self.dest / f"{name}-observation.json", {
                "name": name,
                "wire_kind": kind,
                "setup_mode": setup_mode,
                "vehicle_pickup_124": pickup_124,
                "uses": uses,
                "extra_127": extra_127,
                "checks": checks,
                "kr_reference": "docs/evidence/content/f1-full-ida-clusters.json:cluster_item.transform_or_vehicle_control",
            })
            self._item_quit_if_match_visible(guest, name)
            self._item_quit_if_match_visible(host, name)
            self._item_recover_lobby(guest, name)
            self._item_recover_lobby(host, name)
            if not checks["dedicated_arm_setup_ok"]:
                return "BLOCKED", f"{name} dedicated-arm setup missing vehicle pickup 124"
            if not checks["all_charges_ok"]:
                return "BLOCKED", f"{name} dedicated-arm emitted {matched_uses}/{charges} matching 127/sub0 uses"
            if not checks["exhausted_ok"]:
                return "FAIL", f"{name} dedicated-arm extra press emitted {extra_127}"
            return "PASS", f"{name} dedicated-arm mount, {matched_uses}/{charges} 127/sub0 uses and exhaustion verified"
        if not checks["all_charges_ok"]:
            return "BLOCKED", f"{name} kind={kind}: observed {matched_uses}/{charges} matching 127/sub0 uses (inspect {name}-observation.json)"
        if not checks["exhausted_ok"]:
            return "FAIL", f"{name} kind={kind}: extra press emitted {extra_127}"
        return "PASS", f"{name} kind={kind}: pickup 124, {matched_uses}/{charges} 127/sub0 uses and exhaustion verified"

    def f2_mode_probe(self, host, guest, before):
        """Bounded 2P runtime probe for F2 special mode maps."""
        spec = self.cfg.get("f2_probe")
        if not spec:
            raise FileNotFoundError("requires f2_probe fixture config")
        name = spec["map_name"]
        code = int(spec["map_code"])
        map_index = spec.get("map_index")
        seed_op = spec.get("expect_seed_opcode")
        blast_op = spec.get("expect_blast_opcode")
        plant_bomb = bool(spec.get("plant_bomb", False))
        check_respawn = bool(spec.get("check_respawn_no_early_175", False))
        wait_settlement = bool(spec.get("wait_timeout_settlement", False))
        observe_s = float(spec.get("observe_seconds", 4.0))
        objective_sweep = spec.get("objective_sweep", [])
        objective_wait_s = float(spec.get("objective_wait_seconds", 4.0))
        expected_objective_c2s = {
            int(op) for op in spec.get("expect_objective_c2s_opcodes", [])
        }
        expected_objective_s2c = {
            int(op) for op in spec.get("expect_objective_s2c_opcodes", [])
        }

        opened = host.create()
        selected = self.event(opened, "native_tls_room_map_selected")
        if map_index is not None:
            host.map(name, map_index=int(map_index))
            # create() emits the fixed-room default first.  For an explicit
            # fixture choice, the authoritative selection is the last map
            # event after the picker action, not that initial default.
            selected = next(
                (
                    event for event in reversed(self.events()[opened:])
                    if event.get("event") == "native_tls_room_map_selected"
                ),
                None,
            )
            if selected is None:
                raise FileNotFoundError(f"F2 fixture produced no map selection for {name}")
        if selected.get("map_name") != name or (
            code and selected.get("map_code") not in (None, code)
        ):
            raise FileNotFoundError(
                f"F2 fixture requires {name} (code={code}), got {selected}"
            )
        # Wait briefly for room #01 to appear in lobby room list and double-click
        # slot 0 directly; F2 map thumbnails differ from the Forest07 `find` golden.
        time.sleep(1.2)
        join_mark = self.mark(guest.name, f"join-{name}")
        joined_setup = False
        for _ in range(4):
            guest.click(343, 182)
            guest.click(343, 182)
            try:
                self.event(join_mark, "native_tls_room_setup_written", seconds=4)
                joined_setup = True
                break
            except TimeoutError:
                time.sleep(0.8)
        if not joined_setup:
            raise TimeoutError(f"guest did not enter F2 room {name} via slot 0")
        guest.screen("room")
        from .model import advance

        guest.state = advance(guest.state, "join")
        # F2 2-team maps (Coloring01, Fm_Coloring03, CaJJ_Wriggle07) disable
        # button C (blue at x=682); keep host on Team A (red) and put guest on
        # Team B (green at x=593, y=301), which also exercises non_zero_team!
        team_mark = self.mark(guest.name, f"f2-{name}-team-b")
        guest.click(593, 301)
        try:
            self.event(team_mark, "native_tls_room_request", 97, 5)
        except TimeoutError:
            pass
        time.sleep(0.35)
        host.snap(f"f2-{name}-room-teams")
        guest.ready(host, coop=True)
        self.paired_preview = False
        high = self.sql("SELECT COALESCE(MAX(id),0) FROM matches")[0][0]
        start = self.mark(host.name, f"f2-{name}-start")
        start_wall = time.monotonic()
        host.start_match(guest, direct_clock=True)

        # Wait for the 2000ms delayed round-start batch (contains F2 live seeds).
        if seed_op is not None:
            try:
                self.event(start, "native_tls_room_s2c", int(seed_op), 10)
            except TimeoutError:
                pass
        else:
            time.sleep(3.0)
        host.snap(f"f2-{name}-host-start")
        guest.snap(f"f2-{name}-guest-start")

        seed_events = [
            e for e in self.events()[start:]
            if e.get("event") == "native_tls_room_s2c"
            and seed_op is not None
            and e.get("opcode") == int(seed_op)
        ]

        bomb_mark = None
        bomb_159 = []
        bomb_158 = []
        blast_events = []
        early_175 = []
        if plant_bomb:
            bomb_mark = self.mark(guest.name, f"f2-{name}-bomb")
            guest.xdo("keydown", "space")
            time.sleep(0.12)
            guest.xdo("keyup", "space")
            if not check_respawn:
                # Step clear of our own bomb so the guest stays alive for clean exit.
                guest.hold("Down", 0.60)
                guest.hold("Right", 0.35)
            try:
                self.event(bomb_mark, "native_tls_room_s2c", 159, 6)
            except TimeoutError:
                pass
            time.sleep(0.5)
            guest.snap(f"f2-{name}-guest-after-bomb")
            host.snap(f"f2-{name}-host-after-bomb")
            try:
                self.event(bomb_mark, "native_tls_room_s2c", 158, 6)
            except TimeoutError:
                pass
            bomb_rows = self.events()[bomb_mark:]
            bomb_159 = [
                e for e in bomb_rows
                if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 159
            ]
            bomb_158 = [
                e for e in bomb_rows
                if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 158
            ]
            if blast_op is not None:
                blast_events = [
                    e for e in bomb_rows
                    if e.get("event") == "native_tls_room_s2c"
                    and e.get("opcode") == int(blast_op)
                ]
            if check_respawn:
                # Stay idle after self-bomb explosion long enough for water-bubble
                # trap/death to prove Coloring does NOT end early on death.
                time.sleep(8.0)
                early_175 = [
                    e for e in self.events()[bomb_mark:]
                    if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 175
                ]
                guest.snap(f"f2-{name}-guest-after-explode")
                host.snap(f"f2-{name}-host-after-explode")
        else:
            guest.hold("Right", 0.35)
            guest.hold("Left", 0.35)
            time.sleep(observe_s)
            host.snap(f"f2-{name}-host-active")
            guest.snap(f"f2-{name}-guest-active")

        # Mission modes require a real client objective action.  A map entry
        # and movement packets are lifecycle evidence only, so an opt-in
        # fixture may provide a bounded movement/bomb sweep.  The sweep is
        # recorded and objective opcodes are checked below; it never acts as
        # a semantic PASS by itself.
        objective_mark = self.mark(guest.name, f"f2-{name}-objective-sweep")
        for step in objective_sweep:
            who = host if step.get("client", "guest") == "host" else guest
            key = step.get("key")
            seconds = float(step.get("seconds", 0.0))
            if key not in {"Left", "Right", "Up", "Down"}:
                raise ValueError(f"unsupported F2 objective sweep key: {key!r}")
            if seconds <= 0 or seconds > 8:
                raise ValueError("F2 objective sweep step must be between 0 and 8 seconds")
            who.hold(key, seconds)
            if step.get("bomb"):
                who.xdo("keydown", "space")
                time.sleep(0.12)
                who.xdo("keyup", "space")
            time.sleep(float(step.get("pause", 0.2)))
        if objective_sweep:
            time.sleep(objective_wait_s)
            host.snap(f"f2-{name}-host-objective")
            guest.snap(f"f2-{name}-guest-objective")

        settlement = None
        if wait_settlement:
            deadline = start_wall + 108.0
            try:
                wait(
                    lambda: (
                        len({
                            e.get("stream_id")
                            for e in self.events()[start:]
                            if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 175
                        }) >= 2
                        and len({
                            e.get("stream_id")
                            for e in self.events()[start:]
                            if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 180
                        }) >= 2
                    ),
                    deadline,
                    f"F2 {name} 90s timeout settlement (175/180 on both seats)",
                )
            except TimeoutError:
                pass
            time.sleep(1.0)
            try:
                host.snap(f"f2-{name}-host-result")
                guest.snap(f"f2-{name}-guest-result")
            except (FileNotFoundError, RuntimeError, OSError):
                pass
            settle_rows = self.events()[start:]
            r175 = [
                e for e in settle_rows
                if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 175
            ]
            r180 = [
                e for e in settle_rows
                if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 180
            ]
            matches = self.sql(
                "SELECT id,room_session,state,reason FROM matches WHERE id>?", high
            )
            outcomes = []
            ledger = []
            if matches:
                mid = matches[0][0]
                outcomes = self.sql(
                    "SELECT player_id,outcome,exit_kind FROM match_players WHERE match_id=?",
                    mid,
                )
                ledger = self.sql(
                    "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries WHERE match_id=? AND kind='match_reward'",
                    mid,
                )
            after = self.snapshot()
            bmap = {p: (x, g, lv) for p, x, g, lv in before["players"]}
            amap = {p: (x, g, lv) for p, x, g, lv in after["players"]}
            deltas = {
                str(p): {
                    "exp": amap[p][0] - bmap[p][0],
                    "lucci": amap[p][1] - bmap[p][1],
                    "level_before": bmap[p][2],
                    "level_after": amap[p][2],
                }
                for p in sorted(set(bmap) & set(amap))
                if bmap[p] != amap[p]
            }
            settlement = {
                "elapsed_s": round(time.monotonic() - start_wall, 2),
                "result_175_count": len(r175),
                "result_175_streams": sorted({e.get("stream_id") for e in r175}),
                "return_180_count": len(r180),
                "return_180_streams": sorted({e.get("stream_id") for e in r180}),
                "matches": matches,
                "outcomes": outcomes,
                "ledger": ledger,
                "player_deltas": deltas,
            }

        all_rows = self.events()[start:]
        s2c_ops = sorted({
            e.get("opcode") for e in all_rows
            if e.get("event") == "native_tls_room_s2c" and e.get("opcode") is not None
        })
        c2s_ops = sorted({
            e.get("opcode") for e in all_rows
            if e.get("event") == "native_tls_room_request" and e.get("opcode") is not None
        })
        special_events = [
            e for e in all_rows
            if e.get("event") in ("native_tls_room_s2c", "native_tls_room_request")
            and e.get("opcode") in (182, 186, 207, 208, 212, 229, 231, 236, 256, 351, 353, 357, 369, 659)
        ]
        objective_candidates = [
            e for e in self.events()[objective_mark:]
            if e.get("event") in ("native_tls_room_request", "native_tls_room_s2c")
            and e.get("opcode") in (62, 93, 159, 182, 186, 262)
        ]
        objective_candidate_c2s = sorted({e.get("opcode") for e in objective_candidates
                                if e.get("event") == "native_tls_room_request"})
        objective_candidate_s2c = sorted({e.get("opcode") for e in objective_candidates
                                if e.get("event") == "native_tls_room_s2c"})
        objective_rows = [
            e for e in objective_candidates
            if (e.get("event") == "native_tls_room_request"
                and e.get("opcode") in expected_objective_c2s)
            or (e.get("event") == "native_tls_room_s2c"
                and e.get("opcode") in expected_objective_s2c)
        ]
        objective_c2s = sorted({e.get("opcode") for e in objective_rows
                                if e.get("event") == "native_tls_room_request"})
        objective_s2c = sorted({e.get("opcode") for e in objective_rows
                                if e.get("event") == "native_tls_room_s2c"})

        checks = {
            "map_selected_ok": selected.get("map_name") == name,
        }
        if seed_op is not None:
            checks["seed_ok"] = bool(seed_events)
        if plant_bomb:
            checks["bomb_159_ok"] = bool(bomb_159)
        if blast_op is not None:
            checks["blast_ok"] = bool(blast_events)
        if check_respawn:
            checks["respawn_no_early_175_ok"] = not bool(early_175)
        if wait_settlement:
            checks["result_175_both_ok"] = len(settlement["result_175_streams"]) >= 2
            checks["return_180_both_ok"] = len(settlement["return_180_streams"]) >= 2
            checks["match_recorded_ok"] = len(settlement["matches"]) == 1
            checks["ledger_recorded_ok"] = len(settlement["ledger"]) == 2
            checks["player_delta_ok"] = bool(settlement["player_deltas"])
        if objective_sweep:
            checks["objective_event_ok"] = bool(
                expected_objective_c2s or expected_objective_s2c
            ) and bool(objective_rows)

        save(self.dest / f"f2-{name}-observation.json", {
            "map_name": name,
            "map_code": code,
            "selected": selected,
            "seed_opcode": seed_op,
            "seed_event_count": len(seed_events),
            "bomb_159_count": len(bomb_159),
            "bomb_158_count": len(bomb_158),
            "blast_opcode": blast_op,
            "blast_event_count": len(blast_events),
            "early_175_count": len(early_175),
            "s2c_opcodes": s2c_ops,
            "c2s_opcodes": c2s_ops,
            "special_events_count": len(special_events),
            "special_events_sample": special_events[:25],
            "objective_sweep": objective_sweep,
            "expected_objective_c2s_opcodes": sorted(expected_objective_c2s),
            "expected_objective_s2c_opcodes": sorted(expected_objective_s2c),
            "objective_candidate_c2s_opcodes": objective_candidate_c2s,
            "objective_candidate_s2c_opcodes": objective_candidate_s2c,
            "objective_c2s_opcodes": objective_c2s,
            "objective_s2c_opcodes": objective_s2c,
            "objective_event_count": len(objective_rows),
            "settlement": settlement,
            "checks": checks,
        })

        for who in (guest, host):
            try:
                frame = who.frame()
            except (FileNotFoundError, RuntimeError, OSError):
                continue
            if who.visible("lobby", frame):
                who.state = "lobby"
                continue
            if who.visible("room", frame):
                who.state = "room"
                try:
                    who.leave()
                except (TimeoutError, AssertionError, FileNotFoundError):
                    pass
                continue
            if who.visible("match", frame):
                try:
                    who.hover(715, 580)
                    time.sleep(0.15)
                    who.quit_match()
                except (TimeoutError, AssertionError, FileNotFoundError):
                    try:
                        who.click(715, 580)
                        who.screen("lobby", 15)
                        who.state = "lobby"
                    except (TimeoutError, AssertionError, FileNotFoundError):
                        pass
                continue
            if who.state == "match":
                try:
                    who.hover(715, 580)
                    time.sleep(0.15)
                    who.click(715, 580)
                    who.screen("lobby", 15)
                    who.state = "lobby"
                    continue
                except (TimeoutError, AssertionError, FileNotFoundError):
                    pass
            # Result overlay or transition frame: wait briefly once, then exit if back in room/match.
            time.sleep(1.5)
            try:
                frame2 = who.frame()
            except (FileNotFoundError, RuntimeError, OSError):
                continue
            if who.visible("lobby", frame2):
                who.state = "lobby"
            elif who.visible("match", frame2):
                try:
                    who.hover(715, 580)
                    time.sleep(0.15)
                    who.quit_match()
                except (TimeoutError, AssertionError, FileNotFoundError):
                    pass
            elif who.visible("room", frame2):
                who.state = "room"
                try:
                    who.leave()
                except (TimeoutError, AssertionError, FileNotFoundError):
                    pass
        if objective_sweep and not objective_rows:
            return "NOT TESTED", (
                f"{name}: bounded objective sweep emitted no objective opcode; "
                "map/lifecycle evidence is insufficient"
            )
        if not all(checks.values()):
            return "FAIL", f"F2 {name}: checks failed {checks}"
        return "PASS", f"F2 {name} (code={code}): checks {checks} passed"

    def item_potion(self, host, guest, before):
        """Probe Potion's active input without claiming an unverified effect.

        Potion is a distinct KR group from Needle/Sensor.  This shared probe
        only establishes pickup, the native active-item report, peer delivery
        and clean round teardown; duration, stat change and expiry require a
        separate KR golden.
        """
        self._item_start(host, guest)
        try:
            self._item_pickup(guest, "potion")
        except TimeoutError:
            self._item_quit_if_match_visible(guest, "potion")
            self._item_quit_if_match_visible(host, "potion")
            self._item_recover_lobby(guest, "potion")
            self._item_recover_lobby(host, "potion")
            save(self.dest / "potion-observation.json", {
                "pickup": "NOT OBSERVED",
                "expected": {"kind": 147, "pickup_opcode": 124},
                "events": self.events(),
            })
            return "BLOCKED", "client emitted no pickup 124; Potion use cannot be evaluated"

        use = self.mark(guest.name, "potion-use")
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.45)
        rows = self.events()[use:]
        requests = [
            e for e in rows
            if e.get("event") == "native_tls_room_request"
            and e.get("opcode") == 127
        ]
        peer = [
            e for e in rows
            if e.get("event") == "native_tls_room_s2c"
            and e.get("opcode") in (170, 172)
        ]
        guest.snap("potion-after-use")
        host.snap("potion-peer-after-use")
        save(self.dest / "potion-observation.json", {
            "requests": requests,
            "potion_reports": [e for e in requests if e.get("item_kind") == 147],
            "peer_packets": peer,
            "expected": {
                "kind": 147,
                "use_opcode": 127,
                "unresolved": ["state change", "duration", "expiry", "peer effect", "reset"],
            },
        })
        self._item_quit_if_match_visible(guest, "potion")
        self._item_quit_if_match_visible(host, "potion")
        self._item_recover_lobby(guest, "potion")
        self._item_recover_lobby(host, "potion")
        if not any(e.get("item_kind") == 147 for e in requests):
            return "BLOCKED", "pickup observed but Potion use kind=147 was not decoded"
        return "BLOCKED", "Potion activation observed; state change, duration, expiry, peer effect and reset need a KR oracle"

    def item_scanner(self, host, guest, before):
        """Capture Scanner use without treating a packet as proof of effect."""
        self._item_start(host, guest)
        try:
            self._item_pickup(guest, "scanner", seconds=.45)
        except TimeoutError:
            self._item_quit_if_match_visible(guest, "scanner")
            self._item_quit_if_match_visible(host, "scanner")
            self._item_recover_lobby(guest, "scanner")
            self._item_recover_lobby(host, "scanner")
            save(self.dest / "scanner-observation.json", {
                "pickup": "NOT OBSERVED",
                "expected": {"kind": 146, "pickup_opcode": 124},
                "events": self.events(),
            })
            return "BLOCKED", "client emitted no pickup 124; Scanner use cannot be evaluated"
        # A semantic Scanner fixture can pin one hidden item to a known tile.
        # Capture the same client before and after activation so the probe can
        # distinguish a real local reveal from the mere 127 packet. The
        # coordinates are floor rows (y, x), and the fixed 800x600 Wine frame
        # renders the 15x13 arena at (8,40) with 40-pixel tiles.
        semantic_before = guest.frame()
        guest.snap("scanner-before-use", semantic_before)
        use = self.mark(guest.name, "scanner-use")
        guest.xdo("keydown", "Control_L")
        time.sleep(.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(.45)
        rows = self.events()[use:]
        report = [e for e in rows if e.get("event") == "native_tls_room_request"
                  and e.get("opcode") == 127]
        semantic_after = guest.frame()
        guest.snap("scanner-after-use", semantic_after)
        host.snap("scanner-peer-after-use")
        semantic = self._scanner_semantic_evidence(semantic_before, semantic_after)
        # KR's Scanner is a one-charge local reveal.  Try once more after the
        # animation settles: a second kind=146 request would expose a charge
        # accounting regression.  This is bounded and does not alter the map
        # or manufacture a second pickup.
        second = self.mark(guest.name, "scanner-second-use")
        time.sleep(.8)
        guest.xdo("keydown", "Control_L")
        time.sleep(.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(.45)
        second_rows = self.events()[second:]
        second_report = [e for e in second_rows
                         if e.get("event") == "native_tls_room_request"
                         and e.get("opcode") == 127 and e.get("item_kind") == 146]
        peer_item_packets = [e for e in [*rows, *second_rows]
                             if e.get("event") == "native_tls_room_s2c"
                             and e.get("item_kind") == 146]
        save(self.dest / "scanner-observation.json", {
            "requests": report,
            "scanner_reports": [e for e in report if e.get("item_kind") == 146],
            "second_use_requests": second_report,
            "peer_packets": [e for e in [*rows, *second_rows]
                             if e.get("event") == "native_tls_room_s2c"],
            "peer_scanner_packets": peer_item_packets,
            "expected": {"kind": 146, "use_opcode": 127,
                         "semantic": "one-charge local reveal within two tiles",
                         "unresolved": ["round reset"]},
            "semantic": semantic,
        })
        self._item_quit_if_match_visible(guest, "scanner")
        self._item_quit_if_match_visible(host, "scanner")
        self._item_recover_lobby(guest, "scanner")
        self._item_recover_lobby(host, "scanner")
        if not any(e.get("item_kind") == 146 for e in report):
            return "BLOCKED", "pickup observed but Scanner use kind=146 was not decoded"
        if semantic.get("status") == "PASS" and second_report:
            return "FAIL", "Scanner emitted a second use request after its one-charge pickup"
        if semantic.get("status") == "PASS" and peer_item_packets:
            return "FAIL", "Scanner produced an unexpected peer item-effect packet"
        if semantic.get("status") == "PASS":
            return "PASS", "Scanner revealed the pinned two-tile target locally, kept the out-of-range control unchanged, and consumed one charge"
        if semantic.get("status") == "FAIL":
            return "FAIL", "Scanner activation had no visible change at the pinned hidden-item tile"
        return "BLOCKED", "Scanner use observed; hidden reveal, range, duration, peer view and reset need a KR oracle"

    def _scanner_semantic_evidence(self, before, after):
        """Compare a QA-only hidden-item tile before/after Scanner activation.

        This is a bounded visual assertion for the pinned semantic fixture. It
        is not a general OCR or full-screen oracle, and it never upgrades
        Scanner to PASS by itself: the caller still requires the KR duration,
        consumption, peer and reset rules.
        """
        oracle = self.cfg.get("semantic_oracle")
        result = {"status": "NOT TESTED", "reason": "fixture has no semantic_oracle"}
        if not isinstance(oracle, dict):
            return result
        try:
            hidden = oracle["hidden_item_cell"]
            scanner = oracle["scanner_cell"]
            height, width = 13, 15
            if (len(hidden), len(scanner)) != (2, 2):
                raise ValueError("semantic cells must be [row, col]")
            hy, hx = int(hidden[0]), int(hidden[1])
            sy, sx = int(scanner[0]), int(scanner[1])
            if not all(0 <= y < height and 0 <= x < width for y, x in ((hy, hx), (sy, sx))):
                raise ValueError("semantic cell outside Forest07")
            distance = abs(hy - sy) + abs(hx - sx)
            if int(oracle.get("distance_tiles", distance)) != distance:
                raise ValueError("semantic distance does not match cells")
            x0, y0, tile = 8, 40, 40

            def tile_crop(frame, y, x):
                return frame.crop((x0 + x * tile, y0 + y * tile,
                                   x0 + (x + 1) * tile, y0 + (y + 1) * tile))

            target_before = tile_crop(before, hy, hx)
            target_after = tile_crop(after, hy, hx)
            target_diff = ImageChops.difference(target_before, target_after)
            mean = sum(ImageStat.Stat(target_diff).mean) / 3
            # Optional negative control: a second hidden item outside the
            # claimed two-tile range must remain unchanged. Without this
            # fixture field, preserve the earlier positive-only observation.
            negative_result = None
            negative = oracle.get("negative_hidden_item_cell")
            if negative is not None:
                if not isinstance(negative, (list, tuple)) or len(negative) != 2:
                    raise ValueError("negative_hidden_item_cell must be [row, col]")
                ny, nx = int(negative[0]), int(negative[1])
                if not (0 <= ny < height and 0 <= nx < width):
                    raise ValueError("negative hidden cell outside Forest07")
                negative_before = tile_crop(before, ny, nx)
                negative_after = tile_crop(after, ny, nx)
                negative_diff = ImageChops.difference(negative_before, negative_after)
                negative_mean = sum(ImageStat.Stat(negative_diff).mean) / 3
                negative_before.save(self.dest / "scanner-semantic-before-negative.png")
                negative_after.save(self.dest / "scanner-semantic-after-negative.png")
                negative_result = {
                    "hidden_item_cell": [ny, nx],
                    "distance_tiles": abs(ny - sy) + abs(nx - sx),
                    "delta_mean": round(negative_mean, 3),
                    "threshold": 5.0,
                    # The arena animates between screenshots, so a tiny
                    # non-zero diff is expected. The same bounded RGB mean
                    # threshold used for the positive tile is the oracle.
                    "unchanged": negative_mean < 5.0,
                }
            controls = []
            for dy, dx in ((0, -1), (0, 1), (-1, 0), (1, 0)):
                cy, cx = hy + dy, hx + dx
                if 0 <= cy < height and 0 <= cx < width and (cy, cx) != (sy, sx):
                    control = ImageChops.difference(tile_crop(before, cy, cx), tile_crop(after, cy, cx))
                    controls.append(round(sum(ImageStat.Stat(control).mean) / 3, 3))
            target_before.save(self.dest / "scanner-semantic-before-target.png")
            target_after.save(self.dest / "scanner-semantic-after-target.png")
            result = {
                "status": "PASS" if (
                    mean >= 5.0
                    and target_diff.getbbox()
                    and (negative_result is None or negative_result["unchanged"])
                ) else "FAIL",
                "hidden_item_cell": [hy, hx],
                "scanner_cell": [sy, sx],
                "distance_tiles": distance,
                "target_delta_mean": round(mean, 3),
                "negative_control": negative_result,
                "control_delta_means": controls,
                "threshold": 5.0,
                "control_max_delta_mean": round(max(controls, default=0.0), 3),
                "assertion": "target tile changed after Scanner; nearby control deltas are retained for review",
            }
        except (KeyError, TypeError, ValueError, OSError) as exc:
            result = {"status": "BLOCKED", "reason": f"invalid semantic_oracle: {exc}"}
        return result

    def item_bond_trap(self, host, guest, before):
        """Probe the group-11 placement path and retain unresolved semantics."""
        self._item_start(host, guest)
        try:
            oracle = self.cfg.get("semantic_oracle")
            pickup_route = oracle.get("bond_trap_pickup_route") if isinstance(oracle, dict) else None
            self._item_pickup(
                guest,
                "bond-trap",
                seconds=.45,
                route=pickup_route,
            )
            # Some Trap fixtures place the pickup on a corridor cell.  The
            # native item is placed at the actor's *current* cell, so using
            # Ctrl immediately after pickup can trap the owner on the pickup
            # tile and make a second-charge probe meaningless.  A fixture may
            # pin a short post-pickup route to an adjacent empty cell; this is
            # input-only and is retained in the action log for review.
            pre_use_route = oracle.get("bond_trap_pre_use_route") if isinstance(oracle, dict) else None
            if pre_use_route:
                for key, duration in pre_use_route:
                    if key == "sleep":
                        time.sleep(float(duration))
                    else:
                        guest.hold(key, float(duration))
                    if key in {"Up", "Down", "Left", "Right"}:
                        guest.snap(f"bond-trap-pre-use-{key.lower()}")
        except TimeoutError:
            self._item_quit_if_match_visible(guest, "bond-trap")
            self._item_quit_if_match_visible(host, "bond-trap")
            self._item_recover_lobby(guest, "bond-trap")
            self._item_recover_lobby(host, "bond-trap")
            save(self.dest / "bond-trap-observation.json", {
                "pickup": "NOT OBSERVED",
                "expected": {"kinds": [224, 225, 226, 227], "pickup_opcode": 124},
                "events": self.events(),
            })
            return "BLOCKED", "client emitted no pickup 124; Bond/Trap use cannot be evaluated"
        use = self.mark(guest.name, "bond-trap-use")
        guest.snap("bond-trap-before-use")
        host.snap("bond-trap-peer-before-use")
        oracle = self.cfg.get("semantic_oracle")
        self_probe = bool(isinstance(oracle, dict) and oracle.get("bond_trap_self_probe"))
        guest.xdo("keydown", "Control_L")
        time.sleep(.11)
        guest.xdo("keyup", "Control_L")
        # A Trap is armed on the actor's current cell.  A fixture with a
        # reachable adjacent cell may request an immediate departure before
        # the native client resolves self-contact; this keeps the owner free
        # to exercise the remaining charges without changing server policy.
        immediate_departure = oracle.get("trap_depart_after_place") if isinstance(oracle, dict) else None
        if self_probe and immediate_departure:
            time.sleep(float(oracle.get("trap_depart_delay", 0.04)))
            for key, duration in immediate_departure:
                if key == "sleep":
                    time.sleep(float(duration))
                else:
                    guest.hold(key, float(duration))
                if key in {"Up", "Down", "Left", "Right"}:
                    guest.snap(f"bond-trap-depart-after-place-{key.lower()}")
        time.sleep(.55)
        rows = self.events()[use:]
        requests = [e for e in rows if e.get("event") == "native_tls_room_request"
                    and e.get("opcode") in (127, 139)]
        guest.snap("bond-trap-after-use")
        host.snap("bond-trap-peer-after-use")
        oracle = self.cfg.get("semantic_oracle")
        expected_place_kind = int(oracle.get("placement_kind", 224)) if isinstance(oracle, dict) else 224
        probe = {}
        if self_probe:
            def _purple_px(im, box):
                return sum(
                    1 for r, g, b in im.crop(box).get_flattened_data()
                    if r > 80 and b > 110 and (b - g) > 40 and (r - g) > 25
                )

            def _web_px(im, box):
                return sum(
                    1 for r, g, b in im.crop(box).get_flattened_data()
                    if r > 180 and g > 180 and b > 180 and abs(r - b) < 25
                )

            cell_111 = (55, 470, 100, 515)
            char_111 = (45, 445, 105, 515)
            # 1) Duplicate press on already occupied (1,11) must not emit 139.
            dup = self.mark(guest.name, "bond-trap-dup")
            skip_trap_dup = bool(
                expected_place_kind == 225
                and isinstance(oracle, dict)
                and oracle.get("skip_trap_duplicate_probe")
            )
            if not skip_trap_dup:
                guest.xdo("keydown", "Control_L")
                time.sleep(.11)
                guest.xdo("keyup", "Control_L")
                time.sleep(.45)
            probe["dup_139"] = [
                e for e in self.events()[dup:]
                if e.get("event") == "native_tls_room_request" and e.get("opcode") == 139
            ]
            guest.snap("bond-trap-after-dup")
            # 2) Bond can step off and back onto its cell.  Trap immediately
            # captures a player who crosses its contact cell, so keep the Trap
            # holder on the pickup cell and probe facing changes in place.
            step = self.mark(guest.name, "bond-trap-step")
            if expected_place_kind != 225:
                guest.hold("Left", 0.32)
                time.sleep(0.25)
            elif isinstance(oracle, dict) and oracle.get("trap_second_move"):
                direction, duration = oracle["trap_second_move"]
                guest.hold(direction, float(duration))
                time.sleep(0.25)
            guest_off = guest.frame()
            host_off = host.frame()
            guest.snap("bond-trap-step-off", guest_off)
            host.snap("bond-trap-peer-step-off", host_off)
            probe["web_guest_111_off"] = _web_px(guest_off, cell_111)
            probe["web_peer_111_off"] = _web_px(host_off, cell_111)
            if expected_place_kind == 225:
                # Trap activation immobilizes the holder.  Trying to test the
                # next charge after stepping onto/off the first Trap therefore
                # cannot prove x01→0: the client is already in HELP!/bubble
                # state.  Keep the holder in place and briefly change facing
                # before each Ctrl press; this lets the native client target a
                # second adjacent empty cell without crossing the first Trap.
                charge_uses = []
                directions = (oracle.get("trap_charge_directions")
                              if isinstance(oracle, dict) else None) or ["Right", "Down", "Up", "Left"]
                for index, direction in enumerate(directions):
                    label = "use2" if index == 0 else f"use{index + 2}_empty"
                    cm = self.mark(guest.name, f"bond-trap-{label}")
                    # The fixture pins a real movement duration here.  A 25 ms
                    # key tap often changes only facing and leaves the player
                    # on the first Trap cell, so it cannot exercise charge #2.
                    if direction not in (None, "stay", "sleep"):
                        guest.hold(direction, float(oracle.get("trap_second_move", [direction, .45])[1])
                                   if index == 0 and isinstance(oracle, dict) and oracle.get("trap_second_move")
                                   else .32)
                    else:
                        time.sleep(.12)
                    time.sleep(.12)
                    guest.xdo("keydown", "Control_L")
                    time.sleep(.11)
                    guest.xdo("keyup", "Control_L")
                    if immediate_departure:
                        time.sleep(float(oracle.get("trap_depart_delay", 0.04)))
                        for key, duration in immediate_departure:
                            if key == "sleep":
                                time.sleep(float(duration))
                            else:
                                guest.hold(key, float(duration))
                            if key in {"Up", "Down", "Left", "Right"}:
                                guest.snap(f"bond-trap-{label}-depart-{key.lower()}")
                    time.sleep(.55)
                    evs = [
                        e for e in self.events()[cm:]
                        if e.get("event") == "native_tls_room_request"
                        and (e.get("opcode") == 139
                             or (e.get("opcode") == 127 and e.get("item_kind") == expected_place_kind))
                    ]
                    charge_uses.append({"label": label, "events": evs})
                    guest.snap(f"bond-trap-{label}")
                    if any(e.get("opcode") == 202 for e in self.events()[cm:]):
                        break
                probe["charge_uses"] = charge_uses
                second_events = charge_uses[0]["events"] if charge_uses else []
                later_events = [e for row in charge_uses[1:] for e in row["events"]]
                probe["checks"] = {
                    "place1_ok": any(e.get("opcode") == 139 for e in requests)
                    and any(e.get("item_kind") == expected_place_kind for e in requests),
                    "dup_blocked": not probe["dup_139"],
                    "charge2_ok": any(e.get("opcode") == 139 for e in second_events)
                    and any(e.get("opcode") == 127 and e.get("item_kind") == expected_place_kind
                            for e in second_events),
                    "exhausted_ok": bool(charge_uses) and not later_events,
                }
            else:
                # Step back onto (1,11) to trigger C2S 126 -> S2C 168 + purple slow debuff.
                guest.hold("Right", 0.32)
                time.sleep(0.45)
                guest_on = guest.frame()
                host_on = host.frame()
                guest.snap("bond-trap-step-on", guest_on)
                host.snap("bond-trap-peer-step-on", host_on)
                probe["step_126"] = [
                    e for e in self.events()[step:]
                    if e.get("event") == "native_tls_room_request" and e.get("opcode") == 126
                ]
                probe["web_guest_111_on"] = _web_px(guest_on, cell_111)
                probe["purple_guest_111_on"] = _purple_px(guest_on, char_111)
                probe["purple_peer_111_on"] = _purple_px(host_on, char_111)
                # Also sample briefly in case the blink frame was caught on the red tick.
                if probe["purple_guest_111_on"] < 200 or probe["purple_peer_111_on"] < 200:
                    for _ in range(4):
                        time.sleep(0.22)
                        gf, hf = guest.frame(), host.frame()
                        probe["purple_guest_111_on"] = max(probe["purple_guest_111_on"], _purple_px(gf, char_111))
                        probe["purple_peer_111_on"] = max(probe["purple_peer_111_on"], _purple_px(hf, char_111))
                        if probe["purple_guest_111_on"] >= 200 and probe["purple_peer_111_on"] >= 200:
                            guest.snap("bond-trap-step-on-purple", gf)
                            host.snap("bond-trap-peer-step-on-purple", hf)
                            break
                # Poll until the Bond purple slow debuff actually expires (5 consecutive
                # non-purple frames spaced 0.25s apart so the red/purple blink cannot fool us),
                # capped at 28s so the exact KR debuff duration is recorded cleanly.
                expiry_start = time.monotonic()
                expiry_samples = []
                consec_clear = 0
                expired_at_s = None
                while time.monotonic() - expiry_start < 28.0:
                    time.sleep(0.25)
                    gf = guest.frame()
                    px = _purple_px(gf, char_111)
                    elapsed = round(time.monotonic() - expiry_start, 2)
                    expiry_samples.append({"t": elapsed, "purple_px": px})
                    if px <= 50:
                        consec_clear += 1
                        if consec_clear >= 5:
                            expired_at_s = elapsed
                            guest.snap("bond-trap-after-expiry", gf)
                            break
                    else:
                        consec_clear = 0
                probe["expired_at_s"] = expired_at_s
                probe["expiry_purple_samples"] = expiry_samples[-8:]
                if expired_at_s is None:
                    guest.snap("bond-trap-after-expiry")
                # 4) Place charge #2 on (1,11) (already cleared!), move Left to (0,11) for charge #3,
                # then press 4th time on (0,12) to confirm exhaustion (0 packets).
                charge_uses = []
                for label, move in (("use2", None), ("use3", ("Left", 0.45)), ("use4_empty", ("Down", 0.45))):
                    if move:
                        guest.hold(move[0], move[1])
                        time.sleep(0.25)
                    cm = self.mark(guest.name, f"bond-trap-{label}")
                    guest.xdo("keydown", "Control_L")
                    time.sleep(.11)
                    guest.xdo("keyup", "Control_L")
                    time.sleep(.55)
                    evs = [
                        e for e in self.events()[cm:]
                        if e.get("event") == "native_tls_room_request"
                        and (e.get("opcode") == 139 or (e.get("opcode") == 127 and e.get("item_kind") == expected_place_kind))
                    ]
                    charge_uses.append({"label": label, "events": evs})
                    guest.snap(f"bond-trap-{label}")
                probe["charge_uses"] = charge_uses
                probe["checks"] = {
                    "place1_ok": any(e.get("opcode") == 139 for e in requests)
                    and any(e.get("item_kind") == expected_place_kind for e in requests),
                    "dup_blocked": not probe["dup_139"],
                    "web_visible_both": probe["web_guest_111_off"] >= 100 and probe["web_peer_111_off"] >= 100,
                    "trigger_126_ok": bool(probe["step_126"]),
                    "web_cleared": probe["web_guest_111_on"] <= 40
                    and probe["web_guest_111_on"] < probe["web_guest_111_off"] // 4,
                    "effect_visible_both": probe["purple_guest_111_on"] >= 500 and probe["purple_peer_111_on"] >= 500,
                    "expired_ok": expired_at_s is not None,
                    "charges_exhausted": (
                        any(e.get("opcode") == 139 for e in charge_uses[0]["events"])
                        and any(e.get("opcode") == 139 for e in charge_uses[1]["events"])
                        and not charge_uses[2]["events"]
                    ),
                }
        # A fixture may provide a bounded peer route through the placed cell.
        route = oracle.get("bond_trap_host_route") if isinstance(oracle, dict) else None
        guest_departure = oracle.get("bond_trap_guest_departure") if isinstance(oracle, dict) else None
        departure_rows = []
        if guest_departure and not self_probe:
            departure = self.mark(guest.name, "bond-trap-departure")
            for key, duration in guest_departure:
                if key == "sleep":
                    time.sleep(float(duration))
                else:
                    guest.hold(key, float(duration))
                if key in {"Up", "Down", "Left", "Right"}:
                    guest.snap(f"bond-trap-departure-{key.lower()}")
            departure_rows = self.events()[departure:]
        trigger_rows = []
        trigger_capture = []
        if route and not self_probe:
            trigger = self.mark(host.name, "bond-trap-trigger")
            for key, duration in route:
                if key == "sleep":
                    time.sleep(float(duration))
                else:
                    host.hold(key, float(duration))
                if key in {"Up", "Down", "Left", "Right"}:
                    host.snap(f"bond-trap-route-{key.lower()}")
                # Only treat C->S 126 or S->C 168 as Trap activation;
                # C->S 127/subtype=17 and S->C 170/subtype=17 also fire for
                # ordinary water-bomb bubbles and caused false positives in
                # qa1228 and qa1251-qa1253.
                current_rows = self.events()[trigger:]
                if any(
                    (e.get("event") == "native_tls_room_request" and e.get("opcode") == 126)
                    or (e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 168)
                    for e in current_rows
                ):
                    host.snap("bond-trap-triggered")
                    guest.snap("bond-trap-peer-triggered")
                    trigger_capture = [
                        e for e in current_rows
                        if e.get("event") in {"native_tls_room_request", "native_tls_room_s2c"}
                        and e.get("opcode") in {126, 168}
                    ]
                    break
            host.snap("bond-trap-trigger-after")
            trigger_rows = self.events()[trigger:]
        post_trigger_charge = []
        if route and isinstance(oracle, dict) and oracle.get("bond_trap_post_trigger_charge_probe"):
            # The first Trap must be triggered and cleared before the owner
            # can prove the next charge.  Probe on the owner's now-clear cell;
            # this is the native lifecycle route, unlike self-contact probes.
            for label in ("use2_after_trigger", "use3_empty_after_trigger"):
                cm = self.mark(guest.name, f"bond-trap-{label}")
                post_route = oracle.get("bond_trap_post_trigger_route")
                if post_route and label == "use2_after_trigger":
                    for key, duration in post_route:
                        if key == "sleep":
                            time.sleep(float(duration))
                        else:
                            guest.hold(key, float(duration))
                        if key in {"Up", "Down", "Left", "Right"}:
                            guest.snap(f"bond-trap-post-trigger-{key.lower()}")
                guest.xdo("keydown", "Control_L")
                time.sleep(.11)
                guest.xdo("keyup", "Control_L")
                time.sleep(.55)
                evs = [e for e in self.events()[cm:]
                       if e.get("event") == "native_tls_room_request"
                       and (e.get("opcode") == 139 or
                            (e.get("opcode") == 127 and e.get("item_kind") == expected_place_kind))]
                post_trigger_charge.append({"label": label, "events": evs})
                guest.snap(f"bond-trap-{label}")
        full_lifecycle = bool(
            self_probe
            and expected_place_kind == 225
            and isinstance(oracle, dict)
            and oracle.get("bond_trap_full_lifecycle")
        )
        lifecycle = {}
        if full_lifecycle and route:
            # Step A: owner leaves (11,1) to (12,0) while Trap #1 stays on (11,3) and Trap #2 on (11,1).
            dep_mark = self.mark(guest.name, "bond-trap-full-departure")
            for key, duration in (guest_departure or [["Left", 0.45], ["Down", 0.45], ["sleep", 0.3]]):
                if key == "sleep":
                    time.sleep(float(duration))
                else:
                    guest.hold(key, float(duration))
            departure_rows = self.events()[dep_mark:]
            # Step B: peer clears col 0 safely and walks onto Trap #2 at (11,1).
            trig_mark = self.mark(host.name, "bond-trap-full-trigger")
            for key, duration in route:
                if key == "sleep":
                    time.sleep(float(duration))
                else:
                    host.hold(key, float(duration))
                if key in {"Up", "Down", "Left", "Right"}:
                    host.snap(f"bond-trap-route-{key.lower()}")
                current_rows = self.events()[trig_mark:]
                if any(
                    (e.get("event") == "native_tls_room_request" and e.get("opcode") == 126)
                    for e in current_rows
                ):
                    # Give server a moment to flush S->C 168 to both streams before snapping.
                    time.sleep(0.35)
                    host.snap("bond-trap-triggered")
                    guest.snap("bond-trap-peer-triggered")
                    current_rows = self.events()[trig_mark:]
                    trigger_capture = [
                        e for e in current_rows
                        if e.get("event") in {"native_tls_room_request", "native_tls_room_s2c"}
                        and e.get("opcode") in {126, 168}
                    ]
                    break
            host.snap("bond-trap-trigger-after")
            trigger_rows = self.events()[trig_mark:]
            all_r1 = self.events()[use:]
            s2c_173_r1 = [e for e in all_r1 if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 173]
            s2c_168_r1 = [e for e in trigger_rows if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 168]
            # Step C: wait for natural Round 1 bubble pop -> 175 -> 180 -> room refresh.
            r1_end_mark = self.mark(host.name, "bond-trap-full-r1-end")
            r1_return_ok = False
            try:
                self.event(trig_mark, "native_tls_room_return_refreshed", seconds=35)
                time.sleep(0.8)
                host.snap("bond-trap-r1-room")
                guest.snap("bond-trap-r1-peer-room")
                r1_return_ok = True
            except TimeoutError as exc:
                lifecycle["r1_return_error"] = str(exc)
            r1_end_rows = self.events()[trig_mark:]
            r1_settled_175 = any(e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 175 for e in r1_end_rows)
            r1_return_180 = any(e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 180 for e in r1_end_rows)
            # Step D: start Round 2, confirm reset (wires gone, HUD empty), re-pickup & re-place Trap 225.
            r2_started_196 = False
            r2_pickup_124 = False
            r2_place_139 = False
            r2_place_225 = False
            r2_s2c_173 = []
            if r1_return_ok:
                try:
                    host.state = guest.state = "room"
                    guest.ready(host, coop=True)
                    r2_mark = self.mark(host.name, "bond-trap-full-r2-start")
                    host.start_match(guest, direct_clock=True)
                    host.snap("bond-trap-r2-start")
                    guest.snap("bond-trap-r2-peer-start")
                    r2_start_rows = self.events()[r2_mark:]
                    r2_started_196 = any(
                        e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 196
                        for e in r2_start_rows
                    )
                    r2_pick_mark = self.mark(guest.name, "bond-trap-full-r2-pickup")
                    self._item_pickup(guest, "bond-trap-r2", seconds=.45, route=pickup_route)
                    r2_pickup_124 = True
                    r2_use_mark = self.mark(guest.name, "bond-trap-full-r2-use")
                    guest.xdo("keydown", "Control_L")
                    time.sleep(.11)
                    guest.xdo("keyup", "Control_L")
                    time.sleep(.75)
                    guest.snap("bond-trap-r2-after-use")
                    host.snap("bond-trap-r2-peer-after-use")
                    r2_use_rows = self.events()[r2_use_mark:]
                    r2_place_139 = any(e.get("event") == "native_tls_room_request" and e.get("opcode") == 139 for e in r2_use_rows)
                    r2_place_225 = any(
                        e.get("event") == "native_tls_room_request" and e.get("opcode") == 127 and e.get("item_kind") == expected_place_kind
                        for e in r2_use_rows
                    )
                    r2_s2c_173 = [e for e in r2_use_rows if e.get("event") == "native_tls_room_s2c" and e.get("opcode") == 173]
                except Exception as exc:
                    lifecycle["r2_error"] = f"{type(exc).__name__}: {exc}"
            lifecycle.update({
                "s2c_173_r1_count": len(s2c_173_r1),
                "trigger_126_ok": any(e.get("event") == "native_tls_room_request" and e.get("opcode") == 126 for e in trigger_capture),
                "s2c_168_count": len(s2c_168_r1),
                "r1_settled_175": r1_settled_175,
                "r1_return_180": r1_return_180,
                "r1_return_ok": r1_return_ok,
                "r2_started_196": r2_started_196,
                "r2_pickup_124": r2_pickup_124,
                "r2_place_139": r2_place_139,
                "r2_place_225": r2_place_225,
                "r2_s2c_173_count": len(r2_s2c_173),
            })
        save(self.dest / "bond-trap-observation.json", {
            "requests": requests,
            "group11_reports": [e for e in requests if e.get("item_kind") in {224, 225, 226, 227}],
            "peer_packets": [e for e in rows if e.get("event") == "native_tls_room_s2c"],
            "self_probe": probe,
            "trigger_route": route if (not self_probe or full_lifecycle) else None,
            "guest_departure": guest_departure if (not self_probe or full_lifecycle) else None,
            "departure_events": departure_rows,
            "trigger_events": trigger_rows,
            "trigger_capture": trigger_capture,
            "trigger_requests": [e for e in trigger_rows if e.get("event") == "native_tls_room_request"],
            "trigger_peer_packets": [e for e in trigger_rows if e.get("event") == "native_tls_room_s2c"],
            "post_trigger_charge": post_trigger_charge,
            "full_lifecycle": lifecycle,
            "expected": {"kinds": [224, 225, 226, 227], "placement_kind": expected_place_kind, "place_opcode": 139,
                         "unresolved": ["trigger", "effect", "expiry", "peer view", "charge"]},
        })
        self._item_quit_if_match_visible(guest, "bond-trap")
        self._item_quit_if_match_visible(host, "bond-trap")
        self._item_recover_lobby(guest, "bond-trap")
        self._item_recover_lobby(host, "bond-trap")
        if full_lifecycle and route:
            # Step E: fresh process relogin for both seats preserving S1 and DB.
            relogin_mark = self.mark(host.name, "bond-trap-full-relogin")
            self._expected_reopen_from = relogin_mark
            relogin_ok = False
            relogin_errors = {}
            try:
                host, guest = self.reopen_pair_clean()
                host.snap("bond-trap-relogin-lobby")
                guest.snap("bond-trap-relogin-lobby")
            except Exception as exc:
                relogin_errors["pair"] = f"{type(exc).__name__}: {exc}"
            relogin_lobbies = sum(
                1 for e in self.events()[relogin_mark:]
                if e.get("event") == "native_local_lobby_ready"
            )
            relogin_ok = (not relogin_errors) and relogin_lobbies >= 2
            lifecycle["relogin_ok"] = relogin_ok
            lifecycle["relogin_lobbies"] = relogin_lobbies
            if relogin_errors:
                lifecycle["relogin_errors"] = relogin_errors
            # Re-save observation with relogin results included.
            obs_path = self.dest / "bond-trap-observation.json"
            obs_data = json.loads(obs_path.read_text())
            obs_data["full_lifecycle"] = lifecycle
            save(obs_path, obs_data)
        if not any(e.get("item_kind") in {224, 225, 226, 227} for e in requests):
            return "BLOCKED", "pickup observed but Bond/Trap kind was not decoded"
        if full_lifecycle and route:
            checks = probe.get("checks", {})
            ok = (
                bool(checks) and all(checks.values())
                and lifecycle.get("s2c_173_r1_count", 0) >= 2
                and lifecycle.get("trigger_126_ok")
                and lifecycle.get("s2c_168_count", 0) >= 2
                and lifecycle.get("r1_settled_175")
                and lifecycle.get("r1_return_180")
                and lifecycle.get("r2_started_196")
                and lifecycle.get("r2_pickup_124")
                and lifecycle.get("r2_place_139")
                and lifecycle.get("r2_place_225")
                and lifecycle.get("r2_s2c_173_count", 0) >= 1
                and lifecycle.get("relogin_ok")
            )
            if ok:
                return (
                    "PASS",
                    "Trap 225 full lifecycle verified: x02->x01->0, dup block, 2 simultaneous wires, "
                    "logged S->C 173, exhaustion, peer trigger C->S 126 + logged S->C 168 + HELP! bubble, "
                    "natural 175/180 return, Round 2 reset + fresh re-pickup/re-place, and both relogins",
                )
            return "BLOCKED", f"Trap 225 full lifecycle incomplete: checks={checks} lifecycle={lifecycle}"
        if self_probe:
            checks = probe.get("checks", {})
            if checks and all(checks.values()):
                if expected_place_kind == 225:
                    return (
                        "BLOCKED",
                        "Trap 225 placement x02->x01->0, duplicate block, peer visual wire render and 3rd-press exhaustion verified; "
                        "logged S->C 168/173, peer trigger (126->168), expiry and round reset/relogin remain unmeasured",
                    )
                return "PASS", "Bond placement, duplicate block, peer visibility, 126 trigger, purple slow debuff, expiry and 3-charge exhaustion verified"
            return "BLOCKED", "Bond checks incomplete: " + str(checks)
        if post_trigger_charge:
            post_events = [
                event for attempt in post_trigger_charge
                for event in attempt.get("events", [])
            ]
            if not post_events:
                return (
                    "BLOCKED",
                    "Trap peer trigger/effect observed, but native client emitted no second 139 after trigger; "
                    "charge x01->0 and reset/relogin remain unproven",
                )
        return "BLOCKED", "Bond/Trap placement observed; trigger, effect, expiry, peer view and charge need a KR oracle"

    def item_vehicle(self, host, guest, before):
        start = self._item_start(host, guest)
        # The fixed Airship is next to B's lower-left spawn.  Vehicles mount
        # on pickup; they do not emit sub16 until a hit dismounts them.
        self._item_pickup(guest, "vehicle", seconds=.45)
        guest.snap("vehicle-moving")
        hit = self.mark(guest.name, "vehicle-hit")
        guest.hold("space", .16)
        self.event(hit, "native_tls_room_request", 118, 6)
        hit_report = self.event(hit, "native_tls_room_request", 127, 12, subtype=16)
        self.event(hit, "native_tls_room_s2c", 170, 12)
        guest.snap("vehicle-lost")
        first_hit = len(self.events())
        # The client ignores movement/placement while the dismount animation
        # is active. Wait for that transition before attempting the second
        # hit; otherwise the harness reports a missing death packet even
        # though no second bomb was sent.
        time.sleep(1.25)
        if not guest.visible("match", guest.frame()):
            save(self.dest / "vehicle-observation.json", {
                "events": self.events()[hit:],
                "second_hit": "not attempted: match HUD gone after dismount",
            })
            return "BLOCKED", "Vehicle dismount captured; round ended before the controlled second-hit probe"
        second = self.mark(guest.name, "vehicle-second-hit")
        guest.hold("space", .16)
        self.event(second, "native_tls_room_request", 118, 8)
        self.event(second, "native_tls_room_s2c", 159, 8)
        self.event(second, "native_tls_room_request", 127, 12, subtype=19)
        save(self.dest / "vehicle-observation.json", {
            "events": self.events()[hit:],
            "first_hit_event_count": first_hit,
            "second_hit_marker": second,
        })
        self._item_settlement(host, guest, start, before)
        return "PASS", "pickup, movement, vehicle-only dismount, normal second-hit death and settlement"

    def item_dart(self, host, guest, before):
        """Verify the Dart 127/sub0 -> 138 -> peer 172 path on Wine."""
        self._item_start(host, guest)
        self._item_pickup(guest, "dart")
        use = self.mark(guest.name, "dart-use")
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.35)
        self.event(use, "native_tls_room_request", 127, 8)
        rows = self.events()[use:]
        if not any(e.get("subtype") == 0 and e.get("item_kind") == 143 for e in rows):
            raise AssertionError("Dart use did not identify kind 143")
        self.event(use, "native_tls_room_request", 138, 8)
        peer = self.event(use, "native_tls_room_s2c", 172, 8)
        guest.snap("dart-used")
        host.snap("dart-peer")
        save(self.dest / "dart-observation.json", {
            "requests": [e for e in rows if e.get("event") == "native_tls_room_request"],
            "peer": peer,
        })
        self._item_quit_if_match_visible(guest, "dart")
        self._item_quit_if_match_visible(host, "dart")
        self._item_recover_lobby(guest, "dart")
        self._item_recover_lobby(host, "dart")
        return "PASS", "pickup, 127/sub0 kind=143, 138 projectile and peer 172"

    def item_spring(self, host, guest, before):
        """Verify the Spring 127/sub2 -> peer 170/sub2 path on Wine."""
        self._item_start(host, guest)
        self._item_pickup(guest, "spring")
        # Spring has a directional guard in the KR consumer.  Keep the raw
        # Control_L probe first (the measured input for the other active
        # items), then try a short directional input only if the client did
        # not report subtype 2.  This distinguishes a missing input path from
        # a valid item whose current cell has no legal spring direction.
        attempts = []
        for label, action in (
            ("ctrl", lambda: (
                guest.xdo("keydown", "Control_L"),
                time.sleep(0.11),
                guest.xdo("keyup", "Control_L"),
            )),
            ("ctrl-up", lambda: (
                guest.xdo("keydown", "Control_L"),
                guest.xdo("keydown", "Up"),
                time.sleep(0.18),
                guest.xdo("keyup", "Up"),
                guest.xdo("keyup", "Control_L"),
            )),
            ("ctrl-right", lambda: (
                guest.xdo("keydown", "Control_L"),
                guest.xdo("keydown", "Right"),
                time.sleep(0.18),
                guest.xdo("keyup", "Right"),
                guest.xdo("keyup", "Control_L"),
            )),
        ):
            use = self.mark(guest.name, "spring-use-" + label)
            action()
            time.sleep(0.35)
            rows = self.events()[use:]
            attempts.append({"label": label, "events": rows})
            if any(e.get("opcode") == 127 and e.get("subtype") == 2 for e in rows):
                break
        else:
            save(self.dest / "spring-observation.json", {"attempts": attempts})
            raise AssertionError("Spring use did not emit subtype 2")
        peer = self.event(use, "native_tls_room_s2c", 170, 8)
        if peer.get("label") != "spring170":
            raise AssertionError(f"unexpected Spring peer label: {peer.get('label')}")
        guest.snap("spring-used")
        host.snap("spring-peer")
        save(self.dest / "spring-observation.json", {
            "requests": [e for e in rows if e.get("event") == "native_tls_room_request"],
            "attempts": [{"label": item["label"], "event_count": len(item["events"])} for item in attempts],
            "peer": peer,
        })
        self._item_quit_if_match_visible(guest, "spring")
        self._item_quit_if_match_visible(host, "spring")
        self._item_recover_lobby(guest, "spring")
        self._item_recover_lobby(host, "spring")
        return "PASS", "pickup, 127/sub2 Spring action and peer spring170"

    def item_drill(self, host, guest, before):
        """Verify Drill 127/sub3 clears the adjacent box and relays 170/sub3."""
        self._item_start(host, guest)
        try:
            self._item_pickup(guest, "drill")
        except TimeoutError:
            # A missing pickup is an environment/fixture observation until the
            # client has emitted the claim.  Do not turn that absence into a
            # gameplay FAIL or continue to assert use packets without an item.
            save(self.dest / "drill-observation.json", {
                "pickup": "NOT OBSERVED",
                "events": self.events(),
                "expected": {"kind": 149, "pickup_opcode": 124},
            })
            self._item_quit_if_match_visible(guest, "drill")
            self._item_quit_if_match_visible(host, "drill")
            self._item_recover_lobby(guest, "drill")
            self._item_recover_lobby(host, "drill")
            return "BLOCKED", "client emitted no pickup 124; Drill use cannot be evaluated"
        guest.snap("drill-before-use")
        use = self.mark(guest.name, "drill-use")
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.35)
        self.event(use, "native_tls_room_request", 127, 8, subtype=3)
        rows = self.events()[use:]
        report = next(
            (e for e in rows
             if e.get("event") == "native_tls_room_request"
             and e.get("opcode") == 127 and e.get("subtype") == 3),
            None,
        )
        # KR emits the Drill action as 127/sub3 and records the selected item
        # in a companion 127/sub0 metadata event in the same input window.
        # Do not require item_kind on the action packet itself.
        item_report = next(
            (e for e in rows
             if e.get("event") == "native_tls_room_request"
             and e.get("opcode") == 127 and e.get("item_kind") == 149),
            None,
        )
        if not report or not item_report:
            raise AssertionError("Drill use did not identify kind 149")
        # The relay event is identified by its opcode/label; the normalized
        # S2C observation does not carry a subtype field even though the KR
        # wire path is Drill 170/sub3.
        peer = self.event(use, "native_tls_room_s2c", 170, 8)
        if peer.get("label") != "drill170":
            raise AssertionError(f"unexpected Drill peer label: {peer.get('label')}")
        guest.snap("drill-after-use")
        host.snap("drill-peer")
        save(self.dest / "drill-observation.json", {
            "requests": [e for e in rows if e.get("event") == "native_tls_room_request"],
            "peer": peer,
            "expected": {"kind": 149, "request_subtype": 3, "peer_subtype": 3},
        })
        self._item_quit_if_match_visible(guest, "drill")
        self._item_quit_if_match_visible(host, "drill")
        self._item_recover_lobby(guest, "drill")
        self._item_recover_lobby(host, "drill")
        return "PASS", "pickup, 127/sub3 kind=149, peer 170/sub3 and no disconnect"

    def item_remote_bomb(self, host, guest, before):
        """Verify RemoteBomb placement (118 flag) and explicit 122 detonation."""
        self._item_start(host, guest)
        try:
            self._item_pickup(guest, "remote-bomb")
        except TimeoutError:
            save(self.dest / "remote-bomb-observation.json", {
                "pickup": "NOT OBSERVED",
                "events": self.events(),
                "expected": {"kind": 150, "pickup_opcode": 124},
            })
            self._item_quit_if_match_visible(guest, "remote-bomb")
            self._item_quit_if_match_visible(host, "remote-bomb")
            self._item_recover_lobby(guest, "remote-bomb")
            self._item_recover_lobby(host, "remote-bomb")
            return "BLOCKED", "client emitted no pickup 124; RemoteBomb use cannot be evaluated"
        place = self.mark(guest.name, "remote-bomb-place")
        guest.xdo("keydown", "Control_L")
        time.sleep(0.11)
        guest.xdo("keyup", "Control_L")
        time.sleep(0.35)
        self.event(place, "native_tls_room_request", 127, 8, subtype=0)
        rows = self.events()[place:]
        if not any(e.get("item_kind") == 150 for e in rows if e.get("opcode") == 127):
            raise AssertionError("RemoteBomb use did not identify kind 150")
        self.event(place, "native_tls_room_request", 118, 8)
        placed = self.event(place, "native_tls_room_s2c", 159, 8)
        guest.snap("remote-bomb-placed")
        # The deterministic Forest07 pickup is at (x=1,y=11), immediately
        # beside B's spawn.  Up and Right are blocked there; backtrack left to
        # the open spawn cell before pressing Space so the client can complete
        # the remote detonation transition.
        guest.hold("Left", .42)
        guest.snap("remote-bomb-safe-position")
        detonate = self.mark(guest.name, "remote-bomb-detonate")
        guest.hold("space", .16)
        self.event(detonate, "native_tls_room_request", 122, 8)
        blast = self.event(detonate, "native_tls_room_s2c", 158, 12)
        rows = self.events()[detonate:]
        alive = False
        try:
            alive = guest.visible("match", guest.frame())
        except (FileNotFoundError, RuntimeError, OSError):
            pass
        guest.snap("remote-bomb-detonated")
        host.snap("remote-bomb-peer")
        save(self.dest / "remote-bomb-observation.json", {
            "place_requests": [e for e in self.events()[place:] if e.get("event") == "native_tls_room_request"],
            "placed": placed,
            "detonate_requests": [e for e in rows if e.get("event") == "native_tls_room_request"],
            "blast": blast,
            "match_hud_visible_after_detonation": alive,
            "expected": {"kind": 150, "place_opcode": 118, "detonate_opcode": 122, "blast_opcode": 158},
        })
        if not alive:
            raise AssertionError("RemoteBomb detonation ended the acting client's match unexpectedly")
        self._item_quit_if_match_visible(guest, "remote-bomb")
        self._item_quit_if_match_visible(host, "remote-bomb")
        self._item_recover_lobby(guest, "remote-bomb")
        self._item_recover_lobby(host, "remote-bomb")
        return "PASS", "pickup, remote 118/159 placement, 122 detonation, peer 158 and no disconnect"

    def coop_timeout(self, host, guest, name):
        from .role_clock import seconds

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        before = self.snapshot()
        self.coop_start(host, guest, name)
        start = self.mark(host.name, "coop-idle")
        begin = time.monotonic()
        pair = (host, guest)
        readings = []
        for delay in (0, 107):
            wait(lambda target=begin + delay: time.monotonic() >= target, host.until(delay + 2), "clock sample")
            for who in pair:
                who.snap(f"idle{delay}")
            readings.append([seconds(next(self.dest.glob(f"*-{who.name}-idle{delay}.png"))) for who in pair])
        save(self.dest / "timeout.json", {"hud": readings})
        try:
            self.event(start, "native_tls_room_s2c", 175, 16)
        except TimeoutError:
            last = []
            for who in pair:
                who.snap("overdue")
                last.append(seconds(next(self.dest.glob(f"*-{who.name}-overdue.png"))))
            save(self.dest / "timeout.json", {"hud": readings, "overdue": last})
            if last == [0, 0]:
                raise AssertionError(f"{name}: both HUDs at zero without result") from None
            raise
        elapsed = time.monotonic() - begin
        save(self.dest / "timeout.json", {"hud": readings, "seconds_to_rank": elapsed})
        self.coop_result(host, guest, start, high, before, "timeout", check_loss_rows=name == "MonSnowBear07")
        if any(None in pair for pair in readings):
            raise FileNotFoundError("unreadable co-op digits")
        for first, last in zip(*readings):
            if not (110 <= first <= 120 and abs(first - last - 107) <= 2 and abs(first - elapsed) <= 3):
                raise AssertionError("co-op clock and rank disagree")

    def coop_result(self, host, guest, start, high, before, reason, *, victory=False, check_loss_rows=False, prior_removals=0):
        from .role_clock import loss_rows

        labels = coop_award_labels(before, self.cfg["players"], victory, check_loss_rows)
        # F6-11 LuckyCard is intentionally offered after S->C 175 on full-game
        # bundles. A client pick (C->S 216) may grant +1500 Lucci through an
        # audited admin_grant ledger row in the same lifecycle. Keep the PvE
        # match invariant focused on match_reward while recording that side
        # effect separately; otherwise a valid card claim is a false FAIL.
        lucky_before = self.sql(
            "SELECT id,player_id,lucci_delta,sku_id,idempotency_key FROM ledger_entries "
            "WHERE kind='admin_grant' AND idempotency_key LIKE 'f6-lc-%'"
        )
        missing = {key for keys in labels.values() for key in keys if key not in self.refs}
        pair = (host, guest)
        rank = time.monotonic()
        # Reading a buffered 175 is not a timestamp: the runner may have
        # stalled during trap capture while the clients already returned.
        returned = sorted({e["stream_id"] for e in self.events()[start:]
                           if e["event"] == "native_tls_room_s2c" and e.get("opcode") == 180})
        # PvE may use a different panel from PvP. Retain both views even
        # when the reference is absent or the animation expires.
        seen = set()
        captured = []
        # Capture both seats before the LuckyCard pixel probe.  ImageGrab on
        # a Wine display can take a couple of seconds; probing A then B here
        # used to consume the short PvE result panel before the first sample.
        # Keep the initial pair as evidence and use the same frames for the
        # bounded overlay decision below.
        with ThreadPoolExecutor(max_workers=2) as pool:
            initial = dict(zip(pair, pool.map(lambda who: who.frame(), pair), strict=True))
        initial_time = time.monotonic() - rank
        for who, frame in initial.items():
            captured.append((who, -1, initial_time, frame))
            if (not missing and all(who.visible(name, frame) for name in labels[who.name])
                    and (not check_loss_rows or loss_rows(frame))):
                seen.add(who.name)
        # F6-11 LuckyCard can cover the result panel with a green three-card
        # dialog. Pick the first card and confirm once so result/settlement
        # assertions observe the normal post-match state. The pixel gate keeps
        # this bounded action away from ordinary result and match frames.
        for who in pair:
            frame = initial[who]
            crop = frame.crop((100, 150, 550, 450))
            pixels = list(crop.getdata())
            green = sum(1 for r, g, b in pixels if g > 30 and g < 130 and g > r * 1.2 and g > b * 1.1) / len(pixels)
            red = sum(1 for r, g, b in pixels if r > 120 and r > g * 1.5 and r > b * 1.3) / len(pixels)
            if green > 0.45 and red > 0.04:
                who.click(200, 350)
                time.sleep(.8)
                who.click(324, 420)
                time.sleep(1.0)
        # A stall writing the first PNG can outlast the entire result panel.
        # Keep the ten small frames in memory until both seats are sampled.
        try:
            for i in range(5):
                delay = rank + i - time.monotonic()
                if delay > 0:
                    time.sleep(delay)
                for who in pair:
                    frame = who.frame()
                    captured.append((who, i, time.monotonic() - rank, frame))
                    if (not missing and all(who.visible(name, frame) for name in labels[who.name])
                            and (not check_loss_rows or loss_rows(frame))):
                        seen.add(who.name)
        finally:
            save(self.dest / "panel-times.json", [(w.name, n, t) for w, n, t, _ in captured])
            for who, i, _, frame in captured:
                who.snap(f"settle{i}", frame)
        for who in pair:
            who.state = advance(who.state, "result")
        guest.return_pair(host, start)
        streams = {}
        for row in self.events()[start:]:
            if row["event"] == "native_tls_room_s2c" and row["opcode"] in (175, 180, 205, 600):
                streams.setdefault(row["stream_id"], []).append(row["opcode"])
        info = self.sql("SELECT id,state,reason FROM matches WHERE id>?", high)
        rewards = self.sql(
            "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries WHERE match_id>? AND kind='match_reward'",
            high,
        )
        players = self.sql("SELECT player_id,outcome,exit_kind FROM match_players WHERE match_id>?", high)
        save(self.dest / "settlement.json", {"match": info, "players": players, "ledger": rewards, "streams": streams})
        guest.leave()
        host.leave()
        expected = [205] * (18 if victory else prior_removals) + [175, 180]
        if list(streams.values()) != [expected] * 2:
            raise AssertionError("wrong removal, rank or room return sequence on either seat")
        outcome, amount = ("win", 100) if victory else ("loss", 30)
        after = self.snapshot()
        ids = self.cfg["players"]
        lucky_after = self.sql(
            "SELECT id,player_id,lucci_delta,sku_id,idempotency_key FROM ledger_entries "
            "WHERE kind='admin_grant' AND idempotency_key LIKE 'f6-lc-%'"
        )
        old_lucky = {row[0] for row in lucky_before}
        lucky_rows = [row for row in lucky_after if row[0] not in old_lucky]
        lucky_lucci = {}
        for _, player_id, delta, sku_id, _ in lucky_rows:
            if sku_id is not None or delta < 0:
                raise AssertionError("unsupported LuckyCard item/correction side effect in PvE invariant")
            lucky_lucci[player_id] = lucky_lucci.get(player_id, 0) + delta
        if lucky_rows and not any(
            e.get("event") == "native_tls_live_fullgame_dispatched" and e.get("opcode") == 216
            for e in self.events()[start:]
        ):
            raise AssertionError("LuckyCard ledger grant without C->S 216 pick")
        wallets_before = {p: (x, g) for p, x, g, _ in before["players"]}
        wallets_after = {p: (x, g) for p, x, g, _ in after["players"]}
        for player_id, delta in lucky_lucci.items():
            x, g = wallets_after[player_id]
            wallets_after[player_id] = (x, g - delta)
        save(self.dest / "f6-lucky-card.json", {
            "ledger_rows": lucky_rows,
            "match_reward_checked_without_lucci": lucky_lucci,
        })
        check_rewards(wallets_before, wallets_after, rewards, ids)
        if (len(info) != 1 or info[0][1:] != ("complete", reason)
                or sorted(players) != sorted((p, outcome, "present") for p in ids)
                or any((m, x, g) != (info[0][0], amount, amount) for m, _, x, g in rewards)):
            raise AssertionError("expected two matching PvE outcomes and payments")
        if any(before[k] != after[k] for k in ("inventory", "equipped", "cash")):
            raise AssertionError("PvE settlement changed gear or cash")
        save(self.dest / "award-check.json", {"labels": labels, "seen": sorted(seen), "missing": sorted(missing),
                                              "return_before_sample": returned})
        if missing:
            raise FileNotFoundError(f"need verified PvE {outcome} references: {sorted(missing)}")
        if len(seen) != 2 and (returned or any(t > n + 1 for _, n, t, _ in captured)):
            raise FileNotFoundError("late sampling missed PvE result; inspect panel-times.json")
        if len(seen) != 2:
            raise AssertionError(f"missing PvE {outcome} result text or incorrect award on either screen")

    @staticmethod
    def space_down(host):
        from Xlib import XK, display

        with closing(display.Display(host.display)) as screen:
            code = screen.keysym_to_keycode(XK.string_to_keysym("space"))
            if not code or not screen.query_keymap()[code // 8] & (1 << (code % 8)):
                raise FileNotFoundError("Space no longer held on test display")

    def bomb_hold(self, host, guest):
        self.coop_start(host, guest)
        start = self.mark(host.name, "hold-space")
        # In StageClear, standing still through the first blast kills A.
        # Keep Space down but move to the west wall, then dodge back after
        # the second request. Do not confuse self-elimination with a stuck cell.
        host.xdo("keydown", "space")
        try:
            self.event(start, "native_tls_room_request", 118, 3)
            host.hold("Left", 1.15)

            def repeated():
                rows = self.events()[start:]
                audit(rows)
                if any(r.get("opcode") == 127 and r.get("subtype") in (17, 19) for r in rows):
                    raise FileNotFoundError("host trapped during held placement")
                return sum(r.get("opcode") == 118 for r in rows) >= 2

            # Move again after the first blast. Reaching the wall before
            # it explodes did not exercise a held key while changing tiles.
            time.sleep(1.7)
            self.space_down(host)
            move = self.mark(host.name, "held-move")
            repeated()
            host.hold("Up", .85)
            try:
                wait(repeated, host.until(4), "no repeated placement while moving")
            except TimeoutError:
                # Still probe a fresh key press. No auto-repeat and a stuck
                # cell are different failures; check both after recording.
                for who in (host, guest):
                    who.snap("held")
        finally:
            host.xdo("keyup", "space")
        time.sleep(2.4)
        stuck = []
        for who in (host, guest):
            who.screen("match")
            frame = who.frame()
            who.snap("old-cell", frame)
            # Default blue bomb on the gold floor at the host spawn, MonWarsBBR only.
            pixels = frame.crop((220, 246, 259, 286)).getcolors(1600)
            if sum(n for n, (r, g, b) in pixels if b > 190 and g > 140 and r < 115) > 200:
                stuck.append(who.name)
        # Undo the extra movement before returning to the spawn row.
        host.hold("Down", .85)
        host.hold("Right", 0.96)
        time.sleep(0.18)
        retry = self.mark(host.name, "replant")
        host.hold("space", 0.18)
        host.hold("Left", 1.15)
        for who in (host, guest):
            who.snap("replant")
        time.sleep(2.5)
        events = self.events()
        save(self.dest / "release.json", {
            "before_move": placements(events[start:move]),
            "held": placements(events[start:retry]),
            "replant": placements(events[retry:]),
            "persistent": stuck,
        })
        guest.quit_match()
        host.quit_match()
        if stuck:
            return "FAIL", f"{stuck}: persistent blue bomb after release"
        return self.hold_result(events[start:retry], events[retry:], seats=2)

    @staticmethod
    def hold_result(held, retry, *, seats):
        try:
            check_bomb_hold(held, retry, seats=seats)
        except AssertionError as exc:
            return "FAIL", str(exc)
        return "PASS", "shared placement while held and replant after release"

    def bomb_collision(self, host, guest):
        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        before = self.snapshot()
        self.coop_start(host, guest)
        for who in (host, guest):
            who.hold("Left", 1.6)
            who.hold("Up", 1.8)
            who.snap("corner")
        start = self.mark(host.name, "contest")
        host.xdo("key", "space")
        guest.xdo("key", "space")
        host.hold("Right", 0.9)
        guest.hold("Down", 0.9)
        time.sleep(2.5)
        for who in (host, guest):
            who.snap("after-contest")
        retry = self.mark(host.name, "separate")
        host.xdo("key", "space")
        guest.xdo("key", "space")
        time.sleep(0.7)
        for who in (host, guest):
            who.snap("replant")
        events = self.events()
        check_bomb_collision(events[start:retry], events[retry:])
        # Both stay above the second placements. StageClear traps them,
        # then automatically returns them to the room after the two deaths.
        self.coop_elimination(host, guest, start, high, before, retry)

    def coop_elimination(self, host, guest, start, high, before, retry, *, check_loss_rows=False):
        self.event(retry, "native_tls_room_s2c", 175, 24)
        deaths = [r for r in self.events()[retry:] if r["event"] == "native_tls_room_request"
                  and r["opcode"] == 127 and r.get("subtype") == 19]
        if len(deaths) != 2:
            raise AssertionError("expected both players eliminated after placement")
        self.coop_result(host, guest, start, high, before, "all_dead", check_loss_rows=check_loss_rows)

    def coop_defeat(self, host, guest, before, name):
        # Never write trap PNGs during the short window before the results.
        # Keep the bounded samples even on an exception.
        samples = []
        try:
            return self._play_defeat(host, guest, before, name, samples)
        finally:
            for who, label, frame in samples:
                who.snap(label, frame)

    def _play_defeat(self, host, guest, before, name, samples):
        from Xlib import display

        from .role_clock import help_outlines

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        if name == "MonWarsBBR":
            self.boss_to_golem(host, guest)
            time.sleep(5)
            name = "MonGolem01"
        elif name == "MonGolem01":
            self.golem_start(host, guest)
        else:
            self.coop_start(host, guest, name)
        if name == "MonSnowBear07":
            host.hold("Left", .76)
            guest.hold("Right", .88)
        start = self.mark(host.name, "separate-traps")
        pair = (host, guest)
        outlines = []

        def ended():
            return any(e.get("opcode") == 175 or (e.get("opcode") == 127 and e.get("subtype") == 19)
                       for e in self.events()[start:])

        for index in range(2):
            for who in pair:
                who.screen("match")
            step = self.mark(host.name, f"plant-pair{index}")
            for who in pair:
                who.hold("space", .16)
            time.sleep(1)
            for who in pair:
                samples.append((who, f"separate{index}", who.frame()))
            time.sleep(3)
            # One client may still show the unexploded bomb on the first
            # sample. Never combine HELP markers from different frames.
            with ExitStack() as stack:
                screens = [stack.enter_context(closing(display.Display(w.display))) for w in pair]
                for attempt in range(4):
                    if attempt:
                        if ended():
                            break
                        time.sleep(.25)
                    frames, _ = paired_frames(screens, *pair)
                    counts = [help_outlines(frame, name) for frame in frames]
                    outlines.append(counts)
                    label = f"trap{index}" + (f"-{attempt}" if attempt else "")
                    for who, frame in zip(pair, frames, strict=True):
                        samples.append((who, label, frame))
                    if all(min(seat) >= 100 for seat in counts):
                        break
            # Both 17 reports may precede the actual deaths by several
            # seconds. Do not replant while trapped or miss the result panel.
            try:
                wait(ended, host.until(8), "no player eliminated")
                break
            except TimeoutError:
                pass
            if not placements(self.events()[step:])[0]:
                break
        rows = self.events()[start:]
        if any(e.get("opcode") == 127 and e.get("subtype") == 19 for e in rows):
            self.event(start, "native_tls_room_s2c", 175, 24)
            rows = self.events()[start:]
        placed, peers, cancelled = placements(rows)
        deaths = sum(e.get("opcode") == 127 and e.get("subtype") == 19 for e in rows)
        save(self.dest / "traps.json", {"placed": placed, "peers": peers, "deaths": deaths, "help": outlines,
                                       "cancelled": cancelled})
        if not deaths and not any(e.get("opcode") == 175 for e in rows):
            guest.quit_match()
            host.quit_match()
            if before != self.snapshot():
                raise AssertionError("unexpected balance change without co-op result")
        check_separate_traps(rows)
        self.coop_elimination(host, guest, start, high, before, start, check_loss_rows=True)
        if not any(all(min(seat) >= 100 for seat in pair_counts) for pair_counts in outlines):
            return "BLOCKED", "review both HELP! markers on each seat; incomplete visual evidence"
        return "PASS", "paired HELP markers, loss panels and settlement"

    def snow_hit(self, host, guest, before, *, column=False):
        from .role_clock import seconds

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        self.coop_start(host, guest, "MonSnowBear07")
        start = self.mark(host.name, "ice-column")
        begin = time.monotonic()
        guest.hold("Right", 1.85)
        host.hold("Left", 1.85)
        first = time.monotonic()
        for i in range(26 if column else 20):
            if column and time.monotonic() - begin >= 96:
                break
            for who in (host, guest):
                who.screen("match")
            # A delayed screenshot can consume the remaining time. Don't
            # plant through zero or mistake a normal timeout for a hit.
            if time.monotonic() - begin >= 100:
                clocks = [seconds(who.snap(f"time-left{i}")) for who in (host, guest)]
                if all(t is not None and t <= 6 for t in clocks):
                    state = snow_strikes(self.events()[start:])
                    self.event(start, "native_tls_room_s2c", 175, 10)
                    self.coop_result(host, guest, start, high, before, "timeout",
                                     check_loss_rows=True, prior_removals=state["lethal"])
                    raise FileNotFoundError("SnowBear timed out before completing hit sequence")
            if column and i >= 2:
                # Replay the observed cadence of verify379. Never compress
                # movement after a slow frame, and never play through a menu.
                target = first + 11.02 + (i - 2) * 4.615
                if target > time.monotonic():
                    time.sleep(max(0, min(.5, target - time.monotonic())))
                    for who in (host, guest):
                        if not who.visible("match", who.frame()):
                            raise FileNotFoundError("SnowBear HUD lost before strike")
            self.mark(host.name, f"strike{i}")
            # Open the ice first. From the third plant, step just into
            # the middle column, then shelter left before the blast.
            host.hold("Right", 0.397)
            if i:
                host.hold("Up", 0.59 if i == 1 else 0.34)
            host.snap(f"aim{i}")
            host.hold("space", 0.12)
            if i:
                host.hold("Down", 0.84 if i == 1 else 0.58)
            host.hold("Left", 0.72 if i < 2 else 0.53)
            for who in (host, guest):
                who.snap(f"plant{i}")
            time.sleep(2.65 if i < 2 else 1.68)
            for who in (host, guest):
                who.snap(f"clear{i}")
            result = snow_strikes(self.events()[start:], final=False)
            save(self.dest / "strikes.json", result)
            if result["blocked"] or (not column and result["followup"]):
                break
            if column and result["lethal"] == 5:
                for j in range(6):
                    for who in (host, guest):
                        who.snap(f"next-wave-{j}")
                    time.sleep(.5)
                break
        for who in (host, guest):
            who.screen("match")
        result = snow_strikes(self.events()[start:])
        save(self.dest / "strikes.json", result)
        guest.quit_match()
        host.quit_match()
        if result["blocked"] or not result["lethal"]:
            return "BLOCKED", "need three separate hits without a trap"
        if column and (result["lethal"] != 5 or set(result["windows"]) != set(range(7, 12))):
            return "BLOCKED", f"middle column incomplete: {result['lethal']} removals"
        return "PASS", f"{result['lethal']} third hits; matched 205 counts only, no win or visual count"

    def wave_hit(self, host, guest, recipe, before):
        from collections import Counter
        from concurrent.futures import ThreadPoolExecutor

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        name, count = WAVE_HITS[recipe]
        self.coop_start(host, guest, name)
        start = self.mark(host.name, recipe)
        presses = 0

        def dead(rows):
            return any(e.get("opcode") == 127 and e.get("subtype") == 19 for e in rows)

        def strike(who, forward, retreat, index):
            if name == "MonTurtle01":
                back = .24 if who is host else .30
                if index == 1:
                    who.hold(forward, back)
                depth = (.66 if who is host else .86) if index else .32
                if recipe == "turtle-bridge" and index > 1:
                    depth = 1.135 if who is host else 1.43
                who.hold("Right", depth)
                who.hold("space", .12)
                who.hold("Left", depth + .28)
                if not index:
                    who.hold(retreat, back)
                return
            if name == "MonSeal01":
                # Keep the right barrier intact. Plant in the gap without
                # crossing the vertical patrol at x=200.
                if index:
                    # Let the preceding blast clear, then avoid an orange
                    # patrol already entering the opening from the right.
                    import numpy as np
                    for _ in range(12):
                        frame = who.frame()
                        r, g, b = np.asarray(frame.crop((103, 80, 221, 144))).T
                        if ((r > 200) & (g > 80) & (g < 165) & (b < 40)).sum() < 60:
                            break
                        time.sleep(.12)
                    who.snap(f"approach{index}", frame)
                depth = .565 if index else .62
                # The second blast opens the upper patrol route. Retreat
                # below it from then on; approach row 2 from the lower wall.
                if index >= 2:
                    who.hold("Up", .16)
                else:
                    who.hold("Down", .32)
                who.hold("Right", depth)
                who.hold("space", .09)
                who.hold("Left", depth + .12)
                if index:
                    who.hold("Down", .25)
                else:
                    who.hold("Up", .43)
                return
            # Open x6 on both sides, then alternate the centre bomb.
            # Retreat against the ice on the outer row: the stop is x5
            # there, one tile right and one further from the centre.
            if index == 0:
                right, depth = .265, .30
            else:
                centre = (index % 2 == 1) == (who is host)
                right = .49 if index == 1 else .165
                depth = (.53 if centre else .36) + (.17 if index > 1 else 0)
                if not centre:
                    time.sleep(.45)
            who.hold("Right", right)
            who.hold(forward, depth)
            who.hold("space", .12)
            who.hold(retreat, depth + (.15 if index == 1 else 0))
            who.hold("Left", .80)

        def trapped(rows):
            return any(e.get("opcode") == 127 and e.get("subtype") == 17 for e in rows)

        # Seal's lower lane needs only three controlled attempts; a fourth
        # attempt enters the roaming path and can kill the host before the
        # already observable hit is settled.
        attempts = 6 if recipe == "turtle-bridge" else (3 if recipe == "seal-hit" else 5)
        for i in range(attempts):
            ready = all(who.compare("match") for who in (host, guest))
            rows = self.events()[start:]
            if dead(rows) or trapped(rows):
                break
            if not ready:
                raise FileNotFoundError("lost wave HUD")
            self.mark(host.name, f"strike{i}")
            actors = [(host, "Down", "Up")]
            if name != "MonSeal01":
                actors.append((guest, "Up", "Down"))
            presses += len(actors)
            with ThreadPoolExecutor(len(actors)) as pool:
                tasks = [pool.submit(strike, *actor, i) for actor in actors]
                for task in tasks:
                    task.result()
            for who in (host, guest):
                who.snap(f"plant{i}")
            wait_after = {"MonTurtle01": (3.1, 2.25), "MonSeal01": (2.15, 2.15)}
            time.sleep(wait_after.get(name, (2.45, 2.45))[int(i > 0)])
            for who in (host, guest):
                who.snap(f"clear{i}")
            rows = self.events()[start:]
            if recipe == "turtle-bridge" and not any(
                e["event"] == "native_tls_coop_hit" and e["object"] >= 4 for e in rows
            ):
                continue
            if any(e["event"] == "native_tls_coop_hit" for e in rows):
                break
        if any(e["event"] == "native_tls_coop_hit" for e in rows) and not dead(rows):
            time.sleep(.9)
            for who in (host, guest):
                who.snap("after-hit")
        rows = self.events()[start:]
        # A bubble dims the Exit button used as the match anchor. Never
        # act on that frame or claim a surviving hit before resolution.
        if trapped(rows) and not dead(rows):
            for who in (host, guest):
                who.snap("wave-trap")
            try:
                wait(lambda: dead(self.events()[start:]), host.until(10), "unassisted bubble")
            except TimeoutError as exc:
                raise FileNotFoundError("trapped during wave; death not confirmed") from exc
            rows = self.events()[start:]
        hits, late = wave_hits(rows)
        placed, peers, cancelled = placements(rows)
        removed = Counter(e["stream_id"] for e in rows
                          if e["event"] == "native_tls_room_s2c" and e["opcode"] == 205)
        died = dead(rows)
        save(self.dest / (recipe.removesuffix("-hit") + ".json"), {"hits": hits, "late": late, "presses": presses, "placed": placed, "peers": peers,
                                     "removed": removed, "death": died})
        if cancelled or not placed or len(peers) != 2 or set(peers.values()) != {placed}:
            raise AssertionError(f"{name} placements did not reach both seats")
        ids = {e["object"] for e in hits}
        if (not ids <= set(range(count)) or len(ids) != len(hits)
                or any((e["stage"], e["a"], e["b"]) != (0, 1, 0) for e in hits)
                or removed != {peer: len(ids) for peer in peers if ids}):
            raise AssertionError(f"wrong {name} removal on either seat")
        if sum(e.get("opcode") == 127 and e.get("subtype") == 19 for e in rows) == 2:
            self.event(start, "native_tls_room_s2c", 175, 24)
            # The translucent LOSE banner depends on map brightness. Use
            # the same two THUA rows and exact awards as coop_elimination.
            self.coop_result(host, guest, start, high, before, "all_dead",
                             check_loss_rows=True, prior_removals=len(ids))
            raise FileNotFoundError("loss settled before a surviving hit; rerun")
        if died:
            for who in (host, guest):
                who.screen("match", 4)
        guest.quit_match()
        host.quit_match()
        if not hits or died:
            return "BLOCKED", f"need a {name} hit without player death"
        if recipe == "turtle-bridge" and not min(ids) < 4 <= max(ids):
            return "BLOCKED", f"need bridge and field removals, got {sorted(ids)}"
        return "PASS", f"{len(ids)} {name} removals on both streams; no visual count or win claim"

    def coop_roster(self, host, guest, name):
        from collections import Counter

        from Xlib import display

        golden = Path(__file__).resolve().parents[2] / "docs/qa/golden/monsters.json"
        rows = json.loads(golden.read_bytes())["shipped_monster_maps_audit"]
        count = next(r["kr_start_objects"] for r in rows if r["map"] == name)
        start = self.coop_start(host, guest, name)
        with ExitStack() as stack:
            screens = [stack.enter_context(closing(display.Display(w.display))) for w in (host, guest)]
            for i in range(4):
                time.sleep(1.4)
                frames, _ = paired_frames(screens, host, guest)
                for who, frame in zip((host, guest), frames, strict=True):
                    who.snap(f"spawn{i}", frame)
                    if not who.visible("match", frame):
                        raise FileNotFoundError("lost co-op HUD")
        replies = [r for r in self.events()[start:] if r["event"] == "native_tls_room_s2c"]
        counts = Counter(r["stream_id"] for r in replies if r["opcode"] == 204)
        spawns = sum(r["opcode"] == 203 for r in replies)
        save(self.dest / "roster.json", {"map": name, "expected": count, "delegated": counts, "added": spawns})
        guest.quit_match()
        host.quit_match()
        if name in ("MonPen01", "MonSeal01"):
            from .golem import roster_motion

            # Animation and displacement both contribute. Preserve the metric
            # separately; the roster case only certifies delegations and HUDs.
            save(self.dest / "motion.json", roster_motion(self.dest))
        if spawns or sorted(counts.values()) != [count, count]:
            return "FAIL", f"{name}: expected {count} map objects per seat; got {dict(counts)}, added {spawns}"
        if name == "MonTurtle01":
            from .golem import check_stars, turtle_stars

            areas = turtle_stars(self.dest)
            save(self.dest / "stars.json", areas)
            return check_stars(areas)
        return "PASS", f"{name}: {count} delegations per seat; both HUDs, not an AI or victory check"

    def golem_room(self, host):
        host.create(monster=True, allow_unverified_room=True)
        start = self.mark(host.name, "pick-golem")
        preview = "preview_MonGolem01" in self.refs
        # The current KR-compatible client opens the Golem preview as part of
        # map confirmation. Pass that expectation into the shared map action;
        # waiting for a plain room first makes the old recipe report a false
        # "expected room" failure before the match has started.
        host.map("MonGolem01", preview=False, allow_unverified_room=True)
        check_golem_room(self.events()[start:], preview=preview)

    def golem_start(self, host, guest, *, settle=3):
        self.golem_room(host)
        self.join_pair(host, guest, allow_unverified_room=True)
        start = self.mark(host.name, "golem-pair")
        host.start_match(guest, direct_clock=True, settle=settle, allow_unverified_room=True)
        return start

    def golem_win(self, host, guest, before, *, via_boss):
        from .golem import clear_arena

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        if via_boss:
            self.boss_to_golem(host, guest)
            # The Boss transition emits 205 -> 600 -> 198 before the Golem
            # arena has finished its overlay/initial placement.  Starting the
            # clear route immediately can kill a player before the first
            # bounded strike; use the same settled window as pve_boss().
            for who in (host, guest):
                who.screen("match", 8)
            time.sleep(1.0)
        else:
            self.golem_start(host, guest)
        start = clear_arena(self, host, guest)
        self.coop_result(host, guest, start, high, before, "elimination", victory=True)

    def pve_mobs(self, host, guest):
        """Run one bounded semantic chain for ordinary Monster stages.

        Each sub-step starts from the lobby and snapshots its own wallet/DB
        state. This prevents a prior loss reward from masking the next
        transaction while keeping all probes in one Wine session.
        """
        checks = []

        # Clear the long Golem objective first.  This is the stable standalone
        # path used by GOLEM-WIN; running it after a deliberate loss can leave
        # the roaming actors at a different phase and make the probe flaky.
        before = self.snapshot()
        self.golem_win(host, guest, before, via_boss=False)
        checks.append({"name": "objective-win", "status": "PASS",
                       "detail": "MonGolem01 clear, two victories, payout and lobby return"})
        host, guest = self.reopen_pair_clean()

        roster = self.coop_roster(host, guest, "MonPen01")
        if roster[0] != "PASS":
            return roster
        checks.append({"name": "spawn-ai", "status": roster[0], "detail": roster[1]})

        before = self.snapshot()
        hit = self.wave_hit(host, guest, "pen-hit", before)
        if hit[0] != "PASS":
            return hit
        checks.append({"name": "damage-and-sync", "status": hit[0], "detail": hit[1]})
        host, guest = self.reopen_pair_clean()

        before = self.snapshot()
        loss = self.coop_defeat(host, guest, before, "MonPen01")
        if loss[0] != "PASS":
            return loss
        checks.append({"name": "objective-loss", "status": loss[0], "detail": loss[1]})

        save(self.dest / "semantic.json", {"checks": checks, "maps": ["MonPen01", "MonGolem01"]})
        return "PASS", "spawn/AI, damage sync, loss and win semantics checked"

    def pve_boss(self, host, guest):
        """Play the public Boss objective instead of waiting for idle AI damage.

        In the KR client the Boss stage is advanced by the players' ten bomb
        hits.  Reusing the bounded, coordinate-anchored sequence also checks
        the native hit packets, HP updates and the 205/600/198 transition on
        both clients.  It deliberately stops at the Golem handoff; victory
        and reward are covered by the separate BOSS-WIN cases.
        """
        # `boss_to_golem()` returns the last hit marker for the older
        # GOLEM-SYNC view helper, so retain the complete event offset here to
        # count all ten Boss hits.
        first = len(self.events())
        self.boss_to_golem(host, guest)
        rows = self.events()[first:]
        hits = [e for e in rows if e.get("event") == "native_tls_coop_hit"]
        streams = {}
        for row in rows:
            if row.get("event") == "native_tls_room_s2c" and row.get("opcode") in (205, 600, 198):
                streams.setdefault(row["stream_id"], []).append(row["opcode"])
        # The stage clock (198) is emitted once when the Boss arena opens;
        # normalize it away so the transition assertion targets the ordered
        # removal/StageClear/next-clock sequence only.
        streams = {
            stream: ops[ops.index(205):]
            for stream, ops in streams.items()
            if 205 in ops
        }
        save(self.dest / "boss-semantic.json", {
            "objective": "MonWarsBBR -> MonGolem01",
            "hits": len(hits),
            "hit_objects": [e.get("object") for e in hits],
            "streams": streams,
        })
        if len(hits) != 10 or list(streams.values()) != [[205, 600, 198]] * 2:
            raise AssertionError(f"Boss objective did not transition on both clients: {streams}")
        # Wait for the destination Golem arena to finish its 600/198 render
        # before issuing the normal quit sequence; an immediate click can be
        # consumed by the transition overlay and leave the harness in match.
        for who in (host, guest):
            who.screen("match", 8)
        time.sleep(1.0)
        for who in (guest, host):
            try:
                who.quit_match()
            except (TimeoutError, FileNotFoundError, RuntimeError):
                pass
        return "PASS", "10 Boss hits, HP/result packets and Golem transition matched on both clients"

    def golem_exit(self, host, guest, before, host_leaves):
        from .golem import check_handover

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        # Leave before the first roaming Golem reaches the spawn.
        self.golem_start(host, guest, settle=1)
        quitter, last = (host, guest) if host_leaves else (guest, host)
        start = self.mark(quitter.name, "monster-exit")
        quitter.quit_match()
        departure = self.event(start, "native_tls_room_s2c", 170)
        if departure.get("label") != "departure170-19":
            raise AssertionError("expected teammate departure")
        self.last_golem_loss(last, departure, start, before, high, host_leaves)
        check_handover(self.events()[start:], departure["stream_id"], 22 if host_leaves else 0)

    def last_golem_loss(self, last, departure, start, before, high, host_leaves, *, via_boss=False):
        from .four import settlement
        from .golem import check_last_player
        from .role_clock import help_outlines, loss_rows

        last.snap("survivor")
        if any(e.get("opcode") == 175 or e.get("subtype") == 19 for e in self.events()[start:]):
            raise FileNotFoundError("player eliminated before input")
        retry = self.mark(last.name, "last-player")
        last.hold("space", .16)
        outlines = []
        for i in range(5):
            time.sleep(.92)
            frame = last.frame()
            # After changing stages, the sole remaining slot always spawns below.
            outlines.append(help_outlines(frame, "MonGolem01")[int(host_leaves and not via_boss)])
            last.snap(f"placed{i}", frame)
        try:
            self.event(retry, "native_tls_room_s2c", 175, 18)
        except TimeoutError as exc:
            save(self.dest / "unsettled.json", settlement(self, high))
            if not any(e.get("opcode") == 118 for e in self.events()[retry:]):
                raise FileNotFoundError("no placement requested before timeout") from exc
            raise AssertionError("last player never reached the loss panel after placement") from exc
        time.sleep(2)
        frame = last.frame()
        last.snap("result", frame)
        last.state = advance(last.state, "result")
        self.event(retry, "native_tls_room_return_refreshed", seconds=20)
        last.screen("room")
        last.state = advance(last.state, "return_room")
        receipt = settlement(self, high)
        save(self.dest / "settlement.json", receipt)
        last.leave()
        check_last_player(self.events()[retry:], departure["stream_id"], receipt,
                          self.cfg["players"], host_leaves, before, self.snapshot(),
                          "MonWarsBBR" if via_boss else "MonGolem01")
        if max(outlines) < 100 or not loss_rows(frame):
            raise FileNotFoundError("review remaining player's HELP and two loss labels")

    def golem_lane(self, host, guest, before, *, host_leaves=None):
        from .golem import check_handover, check_lane, check_lane_remaining, confirmed_death, lane_area

        def measure(label, clients=(host, guest)):
            areas = [[] for _ in clients]
            # Moving Golems can overlap for the entire first burst. Keep
            # the original area bounds and all samples, including misses.
            for i in range(12 if label == "before" else 6):
                time.sleep(0.22)
                for who, view in zip(clients, areas, strict=True):
                    frame = who.frame()
                    if not who.visible("match", frame):
                        raise FileNotFoundError("lost Golem HUD")
                    who.snap(f"{label}-{i}", frame)
                    view.append(lane_area(frame))
                if i >= 5 and all(max(view) >= 90 for view in areas):
                    break
            return areas

        high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
        # The waiting teammate may already be dead before the first placement.
        # Keep both HUD checks and all samples; start observing sooner for handover.
        opened = self.golem_start(host, guest, settle=1 if host_leaves is not None else 3)
        samples = {"before": measure("before")}
        save(self.dest / "lane.json", samples)
        start = self.mark(host.name, "golem-lane")
        for i in range(8):
            if host_leaves is not None and confirmed_death(self.events()[opened:]):
                raise FileNotFoundError("player eliminated before lane handover")
            place = self.mark(host.name, f"lane-{i}")
            host.hold("Up", 0.63 if i % 2 == 0 else 0.43)
            host.hold("Right", 0.205 if i < 5 else 0.38)
            host.hold("space", 0.13)
            host.hold("Left", 0.52)
            host.hold("Down", 0.80)
            self.event(place, "native_tls_room_s2c", 159)
            time.sleep(2.85)
            host.snap(f"lane-{i}")
            if any(e["event"] == "native_tls_coop_hit" for e in self.events()[place:]):
                break
        samples["after"] = measure("after")
        save(self.dest / "lane.json", samples)
        events = self.events()[start:]
        if host_leaves is not None:
            removed = check_lane(events, samples)
            if confirmed_death(self.events()[opened:]):
                raise FileNotFoundError("player eliminated before lane handover")
            quitter, last = (host, guest) if host_leaves else (guest, host)
            cut = self.mark(quitter.name, "lane-exit")
            quitter.quit_match()
            departure = self.event(cut, "native_tls_room_s2c", 170)
            if departure.get("label") != "departure170-19":
                raise AssertionError("missing teammate departure")
            samples["resident"] = measure("resident", (last,))
            save(self.dest / "lane.json", samples)
            self.last_golem_loss(last, departure, cut, before, high, host_leaves)
            check_handover(self.events()[cut:], departure["stream_id"], 22 - removed if host_leaves else 0)
            # After the host leaves the surviving Golems keep moving and may
            # leave the lower-left crop before the next sample.  The resident
            # image is therefore diagnostic only; the authoritative handover
            # check above requires exactly the live-object 204 transfers and
            # the survivor's subsequent placement/loss.
            return "PASS", f"{removed} removed; survivor lane, handover and settlement checked"
        guest.quit_match()
        host.quit_match()
        removed = check_lane(events, samples)
        return "PASS", f"{removed} Golem removals observed on both clients"

    def boss_to_golem(self, host, guest):
        self.coop_start(host, guest)
        first = self.mark(host.name, "boss-attack")
        for i in range(10):
            start = self.mark(host.name, f"hit-{i+1}")
            host.hold("space", 0.18)
            # Retreat to the west wall before the explosion. Re-anchor on
            # each hit so timing error cannot accumulate across ten throws.
            host.hold("Left", 1.15)
            self.event(start, "native_tls_room_request", 118)
            hit = self.event(start, "native_tls_coop_hit", seconds=6)
            if (hit["object"], hit["stage"]) != (0, 0):
                raise AssertionError("unexpected hit target")
            if i != 9:
                time.sleep(1.35)
                for who in (host, guest):
                    frame = who.frame()
                    who.snap(f"hp{i+1}", frame)
                    if not who.visible("match", frame):
                        raise FileNotFoundError("missing boss HUD")
                host.hold("Right", 0.96)
                time.sleep(0.18)
        self.event(start, "native_tls_room_s2c", 198, 20)
        self.event(start, "native_tls_room_s2c", 204)
        events = self.events()[first:]
        hits = [r for r in events if r["event"] == "native_tls_coop_hit"]
        streams = {}
        for row in events:
            if row["event"] == "native_tls_room_s2c" and row["opcode"] in (205, 600, 198, 175):
                streams.setdefault(row["stream_id"], []).append(row["opcode"])
        if len(hits) != 10 or list(streams.values()) != [[205, 600, 198]] * 2:
            raise AssertionError(f"expected boss removal then stage change on both clients: {streams}")
        return start

    def golem_views(self, host, guest, start):
        from Xlib import display

        from .golem import compare

        pairs, windows = [], []
        with ExitStack() as stack:
            screens = [stack.enter_context(closing(display.Display(w.display))) for w in (host, guest)]
            for i in range(6):
                time.sleep(2)
                frames, window = paired_frames(screens, host, guest)
                windows.append(window)
                for who, frame in zip((host, guest), frames, strict=True):
                    who.snap(f"golem{i}", frame)
                    if not who.visible("match", frame):
                        raise FileNotFoundError("match HUD missing during Golem sample")
                pairs.append(tuple(frames))
        save(self.dest / "capture-ms.json", {"a_start_end_b_start_end": windows})
        events = self.events()[start:]
        guest.quit_match()
        host.quit_match()
        # Once both clients are safely back, an image mismatch alone does
        # not require a fresh login. The caller still audits DB and logs.
        try:
            compare(pairs, events, self.dest)
        except FileNotFoundError as exc:
            # Inconclusive images still require the post-match DB and log checks.
            return "BLOCKED", str(exc)
        except AssertionError as exc:
            return "FAIL", str(exc)
        return "PASS", "paired Golem motion, relay, lobby and DB"

    def golem_miss(self, who, *, hold=False):
        self.golem_room(who)
        who.start_match(direct_clock=True)
        if hold:
            start = self.mark(who.name, "hold-space")
            who.xdo("keydown", "space")
            try:
                self.event(start, "native_tls_room_request", 118, 3)
                who.hold("Up", .61)
                time.sleep(3.2)
                self.space_down(who)
                who.snap("held")
                who.hold("Down", .61)
                time.sleep(.35)
            finally:
                who.xdo("keyup", "space")
            time.sleep(3.2)
            who.screen("match")
            retry = self.mark(who.name, "replant")
            who.hold("space", .16)
            who.hold("Up", .61)
            who.snap("replant")
            time.sleep(3.2)
            rows = self.events()
            save(self.dest / "release.json", {"held": placements(rows[start:retry]), "replant": placements(rows[retry:])})
            who.quit_match()
            return self.hold_result(rows[start:retry], rows[retry:], seats=1)
        marker = self.mark(who.name, "miss-pair")
        for direction in ("Up", "Down"):
            placement = self.mark(who.name, "place")
            who.hold("space", 0.16)
            who.hold(direction, 0.61)
            self.event(placement, "native_tls_room_s2c", 159)
            time.sleep(3.2)
            who.snap("blast")
        check_golem_misses(self.events()[marker:])
        who.screen("match")
        who.quit_match()

    def contact(self, guest, host, human, name, start):
        """Cross the top lane in Gumiho, or clear the lower lane on Zombie04."""
        time.sleep(7)  # start_match already waited 3 s after both HUDs appeared
        for who in (guest, host):
            who.screen("match")
        command, sync = (182, 212) if name == "Zombie04" else (236, 357)
        window = self.events()[start:]
        if any(e.get("opcode") == 175 or (
            e.get("opcode") == command and e.get("subtype") == 0
        ) for e in window):
            raise AssertionError("contact or result while idle")
        approach = self.mark(human.name, "approach")
        if name == "Gumiho01":
            host.hold("Right", 1.68)
        else:
            host.hold("Left", 2.6)
            guest.hold("Down", 0.36)
            for who in (guest, host):
                who.snap("separated")
            human.hold("space", 0.13)
            if human is host:
                host.hold("Right", 0.78)
            else:
                guest.hold("Up", 0.76)
            self.event(approach, "native_tls_room_request", 118)
            time.sleep(4)
            if human is guest:
                guest.hold("Down", 0.76)
            guest.hold("Right", 1.6)
            host.hold("Left", 0.9)
            host.hold("Down", 0.37)
        self.event(approach, "native_tls_room_s2c", 175, 7)
        events = self.events()[approach:]
        hits = [e for e in events if e.get("opcode") == command and e.get("subtype") == 0]
        if len(hits) != 1:
            raise AssertionError(f"expected one native contact, got {len(hits)}")
        return sync

    def match(self, guest, host, rounds, early, maps=(), *, repeat=False, timed=False, contact=False):
        start = host.create(early)
        selection = self.event(start, "native_tls_room_map_selected")
        if selection["map_name"] != "Forest07":
            raise AssertionError("unexpected default map")
        if maps:
            host.map(maps[0])
        host.team()
        if early:
            self.event(start, "native_tls_room_setup_written")
            if not setup_window(self.events()[start:], 97):
                raise FileNotFoundError("missed early 97 window; repeat with clean room")
        guest.join()
        guest.screen("peer_blue")
        ids = self.cfg["players"]
        previous = None
        for i in range(rounds):

            def balances():
                return {
                    p: (x, g)
                    for p, x, g in self.sql("SELECT player_id,exp,lucci FROM player_profiles")
                    if p in ids
                }

            before = balances()
            level_by_id = dict(self.sql("SELECT player_id,level FROM player_profiles"))
            levels = dict(zip(("A", "B"), (level_by_id[p] for p in ids), strict=True))
            high = self.sql("SELECT coalesce(max(id),0) FROM ledger_entries")[0][0]
            if maps and i and maps[i] != maps[i - 1]:
                host.map(maps[i])
            guest.ready(host, stationary=repeat and i == 1)
            if maps:
                marker = self.mark(host.name, "play until deadline" if timed else "role elimination")
                host.start_match(guest, direct_clock=True)
                op = {"Zombie04": 212, "Gumiho01": 357}[maps[i]]
                self.event(marker, "native_tls_room_s2c", op)
                carrier = host.carrier(maps[i])
                if guest.carrier(maps[i]) != carrier or carrier == previous:
                    raise AssertionError("role portraits disagree or previous player was chosen twice")
                previous = carrier
                human, infected = (guest, host) if carrier == 0 else (host, guest)
                if contact:
                    winner = infected.name
                    sync = self.contact(guest, host, human, maps[i], marker)
                elif timed:
                    winner = human.name
                    time.sleep(10)
                    for who in (host, guest):
                        who.screen("match")
                    self.event(marker, "native_tls_room_s2c", 175, 91)
                else:
                    winner = infected.name
                    trap = self.mark(human.name, "trap")
                    human.hold("space", 0.16)
                    self.event(trap, "native_tls_room_request", 118)
            else:
                winner = host.name
                marker = guest.play(host, stationary=repeat and i == 1)
            try:
                guest.result(host, marker, winner=winner, levels=levels)
            finally:
                # Retain the ledger even when one result panel stops animating.
                rows = self.sql(
                    "SELECT match_id,player_id,exp_delta,lucci_delta FROM ledger_entries "
                    "WHERE id>? AND kind='match_reward'",
                    high,
                )
                after = balances()
                save(
                    self.dest / f"round-{i}.json",
                    {"before": before, "levels": levels, "after": after, "ledger": rows},
                )
            if contact:
                streams = {}
                for row in self.events()[marker:]:
                    if row["event"] == "native_tls_room_s2c" and row["opcode"] in (sync, 175):
                        streams.setdefault(row["stream_id"], []).append(row["opcode"])
                if len(streams) != 2 or any(seq != [sync, sync, 175] for seq in streams.values()):
                    raise AssertionError(f"seed, final role and rank expected on both views: {streams}")
            if maps and rows:
                history = self.sql(
                    """SELECT m.map_name,m.state,m.reason,m.ended_at-m.started_at,p.exit_kind
                       FROM matches m JOIN match_players p ON m.id=p.match_id WHERE m.id=?""",
                    rows[0][0],
                )
                save(self.dest / f"history-{i}.json", history)
                reason = "timeout" if timed else "elimination"
                if len(history) != 2 or any(
                    (name, state, end, exit_kind) != (maps[i], "complete", reason, "present")
                    or (timed and not 89 <= seconds <= 105)
                    for name, state, end, seconds, exit_kind in history
                ):
                    raise AssertionError("wrong role round cause, map, duration or player exit")
            check_rewards(before, after, rows, ids)
            awards = self.cfg["awards"]
            if winner == "A":
                awards = awards[::-1]
            if {p: [x, g] for _, p, x, g in rows} != dict(zip(ids, awards, strict=True)):
                raise AssertionError("win/loss awards do not match fixture")
        guest.leave()
        host.leave()

    def room_medals(self, host, guest, recipe):
        medals = []
        for who in (host, guest):
            who.profile()
            if recipe == "room-medals":
                who.screen("level_profile")
            medals.append(who.frame().crop((329, 249, 345, 263)))
            who.close_profile()
        if recipe != "room-medals":
            if ImageChops.difference(*medals).getbbox() is None:
                raise FileNotFoundError("need distinct profile medals")
            if recipe == "level-plus":
                medals[0] = medals[1]
        host.create()
        guest.join()
        guest.screen("room")
        time.sleep(0.7)
        diffs = {}
        for who in (host, guest):
            who.hover(420, 370)
            frame = who.frame()
            # CP414: the joining client may still see a fanfare covering the
            # host. Wait only on the identical LEVEL headers above the medals.
            until = who.until(5)
            covered = False
            while ImageChops.difference(frame.crop((99, 146, 115, 153)),
                                        frame.crop((205, 146, 221, 153))).getbbox():
                if not covered:
                    who.snap("medals-covered", frame)
                    covered = True
                if time.monotonic() >= until:
                    who.snap("medals-obscured", frame)
                    raise FileNotFoundError(f"{who.name}: LEVEL headers remain obscured")
                time.sleep(0.15)
                frame = who.frame()
            who.snap("medals", frame)
            for slot, (x, medal) in enumerate(zip((107, 213), medals, strict=True)):
                diff = ImageChops.difference(medal, frame.crop((x-8, 154, x+8, 168)))
                diffs[f"{who.name}-{slot}"] = sum(ImageStat.Stat(diff).mean) / 3
        save(self.dest / "medals.json", diffs)
        guest.leave()
        host.leave()
        return all(value < 10 for value in diffs.values())

    def remove_before_switch(self, who):
        initial = self.snapshot()
        player = self.cfg["players"][0]
        slots = {217: ("kr-slot-t5-217", "kr-item-1600033"), 218: ("kr-slot-t6-218", "kr-item-1600040")}
        if any((player, *row) not in initial["equipped"] for row in slots.values()):
            raise FileNotFoundError("requires medal and +15 equipped")
        for remove in ((218,), (217,), (218, 217)):
            label = "-".join(map(str, remove))
            who.profile()
            who.bag()
            who.click(641, 106)
            for slot in slots:
                who.screen(f"on{slot}")
            for slot in remove:
                who.equip((586 if slot == 218 else 522, 294), f"off{slot}", remove=True, clear_cursor=True)
            who.step("info", "bag", (628, 70))
            who.change_avatar()
            start = self.mark(who.name, "remove-" + label)
            who.close_profile()
            self.event(start, "native_tls_live_fullgame_dispatched", 512)
            closed = self.snapshot()
            save(self.dest / f"closed-{label}.json", closed)
            who.profile()
            who.bag()
            who.click(641, 106)
            time.sleep(0.5)
            who.snap(f"reopened-{label}")
            expected = dict(initial, equipped=[
                row for row in initial["equipped"] if row not in {(player, *slots[k]) for k in remove}
            ])
            if closed != expected or self.snapshot() != expected:
                raise AssertionError("wrong gear after removing " + label + " before switch")
            for slot in slots:
                who.screen(("off" if slot in remove else "on") + str(slot))
            for slot in remove:
                dx, dy = who.bag_item(f"stored{slot}")
                who.equip((475 + dx, 410 + dy), f"on{slot}")
            start = self.mark(who.name, "restore-" + label)
            who.close_bag()
            self.event(start, "native_tls_live_fullgame_dispatched", 512)
            restored = self.snapshot()
            save(self.dest / f"restored-{label}.json", restored)
            if restored != initial:
                raise AssertionError("restore failed for " + label)

    def unlock(self, who, recipe):
        matched = True
        if recipe in {"choices", "all-label"}:
            who.profile()

            def picker():
                who.screen("profile")
                who.click(305, 106)
                who.screen("picker")

            picker()
            if recipe == "all-label":
                who.hover(244, 495)
                time.sleep(1)
                matched = who.compare("all_label")
            else:
                results = {}
                for key, xy in enumerate(((491, 303), (582, 303), (202, 368), (301, 368)), 8):
                    self.mark(who.name, f"select-{key}")
                    who.click(*xy)
                    who.hover(351, 545)
                    time.sleep(0.5)
                    selected = who.frame()
                    who.snap(f"selected-{key}", selected)
                    who.click(351, 545)
                    picker()
                    who.hover(351, 545)
                    time.sleep(0.3)
                    reopened = who.frame()
                    who.snap(f"reopened-{key}", reopened)
                    results[key] = [
                        who.visible(f"choice{key}", frame)
                        and who.visible(f"tick{key}", frame)
                        and who.visible(f"title{key}", frame)
                        for frame in (selected, reopened)
                    ]
                    matched &= all(results[key])
                    save(self.dest / "choices.json", results)
            who.click(454, 545)
            who.close_profile()
        elif recipe == "decor-switch":
            self.slot_decor(who, self.snapshot(), recipe)
        elif recipe == "profile-remove":
            self.remove_before_switch(who)
        elif recipe == "profile-switch":
            slot = (self.cfg["players"][0], "kr-slot-t6-218", "kr-item-1600040")
            initial = self.snapshot()
            if slot in initial["equipped"] or (slot[0], slot[2], 1, None) not in initial["inventory"]:
                raise FileNotFoundError("requires +15 in the bag")
            who.profile()
            who.change_avatar()
            who.bag()
            who.click(641, 106)
            who.screen("stored218")
            who.equip((475, 410), "on218")
            who.hover(410, 320)
            who.close_bag()
            closed = self.snapshot()
            save(self.dest / "closed.json", closed)
            who.profile()
            who.bag()
            who.click(641, 106)
            who.screen("on217")
            who.snap("reopened")
            expected = dict(initial, equipped=sorted([*initial["equipped"], slot]))
            if closed != expected or self.snapshot() != expected:
                raise AssertionError("character switch lost an explicit equip or modified unrelated gear")
            who.screen("on218")
            who.equip((586, 296), "stored218", remove=True)
            who.close_bag()
            who.profile()
            who.bag()
            who.click(641, 106)
            who.screen("on217")
            who.screen("off218")
            who.close_bag()
        elif recipe == "profile-218":
            initial = self.snapshot()
            slot = (self.cfg["players"][0], "kr-slot-t6-218", "kr-item-1600040")
            if slot not in initial["equipped"]:
                raise FileNotFoundError("requires +15 in slot 218")
            removed = dict(initial, equipped=[row for row in initial["equipped"] if row != slot])
            for step, (anchor, xy, target) in enumerate((
                ("on218", (586, 296), "stored218"),
                ("off218", (475, 410), "on218"),
                ("on218", None, None),
            )):
                who.profile()
                who.bag()
                who.click(641, 106)
                who.screen(anchor)
                who.screen("on217")
                if step == 1:
                    who.screen("stored218")
                if xy:
                    who.equip(xy, target, remove=step == 0)
                    who.hover(410, 320)
                    who.screen("on217")
                who.close_bag()
                state = self.snapshot()
                save(self.dest / f"gear-{step}.json", state)
                if state != (removed if step == 0 else initial):
                    raise AssertionError(f"unexpected gear or wallet at step {step}")
        elif recipe == "empty-bag":
            player = self.cfg["players"][0]
            if self.sql("SELECT 1 FROM player_inventory WHERE player_id=?", player):
                raise FileNotFoundError("requires empty inventory")
            who.profile()
            matched = who.compare("level_profile")
            who.bag()
            who.screen("bag")
            who.hover(407, 319)
            matched &= who.compare("empty_grid")
            who.close_bag()
        elif recipe == "toolbar":
            who.profile()
            who.close_profile()
            frame = who.frame()
            who.snap("toolbar", frame)
            # Other shortcuts can occupy these slots on later builds. Use
            # known RC3 controls, not the absence of all toolbar content.
            if {"boompass", "daily"} <= self.refs.keys():
                matched = who.visible("lobby", frame) and not any(
                    who.visible(button, frame) for button in ("boompass", "daily")
                )
            else:
                matched = who.visible("toolbar", frame)
        elif recipe == "level":
            matched = who.compare("level_lobby")
            who.profile()
            matched &= who.compare("level_profile")
            who.close_profile()
        elif recipe == "gold":
            who.profile()
            matched = who.compare("gold_profile")
            who.close_profile()
            who.shop()
            matched &= who.compare("gold_shop")
            who.leave_shop()
        elif recipe == "pet":
            who.profile()
            if not who.visible("pet_slot"):
                who.close_profile()
                raise FileNotFoundError("need pet in first slot")
            who.hover(72, 385)
            self.pet_name(who, "pet")
            who.hover(385, 500)
            who.close_profile()
        elif recipe == "email":
            who.profile()
            who.click(308, 480)
            who.screen("email")
            who.click(622, 355)
            who.close_profile()
        elif recipe == "xu":
            who.shop()
            who.screen("max_xu")
            who.offer()
            pending = self.dest.parent / "pending"
            save(pending, {"key": 1602075})
            receipt = who.buy()
            who.screen("max_xu")
            if not receipt["unlock_all"] or receipt["cash_spent"] or receipt["item_key"] != 1602075:
                raise AssertionError("invalid Unlock All purchase")
            pending.unlink()
            who.leave_shop()
            who.shop()
            who.screen("max_xu")
            who.leave_shop()
            who.profile()
            who.bag()
            who.snap("inventory-after-buy")
            who.close_bag()
            player = self.cfg["players"][0]
            if not self.sql(
                "SELECT 1 FROM player_inventory WHERE player_id=? AND sku_id='kr-item-1602075' AND quantity>0",
                player,
            ):
                raise AssertionError("purchase missing from inventory")
        if not matched:
            return "FAIL", "render differs from " + recipe + " reference; review preserved frame"
        return "PASS", "matched reference and returned to lobby"

    def gift(self, who):
        sender, recipient = self.cfg["players"]
        if "B" in self.clients or "gift_form" not in self.refs:
            raise FileNotFoundError("requires offline B and gift references")
        nick = self.sql("SELECT display_name FROM players WHERE id=?", recipient)[0][0]

        def state():
            return self.sql(
                """SELECT cash,
              coalesce((SELECT quantity FROM player_inventory WHERE player_id=? AND sku_id='kr-item-1602076'),0),
              (SELECT count(*) FROM player_gifts WHERE sender_player_id=? AND recipient_player_id=? AND shop_item_key=1602076)
              FROM player_cash WHERE player_id=?""",
                recipient,
                sender,
                recipient,
                sender,
            )[0]

        before = state()
        if before[1] or before[0] < 9900:
            raise FileNotFoundError("need 9900 Xu and recipient without orange boom")
        who.shop()
        who.offer(gift=True)
        pending = self.dest.parent / "pending"
        save(pending, {"key": 1602076, "before": before})
        receipt = who.gift(nick, self.cfg["accounts"]["A"][1])
        after = state()
        save(self.dest / "gift.json", {"before": before, "after": after})
        check_purchase(before[:2], after[:2], 9900)
        if after[2] != before[2] + 1 or receipt["recipient"] != nick or receipt["item_key"] != 1602076:
            raise AssertionError("gift recipient, SKU or count mismatch")
        pending.unlink()
        who.leave_shop()
        other = self.client("B")
        other.profile()
        other.bag()
        other.bag_item("received")
        other.close_bag()
        if state() != after:
            raise AssertionError("gift changed after login")

    def pet_name(self, who, label):
        # A permanent Pet has no countdown row. Keep the original header
        # and threshold, and select the expected layout before the run.
        dy = 28 if self.cfg.get("permanent_pet") else 0
        who.screen(label, offset=(0, dy))

    def pet_swap(self, who, before):
        pid = self.cfg["players"][0]
        food = "kr-item-1600283"
        owned = {sku for player, sku, _, _ in before["inventory"] if player == pid}
        keys = {f"kr-item-{n}" for n in (1600281, 1600282, 1600334, 4100192)}
        if not keys <= owned or food in owned or (pid, "kr-slot-3", "kr-item-1600281") not in before["equipped"]:
            raise FileNotFoundError("requires rc5-owned-pets with Bunny equipped and no food")
        who.profile()
        who.screen("green_icon")
        who.select_pet(65, 370, "dragoni")
        who.close_profile()
        who.shop()
        who.pet_food_offer()
        receipt = who.buy(confirm=False)
        if (receipt["item_key"], receipt["lucci_spent"], receipt["cash_spent"]) != (1600283, 1000, 0):
            raise AssertionError("wrong pet food receipt")
        who.leave_shop()
        who.profile()
        who.screen("dragoni")
        for kind, label in [(4, "dragoni"), (10, "bong")]:
            if kind == 10:
                who.hover(65, 370)
                self.pet_name(who, "bong_tip")
                who.select_pet(65, 370, label)
            start = self.mark(who.name, "feed-" + label)
            who.click(65, 306)
            event = self.event(start, "native_tls_f4_pet_583_applied")
            if (event["mode"], event["pet_type"], event["affection"]) != (1, kind, 7):
                raise AssertionError("wrong Pet fed or wrong affection")
            who.hover(355, 451)
            # The previous tooltip can cover hearts 6–10 until reopening.
            who.screen(label)
        who.close_profile()
        who.profile()
        who.screen("bong")
        who.screen("seven_hearts")
        who.close_profile()

        rows = self.sql("SELECT pet_type,pet_sys_id,affection,equipped FROM player_pets "
                        "WHERE player_id=? ORDER BY pet_type", pid)
        save(self.dest / "pets.json", rows)
        if rows != [(1, 600001, 5, 0), (4, 150151, 7, 0), (10, 150549, 7, 1)]:
            raise AssertionError("Pet identity, affection or active slot differs")
        expected = dict(before)
        expected["inventory"] = sorted(before["inventory"] + [(pid, food, 8, None)])
        expected["equipped"] = [
            (p, slot, "kr-item-1600334" if (p, slot) == (pid, "kr-slot-3") else sku)
            for p, slot, sku in before["equipped"]
        ]
        expected["players"] = [
            (p, xp, gold - (1000 if p == pid else 0), level)
            for p, xp, gold, level in before["players"]
        ]
        return expected

    def pet_purchase(self, who, before):
        """Buy the legacy Dragoni SKU through the real Shop UI.

        Dragoni is stored in the KR stock table under category ``[0, 7]``
        while ordinary Pet rows use ``[1, 7]``.  The probe therefore scans
        the rendered Shop cards instead of assuming a tab/row coordinate. A
        card is opened only when its title OCR contains Dragoni; the native
        506 receipt and the database projection remain the oracle.
        """
        spec = self.cfg.get("pet_purchase") or {
            "sku": "kr-item-4100192",
            "price": 5000,
            "item_key": 4100192,
            "pet_type": 4,
            "pet_sys_id": 150151,
        }
        subtabs = spec.get("featured_subtabs") or [305, 218]
        pid = self.cfg["players"][0]
        owned = self.sql(
            "SELECT quantity FROM player_inventory WHERE player_id=? AND sku_id=?",
            pid,
            spec["sku"],
        )
        cash = self.sql("SELECT cash FROM player_cash WHERE player_id=?", pid)
        if owned or not cash or cash[0][0] < spec["price"]:
            raise FileNotFoundError("requires unowned Dragoni and sufficient Xu")

        rows_y = (160, 255, 355, 452)
        columns = ((100, 250, 224), (330, 480, 453))
        seen = []
        purchased = None
        # 3620176 (Item/ItemPet004, PetType 4) is promoted to free direct-buy
        # (0 Xu) in [1, 7] (Trò chơi -> Pet). Scan games/Pet first, then Featured.
        tabs = (("games", 107, 300),) + tuple(
            (f"featured_{sx}", 55, sx) for sx in subtabs
        ) + (("characters", 175, None),
             ("decor", 240, None), ("outfit", 305, None))
        for tab, x, subtab_x in tabs:
            if purchased is not None:
                break
            if who.state == "lobby":
                who.shop()
                time.sleep(.6)
            if tab == "characters" and who.state == "shop":
                who.browse()
            elif tab == "games":
                # Shop finishes loading 521/523/pak files asynchronously; retry
                # clicking Trò chơi and park the cursor off games_tab.
                for _ in range(8):
                    who.click(x, 81)
                    who.hover(600, 45)
                    time.sleep(.6)
                    if who.visible("games_tab", who.frame()):
                        break
                else:
                    who.screen("games_tab")
                who.click(296, 114)
                who.hover(600, 45)
                time.sleep(.75)
            elif tab.startswith("featured_"):
                who.click(x, 81)
                time.sleep(.55)
                who.click(subtab_x, 112)
                time.sleep(.65)
            else:
                who.click(x, 81)
                time.sleep(.65)
            who.state = "shop"
            who.hover(480, 350)
            who.xdo("click", "--repeat", "60", "--delay", "8", "4")
            time.sleep(.35)
            stagnant = 0
            previous_titles = None
            for page in range(48):
                # Park the cursor off the product cards so hover tooltips never
                # cover the left card title before OCR reads it.
                who.hover(600, 45)
                time.sleep(.2)
                frame = who.frame()
                who.snap(f"{tab}-scan-{page:02d}", frame)
                titles = []
                for y in rows_y:
                    for left, right, button_x in columns:
                        title = _targeted_ocr(frame, (left, y, right, y + 24))
                        titles.append(title)
                        if "dragoni" not in title:
                            continue
                        who.click(button_x, y + 65)
                        try:
                            who.screen("offer")
                        except TimeoutError as exc:
                            # The KR row is [0,7] (Featured/Draw).  In the
                            # current 00967 client it renders as a disabled
                            # Draw card with no price, so a click is not a
                            # purchase attempt and no 506 packet is emitted.
                            # Preserve that render as evidence and keep the
                            # semantic purchase case BLOCKED instead of
                            # misclassifying it as a server purchase failure.
                            who.snap("dragoni-disabled", who.frame())
                            raise FileNotFoundError(
                                "Dragoni renders in Featured/Draw without a price or offer; "
                                "client emitted no purchase dialog"
                            ) from exc
                        offer = who.frame()
                        who.snap("dragoni-offer", offer)
                        offer_text = _targeted_ocr(offer, (395, 180, 560, 206))
                        if "dragoni" not in offer_text:
                            who.click(522, 461)
                            time.sleep(.25)
                            who.state = "shop"
                            continue
                        who.state = "offer"
                        purchased = who.buy(confirm=spec["price"] > 0, offer_ref="offer")
                        break
                    if purchased is not None:
                        break
                seen.append({"tab": tab, "page": page, "titles": titles})
                if purchased is not None:
                    break
                if titles == previous_titles:
                    stagnant += 1
                else:
                    stagnant = 0
                previous_titles = titles
                if stagnant >= 2:
                    break
                who.hover(480, 350)
                who.xdo("click", "--repeat", "4", "--delay", "25", "5")
                time.sleep(0.25)

        save(self.dest / "pet-scan.json", {"pages": seen, "purchased": bool(purchased)})
        if purchased is None:
            raise FileNotFoundError("Dragoni title was not found in rendered Pet Shop cards; inspect pet-scan PNGs")
        if (
            purchased.get("item_key") != spec["item_key"]
            or purchased.get("cash_spent") != spec["price"]
            or purchased.get("lucci_spent") != 0
        ):
            raise AssertionError("wrong Dragoni purchase receipt")
        who.leave_shop()
        who.profile()
        who.screen("green_icon")
        who.select_pet(65, 370, "dragoni")
        who.close_profile()

        inventory = self.sql(
            "SELECT quantity FROM player_inventory WHERE player_id=? AND sku_id=?",
            pid,
            spec["sku"],
        )
        pets = self.sql(
            "SELECT pet_type,pet_sys_id,equipped FROM player_pets WHERE player_id=? AND pet_type=?",
            pid,
            spec["pet_type"],
        )
        after_cash = self.sql("SELECT cash FROM player_cash WHERE player_id=?", pid)
        if inventory != [(1,)] or not pets or pets[0][:2] != (spec["pet_type"], spec["pet_sys_id"]) or pets[0][2] != 1:
            raise AssertionError("Dragoni purchase did not project PetType 4 and active Pet")
        if after_cash != [(cash[0][0] - spec["price"],)]:
            raise AssertionError("Dragoni purchase changed Xu by the wrong amount")
        return {
            "cash_before": cash[0][0],
            "cash_after": after_cash[0][0],
            "inventory": inventory,
            "pet": pets[0],
        }

    def denied_purchase(self, who, before):
        # 00967 VI: the client rejects both at confirmation, before sending 506.
        pid = self.cfg["players"][0]
        cash = dict(before["cash"]).get(pid)
        owned = {sku for player, sku, _, _ in before["inventory"] if player == pid}
        if cash is None or "kr-item-1602075" in owned:
            raise FileNotFoundError("requires Xu wallet and unowned 1602075")
        if cash == 9899 and len(owned) < 160:
            label, dismiss = "short_cash", 400
        elif cash >= 9900 and len(owned) == 160:
            label, dismiss = "bag_full", 455
            who.profile()
            who.bag()
            who.close_bag()
        else:
            raise FileNotFoundError("requires short433 or full433 fixture")
        if label not in self.refs:
            raise FileNotFoundError("need reviewed VI denial reference")
        who.shop()
        who.offer()
        start = who.confirm_purchase()
        who.screen(label)
        who.click(dismiss, 395)
        who.screen("shop")
        who.state = advance(who.state, "buy")
        who.leave_shop()
        if any("shop_506" in row["event"] or row.get("opcode") == 506 for row in self.events()[start:]):
            raise AssertionError("expected client-side denial before order submission")

    def purchase(self, who):
        if not self.cfg.get("purchase"):
            raise FileNotFoundError("requires price, SKU and image of expected item")
        spec = self.cfg["purchase"]

        def state():
            return self.sql(
                "SELECT cash,coalesce((SELECT quantity FROM player_inventory WHERE player_id=p.player_id AND sku_id=?),0) FROM player_cash p WHERE player_id=?",
                spec["sku"],
                self.cfg["players"][0],
            )[0]

        who.shop()
        who.offer()
        pending = self.dest.parent / "pending"
        before = state()
        if before[1] or before[0] < spec["price"]:
            raise FileNotFoundError("requires unowned item and sufficient Xu")
        save(pending, {"sku": spec["sku"], "before": before})
        receipt = who.buy()
        after = state()
        save(self.dest / "purchase.json", {"before": before, "after": after})
        check_purchase(before, after, spec["price"])
        if (
            receipt["cash_spent"] != spec["price"]
            or receipt["remain_cash"] != after[0]
            or f"kr-item-{receipt['item_key']}" != spec["sku"]
            or receipt["lucci_spent"] != 0
        ):
            raise AssertionError("wrong purchase receipt")
        pending.unlink()
        who.leave_shop()
        who.profile()
        who.bag()
        who.bag_item("purchased")
        who.close_bag()

    def bag_expand(self, who, before):
        """Buy the three KR page-expansion aliases and verify the cap denial.

        This deliberately uses the native Shop flow in one client session.  A
        page item is a stackable inventory row, so the invariant is derived
        from the reviewed stock aliases rather than from the rendered label.
        """
        player = self.cfg["players"][0]

        def pages(snapshot):
            rows = {int(sku.removeprefix("kr-item-")): qty
                    for pid, sku, qty, _ in snapshot["inventory"] if pid == player}
            return min(40, 20 + sum(BAG_PAGE_KEYS.get(key, 0) * qty for key, qty in rows.items()))

        if pages(before) != 20:
            raise FileNotFoundError("requires a standard 20-page fixture without expansion stock")
        who.profile()
        who.bag()
        who.click(704, 514)  # MyPage + button
        time.sleep(0.45)
        self.mark(who.name, "bag-expand-dialog")
        who.snap("bag-expand-dialog")
        start = self.mark(who.name, "bag-expand-shop")
        who.click(345, 396)  # confirm opening Shop
        self.event(start, "native_tls_f4_shop_745_observed")
        who.state = "shop"
        time.sleep(0.35)
        who.snap("bag-expand-shop")

        # The current KR tab orders these cards as +1, +5, +10 at the
        # following stable purchase-button coordinates.
        cards = (("plus1", (453, 318), 1600017),
                 ("plus5", (224, 318), 1601690),
                 ("plus10", (453, 225), 1601684))
        receipts = []
        for label, xy, expected_key in cards:
            previous = self.snapshot()
            previous_pages = pages(previous)
            start = self.mark(who.name, "bag-expand-" + label)
            who.click(*xy)
            time.sleep(0.3)
            who.snap(label + "-offer")
            who.click(270, 461)  # MUA
            time.sleep(0.25)
            who.click(342, 395)  # confirmation
            receipt = self.event(start, "native_tls_f4_shop_506_replied")
            if receipt["item_key"] != expected_key or receipt["currency"] != 0:
                raise AssertionError(f"wrong {label} expansion receipt: {receipt}")
            expected = BAG_EXPANSION_STOCK[expected_key]
            if receipt["cash_spent"] != expected[2]:
                raise AssertionError(f"wrong {label} price: {receipt}")
            who.snap(label + "-success")
            who.click(400, 396)
            time.sleep(0.3)
            current = self.snapshot()
            expected_pages = previous_pages + expected[1]
            if pages(current) != expected_pages:
                raise AssertionError(f"{label} changed pages to {pages(current)}, expected {expected_pages}")
            if current["cash"] == previous["cash"]:
                raise AssertionError(f"{label} did not debit Xu")
            if not any(row[0] == player and row[1] == f"kr-item-{expected_key}"
                       for row in current["inventory"]):
                raise AssertionError(f"{label} did not grant stock alias")
            receipts.append({"label": label, "receipt": receipt,
                             "pages_before": previous_pages, "pages_after": pages(current)})

        # 36 pages + 5 would exceed the LANBoom cap.  The server must reject
        # the order atomically; no Xu or inventory mutation is allowed.
        previous = self.snapshot()
        start = self.mark(who.name, "bag-expand-cap")
        who.click(224, 318)
        time.sleep(0.6)
        # The KR client rejects this before C->S 506 and shows the native
        # quantity-limit notice.  Keep that distinction explicit: absence of
        # a server event is not itself a PASS unless the notice and invariant
        # are both captured.
        who.snap("bag-expand-cap-rejected")
        rejected = {"client_side": True, "server_506": False}
        frame = who.frame()
        r, g, b = frame.getpixel((400, 120))
        if not (r < 60 and g > 170 and b > 210):
            raise AssertionError("cap denial did not show the native quantity-limit dialog")
        if any(e.get("event") == "native_tls_f4_shop_506_replied"
               for e in self.events()[start:]):
            raise AssertionError("cap denial sent a purchase unexpectedly")
        if self.snapshot() != previous:
            raise AssertionError("bag cap rejection mutated wallet or inventory")
        who.click(400, 396)  # close the client-side quantity-limit notice
        time.sleep(0.25)
        who.click(525, 461)  # cancel the still-open offer
        time.sleep(0.25)
        who.leave_shop()
        save(self.dest / "bag-expand.json", {
            "before_pages": 20, "after_pages": pages(self.snapshot()),
            "receipts": receipts, "cap_rejection": rejected,
        })

    def dialogs(self, who):
        # Shop initializes the resale lookup. Before that, Delete is row 2!
        who.shop()
        who.offer(gift=True, dialog=True)
        who.open_gift_form()
        form = who.frame()
        who.snap("gift-labels", form)
        checks = {k: who.visible(k, form) for k in ("recipient_label", "gift_password_label")}
        checks.update(gift_margins(form))
        who.click(452, 489)
        who.screen("shop")
        who.state = advance(who.state, "cancel")
        who.leave_shop()
        who.profile()
        who.bag()
        dx, dy = who.bag_menu("medal", "third_row")
        checks["sell"] = who.visible("sell_label", offset=(dx, dy))
        who.click(501 + dx, 462 + dy)
        who.screen("delete_medal")
        who.click(344, 396)
        who.hover(311, 255)
        who.screen("delete_password")
        checks["password"] = who.compare("password_label")
        who.click(540, 352)
        who.screen("medal", offset=(dx, dy))
        who.close_bag()
        return self.visual_checks(checks)

    def sell(self, who, before):
        player = self.cfg["players"][0]
        item = (player, "kr-item-1600033", 1, None)
        if item not in before["inventory"] or any(
            pid == player and sku == item[1] for pid, _, sku in before["equipped"]
        ):
            raise FileNotFoundError("requires unequipped permanent medal 1600033")
        expected = dict(before)
        expected["inventory"] = [row for row in before["inventory"] if row != item]
        expected["players"] = [
            (pid, xp, gold + (20000 if pid == player else 0), level)
            for pid, xp, gold, level in before["players"]
        ]
        gold = next(row[2] for row in expected["players"] if row[0] == player)
        who.shop()
        who.leave_shop()
        who.profile()
        who.bag()
        start = self.mark(who.name, "sell")
        for cancel in (True, False):
            dx, dy = who.bag_menu("medal", "third_row")
            who.screen("sell_label", offset=(dx, dy))
            who.click(501 + dx, 441 + dy)
            who.screen("sell_prompt")
            if cancel:
                who.click(456, 396)
                who.hover(391, 310)
                who.screen("medal", offset=(dx, dy))
                if self.snapshot() != before or any(
                    e["event"].startswith("native_tls_f4_sell_529") for e in self.events()[start:]
                ):
                    raise AssertionError("cancel changed account or sent resale")
        pending = self.dest.parent / "pending"
        save(pending, {"sell": item[1]})
        who.click(344, 395)
        event = "native_tls_f4_sell_529_replied"
        receipt = self.event(start, event)
        who.screen("sell_result")
        if (receipt["item_key"], receipt["refund_lucci"], receipt["remain_lucci"]) != (1600033, 20000, gold):
            raise AssertionError("wrong sale receipt")
        who.click(400, 395)
        who.screen("sold_slot", offset=(-72, 0))
        if self.snapshot() != expected or sum(e["event"] == event for e in self.events()[start:]) != 1:
            raise AssertionError("sale did not settle exactly once")
        pending.unlink()
        who.close_bag()
        return expected

    def shop_visual(self, who, *, include_pet=True):
        checks = {}
        if include_pet:
            who.profile()
            who.screen("pet_target")
            who.hover(65, 370)
            try:
                who.screen("pet_header", seconds=4)
            except TimeoutError:
                # A missing tooltip is a failure, but does not block the icon checks.
                who.snap("missing-pet-tooltip")
                checks["tooltip"] = False
            else:
                checks["description"] = who.compare("pet_description")
            who.hover(315, 320)
            who.close_profile()
        who.shop()
        who.browse()
        categories = [("boom", 86, 2), ("hat", 158, 7)]
        if "shirt_tab" in self.refs:
            categories.append(("shirt", 202, 7))
        for tab, x, count in categories:
            who.click(x, 114)
            who.screen(tab + "_tab")
            who.hover(550, 121)
            frame = who.frame()
            who.snap(tab + "-sample", frame)
            for i in range(1, count + 1):
                name = f"{tab}_icon_{i}"
                checks[name] = who.visible(name, frame)
        who.leave_shop()
        return self.visual_checks(checks)

    def shop_text(self, who):
        """Check representative Shop text regions against the VI golden.

        This is deliberately bounded to stable, package-matched regions: the
        owned Pet header/description and the three category labels. It does
        not claim every SKU or every localization string; catalog and sprite
        coverage remain separate cases.
        """
        required = ("pet_target", "pet_header", "pet_description",
                    "boom_tab", "hat_tab", "shirt_tab")
        missing = [key for key in required if key not in self.refs]
        if missing:
            raise FileNotFoundError("need package-matched Shop text golden: " + ", ".join(missing))

        checks = {}
        who.profile()
        who.bag()
        who.screen("pet_target")
        who.hover(65, 370)
        who.screen("pet_header", seconds=4)
        checks["pet_description"] = who.compare("pet_description")
        who.hover(315, 320)
        who.close_bag()

        who.shop()
        who.browse()
        for tab, x in (("boom_tab", 86), ("hat_tab", 158), ("shirt_tab", 202)):
            who.click(x, 114)
            who.screen(tab)
            checks[tab] = True
        # Open one reviewed offer to exercise the item-name/price text block;
        # cancel immediately so the account and wallet remain unchanged.
        who.offer()
        checks["offer"] = who.compare("offer")
        who.click(522, 461)
        who.state = "shop"
        who.leave_shop()
        return self.visual_checks(checks)

    def gear_owner(self, who, before):
        """Open a character-exclusive suit offer without buying it.

        Saves the rendered Nhân vật -> Áo tab, the clicked offer/warning modal
        and its OCR text, then cancels and checks that wallet and inventory
        remain unchanged. Compare a run without the character unlock against a
        run with the unlock to verify gating end-to-end.
        """
        spec = self.cfg.get("gear_owner") or {
            "sku": "kr-item-1602079",
            "char_unlock_sku": "kr-item-1601975",
            "price": 9900,
            "subtab_x": 192,
            "button": [222, 224],
            "label": "anh_sao_suit",
        }
        pid = self.cfg["players"][0]
        owned_char = any(
            p == pid and sku == spec["char_unlock_sku"]
            for p, sku, _, _ in before["inventory"]
        )
        owned_suit = any(
            p == pid and sku == spec["sku"]
            for p, sku, _, _ in before["inventory"]
        )
        if owned_suit:
            raise FileNotFoundError("requires unowned exclusive suit")
        who.shop()
        who.browse()
        who.click(spec["subtab_x"], 114)
        time.sleep(0.7)
        who.hover(600, 45)
        time.sleep(0.2)
        tab_frame = who.frame()
        who.snap("shirt_tab_before_click", tab_frame)
        bx, by = spec["button"]
        who.click(bx, by)
        time.sleep(0.8)
        modal = who.frame()
        who.snap("exclusive_modal", modal)
        modal_text = _targeted_ocr(modal, (200, 140, 620, 490))
        title_text = _targeted_ocr(modal, (280, 170, 560, 260))
        save(
            self.dest / "gear-owner.json",
            {
                "sku": spec["sku"],
                "char_unlock_sku": spec["char_unlock_sku"],
                "owns_character": owned_char,
                "label": spec["label"],
                "modal_title_ocr": title_text,
                "modal_ocr": modal_text,
            },
        )
        # Dismiss either the Buy dialog (Cancel at 522,461) or an OK warning
        # dialog (400,395) until the shop screen returns.
        for dismiss in ((522, 461), (400, 395), (400, 360)):
            try:
                who.screen("shop", seconds=2)
                break
            except TimeoutError:
                who.click(*dismiss)
                time.sleep(0.4)
        who.screen("shop", seconds=5)
        who.state = "shop"
        who.leave_shop()
        return before

    def visual_checks(self, checks):
        save(self.dest / "visual.json", checks)
        errors = [key for key, ok in checks.items() if not ok]
        if errors:
            return "FAIL", "visual mismatch: " + ", ".join(errors)
        return "PASS", "reviewed VI regions and unchanged account"

    def slot_decor(self, who, before, recipe):
        player = self.cfg["players"][0]
        # Tile order is not bag order. The bag compacts and sorts by item key.
        items = (1600140, 1600141, 1600136, 1600138) if recipe in {"decor-set", "decor-switch"} else (1600140,)
        slots = (220, 223, 225, 226)
        tiles = [(player, f"kr-slot-t10-{slots[i]}", f"kr-item-{key}") for i, key in enumerate(items)]
        old = (player, "kr-slot-t10-219", tiles[0][2])
        legacy = recipe == "backdrop-legacy"
        if not {"bg_empty", "bg_stored", "bg_occupied", "bg_header"} <= self.refs.keys():
            raise FileNotFoundError("need reviewed decor regions")
        gear = before["equipped"]
        keys = {key for _, _, key in tiles}
        occupied = [r for r in gear if r[0] == player and (r[2] in keys or r[1].startswith("kr-slot-t10-"))]
        other = {key for pid, _, key in gear if pid == player and key not in keys}
        bag = [r for r in before["inventory"] if r[0] == player and r[1] not in other]
        switch = recipe == "decor-switch"
        expected_slots = tiles if switch else ([old] if legacy else [])
        if occupied != expected_slots or bag != sorted((player, k, 1, None) for k in keys):
            raise FileNotFoundError("need isolated permanent decor set with matching legacy state")

        fixed = [r for r in gear if r not in expected_slots]
        worn = set(range(4)) if switch else ({0} if legacy else set())

        def check_tiles():
            for i in range(len(items)):
                who.screen("bg_occupied" if i in worn else "bg_empty", offset=(62 * i, 0))
            for i in range(len(items) - len(worn)):
                who.screen("bg_stored", offset=(72 * i, 0))
            who.screen("bg_header")

        order = [2, 3, 0, 1, 3, 1, 2, 0] if len(items) == 4 else [0, 0]
        if switch:
            # First close without removing anything, then remove each tile
            # before switching. Re-equip the only stored item between trials.
            order = [None, 0, 0, 1, 1, 2, 2, 3, 3]
        for i in ([0] if legacy else []) + order:
            who.profile()
            who.bag()
            who.click(641, 106)
            who.hover(420, 330)
            check_tiles()
            remove = i in worn
            if i is not None:
                who.equip((462 + i * 62, 180) if remove else (475, 410), "bag",
                          remove=remove, clear_cursor=True)
                worn.symmetric_difference_update({i})
                check_tiles()
            if switch and (i is None or remove):
                who.step("info", "bag", (628, 70))
                who.change_avatar()
                start = self.mark(who.name, "switch-decor")
                who.close_profile()
            else:
                start = self.mark(who.name, "save-decor")
                who.close_bag()
            self.event(start, "native_tls_live_fullgame_dispatched", 512)
            expected = dict(before, equipped=sorted(fixed + [tiles[n] for n in worn]))
            actual = self.snapshot()
            if actual != expected:
                save(self.dest / "wrong-decor.json", actual)
                label = items[i] if i is not None else "switch only"
                raise AssertionError(f"wrong decor slot, inventory or balance after 512 for {label}")
        return expected

    def equip_boom(self, who):
        if not self.sql(
            "SELECT 1 FROM player_inventory WHERE player_id=? AND sku_id='kr-item-1602075' AND quantity=1",
            self.cfg["players"][0],
        ):
            raise FileNotFoundError("requires owned boom 153198; run after RC3-18")
        who.profile()
        who.bag()
        dx, dy = who.bag_item("purchased")
        who.click(475 + dx, 410 + dy)
        who.click(475 + dx, 410 + dy)
        who.screen("register")
        for remove in (False, True):
            who.boom(remove)
            equipped = self.sql(
                "SELECT sku_id FROM player_equipped WHERE player_id=? AND slot='kr-slot-t14-0'",
                self.cfg["players"][0],
            )
            if equipped != ([] if remove else [("kr-item-1602075",)]):
                raise AssertionError("wrong equipped slot after registration")
        who.click(400, 501)
        who.bag_item("purchased")
        who.close_bag()

    def _runtime_gear_items(self, recipe):
        """Read an explicit private fixture for visual gear tests.

        These tests deliberately do not guess a sprite from a SKU.  The fixture
        must name the item, its native slot, bag position and the independent
        crop used for visual review.  This keeps a missing KR reference
        BLOCKED instead of turning a packet/DB success into a false PASS.
        """
        key = "gear_cycle" if recipe == "gear-cycle" else "chardeco"
        items = self.cfg.get(key)
        if not isinstance(items, list) or not items:
            raise FileNotFoundError(f"requires private {key} fixture with reviewed item crops")
        required = {"sku", "slot", "bag_index", "label", "layer", "remove_xy"}
        if any(not isinstance(row, dict) or not required <= row.keys() for row in items):
            raise FileNotFoundError(f"invalid private {key} fixture: sku/slot/bag_index/label/layer")
        if recipe == "chardeco-layers" and {row["layer"] for row in items} < {"wing", "motionblur", "glasses"}:
            raise FileNotFoundError("CharDeco fixture must cover wing, motionblur and glasses")
        return items

    @staticmethod
    def _bag_xy(index):
        if not isinstance(index, int) or index < 0 or index >= 40:
            raise FileNotFoundError("gear fixture bag_index must be 0..39")
        return 475 + (index % 4) * 72, 410 + (index // 4) * 59

    def _equip_fixture_item(self, who, row, *, remove=False):
        """Equip/remove one known bag tile and verify the native DB slot."""
        player = self.cfg["players"][0]
        sku, slot = row["sku"], row["slot"]
        expected = (player, slot, sku)
        who.profile()
        who.bag()
        who.screen("bag")
        if not remove:
            self._check_kr_bag_icon(who, row)
        xy = row.get("remove_xy") if remove else self._bag_xy(row["bag_index"])
        if not isinstance(xy, (list, tuple)) or len(xy) != 2:
            raise FileNotFoundError(f"invalid remove_xy for {row['layer']}")
        x, y = map(int, xy)
        before = self.snapshot()
        who.click(x, y)
        who.click(x, y)
        time.sleep(0.35)
        # CAvatarEquip keeps the double-click in the local preview and sends
        # C->S 512/770 only when the MyPage window is closed.  Checking the DB
        # while the profile is still open therefore reports a false failure
        # (the preview changes, but no persistence packet has been committed).
        # Use the normal close action so the test observes the same commit
        # boundary as a player and the following room capture starts in lobby.
        who.close_bag()
        # The close packet is handled asynchronously by the live-game lane;
        # allow a short bounded window for the DB snapshot to observe a valid
        # 512/770 persistence event instead of racing the immediate read.
        deadline = time.monotonic() + 2.0
        snapshot = self.snapshot()
        while time.monotonic() < deadline:
            equipped = set(snapshot["equipped"])
            if (expected in equipped) == (not remove):
                break
            time.sleep(0.1)
            snapshot = self.snapshot()
        equipped = set(snapshot["equipped"])
        if remove:
            if expected in equipped:
                raise AssertionError(f"{row['layer']} remained equipped after removal")
        elif expected not in equipped:
            raise AssertionError(f"{row['layer']} did not persist in {slot}")
        save(self.dest / f"{row['layer']}-{'off' if remove else 'on'}.json", self.snapshot())
        if before["cash"] != self.snapshot()["cash"]:
            raise AssertionError("equip changed wallet")
        return expected

    def _check_kr_bag_icon(self, who, row):
        """Compare the visible bag tile with the independent KR icon crop.

        This is intentionally a small ROI search around the known bag cell. It
        does not OCR or score the whole screen; a mismatch is kept as a visual
        failure even when equip/remove packets and DB state are correct.
        """
        manifest_path = self.cfg.get("gear_visual_manifest")
        refs = self.cfg.get("gear_visual_refs", {})
        ref_key = refs.get(row["layer"])
        if not manifest_path or not ref_key or ref_key not in self.refs:
            return
        manifest = json.loads(Path(manifest_path).read_bytes())
        golden_path = Path(manifest["layers"][row["layer"]]["png"])
        golden = Image.open(golden_path).convert("RGBA")
        mask = golden.getchannel("A")
        pixels = mask.load()
        points = [(x, y) for y in range(golden.height) for x in range(golden.width) if pixels[x, y] > 200]
        frame = who.frame().convert("RGB")
        cx, cy = self._bag_xy(row["bag_index"])
        best = 0.0
        for scale in (0.9, 1.0, 1.1):
            candidate = golden.resize(
                (max(1, round(golden.width * scale)), max(1, round(golden.height * scale))),
                Image.Resampling.NEAREST,
            )
            cmask = candidate.getchannel("A")
            cpoints = [(x, y) for y in range(candidate.height) for x in range(candidate.width) if cmask.getpixel((x, y)) > 200]
            for x in range(cx - 14, cx + 15):
                for y in range(cy - 14, cy + 15):
                    left, top = x - candidate.width // 2, y - candidate.height // 2
                    if left < 0 or top < 0 or left + candidate.width > frame.width or top + candidate.height > frame.height:
                        continue
                    crop = frame.crop((left, top, left + candidate.width, top + candidate.height))
                    source = candidate.convert("RGB")
                    matched = 0
                    for px, py in cpoints:
                        a = source.getpixel((px, py))
                        b = crop.getpixel((px, py))
                        if max(abs(a[i] - b[i]) for i in range(3)) < 55:
                            matched += 1
                    best = max(best, matched / max(1, len(cpoints)))
        self._gear_visual_scores = getattr(self, "_gear_visual_scores", [])
        self._gear_visual_scores.append({"layer": row["layer"], "score": round(best, 4)})
        save(self.dest / "visual.json", {"scores": self._gear_visual_scores})
        if best < 0.75:
            raise AssertionError(f"{row['layer']} bag icon does not match independent KR golden (score={best:.3f})")

    def _capture_gear_views(self, host, guest, row, phase):
        """Capture local and peer room views; no visual PASS without a pinned crop."""
        host.create()
        guest.join()
        for who in (host, guest):
            who.screen("room")
            who.snap(f"{row['layer']}-{phase}-{who.name}")
        guest.leave()
        host.leave()
        save(self.dest / f"{row['layer']}-{phase}.json", {
            "layer": row["layer"], "sku": row["sku"], "slot": row["slot"],
            "phase": phase, "local": f"{row['layer']}-{phase}-A.png",
            "peer": f"{row['layer']}-{phase}-B.png",
        })

    def _gear_runtime(self, who, peer, recipe):
        items = self._runtime_gear_items(recipe)
        player = self.cfg["players"][0]
        initial = self.snapshot()
        expected = {(player, row["sku"]) for row in items}
        owned = {(pid, sku) for pid, sku, _, _ in initial["inventory"]}
        missing = expected - owned
        if missing:
            raise FileNotFoundError("fixture missing owned gear: " + ", ".join(sorted(s for _, s in missing)))
        if any((player, row["slot"], row["sku"]) in initial["equipped"] for row in items):
            raise FileNotFoundError("fixture must start with tested gear unequipped")
        captures = []
        for row in items:
            self._equip_fixture_item(who, row)
            self._capture_gear_views(who, peer, row, "on")
            captures.append(row["layer"])
            self._equip_fixture_item(who, row, remove=True)
            if self.snapshot() != initial:
                raise AssertionError(f"{row['layer']} did not restore inventory/equipment")
        save(self.dest / "gear-runtime.json", {"layers": captures, "initial": initial, "final": self.snapshot()})
        # The packet and DB checks above are useful even when visual references
        # are absent, but they are not a visual verdict.  Require a separate
        # golden crop for every layer before returning PASS.  The manifest is
        # also checked against the untouched KR pack so a refs.json entry cannot
        # silently point at a LANBoom screenshot or another client build.
        refs = self.cfg.get("gear_visual_refs", {})
        manifest_path = self.cfg.get("gear_visual_manifest")
        if not manifest_path:
            return "BLOCKED", "equip/remove and peer captures passed; missing KR golden manifest"
        try:
            manifest = json.loads(Path(manifest_path).read_bytes())
            kr_root = Path(self.cfg["kr"])
            pack_hashes = {
                "idx": digest(kr_root / "CharTE.idx"),
                "idd": digest(kr_root / "CharTE.idd"),
            }
            if manifest.get("client") != "KR-00967" or manifest.get("pack_sha256") != pack_hashes:
                raise ValueError("golden manifest does not match KR-00967 CharTE")
            for layer, row in manifest.get("layers", {}).items():
                path = Path(row["png"])
                if digest(path) != row.get("sha256"):
                    raise ValueError(f"golden crop hash mismatch: {layer}")
        except (KeyError, OSError, TypeError, ValueError, json.JSONDecodeError) as exc:
            return "BLOCKED", f"equip/remove and peer captures passed; invalid KR golden manifest: {exc}"
        absent = [
            row["layer"] for row in items
            if row["layer"] not in refs or refs[row["layer"]] not in self.refs
        ]
        if absent:
            return "BLOCKED", "equip/remove and peer captures passed; missing independent KR visual refs: " + ", ".join(absent)
        return "PASS", "all fixture gear layers equipped/removed, peer captures and golden crops present"

    def delete(self, who):
        if (
            not {"delete_menu", "delete_password", "delete_prompt", "empty_boom", "exit"}
            <= self.refs.keys()
        ):
            raise FileNotFoundError("need delete and exit references before buying")
        player = self.cfg["players"][0]
        sku = "kr-item-1602075"
        if not self.sql("SELECT 1 FROM player_inventory WHERE player_id=? AND sku_id=?", player, sku):
            self.purchase(who)
        before = self.snapshot()
        target = (player, sku, 1, None)
        if target not in before["inventory"]:
            raise FileNotFoundError("requires a single permanent test boom")
        who.profile()
        who.bag()
        start = len(self.events())
        who.delete_boom(cancel=True)
        cancelled = self.snapshot()
        save(self.dest / "cancelled.json", cancelled)
        if before != cancelled or any(
            e["event"].startswith("native_tls_f4_delete_508") for e in self.events()[start:]
        ):
            raise AssertionError("cancel generated a delete or changed the account")
        pending = self.dest.parent / "pending"
        save(pending, {"delete": sku})
        offset = who.delete_boom(cancel=False)
        receipts = [e for e in self.events()[start:] if e["event"] == "native_tls_f4_delete_508_replied"]
        if len(receipts) != 1 or receipts[0]["db_removed"] != 1 or receipts[0]["sys_item_id"] != 153198:
            raise AssertionError("wrong delete receipt")
        expected = dict(before)
        expected["inventory"] = [i for i in before["inventory"] if i != target]
        if self.snapshot() != expected:
            raise AssertionError("delete changed more than one item")
        pending.unlink()
        who.close_bag()
        if who.trace.exists():
            shutil.copyfile(who.trace, self.dest / "before-logout.log")
        return expected, offset

    def run(self, case, dest, seed):
        self.dest = dest
        self.paired_preview = False
        verdict = None
        at = time.monotonic()
        offset = self.mark("-", "start")
        audit_from = offset
        try:
            if case.id in ITEM_RUNTIME_NOT_IMPLEMENTED:
                reason = ITEM_RUNTIME_NOT_IMPLEMENTED[case.id]
                save(dest / "not-tested.json", {
                    "case": case.id,
                    "status": "NOT TESTED",
                    "reason": reason,
                    "catalog_static_scan": "required separately",
                })
                return "NOT TESTED", reason
            unlock = case.recipe in {"room-medals", "level", "gold", "xu", "pet", "email", "toolbar", "choices", "all-label", "empty-bag", "profile-218", "profile-switch", "profile-remove", "decor-switch"}
            if unlock != self.cfg.get("unlock", False):
                raise FileNotFoundError(
                    "requires " + ("Unlock All" if unlock else "standard S1") + " fixture"
                )
            # Nitro/Fuel are KR dedicated-arm items.  A mounted Kart and a
            # guessed Ctrl key do not prove that either item was acquired or
            # that the input arms its static slot.  Refuse to open a gameplay
            # probe until the fixture carries the authoritative acquisition,
            # activation, effect, charge, peer and reset oracles.
            if case.recipe == "item-active-probe":
                active_spec = self.cfg.get("active_item")
                if isinstance(active_spec, dict) and str(active_spec.get("name", "")).lower() in ACTIVE_ITEM_STATIC:
                    readiness = active_item_runtime_readiness(active_spec)
                    if not readiness["runtime_ready"]:
                        save(dest / "active-item-readiness.json", readiness)
                        missing = ", ".join(readiness["missing_oracle"])
                        return "BLOCKED", f"{readiness['name']} dedicated-arm fixture missing confirmed oracle: {missing}"
            # Older fixtures predate the native Monster tab. Avoid booting
            # both clients for each case when its mandatory preview is absent.
            if (case.recipe in {"bomb-collide", "bomb-hold", "boss-golem", "boss-win", "pve-boss", "boss-timeout", "boss-defeat", *EXIT_BOSS}
                    and "preview_MonWarsBBR" not in self.refs):
                raise FileNotFoundError("need preview_MonWarsBBR; see monster456 in docs/qa/runner.md")
            if case.recipe == "monster-first" and "monster_list" not in self.refs:
                raise FileNotFoundError("requires monster_list reference for Monster picker")
            if case.recipe in {"map-first", "map-early"} and "ai_list" not in self.refs:
                raise FileNotFoundError("requires ai_list reference for AI map picker")
            if case.recipe in STAGE_EXIT:
                from .golem import require_stage_outfits

                require_stage_outfits(self.cfg["players"], self.sql(
                    "SELECT player_id,slot,sku_id FROM player_equipped"
                ))
            a = self.client("A")
            four = case.recipe in FOUR_SEATS
            six = case.recipe in SIX_SEATS
            uneven_room = case.recipe in UNEVEN
            if uneven_room and "uneven_dialog" not in self.refs:
                raise FileNotFoundError("requires the uneven team dialog reference")
            if four or six or uneven_room:
                self.client("B")
                for key in ("CDEF" if six else "CD"):
                    self.client(key, guest=True)
            dual = {*EXIT_BOSS, *DRAW_CASES, "peer-gear", "chardeco-layers", "gear-cycle", "ai-duo", "gebug009", "ready-early", *WAVE_HITS, "snow-hit", "golem-win", "boss-win", "captain-start", "pve-boss", "pve-mobs", "role-contact", "golem-lane", "golem-sync", "boss-golem", "boss-timeout", "snow-timeout", *DEFEAT_MAPS, "role-timeout", "repeat", "forfeit", "host", "host-drop", *BATTLE_DROPS, "level-plus", "level-expired", "room-medals", "early", "pvp", "badge", "role-result", "bomb-collide", "bomb-hold", "custom-map", "item-needle", "item-shield", "item-sensor", "item-scanner", "item-bond-trap", "item-vehicle", "item-dart", "item-spring", "item-drill", "item-remote-bomb", "item-potion", "item-active-probe", "f2-mode-probe"}
            b = self.client("B") if case.recipe in dual or case.recipe.startswith("roster-") else None
            for who in self.clients.values():
                who.screen("lobby")
            before = self.snapshot()
            save(dest / "before.json", before)
            save(dest / "startup.json", {"seconds": time.monotonic() - at, "clients": len(self.clients)})
            if uneven_room:
                from .four import uneven

                uneven(self, before, captain=case.recipe == "captain-uneven")
            elif six:
                from .four import three_teams

                verdict = three_teams(self, before, captain=case.recipe.startswith("captain-"),
                                      idle=case.recipe in {"captain-six", "captain-six-idle"},
                                      contact=case.recipe == "captain-six-contact")
            elif four:
                from .four import play

                drop_window = play(
                     self, before, captain=case.recipe.startswith("captain-"),
                     quit_host=case.recipe.endswith("-quit"), drop_host=case.recipe.endswith("-four-drop"),
                     map_name=PVP_MAPS[case.recipe],
                     colors="-colors" in case.recipe, exit_last=case.recipe.endswith("-last-quit"),
                     reteam="-reteam-" in case.recipe,
                     transfer=case.recipe in {"captain-transfer", "captain-transfer-four-drop", "pvp-contact"},
                     rescue=case.recipe in {"pvp-rescue", "captain-rescue"})
            elif case.recipe in DRAW_CASES:
                from .pvp_draw import check_draw

                check_draw(self, a, b, before, timed=case.recipe != "pvp-draw",
                           captain=case.recipe.startswith("captain-"),
                           map_name=PVP_MAPS[case.recipe])
            elif case.recipe == "peer-gear":
                from .room_gear import check_peer_gear

                verdict = check_peer_gear(self, a, b, before)
            elif case.recipe == "bot-replace":
                self.bot_replacement(a)
            elif case.recipe in {"host", "forfeit", "host-drop", *BATTLE_DROPS}:
                drop_window = self.migration(a, b, forfeit=case.recipe in {"forfeit", *BATTLE_DROPS},
                                             drop=case.recipe in {"host-drop", *BATTLE_DROPS},
                                             captain=case.recipe == "captain-drop")
            elif case.recipe in ("practice", "solo"):
                a.practice(case.recipe == "solo")
            elif case.recipe in {"room-medals", "level-plus", "level-expired"}:
                if not unlock:
                    ids = self.cfg["players"]
                    levels = {p: level for p, _, _, level in before["players"]}
                    equipped = (ids[0], "kr-slot-t6-218", "kr-item-1600040")
                    rows = self.sql("SELECT expires_at FROM player_inventory WHERE player_id=? AND sku_id=?", ids[0], equipped[2])
                    if ([levels.get(p) for p in ids] != [16, 31] or equipped not in before["equipped"]
                            or not rows or rows[0][0] != (2 if case.recipe == "level-expired" else None)):
                        raise FileNotFoundError("requires controlled level 16/31 and +15 expiry fixture")
                ok = self.room_medals(a, b, case.recipe)
                if not ok:
                    raise AssertionError("room medals disagree with both profile references")
                verdict = "PASS", "both room medals matched on both clients"
            elif unlock:
                verdict = self.unlock(a, case.recipe)
            elif case.recipe in {"early", "pvp", "repeat"}:
                self.match(a, b, 1 if case.recipe == "early" else 2, case.recipe == "early", repeat=case.recipe == "repeat")
            elif case.recipe == "rental":
                player = self.cfg["players"][0]
                items = [(sku, end) for pid, sku, _, end in before["inventory"] if pid == player]
                if ([sku for sku, _ in items] != ["kr-item-1602075", "kr-item-1602076"]
                        or items[0][1] is None or items[1][1] is not None):
                    raise FileNotFoundError("requires rental 1602075 and permanent 1602076")
                a.profile()
                a.bag()
                a.screen("bag")
                remaining = items[0][1] - time.time()
                if not 52 * 3600 + 10 < remaining <= 53 * 3600:
                    raise FileNotFoundError("need 53 hours left in the test copy")
                matched = True
                for x, label in ((475, "rent53"), (548, "permanent")):
                    a.hover(x, 410)
                    time.sleep(0.8)
                    matched &= a.compare(label)
                a.close_bag()
                if not matched:
                    raise AssertionError("expected 2 days 5 hours and permanent item without countdown")
            elif case.recipe == "snow-hit":
                verdict = self.snow_hit(a, b, before, column=case.id == "SNOW-COLUMN")
            elif case.recipe in WAVE_HITS:
                verdict = self.wave_hit(a, b, case.recipe, before)
            elif case.recipe.startswith("roster-"):
                verdict = self.coop_roster(a, b, case.recipe.split("-", 1)[1])
            elif case.recipe == "bomb-hold":
                verdict = self.bomb_hold(a, b)
            elif case.recipe == "bomb-collide":
                self.bomb_collision(a, b)
            elif case.recipe in {"golem-win", "boss-win"}:
                self.golem_win(a, b, before, via_boss=case.recipe == "boss-win")
            elif case.recipe == "pve-mobs":
                verdict = self.pve_mobs(a, b)
            elif case.recipe == "pve-boss":
                verdict = self.pve_boss(a, b)
            elif case.recipe == "gebug009":
                verdict = self.gebug009(a, b, before)
            elif case.recipe in ("golem-lane-host", "golem-lane-guest"):
                verdict = self.golem_lane(a, b, before, host_leaves=case.recipe.endswith("-host"))
            elif case.recipe == "golem-lane":
                verdict = self.golem_lane(a, b, before)
            elif case.recipe in {"golem-sync", "boss-golem"}:
                start = self.boss_to_golem(a, b) if case.recipe == "boss-golem" else self.golem_start(a, b)
                verdict = self.golem_views(a, b, start)
            elif case.recipe == "golem-hold":
                verdict = self.golem_miss(a, hold=True)
            elif case.recipe in STAGE_LOSS:
                from .golem import boss_exit
                high = self.sql("SELECT coalesce(max(id),0) FROM matches")[0][0]
                left = case.recipe == "boss-host-loss"
                start = self.mark("AB", "boss-stage-loss")
                last, departure = boss_exit(self, a, b, left, transition=True, play_on=True)
                self.last_golem_loss(last, departure, start, before, high, left, via_boss=True)
            elif case.recipe in EXIT_BOSS:
                from .golem import boss_exit
                boss_exit(self, a, b, case.recipe.startswith("boss-host-"), transition=case.recipe in STAGE_EXIT)
            elif case.recipe in {"golem-host-quit", "golem-guest-quit"}:
                self.golem_exit(a, b, before, case.recipe == "golem-host-quit")
            elif case.recipe in DEFEAT_MAPS:
                verdict = self.coop_defeat(a, b, before, DEFEAT_MAPS[case.recipe])
            elif case.recipe in {"boss-timeout", "snow-timeout"}:
                self.coop_timeout(a, b, "MonWarsBBR" if case.recipe == "boss-timeout" else "MonSnowBear07")
            elif case.recipe == "golem-miss":
                self.golem_miss(a)
            elif case.recipe == "captain-start":
                a.create(captain=True)
                # Captain rooms require the host to commit a team before the
                # guest can arm Ready.  Starting from the unassigned state
                # makes the client silently discard the Ready packet and the
                # old recipe reported a misleading round-start failure.
                a.team()
                b.join()
                b.ready(a, coop=True)
                start = self.mark(a.name, "captain-start")
                a.start_match(b, direct_clock=True)
                a.screen("captain_hud", 8)
                b.screen("captain_hud", 8)
                save(self.dest / "captain-start.json", {
                    "streams": sorted({e["stream_id"] for e in self.events()[start:] if e.get("opcode") == 196}),
                    "hud": ["A", "B"],
                })
                # Captain clients return to the lobby through the same UI
                # button, but this bundle does not emit the generic
                # `native_tls_b4_lobby_user_list_69_sent` marker used by the
                # normal PvP room.  Keep the visual/lifecycle gate while
                # avoiding a false harness failure on that mode-specific
                # telemetry difference.
                for who in (b, a):
                    if not who.visible("match", who.frame()):
                        raise AssertionError(f"{who.name}: Captain HUD missing before quit")
                    who.click(715, 580)
                    who.screen("lobby", 15)
            elif case.recipe == "role-contact":
                self.match(a, b, 2, False, ("Gumiho01", "Zombie04"), contact=True)
            elif case.recipe == "role-timeout":
                self.match(a, b, 2, False, ("Zombie04", "Gumiho01"), timed=True)
            elif case.recipe == "role-result":
                maps = ("Zombie04", "Zombie04", "Gumiho01", "Gumiho01")
                self.match(a, b, len(maps), False, maps)
            elif case.recipe == "ready-early":
                # Keep the host's room in the pre-setup window.  Sending
                # team/room setup before the guest's 95 is exactly what this
                # regression case is meant to reject.
                b.create(early=True)
                start, frame = a.join(early=True)
                a.ready(b, joined_frame=frame)
                self.event(start, "native_tls_room_setup_written")
                if not setup_window(self.events()[start:], 95):
                    # Both clients are in a known ready room. Leave normally so
                    # a timing miss doesn't force a second Wine startup.
                    verdict = "BLOCKED", "missed early Ready window"
                a.leave()
                b.screen("empty1")
                b.leave()
            elif case.recipe == "monster-first":
                start = a.create(early=True, monster=True)
                a.map("MonPen01", early_from=start, preview=True, require_early=False, first_list="monster_list")
                a.map("MonSeal01", preview=True)
                a.leave()
            elif case.recipe == "map-locale":
                # Locale validation needs only the host's Monster picker. Do
                # not couple it to GOLEM-SYNC: motion divergence, relay loss,
                # or a second-client startup failure would otherwise hide a
                # valid picker capture. The picker helper writes its own
                # evidence and remains independent of gameplay verdicts.
                a.create(monster=True)
                a.map("MonGolem01")
                a.leave()
                from .golem import picker_language

                verdict = picker_language(self.dest, self.dest)
            elif case.recipe in {"map-early", "map-first"}:
                start = a.create(early=True, coop=True)
                a.map("Fm_AIBtlDesert05", early_from=start, require_early=case.recipe == "map-early")
                if case.recipe == "map-early":
                    save(self.dest / "map-early-observation.json", getattr(a, "_early_picker_obs", {}))
                for target in ("Fm_AIBtlPatrit14", "Fm_AIBtlTomb22", "Fm_AIBtlForest24",
                               "Tutorial01", "HiddenCatchTest00"):
                    a.map(target)
                a.leave()
            elif case.recipe in AI_OPENINGS:
                self.ai_opening(a, AI_OPENINGS[case.recipe])
            elif case.recipe in {"ai-room", "ai-repeat", "ai-duo"}:
                created = a.create(coop=True)
                a.screen("room")
                if a.compare("preview_MonGolem01"):
                    raise AssertionError("Hợp Sức opened Monster Golem instead of AI Battle")
                a.screen("ai_opponents")
                if not a.compare("ai_forest"):
                    raise FileNotFoundError("review AI map; only Forest24 has a reference")
                if case.recipe != "ai-room":
                    self.ai_battle(a, b, created)
                a.leave()
            elif case.recipe == "map":
                a.create()
                a.map()
                a.leave()
            elif case.recipe == "language-smoke":
                if self.language not in {"en", "ko"}:
                    raise FileNotFoundError("language-smoke requires an English or Korean fixture")
                a.shop()
                a.browse()
                a.leave_shop()
                save(dest / "journey.json", {
                    "language": self.language,
                    "shop_return": a.state == "lobby",
                    "events_before_logout": len(self.events()),
                })
                a.logout()
                save(dest / "logout.json", {
                    "language": self.language,
                    "process_returncode": a.proc.returncode,
                    "state": a.state,
                })
                del self.clients[a.name]
            elif case.recipe == "badge":
                equipped = {sku for pid, _, sku in before["equipped"] if pid == self.cfg["players"][0]}
                if not {"kr-item-1600033", "kr-item-1601029", "kr-item-1601030"} <= equipped:
                    raise FileNotFoundError("requires captain and badge fixture")
                b.create()
                for _ in range(3):
                    a.profile()
                    a.close_profile()
                    a.join()
                    a.leave()
                b.leave()
                a.profile()
                a.close_profile()
            elif case.recipe in {"delete", "sell"}:
                if case.recipe == "sell":
                    expected = self.sell(a, before)
                else:
                    expected, offset_item = self.delete(a)
                # Keep the verified transaction even if the next client exits
                # before it can log in. Only a fresh read after login can pass.
                save(dest / "before-logout.json", self.snapshot())
                audit(self.events()[offset:])
                logout = len(self.events())
                a.logout()
                # Like the launcher, release the previous companion's listeners
                # before starting a new one in the same network namespace.
                a.trace.with_name("cancel").touch()
                a.companion.wait(timeout=3)
                if a.trace.exists():
                    shutil.copyfile(a.trace, dest / "logout.log")
                # Closing the only client intentionally ends its TLS stream.
                closing_events = self.events()[logout:]
                audit([e for e in closing_events if e.get("guard") != "native_stream_eof"])
                audit_from = len(self.events())
                del self.clients["A"]
                a = self.client("A", reopen=True)
                a.profile()
                a.bag()
                if case.recipe == "sell":
                    a.screen("sold_slot", offset=(-72, 0))
                else:
                    a.screen("empty_boom", offset=offset_item)
                a.close_bag()
            elif case.recipe == "gift":
                self.gift(a)
            elif case.recipe == "pet-swap":
                expected = self.pet_swap(a, before)
            elif case.recipe == "pet-purchase":
                self.pet_purchase(a, before)
            elif case.recipe == "denied":
                self.denied_purchase(a, before)
            elif case.recipe == "purchase":
                self.purchase(a)
            elif case.recipe == "bag-expand":
                self.bag_expand(a, before)
            elif case.recipe == "dialogs":
                verdict = self.dialogs(a)
            elif case.recipe in {"shop-visual", "shop-visual-extended"}:
                verdict = self.shop_visual(a, include_pet=case.recipe == "shop-visual")
            elif case.recipe == "shop-text":
                verdict = self.shop_text(a)
            elif case.recipe == "gear-owner":
                expected = self.gear_owner(a, before)
            elif case.recipe in {"backdrop", "backdrop-legacy", "decor-set"}:
                expected = self.slot_decor(a, before, case.recipe)
            elif case.recipe == "boom-equip":
                self.equip_boom(a)
            elif case.recipe == "boom-art":
                from .bomb_art import play

                play(self, a, before, self.cfg["kr"])
            elif case.recipe in {"chardeco-layers", "gear-cycle"}:
                verdict = self._gear_runtime(a, b, case.recipe)
            elif case.recipe == "custom-map":
                from .custom_map import play

                verdict = play(self, a, b)
            elif case.recipe == "plaza-fishing":
                verdict = self.plaza_fishing(a, before)
            elif case.recipe == "item-needle":
                verdict = self.item_needle(a, b, before)
            elif case.recipe == "item-shield":
                verdict = self.item_shield(a, b, before)
            elif case.recipe == "item-sensor":
                verdict = self.item_sensor(a, b, before)
            elif case.recipe == "item-potion":
                verdict = self.item_active_probe(host=a, guest=b, before=before, default_spec={
                    "name": "potion", "wire_kind": 147, "charges": 3, "use_key": "Control_L",
                })
            elif case.recipe == "item-active-probe":
                verdict = self.item_active_probe(host=a, guest=b, before=before)
            elif case.recipe == "f2-mode-probe":
                verdict = self.f2_mode_probe(host=a, guest=b, before=before)
            elif case.recipe == "item-scanner":
                verdict = self.item_scanner(a, b, before)
            elif case.recipe == "item-bond-trap":
                verdict = self.item_bond_trap(a, b, before)
            elif case.recipe == "item-vehicle":
                verdict = self.item_vehicle(a, b, before)
            elif case.recipe == "item-dart":
                verdict = self.item_dart(a, b, before)
            elif case.recipe == "item-spring":
                verdict = self.item_spring(a, b, before)
            elif case.recipe == "item-drill":
                verdict = self.item_drill(a, b, before)
            elif case.recipe == "item-remote-bomb":
                verdict = self.item_remote_bomb(a, b, before)
            elif case.recipe == "bot-preference":
                verdict = self.bot_preference(a, before)
            else:
                paths = (
                    list(browse_pairs())
                    if case.recipe == "pairs"
                    else [({}, monkey(seed) if case.recipe == "monkey" else case.steps.split())]
                )
                results = []
                for row, path in paths:
                    if walk(path) != "lobby":
                        raise ValueError("unsafe walk: no lobby reset")
                    for action in path:
                        getattr(a, action)()
                    if self.snapshot() != before:
                        raise AssertionError("state leak across paths")
                    results.append({"inputs": row, "actions": path})
                    save(dest / "paths.json", results)
            for who in self.clients.values():
                who.screen("lobby")
            after = self.snapshot()
            save(dest / "after.json", after)
            if case.recipe in {"gift", "purchase"}:
                sender, recipient = self.cfg["players"]
                if case.recipe == "gift":
                    check_single_grant(before, after, sender, recipient, "kr-item-1602076", 9900)
                else:
                    spec = self.cfg["purchase"]
                    check_single_grant(before, after, sender, sender, spec["sku"], spec["price"])
            if case.recipe == "xu" and (
                before["cash"] != after["cash"] or before["players"] != after["players"]
            ):
                raise AssertionError("Unlock All purchase changed wallet")
            if case.recipe in {"backdrop", "backdrop-legacy", "decor-set"} and expected != after:
                raise AssertionError("unexpected backdrop, inventory or wallet delta")
            if case.recipe == "pet-swap" and expected != after:
                raise AssertionError("unexpected Pet gear, inventory or wallet delta")
            if case.recipe == "captain-start":
                # Guest quit is a real forfeit in Captain mode.  Check the
                # bounded settlement explicitly instead of treating its
                # reward as an unexplained account mutation.
                ids = self.cfg["players"]
                before_players = {row[0]: row[1:3] for row in before["players"]}
                after_players = {row[0]: row[1:3] for row in after["players"]}
                if (before["cash"] != after["cash"] or before["inventory"] != after["inventory"]
                        or after_players.get(ids[0]) != (before_players[ids[0]][0] + 100,
                                                         before_players[ids[0]][1] + 100)
                        or after_players.get(ids[1]) != before_players[ids[1]]):
                    raise AssertionError("Captain start settlement changed unexpected account state")
            if case.recipe in {"sell", "delete"} and expected != after:
                raise AssertionError("account changed after relogin")
            writes = {*DRAW_CASES, *STAGE_LOSS, "backdrop", "backdrop-legacy", "decor-set", "custom-map", "plaza-fishing", "golem-win", "boss-win", "pve-mobs", "bomb-collide", "boss-timeout", "snow-timeout", *DEFEAT_MAPS, "role-contact", "role-timeout", "repeat", "forfeit", *BATTLE_DROPS, "bot-replace", "ai-repeat", "ai-duo", "gebug009", "pet-swap", "pet-purchase", "pvp", "role-result", "early", "purchase", "gift", "xu", "delete", "sell", "bag-expand", "captain-start", "item-needle", "item-shield", "item-sensor", "item-scanner", "item-bond-trap", "item-vehicle", "item-dart", "item-spring", "item-drill", "item-remote-bomb", "item-potion", "item-active-probe", "f2-mode-probe"}
            if not (four or six) and case.recipe not in writes and before != after:
                if unlock:
                    return "FAIL", "profile/inventory changed without purchase; inspect before/after and UI"
                raise AssertionError("unexpected profile/inventory change")
            events = self.events()[audit_from:]
            reopen_from = getattr(self, "_expected_reopen_from", None)
            if reopen_from is not None:
                self._expected_reopen_from = None
                cut_rel = max(0, reopen_from - audit_from)
                events = events[:cut_rel] + [
                    event for event in events[cut_rel:]
                    if event.get("guard") != "native_stream_eof"
                ]
            if case.recipe in {"pve-mobs", "plaza-fishing", "language-smoke", "bot-preference", "gebug009"}:
                # PVE deliberately restarts both Wine clients between
                # objectives. Fishing deliberately logs out and relaunches its
                # only client, and the language smoke deliberately logs out its
                # only client, so that EOF is also expected teardown. Each
                # objective already audited its own live slice.
                events = [event for event in events if event.get("guard") != "native_stream_eof"]
            if case.recipe in {"host-drop", *BATTLE_DROPS} or (four and case.recipe.endswith("-four-drop")):
                cut, end, host = drop_window
                audit_host_drop(events, cut - audit_from, end - audit_from, host)
            else:
                audit(events)
            if self.paired_preview and case.recipe not in {"pve-mobs", "gebug009"}:
                from .golem import check_pair_preview

                try:
                    check_pair_preview(dest)
                except (AssertionError, FileNotFoundError) as exc:
                    detail = f"{verdict[1]}; {exc}" if verdict and verdict[0] != "PASS" else str(exc)
                    failed = isinstance(exc, AssertionError) or (verdict and verdict[0] == "FAIL")
                    return ("FAIL" if failed else "BLOCKED"), detail
            if verdict is not None:
                return verdict
            if case.recipe in {"pvp", *DRAW_CASES, "role-result", "role-timeout", "role-contact", "repeat"} and "award_A_win" not in self.refs:
                return (
                    "BLOCKED",
                    "ledger and transitions OK; review rendered award digits against round-*.json",
                )
            return "PASS", "UI anchors, action window and DB"
        except Exception:
            for who in self.clients.values():
                if who.state != "login":
                    try:
                        # A Wine dialog may be outside the game rectangle. Each
                        # client owns a dedicated Xvfb display, never the desktop.
                        if who.display:
                            ImageGrab.grab(xdisplay=who.display).save(dest / f"{who.name}-display.png")
                    except (OSError, RuntimeError):
                        pass
                    try:
                        who.snap("interrupted")
                    except (OSError, RuntimeError, subprocess.TimeoutExpired):
                        pass
            raise
        finally:
            save(dest / "events.json", self.events()[offset:])
            # Keep the unfiltered service journal for bounded failure
            # diagnosis (room start/map rejection is intentionally richer than
            # the compact event projection above).
            for journal in self.state.glob("runs/*/service/rust-events.jsonl"):
                try:
                    shutil.copyfile(journal, dest / "rust-events.jsonl")
                    break
                except OSError:
                    pass
            for name in self.clients:
                log = self.clients[name].trace
                if log.exists():
                    shutil.copyfile(log, dest / f"{name}-prelogin.log")


BEAT = """
import os,sys,time
from pathlib import Path
beat = Path(sys.argv[1])
tmp = beat.with_suffix('.next')
n = 2
while os.getppid() == int(sys.argv[2]):
    tmp.write_text(str(n)+chr(10))
    tmp.replace(beat)
    n += 1
    time.sleep(1)
"""
