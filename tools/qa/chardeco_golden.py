"""Extract the three CharDeco icon goldens from an untouched KR 00967 client.

The output is deliberately kept under ``local/``.  The tracked manifest records
the source pack hash, entry name, dimensions and crop hash so a runtime verdict
cannot silently switch to a LANBoom screenshot or a different client build.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

from PIL import Image

from content_census import Pack
from player_package import oneclick_codec


ENTRIES = {
    "glasses": (35075, 0, 126, "Icon/CharDeco_A0126icon"),
    "wing": (702, 4, 9, "Icon/CharDeco_E0001icon"),
    # SSI1 field_80 for sys item 10007 is 4; I0003 is a different effect.
    "motionblur": (10007, 8, 4, "Icon/CharDeco_I0004Icon"),
}


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def export(kr_root: Path, output: Path) -> dict:
    idx = kr_root / "CharTE.idx"
    idd = kr_root / "CharTE.idd"
    if not idx.is_file() or not idd.is_file():
        raise FileNotFoundError("KR client is missing CharTE.idx/CharTE.idd")
    output.mkdir(parents=True, exist_ok=True)
    pack = Pack(kr_root, "CharTE")
    codec, _ = oneclick_codec(None)
    rows = {}
    for layer, (sys_item_id, field_68, field_80, entry) in ENTRIES.items():
        data = codec.parse(pack.read(entry))
        height, width = data["sizes"][0]
        if width <= 0 or height <= 0:
            raise ValueError(f"invalid KR icon dimensions for {layer}")
        pixels = codec.decode_image(data["images"][0], width, height)[0]
        image = Image.frombytes("RGBA", (width, height), pixels)
        destination = output / f"{layer}.png"
        image.save(destination, format="PNG", optimize=False)
        alpha_bbox = image.getchannel("A").getbbox()
        rows[layer] = {
            "sys_item_id": sys_item_id,
            "field_68": field_68,
            "field_80": field_80,
            "entry": entry,
            "png": str(destination),
            "sha256": sha256(destination),
            "size": [width, height],
            "alpha_bbox": list(alpha_bbox) if alpha_bbox else None,
        }
    return {
        "schema": "lanboom.qa.chardeco-golden.v1",
        "source": "kr_static",
        "status": "confirmed",
        "client": "KR-00967",
        "pack": "CharTE",
        "pack_sha256": {"idx": sha256(idx), "idd": sha256(idd)},
        "layers": rows,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--kr", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    args = parser.parse_args()
    manifest = export(args.kr, args.out)
    args.manifest.parent.mkdir(parents=True, exist_ok=True)
    args.manifest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(args.manifest)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
