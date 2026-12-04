# linbpq and Aether on a shared radio

Started 2026-12-02, at KG9NI's request and the author's direction. linbpq's VARA driver already
works with Aether's host port on the bench: calls in and out complete, and the interlock's
`LISTEN OFF` keeps Aether from answering calls and probes. Two things stand between KG9NI and
running Aether beside his other modems. The sound card has to be shared through a layer every
modem opens. And Aether keys a Morse identifier on its own while linbpq has suspended it, which
on a radio keyed by its audio puts it on the air over the modem that holds the session. A
third is smaller: a call out from the node goes under the node's callsign, not the user's.

This reverses the decision of 2026-10-07 that put BPQ32 out of scope. linbpq is the same
program built for Linux.

## KG9NI's station

From his message of 2026-12-01: a Kenwood TS-570DG, a SignaLink USB, flrig controlling the
radio, and linbpq running a BBS with several modems on VARA-type ports. The modems share the
SignaLink, linbpq interlocks them, and it scans several frequencies with every modem listening.
When one modem hears a call, linbpq locks the others out until that session ends. He found that
Aether "seems to demand exclusive access to the sound device".

A SignaLink keys the radio from its own VOX: any audio played into it transmits. Nothing but
the interlock keeps two modems from transmitting at once.

## What linbpq's VARA driver does

Read from linbpq at commit `228047d` (version 6.0.26.1, October 2026): `VARA.c` (the driver),
`WINMOR.c` (the interlock), `HFCommon.c` (the busy check) and `RigControl.c` (the scan).
linbpq is GPL-3. It was read for its interface and built only in a scratch directory; none of
its code is in this repository.

* **Connection.** It opens the command port named on the port's `ADDR` line and the data port
  one above it, and tries again every 10 s while either is down.
* **Start.** It sends `MYCALL` with the node's callsign and up to four application callsigns,
  then the port's own lines (`BW2300`, for example), then `LISTEN ON`.
* **Interlock.** Ports with the same `INTERLOCK` number form a group. When one port has a
  session (an incoming `CONNECTED`, or a user who has attached the port), linbpq sends
  `LISTEN OFF` to every other VARA port of the group, and `LISTEN ON` when the session ends.
  It does not touch the other modems' sound. A WINMOR port is told `CODEC FALSE` instead.
* **Busy.** A `BUSY ON` from any port of the group holds an outgoing `CONNECT` on every port of
  the group, for up to `BUSYWAIT` seconds (10 by default).
* **Scanning.** Before each step of the radio, linbpq asks every port for permission. A VARA
  port refuses while a `PENDING` stands, for up to six scan intervals. Otherwise it agrees and,
  unless its modem has said `PTT ON`, is sent `LISTEN OFF`; when linbpq releases the permission
  after the step, it is sent `LISTEN ON`. A scan entry can also send `BW2300`, `BW500` or
  `BW2750`, or `LISTEN OFF` to skip the port there. The step itself waits while linbpq's own
  rig control holds the PTT.
* **Keying.** `PTT ON` and `PTT OFF` key the radio through linbpq's rig control only when the
  `ADDR` line names a PTT method. With a SignaLink the modem's audio keys the radio.
* **Calling out.** A node user types `ATTACH 2`, then `C <call>`. linbpq sends `LISTEN OFF`,
  then `CONNECT <the user's callsign> <call>`.
* **Session time limit.** linbpq sends `CLEANTXBUFFER`, then `DISCONNECT`.

## Bench of 2026-12-02

Two daemons of beta.187 joined by `[sim]` at 20 dB: `a.toml` (KK4ODA-5, host port 8300) is the
node's modem, `b.toml` (KK4ODA-6) the far station. linbpq runs `bpq32.cfg`: node KK4ODA-7, a
BBS application call KK4ODA-8, a telnet port, port 2 on Aether and port 3 on a stand-in for
another modem, both in interlock group 1. `tools/linbpq_bench.py` drives the far station
(`station`), types at the node (`node`) and plays the other modem (`othermodem`). The files are
in `bench/`.

| Test | Result |
|---|---|
| linbpq attaches | `MYCALL KK4ODA-7 KK4ODA-8`, `BW2300`, `LISTEN ON`: each answered `OK`; Aether answers for both callsigns |
| KK4ODA-6 calls KK4ODA-7 | `PENDING`, then connected; `?` brought the node's command list back; `B` closed the session from the node |
| `ATTACH 2`, `C KK4ODA-6` at the node | connected, and the far station's line reached the node; the call went as KK4ODA-7 though linbpq asked for KK4ODA |
| Port 3 reports `CONNECTED`; KK4ODA-6 calls and probes KK4ODA-7 | linbpq sent Aether `LISTEN OFF`; neither the call nor the probe was answered |
| KK4ODA-6 probes; Aether answers at 14:08:35; port 3 reports `CONNECTED` at 14:08:49 | Aether keyed its Morse identifier at 14:09:05, 16 s into port 3's session |

Not benched yet: the scan, linbpq's `PTT` keying, the session time limit, a BBS forwarding
session, and anything with a radio.

## Findings

**F1. The sound card.** Aether opens the capture and playback streams of the ALSA device its
`[audio]` names when it starts, and holds both until it stops: a modem that listens for calls
has to. It takes only 32-bit float at 48 kHz, so on a USB codec it needs a device behind ALSA's
plug layer. Named `hw:CARD=CODEC` or `plughw:CARD=CODEC`, it holds the SignaLink alone, and
whichever modem opens it first locks the others out. Modems can share the SignaLink only if
every one of them opens the same sharing layer:

* PipeWire or PulseAudio, when the desktop runs one. Every modem opens the sound server.
* ALSA's dmix (playback) and dsnoop (capture), with no sound server. On a USB codec,
  `default:CARD=CODEC` is that by default: plug over dmix and dsnoop, in alsa-lib's
  `cards/USB-Audio.conf`.

Two layers cannot be mixed: dmix opens the hardware, so it fails while PipeWire holds it, and
the other way round. Three more things bear on it:

* The gateway kit's service unit (`deploy/aetherd.service`) runs aetherd as a system user with
  `ProtectHome=yes`, which hides a desktop user's PipeWire socket. With PipeWire, aetherd has
  to run as the desktop's user.
* While its sound card is down, Aether lists the devices every second to look for it again
  (`card.rs`), and listing opens each ALSA device for a moment. That can fail another modem's
  open of the hardware.
* Checked in the container with ALSA's null device: a name defined in `~/.asoundrc`, with or
  without a hint, is listed by `aetherd --list-devices` and opens. Not checked: a real
  SignaLink, PipeWire, dmix and dsnoop.

**F2. The setup identifier breaks the interlock.** A probe answered, or a call accepted that
came to nothing, is identified on its own 30 s later (ADR-0055 §4, `SETUP_ID_WAIT_S`). Nothing
holds it for the program's `LISTEN OFF`. On the bench it went 16 s into the other port's
session. On KG9NI's SignaLink it would key the radio over that session.

**F3. A call out goes under the node's callsign.** linbpq names the logged-in user in
`CONNECT <user> <call>`, as VARA's published command does. The adapter calls as the named
callsign only when the program's `MYCALL` holds it, and otherwise as the claim's first
(`host/server.rs`, ADR-0106). The node's user saw `*** Connected to KK4ODA-6`, and the far
station saw KK4ODA-7 call.

**F4. Small.** linbpq shows the user `VARA} REGISTERED KK4ODA-7` before a call out connects: it
passes on any line it does not know while a user is attached. `CLEANTXBUFFER` is answered
`WRONG`, which linbpq ignores; the `DISCONNECT` after it does the work.

## The approach

1. **Ask KG9NI for his setup** (the questions below). F1 is a configuration question first,
   and his answers say which layer his other modems use.
2. **F2, the author's decision.** Recommended: while the program attached has answering off,
   the setup identifier waits for it to turn it on again, and goes regardless 9 minutes after
   the transmission it identifies (§97.119(a) allows 10). linbpq turns answering on when the
   other session ends; RMS Trimode turns it off for half a second at a time, so for Trimode
   nothing changes. The alternative is to put the identifier at the end of a probe's answer,
   where no exchange follows; that leaves an accepted call that came to nothing uncovered.
3. **F3, the author's decision.** Recommended: call as the callsign the program names when no
   other program holds it, as VARA's `CONNECT` defines, adding it to the program's claim for
   that call. The closing identifier would then name the user's callsign. The alternative is
   to keep today's rule and say it in the guide.
4. **Bench the scan.** A stand-in for flrig's XML-RPC server (`rig.get_vfo`, `rig.set_vfo`,
   `rig.set_mode`, `rig.get_ptt`) lets linbpq's `RIGCONTROL` scan a list on the bench. Check
   the `LISTEN` steps, the hold on `PENDING`, a `BW500` entry, and `[host] scans` on and off.
5. **F1 in code, if KG9NI's setup shows the need.** Candidates: `--list-devices` on Linux names
   which devices take the hardware alone; the card's retry stops listing every device each
   second.
6. **The guide.** `docs/user/linbpq.md`: the port section of `bpq32.cfg`, Aether's settings
   for a VOX-keyed SignaLink (`[ptt] kind = "none"`, the host port, `[host] scans` for a
   scanning node), and the sound sharing recipe for each layer, written once a Linux machine
   with a USB codec has run it. A bench entry in `docs/spec/host-interfaces.md` §7.
7. **KG9NI on the air**, with his logs and Aether's recordings.

## Built and found the same day

The author chose the narrower F2 rule and asked for steps 4 to 6.

**F2, built (ADR-0055 §5).** The identifier owed for a probe answered, or a call accepted that
came to nothing, waits while the program holding its callsign has turned answering off *after*
that transmission and not on again. It goes regardless nine minutes after the contact's first
transmission. A program that turned answering off before the transmission (Winlink Express
calling out, linbpq's own attached user) holds nothing. The station test
`an_owed_identifier_waits_while_the_program_that_answered_stands_the_station_aside` fails with
the hold taken out. Against linbpq: Aether answered a probe at 16:12:25, linbpq sent `LISTEN OFF`
at 16:12:37 for the other port's session, the log said the identifier was held at 16:12:55, and it
keyed at 16:13:37.954, 50 ms after linbpq's `LISTEN ON`.

**F3, not built.** Calling as the callsign the program names would change what VarAC puts on the
air: the bench notes of 2026-09-15 say VarAC leaves the SSID off its own callsign in `CONNECT`,
where today the claim's SSID callsign goes. And another ham logged into KG9NI's node would call
out, and be identified in Morse, under his own callsign from KG9NI's transmitter. The guide says
calls out go as the node's callsign.

**F1, a message.** On Linux, Aether's error for a device it cannot find now says that a device
another program holds is not listed either, and that every modem sharing the interface has to
open one shared device. cpal opens every ALSA device to list it, so the listing itself is not
changed: that would mean another cpal, which carries Aether's audio on Windows and macOS too.

**Sharing through a sound server, tried.** PulseAudio in the container with a stand-in sink and
source for the SignaLink and an `~/.asoundrc` naming both (`pcm.signalink`, two `type pulse`
halves, a hint): Aether played and captured through it at 48 kHz in float while `aplay` and
`arecord` did the same in 16-bit, all four streams on the server at once. Not tried: PipeWire,
dmix and dsnoop on a real codec.

**The scan (step 4).** `tools/linbpq_bench.py flrig` stands in for flrig; `bench/bpq32-scan.cfg`
scans 7.101 and 3.590 MHz every 5 s, and `bpq32-scan-ptt.cfg` adds `PTT FLRIG` to Aether's
`ADDR` line. Daemon A's output time-stamped to the millisecond:

| What | Result |
|---|---|
| A scan step | `LISTEN OFF`, `rig.set_vfo`, `LISTEN ON` in the same millisecond (16:02:59.795, 16:03:04.880) |
| Three probes, no PTT on the `ADDR` line | the dial moved inside 5 of 6 of Aether's transmissions: all three answers (at +5.04, +4.42, +3.74 s) and two of the three identifiers after them |
| The same with `PTT FLRIG` | inside none of 6; linbpq keyed flrig at each `PTT ON` and held its scan until `PTT OFF` |
| A session, *Scans channels* off | no step from `PENDING` (16:08:18.670) to `DISCONNECTED` (16:08:51.182) |
| Three calls, *Scans channels* on | three connected; no step from each `PENDING` to its `DISCONNECTED` |
| The other port's session | no step, Aether at `LISTEN OFF` throughout, `LISTEN ON` at its end |

**F5, found by the bench.** linbpq's VARA driver never sets the port's PTT state from the modem's
`PTT ON` (its ARDOP driver does), so its scan holds for a modem's transmission only when linbpq
keys the radio itself, through a PTT method on the `ADDR` line. A SignaLink keyed by audio gives
linbpq no such method, and the dial moves under a probe answer or an identifier. `PTT FLRIG` is
the remedy on linbpq's side. It also keys the radio through flrig beside the VOX, so it needs a
radio that sends the SignaLink's audio when keyed by CAT. An Aether-side alternative, saying
`PENDING` before any transmission outside a session, would bend `PENDING` past its published
meaning; it is not proposed.

Not benched: a scan entry with `VN` (a bandwidth change at every step), a BBS forwarding session,
and anything with a radio.

## RETRIES (2026-12-03)

KG9NI's node gives every modem port `RETRIES 20`, and asked that it decide Aether's calls (issue
#20). linbpq's VARA driver has no `RETRIES` of its own: `VARA.c:291-292` appends every CONFIG line
`standardParams` does not know to the modem's init script, so the modem receives it as a command.
Aether now takes it (ADR-0126 §12): `OK`, and the program's calls make that many tries, over 15
taken as 15. On the bench (`a.toml` with Setup's two tries, the node's Aether port with
`RETRIES 3`): linbpq sent `RETRIES 3` after `BW2300` and was answered `OK`; `ATTACH 2`, `C KK4XYZ`
went to the modem as `connect` with `tries` 3, and three tries keyed (0, 11.4 and 43.1 s), then
`DISCONNECTED` 56.5 s after the call, and the node told its user "Failure with KK4XYZ".

## The early PENDING near a step (2026-12-04)

ADR-0138 holds back the early `PENDING` (said when a frame that may be a call arrives) in the
last quarter of a scanning program's window, because RMS Trimode steps without asking and a
late `PENDING` crossed its `LISTEN OFF`. G8BPQ wrote (KG9NI's email of 2026-12-03, quoting him)
that linbpq asks every port before each step and a VARA port refuses while a `PENDING` stands,
so for linbpq the rule might only lose calls. It does not: with linbpq it changes nothing that
120 calls can see.

The bench (`bench/pending_run.py`): real linbpq scanning 7.101 and 3.590 MHz at 5 s a channel
(`ADDR … PTT FLRIG`, the flrig stand-in telling the channel server of each move), the node's
Aether with **Scans channels** on, a caller fixed on 7.101 MHz making two-try calls to the node
(AWGN 15 dB, 2300 Hz) at a random 2–12 s after the last one ended, so the tries meet the scan
at every phase. Two daemons: beta.190 (`on`), and beta.190 with `|| scan.steps_soon(now)`
taken out of the early `PENDING`'s condition in `station/host.rs` (`off`). Six ten-call blocks
an arm, alternated, seeds 101–106 in both (`bench/pending_summary.py`).

| | on (the rule) | off |
|---|---|---|
| calls connected | 44 of 60 | 46 of 60 |
| connect time, median / mean | 9.8 / 15.3 s | 9.9 / 15.4 s |
| early `PENDING`s | 63 | 65 |
| of them in the window's last quarter | 0 | 3 |
| crossed by linbpq's `LISTEN OFF` | 0 | 0 |
| answers on the wrong dial, dial moved while keyed, overlaps | 0, 0, 0 | 0, 0, 0 |

Two calls in 60 is inside the draws' spread (one arm's count moves by about 3.4 calls). The
three late `PENDING`s of the `off` arm held linbpq; none crossed a step. Every connected call
in both arms had an early `PENDING` before it, and 19 in each arm came to nothing
(`CANCELPENDING`).

What did cost calls is another rule of ADR-0138, the same in both arms. linbpq waits 15.0–15.1 s
after a session ends before its next step (all 79 measured), and then steps from that moment, so
Aether takes the beat as unknown and refuses a call it decodes then ("has just restarted its
scan"). 16 calls an arm met it, 8.9–15.0 s after the session; 9 of the `on` arm's 16 failed
calls (7 of the `off` arm's 14) had such a refusal. The bench's calls come soon after the last
session by design, so this overstates how often it happens on the air, where it needs a second
call within about 25 s of a session's end. The rule is there for Trimode, which restarts its
scan at a `CANCELPENDING` and steps without asking. Not measured: linbpq with that refusal
taken out, and the 9 refusals of calls whose frame began before linbpq's last `LISTEN ON`
("stopped listening while it arrived"), which the wrong-dial case needs.

To run it: build linbpq (*Reproduction* below), build the two daemons, then for each block

```
LINBPQ=/path/to/linbpq .venv/bin/python docs/research/linbpq/bench/pending_run.py RUNS on-1 AETHERD_ON 10 101
.venv/bin/python docs/research/linbpq/bench/pending_summary.py RUNS
```

A block whose node daemon hangs at start (once in 13, after the ALSA lines) is run again.

## A second program beside linbpq (2026-12-04)

KG9NI wrote on 2026-12-04 that he has to stop linbpq before RadioPost can use the radio. linbpq's
scan pauses for its own `PENDING`, for its own sessions (its VARA driver sends the rig control
`SCANSTOP`, `VARA.c:534`) and, with a PTT method on the `ADDR` line, while it keys. Neither its VARA
driver's scan permission (`ConnectPending`, `PTTState`) nor `RigControl.c`'s step reads `BUSY`. A call
or session of another program on the same Aether reaches linbpq only as `BUSY ON` and
`PTT ON`/`PTT OFF` (ADR-0106), so linbpq goes on stepping the radio.

The bench (`bench/share_run.py`): real linbpq scanning 7.101 and 3.590 MHz at 5 s a channel
(`ADDR … PTT FLRIG`, the flrig stand-in telling the channel server of each move), the node's Aether
with **Scans channels** on, and on its control API a stand-in for RadioPost: `hello`, a claim of
`VE3ZZA`, then six calls of six tries each to VE3ZZB-6, a station fixed on 3.590 MHz (AWGN 10 dB,
2300 Hz). Each session carries 400 bytes out and 2000 back, then the program disconnects. Daemons
of `48d0e68` (beta.190 and a tools commit).

| Arm | Calls connected | Connect time | 2000 bytes back after | Moves during sessions |
|---|---|---|---|---|
| `scan`: linbpq scans throughout | 0 of 6, each after its six tries | 88–95 s to give up | — | — |
| `scanstop`: the node's sysop types `RADIO 2 SCANSTOP`, the radio set to 3.590 MHz at flrig, `RADIO 2 SCANSTART` after the session | 6 of 6 | 2.8–8.2 s | 12.5–17.2 s | none |

In the `scan` arm the far station heard 30 of the program's tries and answered several. linbpq,
keying flrig for each try, had its scan step fall due meanwhile and took it as soon as the key
dropped: all 36 releases were followed by a move 4–101 ms later, so no answer was heard. Without
`PTT FLRIG` the step would not wait for the key at all (F5).

`RADIO 2 SCANSTOP` from a telnet session logged in with the `SYSOP` flag answered `Ok`, and so did
`SCANSTART`; the scan went on between calls. A claim by the second program of linbpq's node or BBS
callsign (`VE3ZZA-7`, `VE3ZZA-8`) is refused, the holder named as the host program; the base
callsign, which linbpq does not hold, is taken.

So a second program on the node's Aether works only while linbpq's scan is stopped, and only under
a callsign linbpq does not claim. Not benched: another modem of the interlock group answering a call
during the second program's session (linbpq does not know of that session either).

To run it: `LINBPQ=/path/to/linbpq .venv/bin/python docs/research/linbpq/bench/share_run.py RUNS ARM
DAEMON CALLS`, ARM `scan`, `scanstop` or `callsign`.

## Questions for KG9NI

* Which Linux distribution and release, and is PipeWire or PulseAudio running?
* Which modems share the SignaLink, and what sound device does each one open? (For VARA under
  Wine, the Wine audio driver; for ardopcf, its device arguments.)
* Does aetherd run as your own user or from the gateway kit's service unit?
* What did Aether say when it would not share: the panel's banner, or the daemon's first lines
  at start? And what does `aetherd --list-devices` print?
* The `bpq32.cfg` sections of the ports in the interlock group, and the `RIGCONTROL` lines.
* Does linbpq key the radio (a `PTT` method on the `ADDR` lines), or the SignaLink's VOX?

## Reproduction

linbpq builds in a scratch directory from `https://github.com/g8bpq/linbpq` with
`libconfig-dev libpcap-dev libminiupnpc-dev zlib1g-dev`, MQTT left out, and gcc's own
libbacktrace:

```
make nomqtt LIBS="-lminiupnpc -lm -lz -lpthread -lconfig -lpcap -L/usr/lib/gcc/x86_64-linux-gnu/13 -lbacktrace"
```

(its makefile ends in `sudo setcap`, which a bench needs for no port above 1024: take the line
out). Then each daemon from its own directory (`aetherd --config a.toml`, `b.toml`), the other
modem (`python tools/linbpq_bench.py othermodem 8400 --inject inject.txt`), linbpq from the
directory holding `bpq32.cfg`, and the steps:

```
python tools/linbpq_bench.py station 8516 connect=KK4ODA-7 until=connected,90 'send=?\r' wait=20 'send=B\r' until=disconnected,90
python tools/linbpq_bench.py node 'ATTACH 2|3' 'C KK4ODA-6|45'
echo "CONNECTED KG9NI-1 KK4ODA-7 2300" > inject.txt
```

For the scan, start `python tools/linbpq_bench.py flrig 12345` first and run linbpq from a copy of
`bpq32-scan.cfg` or `bpq32-scan-ptt.cfg` named `bpq32.cfg`; set `[host] scans` in `a.toml` for the
runs with *Scans channels* on. The stand-in logs every set with the time, and piping daemon A's
output through a line stamper gives the host lines the same clock.
