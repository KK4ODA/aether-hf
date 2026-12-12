# ADR-0150: Nothing radiates while another program plays on the sound card

**Status:** accepted for building, 2026-12-12 (the author chose "build it now, then the
gateway" for Stone Mountain's RadioPost gateway beside its Winlink gateway). Built and tested
sans clock and in the station. Not tried on Windows, where alone it acts, nor on a radio. No
wire change, no configuration key, no schema bump.

## 1. Context

The Stone Mountain station runs a Winlink RMS gateway: VARA FM and a packet soundmodem on one
FTM-6000, one sound card, and the PTT shared by a VSPE serial splitter. A RadioPost gateway on
Aether FM is to join them. Each program keys the radio its own way, and Windows' shared mode
mixes whatever each plays into the card's output.

While VARA FM or the soundmodem transmits, the radio's receive audio goes quiet. Aether's busy
reading listens to that audio, so it reads the channel as clear. As a gateway, Aether keys on
its own to answer a call, and for its closing identifier. A RadioPost client that cannot hear a
Winlink client may call while VARA FM transmits; Aether's answer then goes into VARA's
transmission, mixed by Windows, and both sessions suffer. ADR-0141 holds a station's own starts
while the radio says it transmits, but only a radio asked over CAT, rigctld or FLRig can say so.
A keying line, a splitter or VOX cannot ask.

The same holds on HF wherever Aether shares a card: beside VarAC, beside linbpq's other modems
(KG9NI's SignaLink), beside Winlink Express on VARA.

## 2. Decision

### 2.1 The card's output is the witness

A program that keys the shared radio plays on the shared card. Windows lets any program capture
a playback device's mix (WASAPI loopback: an input stream asked of an output device; cpal 0.18
sets `AUDCLNT_STREAMFLAGS_LOOPBACK` for it). `SoundCard` opens one beside its playback stream
(`audio::hear_output`), on Windows only, and goes on without it when it will not open, saying so
on standard error once.

`crate::elsewhere::Elsewhere` (sans clock) judges whose the audio is:
- the playback callback marks this station's own audio: any sample above `LOUD` (-60 dBFS)
  marks it until the buffer has left the device;
- a loopback block whose peak is above `LOUD` and which comes more than `OWN_MARGIN_S` (0.4 s)
  after this station's own audio left is another program's. The mixer delivers exact zeros
  when nothing plays.

`AudioIo::played_elsewhere_ago` says how long ago that was; the run loop hands it to
`Station::played_elsewhere` with the card's other readings.

### 2.2 What waits

While another program played within `HOLD_S` (0.5 s, its key tail), nothing that radiates
starts: a call, a probe, a beacon, a datagram, the identifier, and an answer in its slot. A
slot answer held past its slot is dropped by the keying gate as late (ADR-0071). Half a session
lost is better than two. Only a start the station chose moves the engine's timers
(`on_tx_delayed`); a slot answer keeps its slot. The Log says *another program is playing on
the sound card* once a hold. The same time is kept as `keyed_elsewhere_at`, so a scan does not
move the radio under that program's transmission (ADR-0129 §18).

A transmission already under way is not cut: while Aether plays, the loopback carries its own
audio and another program's cannot be told from it.

## 3. What it removes

Nothing. It adds one stream, one small judge and one hold.

## 4. Consequences

- A system sound or a media player on the radio's output device holds Aether too. The manual says
  to keep them off that device. Audio played on that device keys a VOX interface anyway.
- On Linux and macOS no loopback opens and nothing changes. PipeWire's monitor sources could
  serve; not built until a station asks.
- A program that keys the radio and plays nothing, such as an operator on the microphone, is not
  seen; ADR-0141 sees that where the radio can be asked.
- Owed: a Windows check with two programs on one card (VARA or a soundmodem beside Aether),
  to confirm the loopback delivers zeros when idle and the hold starts within a block.
