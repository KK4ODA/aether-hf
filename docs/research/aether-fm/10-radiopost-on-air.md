# Aether FM Phase F: RadioPost on the air (sessions F1 and F2)

RadioPost carried mail over Aether FM on the air on 2026-12-14, client to gateway and station to
station, and every message arrived whole and once. Gate 6 passes on four of its rows and misses
one: a large transfer ran at 41 % of rung 5's rate, against 85 %. The cause was the link's slot
sizing, not FM: a slave with a long queue was granted alternating rooms of 6 and 1 frames. That is
fixed (ADR-0135 §8). Two rows were not measured, since no RPMI trace was set. The session found
four RadioPost defects, three of them fixed in RadioPost PR 16. Session F2 (2026-12-15) ran the
large transfer again with the fix: full rooms, 60 % of rung 5, the exchange's own ceiling.

## Stations and set-up

| | Home | Stone Mountain |
| --- | --- | --- |
| Radio | IC-9700, FM-D, keyed by RTS on COM13 | FTM-6000 on a Digirig, keyed by RTS (VSPE) |
| Aether | portable `aetherd --air fm` (zip fm-air-89cbf32c, 0.2.0-beta.202), control port 8525 | the same |
| RadioPost | client 0.1.0-beta.54 as KK4ODA | RadioPost Gateway as WD5EMA-12 (automatic control, "operator checks rules"); client as KK4ODA and WD5EMA |
| Channel | 145.530 MHz FM, 12.5 kHz | the same |

The gateway was registered with radiopost.org for the session only and unregistered at 02:34:22Z
(credential 56 revoked). Times below are UTC, read from both stations' uploads
(`aetherd-fm.log`, `radiopost.log`, `gateway.log` and the recordings' sidecars).

## The calls

| Call | Time | Result |
| --- | --- | --- |
| First contact, gateway | 01:51:24 to 01:54:21 | 3 messages up, 1 down (36 176 bytes, listed 01:51:41, arrived 01:54:09); the Gmail test email collected by radio |
| Known peer, gateway | 01:59:00 to 01:59:37 | 1 message up; 34 s by the operator's watch |
| Broken link, gateway | 02:08:39, cut about 02:09:12 | message nd6gzj (2 244 bytes) held at 960 bytes |
| Resume, gateway | 02:10:18 to 02:10:48 | the rest of nd6gzj, stored once |
| Station to station | 02:32:12 to 02:33:00 | one message each way (WD5EMA's 7 216 bytes), 48 s |

A call at 01:58:00 was stopped by the operator. The station-to-station test took four tries
before the one that worked, each for a RadioPost defect below.

The broken link was a VFO move to a quiet frequency for about 90 s. The plan's 40 dB attenuator
would have meant pulling the antenna under transmission, which the operator refused. The cut came
during the gateway's download of a 2.2 kB message, not the 50 kB the plan named, so this row is
weaker evidence than the harness's (Phase F prep: 90 s outage, 34.4 of 50.7 kB resumed).

## Gate 6 (J.2) row by row

| Row | Criterion | Result |
| --- | --- | --- |
| Station to station | byte for byte | Pass. Both messages delivered; each side kept the session to report to the post office. |
| Client to gateway | completes | Pass, twice (first contact about 3 min, known peer 37 s). |
| Weak or intermittent links | stored once within three sessions; resumed at a non-zero offset | Pass. The client held 960 of 2 244 bytes; the next call carried 1 446 and the message was stored once. |
| Recovery after a disconnect | `disconnected` under 60 s; RP-3's 300 s timer first in 0 runs | Pass at the client: Aether said `disconnected: no response` about 45 s after the cut. The gateway's Aether never declared the link lost: it stayed up about 72 s, until the client called again ("KK4ODA called again"). The harness showed the same (about 100 s). |
| Retransmission and buffering | 0 duplicate PDUs | Not measured: no RPMI trace was set. |
| Large messages | 85 % of the PHY rate | Miss: 41 % (below); 60 % in F2 with full rooms. |
| Short control traffic | 0 RP-3 turns split | Not measured: no RPMI trace was set. |
| No conflicting retries | 0 | Pass: no RadioPost retry while a link was up. |

## The large transfer

The first contact's 36 kB download ran at about 1.95 kbit/s. The home station filed 98 data
frames from the gateway: 89 at rung 5 decoded, 4 at rung 6 failed, 4 at rung 4 and 1 at rung 2
decoded. Rung 5 carries 397 bytes in a 0.668 s frame, about 4.75 kbit/s, so the path was clean and
the rung right; the time went elsewhere.

The gateway, as slave, sent alternate transmissions of six frames and one (C555555, then C5),
later five and two (C55555, then C55): seven frames over two transmissions, every time. A slave
states how many frames it still has in a 3-bit field, so 7 means "seven or more". The master took
the frames it had just decoded from that count (ADR-0135 §2): it read 7, decoded 6, and granted
1. Every second exchange carried one frame for a whole turnaround's cost. The rule is HF's too;
on HF the same alternation showed in the model at 2 300 Hz (rooms 3, 4, 3, 4).

Fixed (ADR-0135 §8, aether-hf branch `claude/project-thread-c0xksh`): a count at the field's top
is taken as it stands. In the model the slave's rooms became 6, 6, 6, and 20 kB at 500 Hz went
14 % sooner. No wire change, so only the master needs the build. The FM build (branch
`claude/project-thread-n6am2a`) needs the change before the large-transfer row is run again.

## RadioPost defects

1. **A station call on FM asked for a bandwidth.** The panel's P2P call always sent its
   **Bandwidth** (2300 or 500 Hz), and Aether FM refused it as `unsupported`. Worked around on the
   air with the command line, `radiopost call WD5EMA --station --adapter ws://127.0.0.1:8525/v1
   --dial 145.53`. Fixed in RadioPost PR 16: a call on Aether FM or VARA FM names no bandwidth.
2. **"Set the radio to 145.530 MHz USB by hand"** on an FM channel. Fixed in PR 16: it says FM.
3. **The mountain PC's DNS over HTTPS failed**, so its client never fetched radiopost.org's key,
   and the station call was refused `unknown-post-office`. Worked around with `radiopost --as
   WD5EMA trust radiopost.org c51ee33e…9c76` (kid 37030f82). PR 16 makes the refusal name that
   command. Not built: fetching the key through the post office's signed info document when DNS
   fails.
4. **The mountain client's modem address was 8515** (Aether HF's port) since 00:55, so the first
   station call went unanswered. An operator's error, found by the log; nothing to fix beyond the
   Setup guide.

## Owed

- The large-transfer row against 85 %: full rooms reach 60 % (session F2, below); more needs a
  longer FM room.
- Duplicate PDUs and split turns over a long transfer (F2's trace covers a short call only).
- The broken-link row again on the air: both ends should now declare the cut lost in about
  46 s (below).

## The link timeout after a cut (fixed 2026-12-14)

The gateway held the cut link because its link timeout, four whole exchanges, priced an idle
exchange with the tone floor's open window (10 s, doubled) and floor control frame. FM has no
floor and never opens that window, so its exchange read 26.8 s instead of 15.5, and the
timeout 107 s. The master gives up after nine silent slots (43 s with little to send, about
70 s with a long queue), or at its own link timeout. Fixed on master (`floor_modes > 0` decides
the window; HF unchanged, its vectors byte for byte). Four of FM's corrected exchanges are
still 62 s, past J.2, so FM's protocols count three (`FM_LINK_TIMEOUT_EXCHANGES`, the author's
choice): about 46 s.

On the harness (`bench/scenarios/fm/fm-narrow-cut.toml`: the called station sending 50 kB, a
150 s outage, three draws), from the cut to idle:

| Build | Client (master) | Gateway (slave) |
| --- | --- | --- |
| Before | 58.3 s | 102.7 s |
| The window fixed | 58.3 s | 58.3 s or sooner |
| With three exchanges | 43.9–44.0 s | 45.2–45.4 s |

Every draw's next call connected and carried its message; no radiated overlap.

## Session F2: the large transfer again (2026-12-15)

The slot fix works on the air: the gateway sent full rooms of six frames in every exchange, and a
51 327-byte random file came down at 2.84 kbit/s, 60 % of rung 5's rate. That is the ceiling of
the exchange itself, so the 85 % row still misses. Reaching it needs longer FM rooms, a protocol
change on FM only.

Both stations ran the FM zip `fm-air-d7e83716` (the slot fix, ADR-0135 §8, and the link timeout
in FM's own family) and RadioPost 0.1.0-beta.58, with `RADIOPOST_RPMI_TRACE` on. The file was
made incompressible (`Random.NextBytes`): the first try's "50 kB" text file deflated to
2 126 bytes, and so had F1's.

| Call | Time | Result |
| --- | --- | --- |
| Text file | 00:21:50 to 00:22:19 | one 2 345-byte message down (the deflated text); traced |
| Random file | 00:33:19 to 00:36:06 | message 7ey642, 51 327 bytes, listed 00:33:24, received 00:36:00 |

The home station (master) filed 136 data frames from the gateway: 127 at rung 5 and 6 at rung 4,
all decoded alone, and 6 at rung 6 that failed (4 at RV 0, 2 at RV 2; 2 blocks rescued by
combining). The rate controller tried rung 6 in four transmissions at 15 to 17 dB and stayed at
5. No silent slot, forfeit or late drop. The SNR read 14 to 20 dB.

From the gateway's first data frame (40.8 s into the recording) to its last (190.9 s), Aether
delivered 53 218 bytes (the file and RadioPost's framing) in 150.1 s: 2.84 kbit/s. The operator
saw a little over 3 kbit/s on the dashboard. F1's 36 kB had run at 1.95 kbit/s.

| Part of one exchange | Seconds |
| --- | --- |
| Master keyed: its header (0.668 s), the key lead and tail | 0.88 |
| Master's release to the slave's first frame on the air (decode, slave's key lead) | 0.70 |
| Slave's transmission: its answer and six rung-5 frames | 4.68 |
| Slave's last frame to the master's key | 0.35 |
| Total | 6.61 |

Six frames carry 2 382 bytes in 4.01 s of the 6.61 s: 61 % of rung 5, 2.88 kbit/s. The transfer
ran at that ceiling. The rest is two control frames (23 %) and two turnarounds (16 %). On HF a
data frame is 1.054 s, so the same six frames are a larger share of an exchange; FM's 0.668 s
frames make the fixed costs weigh more.

What the room would need, at these turnarounds:

| Data frames a room | Slave keyed | Share of rung 5 |
| --- | --- | --- |
| 6 (now) | 4.7 s | 61 % |
| 12 | 8.7 s | 76 % |
| 20 | 14.0 s | 84 % |
| 24 | 16.7 s | 86 % |

A room's size is a protocol constant (`MAX_BURST`, six data frames, stated in each frame's
count). A longer FM room is a change to FM's protocol only, which has no stations on the air
but these two. Leaving out the slave's answer frame when data follows would give 67 % at six
frames. Either is the author's call; so is restating the row as a share of the exchange's own
ceiling.

The RPMI trace of the random file's call was not uploaded, so its duplicate-PDU and split-turn
rows are counted from the text file's call only: one message, no PDU sent twice, no turn split.
RadioPost names a message by the hash of its content, so "received 7ey642" is the byte-for-byte
check.
