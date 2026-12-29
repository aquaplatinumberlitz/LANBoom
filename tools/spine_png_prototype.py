#!/usr/bin/env python3
"""Create a minimal Spine 4.3 JSON skeleton and atlas for one PNG.

This is a proof-of-pipeline tool for a flattened launcher image. It creates one
region attachment and a gentle idle rotation. It intentionally emits JSON, not
Spine's binary ``.skel`` format; binary export must be done by Spine Editor.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

from PIL import Image


def build(source: Path, output: Path) -> tuple[Path, Path]:
    with Image.open(source) as image:
        width, height = image.size
    output.mkdir(parents=True, exist_ok=True)
    texture = output / source.name
    if texture.resolve() != source.resolve():
        texture.write_bytes(source.read_bytes())
    atlas = output / f"{source.stem}.atlas"
    atlas.write_text(
        f"{texture.name}\n"
        f"size: {width}, {height}\n"
        "format: RGBA8888\n"
        "filter: Linear, Linear\n"
        "repeat: none\n"
        f"{source.stem}\n"
        f"  bounds: 0, 0, {width}, {height}\n"
        "  rotate: false\n"
        "  index: -1\n",
        encoding="utf-8",
    )
    skeleton = {
        "skeleton": {
            "spine": "4.3.26",
            "x": 0,
            "y": 0,
            "width": width,
            "height": height,
            "images": "",
        },
        "bones": [
            {"name": "root"},
            {"name": "backdrop", "parent": "root", "length": width},
        ],
        "slots": [{"name": "backdrop", "bone": "backdrop", "attachment": source.stem}],
        "skins": [
            {
                "name": "default",
                "attachments": {
                    "backdrop": {
                        source.stem: {
                            "type": "region",
                            "path": source.stem,
                            "x": width / 2,
                            "y": height / 2,
                            "width": width,
                            "height": height,
                        }
                    }
                },
            }
        ],
        "animations": {
            "idle": {
                "bones": {
                    "backdrop": {
                        "rotate": [
                            {"value": -0.35, "time": 0.0},
                            {"value": 0.35, "time": 1.2},
                            {"value": -0.35, "time": 2.4},
                        ]
                    }
                }
            }
        },
    }
    skeleton_path = output / f"{source.stem}.json"
    skeleton_path.write_text(json.dumps(skeleton, indent=2) + "\n", encoding="utf-8")
    return skeleton_path, atlas


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("png", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    skeleton, atlas = build(args.png, args.output)
    print(f"Wrote {skeleton}")
    print(f"Wrote {atlas}")
    print("Binary .skel export still requires Spine Editor 4.3.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
