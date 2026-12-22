"""Watch a Winlink Express mailbox folder for a new message; on its arrival touch RUN/arrived,
then check its attachment against a SHA-256. Prints only sizes, hashes and times, never headers.

python -I watch.py RUN_DIR MESSAGES_DIR SHA256
"""

import email
import email.policy
import hashlib
import json
import sys
import time
from pathlib import Path

run_dir, folder, want = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
before = {p.name for p in folder.glob("*.mime")}
(run_dir / "watching").write_text(json.dumps(sorted(before)), encoding="utf-8")
while True:
    new = [p for p in folder.glob("*.mime") if p.name not in before]
    if new:
        break
    time.sleep(0.2)
(run_dir / "arrived").write_text(str(time.time()), encoding="utf-8")
seen_at = time.time()
result = {"file": new[0].name, "seen_wall": seen_at}
for _ in range(50):
    try:
        msg = email.message_from_bytes(new[0].read_bytes(), policy=email.policy.default)
        parts = [
            (p.get_filename(), p.get_payload(decode=True)) for p in msg.walk() if p.get_filename()
        ]
        if parts:
            result["attachments"] = [
                {"bytes": len(b or b""), "sha256": hashlib.sha256(b or b"").hexdigest()}
                for _, b in parts
            ]
            if any(a["sha256"] == want for a in result["attachments"]):
                break
    except Exception as error:  # a file still being written
        result["error"] = repr(error)
    time.sleep(0.2)
result["verified"] = any(a["sha256"] == want for a in result.get("attachments", []))
(run_dir / "arrival.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
print(json.dumps(result))
