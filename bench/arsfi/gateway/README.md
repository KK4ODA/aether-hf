# Gateway behaviour on 0.3.0-beta.26, for ARSFI Section 4

ARSFI's standard, Section 4: "Demonstrate that the station defers new calls on a busy channel,
releases push-to-talk on timeout or host failure, and returns to unattended listening after
recovery." These scenarios show each on the harness, with the daemon built from the tag
`v0.3.0-beta.26` (the build the screening record tested). Run on 2026-12-25.

Three of the four pass. **Busy-channel deferral fails in every draw**: the station calls into
another station's exchange.

## How they run

Each scenario is two daemons through the scenario harness (`tools/session_matrix.py`): `b` is
the gateway (KK4ODA, a host program standing in for RMS Trimode), `a` the client (KE4QCM, a
host program standing in for Winlink Express). 2300 Hz, ITU Good at 10 dB.

```
python tools/session_matrix.py bench/arsfi/gateway/g2-key-watchdog-2300.toml \
    --daemon <beta.26 aetherd> --out <dir>
python bench/arsfi/gateway/judge.py <dir>/g1-busy-deferral-2300 ...
```

The harness's own pass column says only that the session completed. `judge.py` is the verdict
for the busy scenarios: it rebuilds when the other signal was on the air (the QRM source's own
schedule, 10 ms steps) and checks each of the client's call tries against it. A try that
overlaps the other signal at all fails.

## Results

| Scenario | What it shows | Draws | Verdict |
|---|---|---|---|
| `g2-key-watchdog-2300` | `max_key_s` = 8 s at the gateway; a 10 s tuner tone | 1 | Pass: keyed 14.4 to 22.4 s of air, exactly 8.0 s, "watchdog: key time exceeded"; then answered a call and carried mail |
| `g3-gateway-program-dies-2300` | The gateway's host program vanishes while sending 20 kB, then restarts | 1 | Pass: the station sent the dead program's queue for 60 s at most, closed, identified, went idle and answered the restarted program's next call |
| `g4-client-program-dies-2300` | The client's host program vanishes during a session, then restarts | 1 | Pass: as g3 from the other end; the next call was answered |
| `g1-busy-deferral-2300` | Another station's ARQ exchange (bursts, turnarounds) on the channel when the client asks to call | 3 | Fail, 3 of 3 |
| `g1s-busy-steady-signal-2300` | One steady signal that never pauses | 3 | Fail, 3 of 3 |
| `g1b-busy-both-ends-heard-2300` | g1 with both ends of the other exchange heard at one level | 3 | Fail, 3 of 3 |

No run had a radiated overlap between the two daemons, and no keying longer than `max_key_s`.

### g1: the call tries against the other signal

| Draw | Held | Try (s of air) | Over the other signal |
|---|---|---|---|
| g1 s101 | 5.0 s | 39.99 to 46.83 | 5.94 s |
| g1 s1101 | 0.4 s | starts as a burst ends | 5.77 s |
| g1 s2101 | 14.7 s | 49.71 to 56.55 | 5.36 s |
| g1s s101 | 5.8 s | | 6.83 s |
| g1s s1101 | 0.6 s | | 6.84 s |
| g1b s101 | 6.0 s | 41.05 to 47.88 | 6.15 s |
| g1b s1101 | 0.4 s | 35.39 to 42.23 | 5.77 s |
| g1b s2101 | 55.6 s | 90.61 to 97.44 | 6.08 s |

## Why the deferral fails

beta.26 holds a call while its busy detector says the channel is busy (`held_for_busy`,
`station.rs`). The detector calls the channel busy when the audio stands 6 dB over a learned
noise floor, and clear 0.75 s after it falls below. Two things defeat it:

1. **A turnaround is longer than the hangover.** In g1 s2101 the near station's burst ended at
   48.49 s. Its partner's answer, heard 6 dB weaker, stood 2.8 dB over the floor, under the
   margin. The hangover ran out and the client keyed at 49.71 s, inside the answer. The near
   station's next burst came at 50.53 s, inside the client's 6.8 s call try.
2. **A long burst is learned as the floor.** The floor is the lowest steady level over the last
   few seconds. A burst longer than that raises the floor to the burst (g1b: from −22.5 to
   −17.6 dBFS), the threshold follows it, and the station reads the channel as clear in the next
   gap. A signal that never pauses (g1s) is learned in about 5 s.

So beta.26 defers only while energy stands 6 dB over its floor, and for 0.75 s after. It does
not wait out another mode's ARQ turnarounds, and it does not hold against a signal it has
learned as noise.

The watchdog and the host-failure behaviour are as the code says. On a host failure the key is
not dropped at once: the station closes the session as Disconnect does, sending what the dead
program queued for up to 60 s (each transmission within `max_key_s`), then identifies and
listens.

## Not covered here

- The Windows shell restarts the daemon only when it exits with code 75; a crash shows a dialog
  and is not restarted. Linux's systemd unit restarts it (`Restart=on-failure`).
- A real radio's keying. The harness keys nothing; `g2` shows the daemon's watchdog, not a
  radio's own timeout.
