# ADR-0166: A session VarAC keys stays under its 25 s PTT limit

**Status:** accepted 2026-12-25 (the author's choice, 2026-12-24); built, tested in the daemon and
on the harness. Not on the air.

## 1. Context

K3JSJ (the Modem Multiplexer's author) wrote on 2026-12-23 that VarAC forces its PTT off after
20 s keyed. VarAC's release notes say so for V3.8.8 (25 May 2022): "Safety mechanism for PTT
staying keyed for over 20 seconds. initiating PTT OFF." Later notes add a PTT OFF every minute
(V6.6.13, V7.1.4's `SafetyPTTOffEveryMinute`), and VarAC's manual 10.1.0 documents only that one.

VarAC keys the radio itself when the modem says `PTT ON` on the host port (Aether's `[ptt] kind =
"host"`, ADR-0025). A transmission longer than VarAC's limit loses its end: the radio stops
transmitting while Aether still sends audio.

**The measurement (2026-12-24, HAM-MiniPC).** VarAC 16.1.8, the version on the air there, against
a stand-in modem that held `PTT ON` for 30 s, VarAC's PTT going to a Hamlib dummy rig. The pass
line written before the run was "PTT OFF within 25 s". VarAC turned PTT off **25.8 s** after its
PTT ON, idle and in a session alike, and logged "PTT is ON for too long (25 seconds). Turning PTT
OFF. This is a safety mechanism". It did not key again while the modem still held PTT ON. The
line was missed by 0.8 s, so this ADR does not rest on it: it rests on Aether's transmissions of
26.8 s, which 16.1.8 cuts at 25.8 s.

Not measured: VarAC 15.0.18 (the scratch copies on the bench), and 17.1.9, the newest release
(23 November 2026), which was not on that computer. Whether 17.1.9 keeps the same limit is
unconfirmed.

**Aether's transmissions near the limit,** from the model, the same at 2300 and 500 Hz: a tone
data frame is 5.36 s and a tone header 3.2 s, so five headerless tone frames are 26.8 s and a
header with four is 24.6 s; 22 OFDM data frames are about 23 s. With the host's 0.15 s lead and
the tail, the station's limit (`max_key_s` 30 s less lead, tail and a 1 s margin) allows both.
KISS broadcasts were already split under 25 s (`DATAGRAM_KEYING_S`, PR 45). Calls, beacons and
identifiers stay under 7 s.

## 2. Decision

While the station is keyed by its external program (`[ptt] kind = "host"`) and the program
attached said `CHAT ON`, every transmission of a session is held to the same 25 s keying the KISS
port already uses: the engine's burst limit is `25 − lead − tail − 1` s, about 23.6 s, so the
whole keying ends under 24 s. VarAC says `CHAT ON`; Winlink Express, RMS Trimode and Pat do not,
so their sessions keep the station's own limit. A station Aether keys itself keeps its limit
whatever a program says. The limit follows the program: set when it says `CHAT ON`, put back when
it says `CHAT OFF` or leaves (`Station::varac_keys`, `refresh_burst_cap`).

At the tone rungs a headerless transmission goes from five frames to four (data air −3.6 % an
exchange) and one with a header from four to three (−8.3 %). OFDM transmissions lose a frame or
two of up to 22. No wire change: the other station sizes its answers from the room the header
grants.

What it removes: nothing. The KISS port's 25 s constant is now shared by sessions.

Rejected: shortening every station's keying (the author's rule: not for everyone), and a
setting (the operator would have to know VarAC's limit).

## 3. Pass criteria (written before the harness ran)

Scenarios `80m-varac-keyed-weak-file-500` and `-2300`: two VarAC stand-ins that key their own
radios, ITU Moderate at −3 dB, a 3 kB file and a 1.5 kB reply. Three draws each (`--seeds 3`), on
the build before (master `1293c0e`) and on this one, in the cloud container.

- **K1** The build before keys longer than 24 s in at least one draw of each scenario (the
  scenarios reach the limit). This build keys no transmission longer than 24.0 s in any draw
  (`max_keyed_s = 24.0`).
- **K2** No radiated overlap and no invariant broken on this build; at least as many draws
  delivered as on the build before.
- **K3** The median of the paired ratios of air time (this build over the build before) at most
  1.10 for each scenario.
- **K4** The sessions of programs that do not say `CHAT ON`, and of stations Aether keys itself,
  are unchanged: held by the unit test `a_session_varac_keys_stays_inside_its_25_s_ptt_limit`,
  since the harness does not repeat a run to the byte.

## 4. Results

Run 2026-12-25 in the cloud container, the build before (`1293c0e`) and this one, three draws
each (seeds 166, 1166, 2166). Air is the run's whole air time; the longest keying is either
station's, from the channel's record (`channel.json`), lead and tail included.

| Scenario, draw | Longest keying before | Longest keying now | Air before | Air now | Ratio |
|---|---|---|---|---|---|
| 500 Hz, 166 | 25.1 s | 19.8 s | 412.2 s | 428.6 s | 1.040 |
| 500 Hz, 1166 | 27.7 s | 21.9 s | 402.3 s | 450.4 s | 1.120 |
| 500 Hz, 2166 | 25.1 s | 21.9 s | 431.9 s | 483.5 s | 1.119 |
| 2300 Hz, 166 | 27.7 s | 19.8 s | 396.9 s | 312.4 s | 0.787 |
| 2300 Hz, 1166 | 22.3 s | 21.9 s | 353.5 s | 377.6 s | 1.068 |
| 2300 Hz, 2166 | 25.1 s | 19.8 s | 405.3 s | 331.7 s | 0.818 |

- **K1 passes.** Before, five draws of six keyed 25.1 s (a tone header and four frames) or
  27.7 s (five tone frames); VarAC 16.1.8 would have cut each. Now the longest keying is 21.9 s
  (four tone frames).
- **K2 passes.** Every draw delivered both transfers on both builds; no radiated overlap, no
  collision, no invariant broken.
- **K3 misses at 500 Hz.** The median ratio is 1.119 against the line of 1.10; at 2300 Hz it is
  0.818. Three draws cannot resolve a difference this size: the paired ratio of one draw varies
  by about ±0.17 on these paths (rate review 6), and the 2300 Hz draws went faster, which the cap
  cannot cause. The cost expected from the frame counts is 3 to 8 %. A narrow miss goes to the
  author with its numbers; it does not pass by rule.
- **K4 passes:** the unit test holds the station's own limit for a Winlink program (no `CHAT
  ON`), for a program that leaves, and for a station Aether keys itself.

## 5. Ten more draws at 500 Hz (rule written before they ran)

K3's miss at 500 Hz is tested again on ten new draws of `80m-varac-keyed-weak-file-500`
(variants 3 to 12, seeds 3166 to 12166), each run on both builds. They are judged on their own:
the median of their ten paired air-time ratios must be at most 1.10, and K1 and K2 must hold on
them. The first three draws are reported beside them and not pooled in. If the ten pass, the
change merges; if they miss, it waits for the author, since moving a line after seeing a result
is the author's decision.

Results (2026-12-25, both builds, the ten draws on their own):

| Draw | Longest keying before | Now | Air before | Air now | Ratio | 3 kB file before | Now |
|---|---|---|---|---|---|---|---|
| 3166 | 25.1 s | 19.8 s | 439.2 s | 458.7 s | 1.044 | 259 s | 257 s |
| 4166 | 25.1 s | 19.8 s | 432.2 s | 455.7 s | 1.054 | 253 s | 278 s |
| 5166 | 25.1 s | 19.8 s | 417.6 s | 496.3 s | 1.188 | 232 s | 257 s |
| 6166 | 25.1 s | 21.9 s | 472.9 s | 473.8 s | 1.002 | 283 s | 273 s |
| 7166 | 25.1 s | 19.8 s | 430.6 s | 450.2 s | 1.046 | 256 s | 273 s |
| 8166 | 27.7 s | 19.8 s | 450.5 s | 473.2 s | 1.050 | 246 s | 257 s |
| 9166 | 25.1 s | 21.9 s | 470.0 s | 353.6 s | 0.752 | 264 s | over 300 s |
| 10166 | 25.1 s | 19.8 s | 416.7 s | 431.6 s | 1.036 | 256 s | 254 s |
| 11166 | 25.1 s | 19.8 s | 427.6 s | 452.0 s | 1.057 | 253 s | 270 s |
| 12166 | 27.7 s | 19.8 s | 431.5 s | 478.9 s | 1.110 | 257 s | 267 s |

- **K1 passes:** the build before keyed 25.1 or 27.7 s in all ten draws; now 21.9 s at most.
- **K3 passes:** the median ratio of the ten is 1.048 (1.050 without draw 9166).
- **K2 misses by one draw.** No overlap on either build, but in draw 9166 the 3 kB file took
  302 s of air, past the scenario's 300 s budget (`transfer_s`), so the harness counts it as not
  delivered and its run ended there (hence its short air). All 3,000 bytes reached the program, at
  317.6 s on its clock against the send at 15.3 s. The build before delivered ten of ten.

By §5's rule a miss waits for the author.
