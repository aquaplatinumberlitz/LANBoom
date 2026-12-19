"""Durable per-attempt report and coverage by evidence layer."""

import fcntl
import json
import time

from .cases import AI_OPENINGS, BATTLE_DROPS, DEFEAT_MAPS, DRAW_CASES, EXIT_BOSS, PVP_MAPS, SIX_SEATS, STAGE_EXIT, UNEVEN, WAVE_HITS, registry


def write(path, text):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(path)


def save(path, value):
    write(path, json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def verdict(attempts):
    if not attempts:
        return "NOT TESTED"
    last = attempts[-1]["status"]
    if last == "PASS" and any(a["status"] == "FAIL" for a in attempts):
        return "FLAKY"
    return last


class Report:
    def __init__(self, path, identity, resume, cases):
        path.mkdir(exist_ok=True, parents=True)
        self.lock = (path / ".lock").open("a")
        try:
            fcntl.flock(self.lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self._load(path, identity, resume, cases)
        except BaseException:
            self.lock.close()
            raise

    def _load(self, path, identity, resume, cases):
        self.path = path
        self.file = path / "qa_report.json"
        if resume:
            self.data = json.loads(self.file.read_bytes())
            if self.data["identity"] != identity:
                raise ValueError("different build, fixture, plan or seed: choose a new run")
        else:
            if self.file.exists():
                raise ValueError("existing run: use --resume or another --run")
            self.data = {"identity": identity, "cases": {}, "sessions": [], "open_beta": False}
        for case in cases:
            self.data["cases"].setdefault(case.id, dict(**vars(case), attempts=[], status="NOT TESTED"))
        self.flush()

    def begin(self, case):
        row = self.data["cases"][case.id]
        num = len(row["attempts"]) + 1
        dest = self.path / case.id / str(num)
        while dest.exists():
            num += 1
            dest = self.path / case.id / str(num)
        dest.mkdir(parents=True)
        row["status"] = "NOT TESTED"
        row["attempts"].append(
            {
                "start": time.time(),
                "status": "NOT TESTED",
                "reason": "interrupted",
                "evidence": str(dest.relative_to(self.path)),
            }
        )
        self.flush()
        return dest

    def end(self, case, status, reason):
        row = self.data["cases"][case.id]
        last = row["attempts"][-1]
        last.update(status=status, reason=reason, seconds=round(time.time() - last["start"], 2))
        row["status"] = verdict(row["attempts"])
        self.flush()

    def flush(self):
        rows = list(self.data["cases"].values())
        pending = [
            c["id"]
            for status in ("NOT TESTED", "BLOCKED", "FAIL", "FLAKY")
            for c in rows
            if c["status"] == status
        ]
        self.data["next"] = pending[0] if pending else None
        self.data["p0_pending"] = [
            c.id
            for c in registry()
            if c.priority == "P0" and self.data["cases"].get(c.id, {}).get("status") != "PASS"
        ]
        self.data["p0_pending"] += [
            c["id"] for c in rows if c["lane"] == "data" and c["priority"] == "P0" and c["status"] != "PASS"
        ]
        self.data["rc3_pass"] = sum(c["status"] == "PASS" and c["id"].startswith("RC3-") for c in rows)
        save(self.file, self.data)
        lines = [
            "# LANBoom QA",
            "",
            f"Open Beta: chưa nghiệm thu. RC3: {self.data['rc3_pass']}/16.",
            "P0 chưa đạt: " + ", ".join(self.data["p0_pending"]),
            "",
            "Tiếp theo: " + str(self.data["next"]),
            "",
            "| Ca | Mức | Trạng thái | Lượt | Bằng chứng / lý do |",
            "|---|---|---|---:|---|",
        ]
        for row in rows:
            a = row["attempts"]
            detail = (
                (f"[{a[-1]['evidence']}]({a[-1]['evidence']}/) " + a[-1]["reason"]) if a else row["expect"]
            )
            lines.append(f"| {row['id']} | {row['priority']} | {row['status']} | {len(a)} | {detail} |")
        write(self.path / "qa_summary.md", "\n".join(lines) + "\n")

    def coverage(self, catalog):
        def cell(data="NOT TESTED"):
            return {"data": data, "display": "NOT TESTED", "behavior": "NOT TESTED"}

        table = {
            "modes": {m: cell() for m in ["Normal", "Boss", "Solo", *catalog.get("modes", [])]},
            "maps": {k: cell(v["geometry"]) for k, v in catalog.get("maps", {}).items()},
            "shop": {k: dict(id=v["id"], **cell(v["data"])) for k, v in catalog.get("shop", {}).items()},
            "equipment": {
                k: cell()
                for k in ["boom", "hat", "shirt", "glasses", "wings", "216", "217", "218", "pet", "rental",
                          "backdrop", "backdrop-legacy", "decor-set", "decor-switch", "shop-visual", "dialogs", "sell", "profile-remove", "profile-switch", "profile-218", "choices", "empty-bag", "all-label"]
            },
            "multiplayer": {
                k: cell() for k in ["pvp", "role-elimination", "role-timeout", "role-contact", "golem-win", "boss-win", "pve-boss", "pve-mobs", "golem-sync", "golem-lane", "boss-golem", "boss-timeout", "snow-timeout", *EXIT_BOSS, *DEFEAT_MAPS, "boss-gauge", "boss-clock", "role-clock", "role-marker", "guest", "gift", "host", "coop", "2P", "early-team", "bot-replace"]
            },
            "lifecycle": {
                k: cell()
                for k in [
                    "launcher",
                    "server",
                    "tray",
                    "modal-hover",
                    "relaunch",
                    "account-relogin",
                    "heartbeat",
                    "quit",
                    "login",
                ]
            },
        }

        def passed(area, key, case, layers=("display", "behavior")):
            if key in table[area]:
                entry = table[area][key]
                entry["proof"] = case["attempts"][-1]["evidence"]
                for layer in layers:
                    entry[layer] = "PASS"

        hit_maps = {recipe: info[0] for recipe, info in WAVE_HITS.items()}
        hit_maps["snow-hit"] = "MonSnowBear07"
        for row in self.data["cases"].values():
            recipe = row["recipe"]
            if recipe == "ccfesta":
                entry = table["modes"].setdefault("CCFesta", cell())
                entry["behavior"] = row["status"]
                entry["scope"] = "one player vs bot, promotion, ticket and relogin; review UI separately"
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                table["maps"].setdefault("CustomMap15x13", cell())["ccfesta"] = entry.copy()
            if recipe.startswith("roster-") or recipe in hit_maps:
                name = hit_maps[recipe] if recipe in hit_maps else recipe.split("-", 1)[1]
                # A single kill does not certify a whole column or a bridge.
                key = row["id"].lower() if recipe in hit_maps else recipe
                entry = table["multiplayer"].setdefault(key, cell())
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                if name in table["maps"]:
                    layer = key.split("-", 1)[1] if recipe in hit_maps else "roster"
                    table["maps"][name][layer] = entry.copy()
            if recipe in {"bomb-hold", "golem-hold"}:
                name = "MonWarsBBR" if recipe == "bomb-hold" else "MonGolem01"
                if name in table["maps"]:
                    entry = table["maps"][name]["hold"] = cell()
                    entry.update(behavior=row["status"], scope=row["expect"])
                    if row["attempts"]:
                        entry["proof"] = row["attempts"][-1]["evidence"]
            if recipe in {"boss-gauge", "boss-clock", "role-clock", "role-marker", "sell-name"}:
                # Replays can verify a frame, never a login, transaction or round.
                area = "equipment" if recipe == "sell-name" else "multiplayer"
                entry = table[area].setdefault(recipe, cell())
                entry.update(display=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                continue
            if recipe in PVP_MAPS or recipe in UNEVEN:
                entry = table["multiplayer"].setdefault(recipe, cell())
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["status"] == "PASS" and recipe in DRAW_CASES | SIX_SEATS | UNEVEN:
                    entry["display"] = "PASS"
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                if recipe in UNEVEN:
                    continue  # Start was refused; there was no map gameplay.
                arena = PVP_MAPS[recipe]
                if arena in table["maps"]:
                    table["maps"][arena][recipe] = entry.copy()
                continue
            if recipe == "peer-gear":
                entry = table["equipment"].setdefault(recipe, cell())
                entry.update(behavior=row["status"], display=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                continue
            if recipe in {"ai-repeat", "ai-duo", *AI_OPENINGS}:
                entry = table["modes"].setdefault("AI Battle: " + recipe, cell())
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                if row["status"] == "PASS":
                    entry["display"] = "PASS"
                name = AI_OPENINGS.get(recipe, "Fm_AIBtlForest24")
                if name in table["maps"]:
                    table["maps"][name][recipe] = entry.copy()
                continue
            if recipe == "ai-room":
                entry = table["modes"].setdefault("AI room", cell())
                entry.update(display=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
            if recipe in {"ready-early", "host-drop", *BATTLE_DROPS, "repeat", "map-first", "map-early", "monster-first"}:
                entry = cell()
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
                if row["status"] == "PASS":
                    entry["display"] = "PASS"
                if recipe.startswith("map-") or recipe == "monster-first":
                    # A preview and selection do not prove a playable match.
                    names = (("MonPen01", "MonSeal01") if recipe == "monster-first" else
                             ("Fm_AIBtlDesert05", "Fm_AIBtlPatrit14", "Fm_AIBtlTomb22", "Fm_AIBtlForest24"))
                    for name in names:
                        if name in table["maps"]:
                            table["maps"][name][recipe] = entry.copy()
                else:
                    table["multiplayer"][recipe] = entry
            if recipe in ("golem-win", "boss-win", "pve-boss", "golem-sync", "golem-lane", "boss-golem", "boss-timeout", "snow-timeout", *EXIT_BOSS, *DEFEAT_MAPS):
                entry = table["multiplayer"][recipe]
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
            if recipe == "pve-mobs":
                entry = table["multiplayer"][recipe]
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
            if recipe == "pve-boss":
                entry = table["multiplayer"].setdefault(recipe, cell())
                entry.update(behavior=row["status"], scope=row["expect"])
                if row["attempts"]:
                    entry["proof"] = row["attempts"][-1]["evidence"]
            if recipe in ("boss-timeout", "snow-timeout", *EXIT_BOSS, *DEFEAT_MAPS):
                name = DEFEAT_MAPS.get(recipe, "MonWarsBBR" if recipe != "snow-timeout" else "MonSnowBear07")
                if name in table["maps"]:
                    table["maps"][name][recipe.split("-", 1)[1]] = table["multiplayer"][recipe]
                if (recipe in STAGE_EXIT or recipe == "boss-defeat") and "MonGolem01" in table["maps"]:
                    table["maps"]["MonGolem01"][recipe] = table["multiplayer"][recipe]
            if row["status"] != "PASS":
                continue
            if recipe == "modal-hover":
                passed("lifecycle", recipe, row, ("display",))
                table["lifecycle"][recipe]["scope"] = row["expect"]
            elif recipe and recipe not in {"tray", "invite"}:
                passed("lifecycle", "login", row)
            if recipe in {"backdrop", "backdrop-legacy", "decor-set", "decor-switch", "shop-visual", "dialogs", "sell", "profile-remove", "profile-switch", "profile-218", "choices", "empty-bag", "all-label", "rental"}:
                layers = ("display",) if recipe in {"all-label", "rental", "dialogs", "shop-visual"} else ("display", "behavior")
                passed("equipment", recipe, row, layers)
                table["equipment"][recipe]["scope"] = row["expect"]
            if recipe == "invite":
                passed("lifecycle", "launcher", row)
                table["lifecycle"]["launcher"]["scope"] = "first offline S1 invite enables Play"
            if recipe == "tray":
                passed("lifecycle", "tray", row)
                table["lifecycle"]["tray"]["scope"] = "Fluxbox and mock SNI watcher only"
            if recipe in {"cycle", "remember", "login-exit", "relogin"}:
                passed("lifecycle", "relaunch", row)
            if recipe == "cycle":
                passed("multiplayer", "guest", row)
                table["multiplayer"]["guest"]["scope"] = "Guest 1P then account, same server"
            if recipe == "heartbeat":
                passed("lifecycle", "heartbeat", row, ("behavior",))
                table["lifecycle"]["heartbeat"]["scope"] = "20 seconds hidden, final Shop interaction"
            if recipe == "beat-loss":
                passed("lifecycle", "account-relogin", row)
                table["lifecycle"]["account-relogin"]["scope"] = "launcher paused; Retry and Shop on same S1"
            if recipe == "stop-server":
                passed("lifecycle", "server", row)
                table["lifecycle"]["server"]["scope"] = "stop S1 in lobby; no reconnect claim"
            if recipe == "host":
                passed("multiplayer", "host", row)
                table["multiplayer"]["host"]["scope"] = "idle room, Ready reset and new host in second slot"
            if recipe == "forfeit":
                passed("lifecycle", "quit", row)
                table["lifecycle"]["quit"]["scope"] = "Forest07, both seats quit in turn and rejoin"
            if recipe == "bot-replace":
                passed("multiplayer", "bot-replace", row)
                table["multiplayer"]["bot-replace"]["scope"] = "Forest07, one Hard bot, host loses"
            if recipe == "pet-swap":
                passed("equipment", "pet", row)
                table["equipment"]["pet"]["scope"] = "owned pets, swap and feed only"
            if recipe in {"level-plus", "level-expired"}:
                passed("equipment", "218", row)
                table["equipment"]["218"]["scope"] = "room medals: " + recipe
            if row["recipe"] == "solo":
                passed("modes", "Solo", row)
                table["modes"]["Solo"]["scope"] = "practice loss and return only"
            if row["recipe"] == "practice":
                passed("lifecycle", "quit", row)
                table["lifecycle"]["quit"]["scope"] = "practice only"
            if row["recipe"] == "delete":
                passed("lifecycle", "account-relogin", row)
            if row["recipe"] == "gift":
                passed("multiplayer", "gift", row)
            if row["recipe"] in ("gift", "purchase"):
                sku = 1602076 if row["recipe"] == "gift" else 1602075
                for k, stock in catalog.get("shop", {}).items():
                    if stock["id"] == sku and stock["price"] == 9900 and stock["currency"] == 0:
                        passed("shop", k, row)
                        table["shop"][k]["scope"] = "inventory sprite; " + row["recipe"]
            if row["recipe"] == "boom-equip":
                passed("equipment", "boom", row)
                table["equipment"]["boom"]["scope"] = "register/remove 153198 only"
            if row["recipe"] == "boom-art":
                passed("equipment", "boom", row)
                table["equipment"]["boom"]["scope"] = row["expect"]
                for key, stock in catalog.get("shop", {}).items():
                    if stock["id"] in (4100342, 5310033):
                        passed("shop", key, row)
                        table["shop"][key]["scope"] = "seeded: bag, register, place, remove; no purchase"
            if recipe in ("golem-win", "boss-win", "pve-boss", "golem-sync", "golem-lane", "boss-golem", "boss-timeout", "snow-timeout", *EXIT_BOSS, *DEFEAT_MAPS):
                passed("multiplayer", recipe, row)
            if recipe in ("golem-win", "boss-win"):
                for name in (("MonWarsBBR", "MonGolem01") if recipe == "boss-win" else ("MonGolem01",)):
                    if name in table["maps"]:
                        passed("maps", name, row, ("behavior",))
                        table["maps"][name]["scope"] = row["expect"]
            if (recipe == "golem-miss" and "MonGolem01" in table["maps"]
                    and table["maps"]["MonGolem01"]["behavior"] != "PASS"):
                passed("maps", "MonGolem01", row, ("behavior",))
                table["maps"]["MonGolem01"]["scope"] = "solo: two missed bombs, quit to lobby only"
            if row["recipe"] in {"bomb-hold", "bomb-collide"}:
                for area, key in [("maps", "MonWarsBBR"), ("multiplayer", "coop")]:
                    if key in table[area]:
                        passed(area, key, row, ("behavior",))
                        table[area][key]["scope"] = "MonWarsBBR: bomb placement and exit only"
            if row["recipe"] == "map":
                passed("maps", "Forest12", row, ("display",))
            if row["recipe"] in {"early", "pvp"}:
                passed("maps", "Forest07", row)
                passed("modes", "Normal", row)
                table["modes"]["Normal"]["scope"] = "Forest07 1P vs 1P self-trap"
            if recipe == "role-contact":
                passed("multiplayer", recipe, row)
                table["multiplayer"][recipe]["scope"] = row["expect"]
                for name in ("Zombie04", "Gumiho01"):
                    if name in table["maps"]:
                        passed("maps", name, row)
                        table["maps"][name]["scope"] = "two clients: role portraits, contact and timed win"
            if recipe == "role-timeout":
                passed("multiplayer", "role-timeout", row)
                table["multiplayer"]["role-timeout"]["scope"] = (
                    "Zombie04, Gumiho01: two live players at server deadline, receipts and history only"
                )
            if row["recipe"] == "role-result":
                passed("multiplayer", "role-elimination", row)
                table["multiplayer"]["role-elimination"]["scope"] = (
                    "Zombie04, Gumiho01: self-trap in either seat, both award panels and ledger only"
                )
            if row["id"] == "PVP-REWARDS":
                passed("multiplayer", "pvp", row)
            if row["id"] == "ROOM-TEAM-EARLY":
                passed("multiplayer", "early-team", row)
        table["catalog_only_maps"] = {k: cell() for k in catalog.get("not_packaged", [])}
        table["regressions"] = {
            c.id: self.data["cases"].get(c.id, {}).get("status", "NOT TESTED") for c in registry()
        }
        save(self.path / "coverage.json", table)

    def proof(self):
        shots = sorted(self.path.glob("*/*/*.png"))
        if not shots:
            return
        from PIL import Image, ImageDraw

        shots = shots[-48:]
        out = Image.new("RGB", (960, 270 * ((len(shots) + 2) // 3)), "#18212f")
        for i, file in enumerate(shots):
            with Image.open(file) as image:
                x, y = 320 * (i % 3), 270 * (i // 3)
                out.paste(image.convert("RGB").resize((320, 240)), (x, y))
                ImageDraw.Draw(out).text(
                    (x + 4, y + 245), str(file.relative_to(self.path))[:48], fill="white"
                )
        out.save(self.path / "proof_sheet.png")
