"""Read-only timing and delivery diagnostics for a two-client Golem attempt."""

import argparse
import json
from collections import Counter
from pathlib import Path
from statistics import median, quantiles


def timings(samples):
    if len(samples) < 2:
        return None
    return [round(x / 1e6, 3) for x in (median(samples), quantiles(samples, n=20)[18])]


def pair_window(rows, relay, start, end):
    """Join unique state digests within this round, never across a shared log."""
    stamps = {key: {} for key in "AIOB"}

    def add(key, stamp, digest):
        if key not in stamps or not start - 500_000_000 <= stamp < end + 500_000_000:
            return
        if digest in stamps[key]:
            raise ValueError(f"ambiguous {key} digest in measurement window")
        stamps[key][digest] = stamp

    for row in rows:
        if row[1] in ("A", "B") and row[2] == "udp" and row[5] == 16:
            add(row[1], row[0], row[6])
    tx = {k: t for k, t in stamps["A"].items() if start <= t < end}
    if not tx:
        raise ValueError("no host state packets")
    for kind, timestamp, digest, _ in relay:
        if kind in ("I", "O") and digest in tx:
            add(kind, int(timestamp), digest)
    pairs = [(t, stamps["B"][k]) for k, t in tx.items() if k in stamps["B"]]
    if any(a > b for a, b in pairs):
        raise ValueError("reversed endpoint timestamps")
    result = dict(sent=len(tx), seen=len(pairs), missing=len(tx) - len(pairs),
                  p50_p95_ms=timings([b - a for a, b in pairs]))
    if stamps["I"] or stamps["O"]:
        paths = [[stamps[key][digest] for key in "AIOB"] for digest in tx
                 if all(digest in stamps[key] for key in "IOB")]
        if any(path != sorted(path) for path in paths):
            raise ValueError("reversed relay timestamps")
        result.update(ingress=len(stamps["I"]), egress=len(stamps["O"]), complete=len(paths),
                      segments_ms=[timings([p[i + 1] - p[i] for p in paths]) for i in range(3)])
    return result


def check_pair(control, trial):
    """Accept an interval comparison only when the actual runtime inputs match."""
    def inputs(attempt, ms):
        root = attempt.parents[1]
        build = json.loads((root / "build.json").read_bytes())
        identity = json.loads((root / "qa_report.json").read_bytes())["identity"]
        if build.pop("ms") != ms or identity.pop("interval") != ms:
            raise ValueError(f"expected {ms} ms run")
        if (build.pop("client") == build["original"]) != (ms == 200):
            raise ValueError("unexpected client copy")
        override = identity.pop("companion", None)
        if not build.get("companion") or (override and build["companion"] != override):
            raise ValueError("missing or inconsistent runtime companion")
        return attempt.parent.name, build, identity

    if inputs(control, 200) != inputs(trial, 100):
        raise ValueError("mismatched scenario, build, companion or runner; not an interval comparison")


def replay(folder):
    def read(name):
        return json.loads((folder / name).read_bytes())

    counters = read("capture-stats.json")
    if any(name not in counters or counters[name][1] for name in ("A", "B")):
        raise ValueError("missing or dropped capture samples")
    actions = map(json.loads, (folder / "actions.jsonl").read_text().splitlines())
    quit_at = next((a["at"] for a in actions if a["action"] == "quit_match"), None)
    if quit_at is None:
        raise ValueError("missing end of paired observation")
    end = int(quit_at * 1e9) - 500_000_000
    start = end - 9_000_000_000
    logs = folder.parents[1].glob("relay-*.log")
    relay = (line.split() for path in logs for line in path.read_text().splitlines())
    rows = read("edges.json")
    result = pair_window(rows, relay, start, end)
    # A also sees the bridge in the host namespace. Isolate the dominant
    # host flow, and report B's incoming QUIC payload separately.
    traffic = [r for r in rows if start <= r[0] < end]
    ports = Counter(r[3] for r in traffic if r[1:3] == ["A", "quic-tx"])
    if ports:
        host = ports.most_common(1)[0][0]
        result["quic_payload_Bps"] = {
            "dominant_tx": round(sum(r[5] for r in traffic if r[1:4] == ["A", "quic-tx", host]) / 9, 1),
            "peer_rx": round(sum(r[5] for r in traffic if r[1:3] == ["B", "quic-rx"]) / 9, 1),
        }
    data = read("golem.json")
    result.update(window_ns=[start, end], relay=data["relay"], median_outside=median(data["outside"]),
                  peak_outside=max(data["outside"]), median_apart=median(data["apart"]))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pair", action="store_true", help="require matching 200 ms and 100 ms attempts")
    parser.add_argument("attempts", type=Path, nargs="+")
    args = parser.parse_args()
    if args.pair:
        if len(args.attempts) != 2:
            parser.error("--pair needs two attempts: 200 ms then 100 ms")
        try:
            check_pair(*args.attempts)
        except (KeyError, ValueError) as exc:
            parser.error(str(exc))
    print(json.dumps({str(p): replay(p) for p in args.attempts}, indent=2))
