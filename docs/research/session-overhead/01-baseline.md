# Session overhead: the field check and the baseline account

Status: working notes, 2026-12-28. Study only: nothing here changes Aether.

Identification takes most of a session's ending. In the beta.32 baseline the ending lasts a
median 10.6 s, and 8.7 s of it is the two Morse identifiers. A first call to a station not heard
in the last 15 minutes takes about 10 s, against about 3 s when the station was heard. Calling
and ending together are 51 to 59 % of the field's short sessions, so the study goes on
(00-plan.md §3.3: the line was 30 %).

## The field check

Three caller logs from the uploads (`/mnt/project-files/session-overhead/field/`), read with
`scratch/field_log.py`. Each session runs from the program's connect request to the release of the
caller's closing identifier. The middle is the session between connected and the disconnect.

| Caller, path | Sessions | Median total | Call | Middle | Ending |
|---|---|---|---|---|---|
| K2MO to K4NWX, 20 m, 2300 Hz, 2026-12-21 | 4 | 28.4 s | 15 % (2.7 s, one 8.1 s) | 42 % | 44 % (10.3 s) |
| K2MO to KK4ODA-1, 40 m, 2026-12-27 21:34Z | 3 | 81.0 s | 7 % (2.6 to 10.9 s) | 75 % | 18 % (10.3 to 30.8 s) |
| K2MO to KK4ODA-1, 2026-12-27 22:22Z | 3 | 71.4 s | aborted by the operator | | |

The second set's share is low because one session carried a 187 s transfer. Its two short sessions
are 51 % and 59 % call and ending. Calls whose first try was a both-ways try (H) took 9.7 to
10.9 s; calls with an OFDM try (C) to a station heard strong took 2.6 to 2.8 s. The 30.8 s ending
(21:34Z) holds a repeated DISC.

## The baseline account

beta.32 (`v0.3.0-beta.32`), the nine short scenarios of 00-plan.md §3.4, ten draws each: 90 runs,
200 sessions, all passed and connected. `scratch/account.py` splits each session by the harness's
own record of every keying (`channel.json`). Shares are of the summed T_release (15 388 s).

| Phase | Share |
|---|---|
| Call (request to the acceptance's end) | 10.3 % |
| Data transmissions | 49.8 % |
| Control transmissions in the middle | 7.9 % |
| Silence in the middle | 18.7 % |
| Ending (first DISC to the last transmission's end) | 13.4 % |

The harness's short scenarios carry more data than the field's, so their call and ending shares
are smaller: 24 % together, against the field's 51 to 59 %.

The ending, median over 200 sessions:

| Part | Median |
|---|---|
| DISC | 0.86 s |
| DISC_ACK with the slave's Morse identifier behind it | 4.97 s |
| The master's Morse identifier | 3.70 s |
| Silence | 1.03 s |
| Whole ending | 10.56 s |

13 % of endings needed a second DISC. A call of one try took a median 8.0 s, which includes the
harness's 3.4 s listening at start. In `40m-closing-identifiers-2300` the second session of a
chain lost its first OFDM try (3.3 s) in 40 of 50 sessions: the called station had just ended the
previous session.

## Arithmetic ceilings

These are upper bounds from the timings above, not measurements.

- **Data identifier (option 3).** A data identifier for a callsign of six characters or fewer is
  one control frame: 0.43 s in the OFDM family, 3.2 s on the floor. A master that decodes its
  slave's identifier keys its own after it (ADR-0127). In OFDM the ending would be about 3 s, a
  saving of up to 7.5 s a session. It needs no change on the air: `identify_by = "data"` is a
  setting today.
- **Declared identifier length (option 4).** It matters only where the master does not decode the
  slave's identifier and waits the declared 3.5 s. Its ceiling is about 3 s in those sessions.
- **First try's kind (option 2).** An H try is about 6.8 s on the air and a C try about 1.3 s keyed
  (K2MO's log). The ceiling is 5.5 s of air, 7 to 8 s in the field's calls, for each first call to a station heard more than 15 minutes ago. It needs no
  change on the air.
- **Call pause (option 1).** It acts only on calls that reach their last try. No call in the short
  set did; on the air the unanswered calls of 2026-12-27 did. The ceiling is the pause, 15 s plus up
  to a try's length, and it trades directly against the hidden-caller line C1.

## Next

The data identifier is the first candidate. It needs no build: the same nine scenarios and seeds
run with `--identify-by data` and are paired with the baseline by draw (started 2026-12-28 14:58Z).
Judged by 00-plan.md §4 and its amendment 1.
