"""Read actual packaged inputs. A successful comparison is data evidence only."""

import hashlib
import json
import tarfile
import zlib
from collections import Counter
from pathlib import Path

from .cases import DEFEAT_MAPS, EXIT_BOSS, PVP_MAPS, STAGE_EXIT, WAVE_HITS


def require_maps(recipe, catalog):
    """Check the actual stage sequence, including transitions after a boss."""
    if recipe in PVP_MAPS:
        stages = ("Forest07", PVP_MAPS[recipe]) if PVP_MAPS[recipe] != "Forest07" else ("Forest07",)
    elif recipe.startswith("roster-"):
        stages = (recipe.removeprefix("roster-"),)
    elif recipe in WAVE_HITS:
        stages = (WAVE_HITS[recipe][0],)
    elif recipe in DEFEAT_MAPS:
        stages = (DEFEAT_MAPS[recipe],)
    elif recipe in {"snow-hit", "snow-timeout"}:
        stages = ("MonSnowBear07",)
    elif recipe == "monster-first":
        stages = ("MonPen01", "MonSeal01")
    elif recipe in {"boss-golem", "boss-win", *STAGE_EXIT}:
        stages = ("MonWarsBBR", "MonGolem01")
    elif recipe in {*EXIT_BOSS, "boss-timeout", "bomb-hold", "bomb-collide"}:
        stages = ("MonWarsBBR",)
    elif recipe == "pve-mobs":
        stages = ("MonPen01", "MonGolem01")
    elif recipe in {"golem-win", "golem-hold", "golem-miss", "golem-lane", "golem-sync", "boom-art"}:
        stages = ("MonGolem01",)
    elif recipe == "pve-hero":
        stages = ("CAhero01",)
    else:
        return
    missing = [stage for stage in stages if stage not in catalog.get("maps", {})]
    if missing:
        raise FileNotFoundError("S1 package missing map(s): " + ", ".join(missing))
    # Presence alone is insufficient for the CA Hero probe.  Admit Wine only
    # when the current package carries the exact representative geometry; the
    # objective and settlement oracle remain a separate runtime gate.
    if recipe == "pve-hero":
        require_pve_hero_fixture(catalog)


def require_pve_hero_fixture(catalog):
    """Validate the current CAhero representative before admitting Wine.

    This is deliberately a geometry/package gate.  It does not assert the
    RPG objective, target list, trigger, or settlement semantics, which still
    require authoritative runtime evidence.
    """
    row = catalog.get("maps", {}).get("CAhero01")
    if row is None:
        raise FileNotFoundError("S1 package missing map(s): CAhero01")
    expected = {"code": 94, "geometry": "PASS", "width": 15, "height": 13, "spawns": 8}
    mismatches = [key for key, value in expected.items() if row.get(key) != value]
    if mismatches:
        raise ValueError("CAhero01 fixture mismatch: " + ", ".join(mismatches))


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def stock(data):
    raw = memoryview(zlib.decompress(data[18:]) if data[13] == 1 else data[14:])
    pos = 0

    def take(n):
        nonlocal pos
        pos += n
        if pos > len(raw):
            raise ValueError("truncated stock")
        return bytes(raw[pos - n : pos])

    def number(n=4):
        return int.from_bytes(take(n), "little")

    for _ in range(number()):
        key, kind = number(), number(1)
        take(number())  # localized title
        value, item, qty = number(), number(), number()
        icon, price, ref = take(number()), number(), number()
        meta, currency, tail = take(12), number(1), take(83)
        yield key, kind, value, item, qty, icon, price, ref, meta, currency, tail
    if pos != len(raw):
        raise ValueError("unexpected trailing stock bytes")


def inspect(server, kr, *, repo_shop=None):
    maps, shop = {}, {}
    queue_messages = None
    repo_shop = Path("server/shop-ssi1") if repo_shop is None else Path(repo_shop)
    with tarfile.open(server, "r:gz") as archive:
        for entry in archive:
            if not entry.isfile() or entry.size > 32_000_000:
                continue
            name = entry.name.removeprefix("BoomServer/")
            if name == "config.template.json":
                config = json.load(archive.extractfile(entry))
                queue_messages = (config.get("authenticated_relay") or {}).get("queue_messages")
            if name.startswith("pack-data/") and name.endswith(".json"):
                maps[Path(name).name] = archive.extractfile(entry).read()
            if name.startswith("shop-ssi1/fxstock") and name.endswith(".ini"):
                shop[Path(name).name] = archive.extractfile(entry).read()
    manifest = maps.pop("manifest.json", None)
    if manifest is None:
        # A package without the pin manifest cannot be compared to the KR
        # catalog.  Surface this as an environment/package blocker so the
        # runner never turns an archive-shape error into a gameplay FAIL or a
        # misleading NOT TESTED result.
        raise FileNotFoundError("server archive missing pack-data/manifest.json")
    try:
        pins = json.loads(manifest)["files"]
    except (ValueError, KeyError, TypeError) as exc:
        raise FileNotFoundError("server archive has invalid pack-data/manifest.json") from exc
    census = {m["name"]: m for m in json.loads(Path("docs/content/census.json").read_bytes())["maps"]}
    errors, rows = [], {}
    for file, sha in pins.items():
        if file.endswith(".json") and hashlib.sha256(maps.get(file, b"")).hexdigest() != sha:
            errors.append(file)
    for file, data in maps.items():
        m = json.loads(data)
        if "map_code" not in m or "spawns" not in m:
            continue
        name = m["name"]
        src = census.get(name)
        same = src and (src["width"], src["height"], src["spawns"]) == (
            m["width"],
            m["height"],
            len(m["spawns"]),
        )
        if file not in pins or name in rows:
            errors.append(file)
        rows[name] = {
            "code": m["map_code"],
            "geometry": "PASS" if same else "FAIL" if src else "BLOCKED",
            "width": m.get("width"),
            "height": m.get("height"),
            "spawns": len(m.get("spawns", [])),
        }
    if not rows or len(rows) != len({r["code"] for r in rows.values()}):
        errors.append("missing maps or duplicate map codes")
    expected = {f"fxstock{i}.ini" for i in range(4)}
    if shop.keys() != expected:
        errors.append("missing stock tables")
    items = {}
    shop_oracles = {}
    for file, data in sorted(shop.items()):
        actual = list(stock(data))
        actual_counter = Counter(actual)
        kr_source = kr / file
        repo_source = repo_shop / file
        kr_oracle = Counter(stock(kr_source.read_bytes())) if kr_source.is_file() else None
        repo_oracle = Counter(stock(repo_source.read_bytes())) if repo_source.is_file() else None
        if kr_oracle is not None and actual_counter == kr_oracle:
            oracle = kr_oracle.copy()
            shop_oracles[file] = "kr-00967"
        elif repo_oracle is not None and actual_counter == repo_oracle:
            oracle = repo_oracle.copy()
            shop_oracles[file] = "server/shop-ssi1"
        elif kr_oracle is not None:
            oracle = kr_oracle.copy()
            shop_oracles[file] = "mismatch"
            errors.append(file)
        elif repo_oracle is not None:
            oracle = repo_oracle.copy()
            shop_oracles[file] = "mismatch"
            errors.append(file)
        else:
            oracle = None
            shop_oracles[file] = "missing_oracle"
        for i, record in enumerate(actual):
            key, kind, _, item, qty, icon, price, _, _, currency, tail = record
            status = "BLOCKED" if oracle is None else "PASS" if oracle[record] else "FAIL"
            if status == "PASS":
                oracle[record] -= 1
            items[f"{file}:{i}"] = {
                "id": key,
                "item": item,
                "kind": kind,
                "category": list(tail[15:17]),
                "price": price,
                "currency": currency,
                "qty": qty,
                "icon": icon.hex(),
                "data": status,
            }
    return {
        "maps": rows,
        "relay_queue_messages": queue_messages,
        "shop": items,
        "shop_oracles": shop_oracles,
        "errors": errors,
        "not_packaged": sorted(census.keys() - rows.keys()),
        "modes": [
            m["mode"]
            for m in json.loads(Path("docs/evidence/content/f2-mode-catalog.json").read_bytes())["modes"]
        ],
    }
