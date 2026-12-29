#!/usr/bin/env python3
"""Build a small Spine prototype from the flattened two-girl launcher PNG.

The source is intentionally treated as a flattened illustration.  This tool
creates four coarse foreground layers (two girls and two orbs), an inpainted
backdrop, a Spine 4.3 JSON skeleton, and a multi-page atlas.  It is a launcher
prototype rather than a replacement for hand-painted PSD layers: hair, eyes,
hands, and occluded pixels remain grouped with each girl.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageFilter


W, H = 2652, 1567


def polygon(points: list[tuple[int, int]]) -> np.ndarray:
    mask = np.zeros((H, W), dtype=np.uint8)
    cv2.fillPoly(mask, [np.asarray(points, dtype=np.int32)], 255)
    return mask


def circle(cx: int, cy: int, radius: int) -> np.ndarray:
    mask = np.zeros((H, W), dtype=np.uint8)
    cv2.circle(mask, (cx, cy), radius, 255, -1)
    return mask


def feather(mask: np.ndarray) -> np.ndarray:
    # A very small feather keeps the coarse manual contour from producing a
    # one-pixel halo when it is moved by a few pixels in the idle animation.
    return cv2.GaussianBlur(mask, (0, 0), 1.4)


def make_masks() -> dict[str, np.ndarray]:
    left = polygon([
        (260, 145), (410, 138), (470, 205), (575, 215), (690, 250),
        (800, 330), (870, 430), (950, 470), (1040, 520), (1120, 620),
        (1185, 760), (1170, 850), (1110, 930), (1050, 1020), (1000, 1140),
        (950, 1240), (880, 1350), (820, 1430), (730, 1470), (630, 1455),
        (520, 1400), (420, 1335), (345, 1240), (300, 1130), (270, 1010),
        (245, 880), (240, 720), (250, 560), (220, 420),
    ])
    right = polygon([
        (1770, 180), (1900, 180), (2050, 190), (2180, 225), (2310, 240),
        (2410, 320), (2440, 450), (2450, 600), (2430, 760), (2400, 900),
        (2370, 1030), (2300, 1140), (2250, 1240), (2190, 1350),
        (2110, 1460), (1950, 1490), (1830, 1430), (1720, 1360), (1600, 1280),
        (1500, 1200), (1440, 1100), (1370, 1000), (1310, 900), (1270, 770),
        (1280, 650), (1320, 540), (1380, 450), (1450, 390), (1540, 330),
        (1630, 260),
    ])
    left_orb = circle(235, 820, 145)
    right_orb = circle(2395, 820, 145)

    # The title and large foreground ribbons remain static.  Removing them
    # from the character masks prevents the word START from wobbling with a
    # girl's bone.
    text_cut = np.zeros((H, W), dtype=np.uint8)
    cv2.rectangle(text_cut, (820, 1030), (1900, 1455), 255, -1)
    left = cv2.bitwise_and(left, cv2.bitwise_not(text_cut))
    right = cv2.bitwise_and(right, cv2.bitwise_not(text_cut))
    left = cv2.bitwise_and(left, cv2.bitwise_not(left_orb))
    right = cv2.bitwise_and(right, cv2.bitwise_not(right_orb))
    return {
        "left_girl": feather(left),
        "right_girl": feather(right),
        "orb_left": feather(left_orb),
        "orb_right": feather(right_orb),
    }


def write_rgba(image: np.ndarray, alpha: np.ndarray, path: Path) -> None:
    rgba = np.dstack([image[:, :, ::-1], alpha])  # BGR -> RGBA
    Image.fromarray(rgba, "RGBA").save(path)


def atlas_text(names: list[str]) -> str:
    pages: list[str] = []
    for name in names:
        pages.extend([
            f"{name}.png",
            f"size: {W}, {H}",
            "format: RGBA8888",
            "filter: Linear, Linear",
            "repeat: none",
            name,
            f"  bounds: 0, 0, {W}, {H}",
            "  rotate: false",
            "  index: -1",
            "",
        ])
    return "\n".join(pages)


def skeleton(names: list[str]) -> dict:
    bones = [{"name": "root"}, {"name": "backdrop", "parent": "root"}]
    bones += [{"name": name, "parent": "root"} for name in names[1:]]
    slots = [{"name": name, "bone": name, "attachment": name} for name in names]
    attachments = {
        name: {
            name: {
                "type": "region",
                "path": name,
                "x": W / 2,
                "y": H / 2,
                "width": W,
                "height": H,
            }
        }
        for name in names
    }
    return {
        "skeleton": {"spine": "4.3.26", "x": 0, "y": 0, "width": W, "height": H, "images": ""},
        "bones": bones,
        "slots": slots,
        "skins": [{"name": "default", "attachments": attachments}],
        "animations": {
            "idle": {
                "bones": {
                    "left_girl": {
                        "rotate": [{"value": -0.35, "time": 0}, {"value": 0.35, "time": 1.4}, {"value": -0.35, "time": 2.8}],
                        "translate": [{"x": 0, "y": 0, "time": 0}, {"x": 2, "y": 1, "time": 1.4}, {"x": 0, "y": 0, "time": 2.8}],
                    },
                    "right_girl": {
                        "rotate": [{"value": 0.35, "time": 0}, {"value": -0.35, "time": 1.4}, {"value": 0.35, "time": 2.8}],
                        "translate": [{"x": 0, "y": 0, "time": 0}, {"x": -2, "y": 1, "time": 1.4}, {"x": 0, "y": 0, "time": 2.8}],
                    },
                    "orb_left": {
                        "translate": [{"x": 0, "y": -8, "time": 0}, {"x": 4, "y": 8, "time": 1.4}, {"x": 0, "y": -8, "time": 2.8}],
                    },
                    "orb_right": {
                        "translate": [{"x": 0, "y": 8, "time": 0}, {"x": -4, "y": -8, "time": 1.4}, {"x": 0, "y": 8, "time": 2.8}],
                    },
                }
            }
        },
    }


def build(source: Path, output: Path) -> Path:
    output.mkdir(parents=True, exist_ok=True)
    layers = output / "layers"
    layers.mkdir(exist_ok=True)
    source_bgr = cv2.imread(str(source), cv2.IMREAD_COLOR)
    if source_bgr is None or source_bgr.shape[:2] != (H, W):
        raise ValueError(f"expected {W}x{H} PNG, got {source}")
    masks = make_masks()
    union = np.zeros((H, W), dtype=np.uint8)
    for mask in masks.values():
        union = cv2.max(union, mask)
    clean = cv2.inpaint(source_bgr, union, 7, cv2.INPAINT_TELEA)
    names = ["backdrop", "left_girl", "right_girl", "orb_left", "orb_right"]
    write_rgba(clean, np.full((H, W), 255, np.uint8), layers / "backdrop.png")
    for name in names[1:]:
        write_rgba(source_bgr, masks[name], layers / f"{name}.png")
    with Image.open(layers / "backdrop.png") as base:
        preview = base.convert("RGBA")
        for name in names[1:]:
            overlay = Image.open(layers / f"{name}.png").convert("RGBA")
            preview.alpha_composite(overlay)
        preview.save(output / "preview.png")
    (output / "two_girls.atlas").write_text(atlas_text(names), encoding="utf-8")
    (output / "two_girls.json").write_text(json.dumps(skeleton(names), indent=2) + "\n", encoding="utf-8")
    return output / "two_girls.json"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("png", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    print(f"Wrote {build(args.png, args.output)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
