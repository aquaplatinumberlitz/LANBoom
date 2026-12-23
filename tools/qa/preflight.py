"""Cheap, deterministic checks that run before starting Wine.

The Wine runner can spend several minutes booting clients before discovering
that a fixture omitted one UI anchor.  This module turns that into a fast,
actionable preflight failure while leaving runtime verdicts unchanged.
"""

import json
import shutil
import subprocess
from pathlib import Path


def required_reference_keys(cases):
    """Return the UI anchors implied by the selected case steps."""
    keys = set()
    for case in cases:
        if not getattr(case, "recipe", ""):
            continue
        steps = str(getattr(case, "steps", "")).lower().split()
        keys.update(("login", "lobby"))
        if "create" in steps:
            keys.add("choose")
        if "join" in steps:
            keys.add("find")
        if "room" in steps or "ready" in steps or "play" in steps:
            keys.add("room")
        if "ready" in steps:
            keys.add("ready")
        if "play" in steps:
            keys.add("match")
        if "result" in steps:
            keys.add("result")
    return tuple(sorted(keys))


def validate_references(refs_path, cases):
    """Return missing reference diagnostics without launching a client."""
    path = Path(refs_path)
    if not path.is_file():
        return [{"key": "refs", "path": str(path), "reason": "missing refs manifest"}]
    try:
        refs = json.loads(path.read_bytes())
    except (OSError, ValueError) as exc:
        return [{"key": "refs", "path": str(path), "reason": f"invalid JSON: {exc}"}]
    missing = []
    for key in required_reference_keys(cases):
        value = refs.get(key)
        if not isinstance(value, (list, tuple)) or not value:
            missing.append({"key": key, "reason": "missing anchor"})
            continue
        image = Path(value[0])
        if not image.is_file():
            missing.append({"key": key, "path": str(image), "reason": "missing image"})
    return missing


def validate_runtime_environment(*, require_user_namespace=True):
    """Check cheap host prerequisites before allocating Wine clients.

    A failed user-namespace setup is a harness/environment blocker.  Detect it
    before booting Wine so a batch records one precise blocker instead of
    spending minutes repeatedly starting clients that cannot run.
    """
    missing = []
    if require_user_namespace:
        unshare = shutil.which("unshare")
        if not unshare:
            return [{"key": "unshare", "reason": "command not found"}]
        try:
            probe = subprocess.run(
                [unshare, "-Urn", "true"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
                timeout=5,
                check=False,
            )
        except (OSError, subprocess.TimeoutExpired) as exc:
            return [{"key": "unshare", "reason": f"probe failed: {exc}"}]
        if probe.returncode:
            detail = (probe.stderr or "").strip().splitlines()
            reason = detail[-1] if detail else f"exit {probe.returncode}"
            missing.append({"key": "unshare", "reason": reason})
    return missing
