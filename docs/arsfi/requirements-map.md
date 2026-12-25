# Section 4 requirements on Aether HF 0.3.0-beta.26

Three of the gateway behaviours Section 4 asks for are shown on 0.3.0-beta.26: the key is
released at its time limit, a Winlink program that dies has its session closed in order, and the
station listens again when the program comes back. The fourth, deferring a new call on a busy
channel, failed in 9 of 9 draws. The scenarios, their runs and the reasons are in
[`bench/arsfi/gateway/README.md`](../../bench/arsfi/gateway/README.md).

Section 4's words: "Demonstrate that the station defers new calls on a busy channel, releases
push-to-talk on timeout or host failure, and returns to unattended listening after recovery.
Document how a sysop enables, disables and rolls back the mode."

All demonstrations ran on the scenario harness: two daemons built from the tag
`v0.3.0-beta.26`, each with a program on its VARA-compatible host port standing in for RMS
Trimode (the gateway) or Winlink Express (the client), 2300 Hz, ITU Good at 10 dB. The harness
keys no radio.

## Defers new calls on a busy channel

**Setting.** `[radio] wait_for_clear = true` (Setup step 4, *Wait for a clear channel*; on in every
trial of the record).

**What the build does.** A call or a probe waits while the busy detector says the channel is busy.
Nothing else waits: inside a session the link's own slots decide who transmits (ADR-0069). The
detector calls the channel busy when the audio stands 6 dB over a noise floor it learns, and
clear 0.75 s after it falls back.

**What the program sees.** `BUSY ON` and `BUSY OFF` outside a session. A `CONNECT` is answered
`OK` at once and the call goes when the channel reads clear; `CONNECTED` or `DISCONNECTED`
follows as for any call.

**Evidence.** Fails. In every draw of three scenarios (another station's ARQ exchange, the same
with both of its ends heard at one level, and one steady signal) the client's first call try
overlapped the other signal by 5.4 to 6.8 s. Two causes: the other station's turnaround is
longer than the 0.75 s hangover, so the call goes in the gap and the next burst lands on it;
and a burst longer than a few seconds is learned as the floor, after which it no longer reads
as busy.

**Status.** Reported as a known limitation of 0.3.0-beta.26, with its remedy, in
[claim.md](claim.md). The detector acts only before a call, so it does not touch the screen's
figures. The submitted build is not changed: the standard asks for one build and fixed settings
throughout.

## Releases push-to-talk on timeout

**Setting.** `[radio] max_key_s`, the key-time watchdog: 30 s in every trial of the record. The link
plans each transmission to end inside it, and a transmission still keyed at the limit is cut and
the key released.

**What the program sees.** `PTT OFF`. The daemon's log says `watchdog: key time exceeded`.

**Evidence.** Passes. `g2`: the limit set to 8 s and a 10 s tuner tone asked for; the station
keyed for exactly 8.0 s of air, logged the watchdog, then answered a call and carried mail. No
keying longer than the limit in any of the six scenarios' runs.

A session lost because the other station stopped answering ends at the link timeout, and the
program hears `DISCONNECTED` at once (host interface specification §4).

## Releases push-to-talk on host failure

**What the build does.** When the Winlink program's connection to the host port closes, its
call stops and its session closes as `DISCONNECT` does (ADR-0107): what it had queued is sent
for one minute at most, each transmission inside `max_key_s`, the station sends its closing
identifier, and it goes idle. The key is not dropped in the middle of a transmission.

**Evidence.** Passes. `g3`: the gateway's program vanished while sending 20 kB; the station
sent for 60 s at most, closed, identified, went idle, and answered the restarted program's next
call. `g4`: the client's program vanished mid-session, with the same result from the other end.

**Not shown.** A sound card that goes away: the build releases the key at once and refuses to
transmit until the card is back (ADR-0137), and tells the program `MISSING SOUNDCARD`; no
demonstration was run. The daemon itself crashing: not demonstrated (see Return to listening).

## Returns to unattended listening after recovery

**What the build does.** The host port takes the newest connection (§2 of the host interface
specification), so a Winlink program that restarts, or RMS Trimode restarting its "VARA
program", attaches again without anyone at the station. Once it says `MYCALL` and `LISTEN ON`
the station answers calls to its callsigns again.

**Evidence.** Passes for the program: `g3` and `g4` above, the next call answered in each.

**The daemon itself.** On Linux the systemd unit restarts a daemon that fails
(`deploy/aetherd.service`, `Restart=on-failure`, 5 s). On Windows the desktop shell restarts the
daemon only when the daemon exits asking to be started again (exit code 75); a daemon that crashes leaves a dialog on the screen and is not restarted. Neither was
demonstrated for the package.

## What a gateway program says and hears

The lines RMS Trimode uses, from the host interface specification
([`docs/spec/host-interfaces.md`](../spec/host-interfaces.md) §3 and §4, unchanged between
0.3.0-beta.26 and this tree):

| Line | Direction | In a gateway |
|---|---|---|
| `MYCALL <call>` | program to modem | The gateway's callsign; while attached the station answers no other of its own |
| `LISTEN ON` / `LISTEN OFF` | program to modem | Whether calls are answered; off until the program says on |
| `BW2300`, `BW500` | program to modem | The bandwidth, changed between sessions only |
| `CWID ON`, `PUBLIC ON` | program to modem | Recorded; a US callsign identifies at the end of every session whatever the program says |
| `DISCONNECT`, `ABORT` | program to modem | Ends the program's own session or call, in order or at once |
| `PENDING`, `CANCELPENDING` | modem to program | A call is arriving, or came to nothing |
| `PTT ON` / `PTT OFF` | modem to program | Every keying of the program's sessions; a program that keys the radio keys on these |
| `CONNECTED <caller> <called> <bandwidth>` | modem to program | A session came up |
| `BUFFER <bytes>` | modem to program | The program's bytes not yet acknowledged by the other station |
| `DISCONNECTED` | modem to program | The session ended, after this station's closing identifier |
| `BUSY ON` / `BUSY OFF` | modem to program | The channel outside a session |
| `MISSING SOUNDCARD` | modem to program | The sound card would not open, or went away |
| `IAMALIVE` | modem to program | Every 10 s |

`VERSION` answers `VERSION Aether HF 0.3.0-beta.26`: the modem never says it is VARA, and an
Aether gateway must not be listed as a VARA gateway.
