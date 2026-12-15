# ADR-0151: FM rooms of up to 22 frames

**Status:** accepted, built 2026-12-15 (the author chose "go with A": build longer FM rooms and
measure speed and fade cost before any air test). Model, port and vectors built; the harness A/B
of §5 passes K1 to K5. Not yet on the air. Link protocol: FM protocol 2 (version 34). FM protocol 1 stations do not connect to it.
HF unchanged.

## 1. Context

Session F2 of Phase F (2026-12-15, `docs/research/aether-fm/10-radiopost-on-air.md`) carried a
51 327-byte random file from the mountain gateway to the home client at 2.84 kbit/s: 60 % of
rung 5's 4.75 kbit/s. Every room was full (six data frames), so the slot fix of ADR-0135 §8
worked, and the limit was the room itself. One exchange took 6.61 s:

| Part | Seconds |
|---|---|
| Master's header, keyed | 0.88 |
| Master's release to the slave's first frame | 0.70 |
| Slave's answer and six data frames | 4.68 |
| Slave's end to the master's key | 0.35 |

Six 0.668 s frames are 4.01 s of 6.61, 61 %. Gate 6's large row asks for about 85 %. The fixed
part of an exchange (2.6 s) is the same whatever the room, so only a longer room raises the
share: 12 data frames give 76 %, 20 give 84 %, 22 about 85 %, 24 86 %.

Six is HF's number, set by the control frame's three-bit fields (`count`, `n`, `missed`) and a
16-frame window with a 16-bit bitmap. HF frames are short and its exchanges carry many frames
already; FM's two-block frames make the fixed part weigh three times as much.

## 2. Decision

### 2.1 FM protocol 2

FM's link protocol 2 is version `FM_PROTOCOL_BASE + 2` (34). On it:

- a transmission carries up to `WIDE_MAX_DATA` (22) data frames;
- the selective-repeat window is `WIDE_WINDOW` (24) frames, and a measurement up to 23;
- `count`, `n` and `missed` run to `WIDE_FIELD_MAX` (31); 31 is `missed`'s "no count read" and
  `n`'s "this many or more".

HF's protocols keep 6, 16 and 7. `GrantConfig.max_data_frames` defaults to 22, and the engine
caps it at the protocol's own (`_max_data`).

### 2.2 Two more bytes, only when needed

The engine's control frame (`GrantFrame`) stays seven bytes and gains two optional ones
(`GRANT_WIDE_BYTES`):

```text
7: count, high (2) | n, high (2) | missed, high (2) | 0 (2)
8: bitmap bits 16-23
```

A frame is encoded with them only when `wide` (FM protocol 2) and a field needs them. A frame
without them reads as their zeros, so a seven-byte frame means what it always meant.

### 2.3 Where they go on FM

The FM control frame (`aether_model.fm.frames.ControlFrame`) is the lowest rung's 27-byte
codeword: the engine's seven bytes, a flags byte, the callsign, Stage 1's report (2 bytes) and
Stage 2's Δ (1 byte). Flags bit `0x20` (`wide`) says the engine's two more bytes follow Δ. They
go last so the first seven stay where FM protocol 1 reads them.

Seven, one, fifteen, two, one and two bytes are 28, one over the codeword. Only a 15-character
callsign with both reports and the two bytes reaches it. Then Δ is left out, and if still over,
the report: the engine's bytes and the callsign never are. Stage 2 repeats its probe every data
transmission, so one Δ lost costs nothing lasting.

### 2.4 The link timeout keeps the six-frame exchange

FM's link timeout is three exchanges (2026-12-14). Counted with 22-frame rooms, three exchanges
are about 100 s, past Gate 6's J.2 (a cut declared lost within 60 s). The timeout keeps counting
the six-frame exchange (about 46 s). The cost: a fade that silences a station for more than about
46 s ends the session, and with 15 s transmissions a fade of about 30 s can already reach that.
The harness's fading scenarios measure it.

### 2.5 A try counts in sixes

The rate controller's wait before a try is `probe_every` (6) full transmissions, and a try is one
frame of the rung above in each transmission, decided once three such frames have gone. Counted
in rooms of 22, the wait was 132 frames of air (88 s), longer than a 50 kB transfer, and a try
took three rooms. The first A/B arm (rooms alone) showed it: on the clean path the six-frame
build climbed from rung 7 to 9 while the 22-frame build sent all 85 frames at 7, and on
`fm-bulk-rician` draw 7 it sent 129 of 133 frames at rungs 4 and 5 against the six-frame build's
4 to 9, for no gain.

Now a wait counts transmissions of at most `TRY_FRAMES_EVERY` (6) frames, and a try puts one
frame at the rung above in each six of the room: three in a room of 22, so a try is decided in
one transmission (`rate.TRY_FRAMES_EVERY`, `GrantedEngine._data_frames`; model and port). With
rooms of six or fewer both rules are what they were, so HF and FM protocol 1 do not change.

## 3. What it removes

Nothing on HF. On FM, protocol 1: a station of FM protocol 1 and one of protocol 2 refuse each
other's calls, as any two protocols do, so both Phase F stations need the new zip.

## 4. Criteria, set before the runs

Judged on the harness (`bench/scenarios/fm/`, three draws each, paired by seed) against the
six-frame build (the FM branch at d7e8371):

- **K1, speed.** `fm-bulk-narrow` and `fm-bulk-weak` (a 50 kB reply, narrow FM at 30 and 16 dB):
  median reply rate at least 1.25 times the six-frame build's.
- **K2, fading.** `fm-bulk-rician` and `fm-mobile-rician`: median no slower than 0.95 times the
  six-frame build's.
- **K3, completion.** Every FM scenario passes every draw the six-frame build passes.
- **K4, overlap.** No radiated overlap.
- **K5, J.2.** `fm-narrow-cut`: both ends declare the cut lost within 60 s.

On the air (session F3): the large row at 80 % of what its frames carry or better.

## 5. Results

The harness, every FM scenario (12) × 3 draws on each build, the six-frame build at d7e8371
against this one (rooms and §2.5). Reply or message rate in bit/s, median of three:

| Scenario | Six-frame | 22-frame | Ratio |
|---|---|---|---|
| `fm-bulk-narrow` (30 dB, 50 kB) | 4381 | 5891 | 1.34 |
| `fm-bulk-weak` (16 dB, 50 kB) | 2183 | 2992 | 1.37 |
| `fm-bulk-rician` (25 dB, Rician, 50 kB) | 3630 | 4762 | 1.31 |
| `fm-mobile-rician` (3 kB message) | 4528 | 4444 | 0.98 |

- **K1** passes: 1.34 and 1.37.
- **K2** passes: 1.31 and 0.98 (the 3 kB message fits one room on both builds; one draw of
  three is 2 % slower, one 42 % faster).
- **K3** passes: 36 of 36 runs pass on each build.
- **K4** passes: no radiated overlap and no invariant broken in any run.
- **K5** passes: `fm-narrow-cut`'s client declares the cut lost 45.9 s after it and the gateway
  at once after, in all three draws (six-frame build 44.0 s).

The Phase E scenarios' 10 kB messages run about 1.4 times as fast (2.52 to 3.51 kbit/s at the
right start), and `fm-wide-weak` 1.36 times. Rooms alone, without §2.5, gave 1.29 on
`fm-bulk-narrow` and 1.00 on `fm-bulk-rician` draw 7.

Against what its own frames carry on the air (each frame's rung rate, averaged over the frames
sent), a 50 kB reply delivers 73 to 82 % on the 22-frame build and 51 to 58 % on the six-frame
build; F2 on the air was 60 %. The rest is the first exchanges, whose rooms are short while the
window opens, and the four or five full rooms after them, so a longer transfer comes closer to
the 85 % of §1. On the air, session F3 repeats F2's 51 kB random file; the target is 80 % of what
its frames carry.
