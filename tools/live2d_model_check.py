#!/usr/bin/env python3
"""Validate the files referenced by a Live2D Cubism model zip.

This is a packaging check only. Rendering and physics execution are verified by
the Ayagami runtime; this script deliberately has no third-party dependency.
"""

from __future__ import annotations

import argparse
import json
import posixpath
import sys
import zipfile
from pathlib import PurePosixPath


def fail(message: str) -> None:
    raise ValueError(message)


def safe_member(name: str) -> str:
    normalized = posixpath.normpath(name.replace("\\", "/"))
    if normalized.startswith("../") or normalized in ("..", ".") or normalized.startswith("/"):
        fail(f"unsafe archive member: {name}")
    return normalized


def resolve(base: str, reference: str) -> str:
    return safe_member(posixpath.join(base, reference))


def check(path: str) -> dict[str, object]:
    with zipfile.ZipFile(path) as archive:
        members = {safe_member(info.filename) for info in archive.infolist() if not info.is_dir()}
        models = sorted(name for name in members if name.lower().endswith(".model3.json"))
        if len(models) != 1:
            fail(f"expected exactly one .model3.json, found {len(models)}")
        model_path = models[0]
        with archive.open(model_path) as stream:
            model = json.load(stream)

        refs = model.get("FileReferences")
        if not isinstance(refs, dict):
            fail(f"{model_path}: missing FileReferences")
        base = str(PurePosixPath(model_path).parent)

        required = {"Moc": ".moc3", "Physics": ".physics3.json"}
        checked: dict[str, str] = {}
        for key, suffix in required.items():
            value = refs.get(key)
            if not isinstance(value, str) or not value:
                fail(f"{model_path}: FileReferences.{key} is required")
            member = resolve(base, value)
            if member not in members:
                fail(f"missing {key}: {member}")
            if not member.lower().endswith(suffix):
                fail(f"{key} has unexpected extension: {member}")
            checked[key] = member

        textures = refs.get("Textures")
        if not isinstance(textures, list) or not textures:
            fail(f"{model_path}: FileReferences.Textures must be a non-empty array")
        checked_textures = []
        for value in textures:
            if not isinstance(value, str) or not value:
                fail(f"{model_path}: invalid texture reference")
            member = resolve(base, value)
            if member not in members:
                fail(f"missing texture: {member}")
            checked_textures.append(member)

        optional = {}
        for key in ("Pose", "DisplayInfo", "UserData"):
            value = refs.get(key)
            if isinstance(value, str) and value:
                member = resolve(base, value)
                if member not in members:
                    fail(f"missing optional {key}: {member}")
                optional[key] = member

        return {
            "model3": model_path,
            "moc3": checked["Moc"],
            "physics3": checked["Physics"],
            "textures": checked_textures,
            "optional": optional,
            "members": len(members),
        }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model_zip", help="zip containing one Cubism .model3.json")
    args = parser.parse_args()
    try:
        result = check(args.model_zip)
    except (OSError, ValueError, json.JSONDecodeError, zipfile.BadZipFile) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    print(json.dumps({"status": "pass", **result}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
