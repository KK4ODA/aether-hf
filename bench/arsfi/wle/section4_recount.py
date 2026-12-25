"""Recount Section 4's counted sessions from raw facts: each message's attachment SHA-256 against
the payload file the driver wrote, and its id count in the Relay store now; for messages
collected, the Inbox count the driver took from the files when it judged (the client copies are
re-mirrored before every session, so those Inboxes are gone now). Read-only. Prints no content."""

import csv
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import section4 as s4

RUNS = s4.RUNS
relay = s4.RELAY_DIR / "Messages"
with open(RUNS / "results.csv", newline="", encoding="utf-8") as f:
    rows = list(csv.DictReader(f))


def payload(mid: str) -> str:
    p = RUNS / "payloads" / f"{mid}.dat"
    return s4.sha(p.read_bytes()) if p.exists() else ""


def relay_check(mid: str) -> str:
    n = s4.count_id(relay, mid)
    want = payload(mid)
    got = s4.attachment_hashes(relay / f"{mid}.mime")
    ok = "no payload" if not want else ("match" if (s4.SIZE, want) in got else "NO MATCH")
    return f"{mid} relay:{n} sha:{ok if n else '-'}"


delivered = []
extra = []
not_delivered = []
for r in rows:
    if r["counted"] != "True" or not r["session"].startswith("k") or r["session"].startswith("k-"):
        continue
    sent = r["sent_ids"].split()
    exp = r["expected_ids"].split()
    inbox = dict(x.split(":") for x in r["inbox_counts"].split()) if r["inbox_counts"] else {}
    parts = [relay_check(m) for m in sent]
    for m in exp:
        parts.append(
            f"{m} inbox:{inbox.get(m, '0')} sha-at-judge:{r['received_sha_ok']} "
            f"(gateway copy {relay_check(m).split(' ', 1)[1]})"
        )
    valid = "valid" if r["valid"] == "True" else f"invalid ({r['reason']})"
    raw_ok = (
        r["valid"] == "True"
        and all(
            s4.count_id(relay, m) == 1 and relay_check(m).split("sha:")[1] == "match" for m in sent
        )
        and all(inbox.get(m) == "1" for m in exp)
        and r["received_sha_ok"] in ("", "True")
    )
    if r["valid"] == "True" and "-x" in r["session"]:
        extra.append(f"{r['session']} {r['kind']} {'delivered' if raw_ok else 'not delivered'}")
    elif r["valid"] == "True":
        (delivered if raw_ok and (sent or exp) else not_delivered).append(
            f"{r['session']} {r['kind']}"
        )
    print(f"{r['session']:14} {r['kind']:12} {valid:9} " + "; ".join(parts))
print()
print(
    f"valid counted: {len(delivered) + len(not_delivered)}, "
    f"delivered by raw facts: {len(delivered)}"
)
print("added sessions:", ", ".join(extra) or "none")
print("not delivered:", ", ".join(not_delivered) or "none")
