
## 2026-12-25 10:33Z: check dates copied into the Section 4 templates (bench step)

The Winlink Express Registration window opened at k2-4 (03:43Z), 24 h 21 s after the templates'
Last Registration Check (12-24 03:42:36Z, copied in on 12-24 with the author's approval). On the author's
"Can you restart" (10:32Z) and the coordinator's instructions, the three keys Last Registration
Check, Last Password Check and Last Password Recovery Email Check were set in s4-a, s4-a-send,
s4-b and s4-b-send to what Winlink Express last wrote: rmsx-a's 12-25 03:49:00-02Z stamps for
KK4ODA; rmsx-b's WD5EMA section (check 12-25 03:37:29Z, password stamps 12-25 00:55:47-48Z) for
WD5EMA, the 2026-10-08 section untouched. No other key changed. Backups: RMS Express.ini.pre-date
in each template. (A first edit at 10:32:43Z had written the current time into all stamps; it was
undone from its backup before this copy.) The dates hold until 12-26 03:37Z.

## 2026-12-25 14:31Z: scratch Trimode's daily usage limit raised (bench step)

Finding: from 13:57Z the scratch Trimode refused WD5EMA over its daily limit ("WD5EMA has no time
remaining with KK4ODA-10, usage reset at 0000z - Disconnecting", 4 s after connecting; ABORT 30 s
later). The limit was the ini's Default Max Daily Usage=120, minutes per callsign per UTC day. Three
seed sends were refused this way (k6-2-seed2-a1, k6-3-seed1-a1, k6-3-seed2-a1) before any message
moved, and each message stayed whole in WD5EMA's Outbox: uncounted rows, "not delivered, no loss".
With no mail waiting, k6-3-a1, -a2 and -a3 each ended about 22 s after the call and stay invalid,
"transfer ended before the cut".

On the coordinator's yes (14:29Z), Default Max Daily Usage was set to 1440 in the scratch
`RMS Trimode.ini` at 14:31Z; no other key changed. It goes back from `RMS Trimode.ini.pre-s4` at
the end. The run script now stops at a seed that is not delivered.

## k7-2-a1: the recall cancelled by Winlink Express's busy-channel check (counted, valid)

Winlink Express's busy-channel check cancelled the recall while the gateway still held the session
the kill left open; the driver did not call again. Message whole in the Outbox, held 0 times, not
marked sent. The row stays in the count as recorded, verdict "not delivered, no loss": the method
makes a session invalid only for a bench fault before the call.

From the daemons' logs and session histories (`a` the client's, `b` the gateway's):
- Winlink Express was killed at 15:43:14.8Z, 51.8 s after the call. The client's daemon, the
  session's master, then closed the session as Disconnect does, with its 60 s drain: "closing:
  sending the last 37396 bytes (60 s at most)".
- The restarted Winlink Express attached at 15:43:42Z while that session was still up, said
  `LISTEN ON`, and never sent `CONNECT`: its Busy Channel dialog counted down and cancelled.
- The session ended at 15:44:23-24Z, 68.9 s after the kill: the client's daemon "disconnect: 1058
  bytes not delivered; closing 69 s after the disconnect was asked", end `closed`; the gateway's
  daemon end `peer disconnected` at 15:44:23.7Z. Not a link timeout. Both identifiers went out
  (15:44:28.5Z gateway, 15:44:32.9Z client).
- The gateway's daemon received 49 888 of the client's 50 946 bytes; Trimode stored nothing of the
  incomplete message (held 0 times).
- The driver's recall had failed ("the call: not within 30 s") and its loop then waited for a
  DISCONNECTED that a cancelled call never brings, until the 1200 s limit at 16:02:22Z.

## k7-5-a1: the same as k7-2 (counted, valid)

The same note applies. Winlink Express was killed at 16:18:47.6Z, 52.1 s after the call; the
client's daemon closed the session with its drain ("closing: sending the last 38897 bytes (60 s
at most)"; "disconnect: 253 bytes not delivered; closing 72 s after the disconnect was asked"),
end `closed` at the client 16:20:01.7Z and `peer disconnected` at the gateway 16:20:00.7Z, 73 s
after the kill; not a link timeout. The restarted Winlink Express attached at 16:19:19Z, never sent
`CONNECT` (its Busy Channel dialog counted down from 16:20:20Z), and the driver waited to the
1200 s limit. Message 32D0UZY44HY4 whole in the Outbox, held 0 times, not marked sent. Both
identifiers went out.

## 2026-12-25 16:39Z: the recall loop fixed before kind 8 (driver change)

On the coordinator's yes (16:16Z), the run was held after k7-5 (a `hold` file the run script
checks before any kind) and `section4.py`'s recall loop changed: a recall that has not connected
within 120 s (`RECALL_CONNECT_S`) calls again, up to the 20-minute limit, as the written method
says ("the client calls again until delivered or 20 min"). One added kind-7 session, k7-x1, runs
after the fix; it is an addition in its own row, never a substitute for k7-2.
The fix is commit a0df1ea5 on claude/project-thread-4sntqq, pushed 16:40Z.

## 2026-12-25 18:52Z: the run ended; tally from raw facts; bench restored

Kind 8 (kill Trimode while receiving) delivered 5 of 5: 493, 521, 497, 422, 503 s call to FQ, the
kill at 94.4-94.6 s, two calls each, each message once in KK4ODA's Inbox with a matching hash.

`section4_recount.py` (output in `recount.txt`) recounts every counted row from raw facts: a sent
message's attachment SHA-256 against its payload file and its id count in the Relay store now; a
collected message's Inbox count as the driver read it from the files when it judged (the client
copies are re-mirrored before each session) and the gateway copy's hash. 35 valid counted
sessions, 33 delivered; not delivered k7-2 and k7-5 (kill-client), each message whole in the
Outbox, held 0 times. Added session k7-x1 delivered. No duplicate, no partial, no message marked
sent and not held. Kind 4, judged on all: teardown clean in 36 of 36 valid sessions (k7-x1
included), both closing identifiers in 36 of 36.

The scratch `RMS Relay.ini` and `RMS Trimode.ini` were put back from their `.pre-s4` copies (the
ini as it stood after the run is kept as `.after-s4`); Default Max Daily Usage is 120 again. The
firewall rules, the templates (with their `.pre-date` copies) and the live gateway were left as
they are.
