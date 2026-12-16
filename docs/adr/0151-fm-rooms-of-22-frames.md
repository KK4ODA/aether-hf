# ADR-0151: FM rooms of up to 22 frames

**Status:** accepted, built 2026-12-15 (the author chose "go with A": build longer FM rooms and
measure speed and fade cost before any air test). Model, port and vectors built; the harness A/B
of §5 passes K1 to K5. On the air in F3 (§6), F4 (§7) and F5 (§8); §2.6 to §2.8 came from them. Link protocol: FM protocol 2 (version 34). FM protocol 1 stations do not connect to it.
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

### 2.6 Stage 2 probes by sequence number and moves per six frames

Session F3 (2026-12-15, §6) found two faults in Stage 2's level loop (ADR-0117 §2.3) on rooms of
22. The probe's two levels went by the parity of the frames to follow, which a frame states only
up to three: a room of 22 went 20 frames high and 2 low, and the Δ heard was read from two low
frames at the room's end. And the loop moves at most 0.5 dB an answer, which at a 6.6 s exchange
was 4.5 dB a minute and at a 17 s exchange was 1.7: the mountain's level, 4 dB under what the
data asked for, climbed 4 dB over the whole 50 kB file and the transfer ran at rungs 3 and 4.

Now a data frame goes high when its sequence number is odd, at the sender and at the receiver,
which reads the byte from the frame it decoded (`probed_high` in the daemon's FM air): a room's
new frames alternate, 11 and 11, and a block keeps its level through its copies. And the loop's
rate limits are per `FRAMES_A_STEP` (6) data frames of the transmission the Δ was measured over
(`LevelLoop.update(…, frames)`, `update_over`; model and port, the FM vectors' `room_loop`): a Δ
over 22 frames moves the level up to 2 dB, a reading of eleven frames each way being steadier
than one of three. A station of the build before reads the other's probe wrongly, so both
stations take the new zip.

### 2.7 A long room's tries go last

In F3's call 2 three tries at rung 6 were the first new frames of a room and failed, twice. The
lowest frame not acknowledged sets the base of the 24-frame window, so the room after them
carried those three and two new frames, 5 of 22 (about 11 s, a tenth of the transfer). In a room
of more than six frames the tries are now its last new frames (`GrantedEngine._try_now`, model
and port): a lost try holds the base at the room's end, and the next room is full. In a room of
six or fewer the tries stay first, so HF does not change (the granted vectors' HF sessions are
byte for byte; only `fm-air` moved).

### 2.8 A lost try goes again at the choice

In F4's second run (§7) two tries at rung 6 failed at a room's end, went again first in the next
room at rung 6, failed again, and the room after carried 5 frames: §2.7 had moved the first copy,
not the copies after it. On the air a rung-6 block whose first copy failed failed its second
copy too 41 times in 46 (home's recordings of F3 and F4): combining did not rescue it. In a room
of FM protocol 2 a try whose copy failed is now re-encoded at the station's choice at once, and
when its body fits no slower rung whole it goes in pieces there (`_TxRecord.tried`,
`try_lost` in `_data_frames`; model and port; the granted vectors' `fm-try-lost` session).
HF's rooms are unchanged.

The model's simulator puts the cost at 3 to 4 % of a 50 kB transfer at 12 to 20 dB
(`_bulk`: 4735 to 4577 bit/s at 20 dB), because its combining rescues a second copy at the try's
rung where the air did not. `test_fm_protocol_2_grants_rooms_of_22_frames_and_carries_more` asks
1.2 times protocol 1 for that reason (it asked 1.25; the simulator now gives 1.23). The harness's
twelve FM scenarios, three draws each, are unchanged against §2.7's build: 36 of 36 pass, no
overlap, the same rate in 32 runs, three 2 to 4 % slower and one faster; its channel seldom
loses a try.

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

## 6. Session F3 on the air

2026-12-15 02:21Z to 02:30Z, zip `fm-air-5504ed7b` at both stations (KK4ODA at home, WD5EMA-12
on Stone Mountain, 145.530 MHz), a 50 kB random file down to home twice. Call 1 ran on the drive
sliders left from F2 (mountain −5 dB, home −22 dB): 3.20 kbit/s at rungs 3 and 4 (64 and 105
frames), 86 % of what its frames carry. Call 2 (mountain −15 dB, home −27 dB): 3.97 kbit/s, 131
frames at rung 5, 84 % of rung 5's rate, 1.40 times F2's 2.84 kbit/s. The target of §5 is met.

Call 1's rungs were the level. Stage 1's ladder in the call put the mountain at −20.5 dBFS (the
SNDR of its steps peaked there and fell above it); home's Stage 2 answers then said +2 to +4 dB
in every exchange, and the level climbed 0.5 dB an answer to −16.5 dBFS by the file's end. Call 2
started at its slider, −16.5 dBFS, and home read 14 to 17 dB against call 1's 11 to 12. Its one
loss was the stalled room of §2.7. §2.6 and §2.7 are the fixes; F4 repeats the file with both
stations on the build that has them.

## 7. Session F4 on the air

2026-12-15 11:57Z to 12:09Z, zip `fm-air-b2fcf4bc` at both stations, the 50 kB random file down
to home three times: the mountain's slider at −15 dB twice, then at −5 dB; home's at −27 dB.
3.29, 3.21 and 2.95 kbit/s. §2.6 worked: every room of 22 was probed 11 high and 11 low, and the
level moved about 1 dB an answer (run 3 started 5 dB over and settled near −16 dBFS, where the
−15 slider runs). Run 1 opened at rung 3 and climbed to rung 5 in four rooms; run 2 lost a room
to the stall of §2.8; run 3's acceptance read strong, its first rooms went at rung 6 (13 of 50
frames decoded) and the run stayed at rung 4. In runs 1 and 2 the mountain sat at its slider and
home's answers asked for 1 to 2 dB more.


## 8. Session F5 on the air

2026-12-15 23:30Z to 23:38Z, zip `fm-air-6c8ac7b0` at both stations, the 50 kB random file down
to home twice, home's slider at −27 dB. With the mountain at −15 dB: 3.68 kbit/s; the run opened
at rung 4 and took about 35 s to reach rung 5. With the mountain at −12 dB: 3.77 kbit/s, 80 % of
rung 5's rate; home read the mountain about 3 dB cleaner (Stage 1 SNDR 15.5 against 12.9 dB).
§2.8 worked in both: three rung-6 tries lost in one room went once as six rung-4 pieces in a room
of their own, and the room after it was full. No forfeit, silent slot or late drop.

The remaining loss is ordinary frames lost in fades: each holds the 24-frame window like a try
did, and run 2's room after two such losses carried 15 frames. A wider acknowledgement window
would win about 4 % and needs another FM protocol; the author chose to stop here (2026-12-15).
The mountain still ran at its slider at −12 dB with home asking for 1 to 2 dB more; F4's run at
−5 dB was the slowest, so −12 dB stays its setting.
