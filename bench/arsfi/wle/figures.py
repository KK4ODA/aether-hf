"""The figures of one Winlink Express trial, read from its whole run folder.

    python -I bench/arsfi/wle/figures.py RUN_DIR

RUN_DIR is what ``drive.py`` and ``watch.py`` leave: ``arrival.json``, ``channel.json`` and
``status_end.json``, and each station's ``aetherd.out`` and session recording under ``a`` and
``b``. Only the first three of those are kept in the repository; the logs and recordings stay in
the run folder. The times come from the daemons' logs because the host trace carries none:
CONNECT is the control connect the program's ``CONNECT`` set off. Prints counts, sizes, hashes
and times, never what was sent.
"""

import collections
import datetime as dt
import json
import re
import statistics
import sys
from pathlib import Path

LINE = re.compile(r"^(\d{4}-\d\d-\d\dT[\d:.]+)Z (\w+)\s+(.*)$")
SENT = re.compile(r"<(\d+) base64")
SLOW = re.compile(r"slow|behind|late|ran dry|starv|capture|skip|stuck|loop:")
PAYLOAD_BYTES = 120_000


def log_lines(path):
    """(time, message) for every time-stamped line of a daemon's log."""
    out = []
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        if m := LINE.match(raw):
            out.append((dt.datetime.fromisoformat(m.group(1)).replace(tzinfo=dt.UTC), m.group(3)))
    return out


def first(lines, pattern):
    return next((t for t, m in lines if re.search(pattern, m)), None)


def every(lines, pattern):
    return [t for t, m in lines if re.search(pattern, m)]


def hms(t):
    return t.strftime("%H:%M:%S.%f")[:-4] if t else "?"


def recording(run, who):
    return json.loads(next((run / who / "recordings").glob("*.json")).read_text())


def main(run):
    a = log_lines(run / "a" / "aetherd.out")
    b = log_lines(run / "b" / "aetherd.out")
    connect = first(a, r"control: connect \{")
    connected = first(a, r"connected: ")
    writes = [(t, int(SENT.search(m).group(1)) * 3 // 4) for t, m in a if "control: send {" in m]
    message = max(writes, key=lambda w: w[1])
    arrival_rec = json.loads((run / "arrival.json").read_text())
    arrival = dt.datetime.fromtimestamp(arrival_rec["seen_wall"], dt.UTC)
    elapsed = (arrival - connect).total_seconds()
    print(f"CONNECT {hms(connect)}Z; acceptance {(connected - connect).total_seconds():.1f} s")
    print(
        f"first data write +{(writes[0][0] - connect).total_seconds():.1f} s; "
        f"largest write {message[1]} B at +{(message[0] - connect).total_seconds():.1f} s"
    )
    print(
        f"arrival {hms(arrival)}Z; {elapsed:.1f} s from CONNECT "
        f"({PAYLOAD_BYTES / elapsed * 60:,.0f} B/min), "
        f"{(arrival - message[0]).total_seconds():.1f} s from the write; "
        f"within 10 min: {elapsed <= 600}"
    )
    for att in arrival_rec.get("attachments", []):
        print(f"attachment {att['bytes']} B, verified {arrival_rec.get('verified')}")

    channel = json.loads((run / "channel.json").read_text())
    for way, v in channel["ionos"].items():
        print(f"S:N {way} {v['snr_db']} dB over {v['signal_s']} s")
    print(
        f"overlap {channel['overlap_s']}, both keyed {channel['both_keyed_s']} s, "
        f"collisions {len(channel['collisions'])}"
    )
    for call, s in channel["stations"].items():
        print(f"{call}: stalls {len(s['stalls'])}, capture skips {len(s['capture_skips'])}")
    for who, s in json.loads((run / "status_end.json").read_text()).items():
        print(f"{who} clipping {json.dumps(s.get('metrics', {}).get('clipping'))}")

    sender, receiver = recording(run, "a"), recording(run, "b")
    data = [f for f in sender["sent"] if f["kind"] == "data"]
    by_rung = collections.Counter(f["mode"] for f in data)
    blocks = collections.Counter(f["seq"] for f in data)
    print(f"sent data by rung {dict(sorted(by_rung.items(), reverse=True))}")
    print(
        f"blocks {len(blocks)}, copies {len(data)}, retransmissions {len(data) - len(blocks)}, "
        f"most copies of one block {max(blocks.values())}"
    )
    heard = [f for f in receiver["frames"] if f["kind"] == "data" and f.get("mode", 0) >= 11]
    seen, at_first = set(), 0
    for f in heard:
        if f.get("seq") not in seen:
            seen.add(f.get("seq"))
            at_first += bool(f["decoded"])
    rescued = sum(1 for f in receiver["frames"] if f.get("rescued"))
    print(f"receiver: {len(seen)} blocks, {at_first} at the first copy, {rescued} by combining")
    readings = [f["snr_3k_db"] for f in heard if f.get("snr_3k_db") is not None]
    if readings:
        print(
            f"receiver reads the data at median {statistics.median(readings):.1f} dB "
            f"({min(readings):.1f} to {max(readings):.1f})"
        )

    disconnect = first(a, r"control: disconnect")
    ends = sorted(every(a, r"ptt: released") + every(b, r"ptt: released"))
    print(
        f"caller's DISCONNECT {hms(disconnect)}Z, "
        f"{(disconnect - arrival).total_seconds():.1f} s after arrival; "
        f"last transmission ended {hms(ends[-1])}Z"
    )
    slow = [m for _, m in a + b if SLOW.search(m)]
    print(f"slow-pass lines: {len(slow)}")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
