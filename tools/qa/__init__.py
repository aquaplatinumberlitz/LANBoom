"""Shared LANBoom QA primitives. No client starts on import."""

import shutil


def require_space(path, minimum_gib):
    """Reject new work before allocating scratch space. Never evict evidence."""
    free = shutil.disk_usage(path).free
    if free < minimum_gib * 1024**3:
        raise FileNotFoundError(
            f"{path}: {free / 1024**3:.2f} GiB free, need {minimum_gib} GiB; "
            "check the volume and retention plan before --resume"
        )
