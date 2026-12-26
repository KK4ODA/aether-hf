# ADR-0125: Legacy packet runs beside Aether FM, built from public specifications

**Status:** proposed, 2026-11-14. This is the Aether FM proposal's FM-13
(`docs/research/aether-fm/00-proposal.md` §D.6, §L), with the author's decision 7 (legacy packet
from the start). It is its own track: specified now, built in step 10.4 beside the core modem,
and tested in step 10.5. Built so far (§6): stage P-a and the AFSK half of stage P-b; §7 the KISS port as a packet TNC; §8 the AGW port.

## 1. Context

On VHF and UHF, packet radio is what most stations already run: APRS, BBSs, nodes, and Winlink's
RMS Packet gateways. A station that speaks Aether FM and packet on one radio serves both, and
needs no second program for the old one.

Packet's signals are long established. So the research risk is small; the cost is building and
testing time (risk R16).

## 2. Decision

### 2.1 What is built, from which document

| Part | What it is | Audio path | Specification |
|---|---|---|---|
| 1200 baud AFSK | Bell 202 tones (1 200 / 2 200 Hz), NRZI, HDLC framing with bit stuffing and the FCS | Voice path | AX.25 2.2 (TAPR); Bell 202 |
| 9600 baud | G3RUH: scrambled (1 + x¹² + x¹⁷), shaped baseband | Flat port | James Miller's 1988 design note |
| FX.25 | Reed-Solomon around an unchanged AX.25 frame, so plain TNCs still read it | Either | The FX.25 specification (its tag table as the TAPR DCC 2020 paper by JE1WAZ prints it) |
| IL2P | Reed-Solomon, a scrambler and a compact header | Either | The IL2P draft 0.6 (TARPN) |
| AX.25 connected mode | Connect and disconnect, I-frames, RR, REJ and SREJ, windows and timers | Either | AX.25 2.2 |

The repository's licence (MIT or Apache-2.0) forbids copying GPL code. Dire Wolf (GPL-2.0) is a
reference for interoperability and for its published test results, never a source of code.

### 2.2 Where it lives

- A crate `aether-packet` (ADR-0112): the modems, the framing and AX.25.
- Model first, as every layer has been: a Python reference in `model/aether_model/packet/` with
  vectors the port is held to bit for bit, for:
  - HDLC with its stuffing and FCS;
  - NRZI;
  - the G3RUH scrambler;
  - the FX.25 and IL2P encoders.

### 2.3 How it shares the station

- **Shared:** audio, keying, the regulatory gate, recording and the panel.
- **Both receivers run on the same audio.** A station hears packet and Aether FM on one channel at
  once.
- **Packet keeps its own rules on the air:** CSMA with p-persistence, and AX.25's own ARQ. Granted
  slots are Aether FM's alone.
- **Aether FM counts packet as busy:** a packet frame heard is activity (ADR-0120 §2.2).
- **Levels:**
  - AFSK has a constant envelope, so it goes just under the limiter knee calibration found
    (ADR-0117).
  - 9600 goes at the flat port's knee and the operator's deviation check (G3RUH's ±3 kHz).
  - Packet partners report nothing back, so packet's level is never looped.
- **Identification:** AX.25 frames carry the callsign in their address field, which identifies the
  station by packet's established reading (ADR-0123 §3).

### 2.4 Interfaces

- The KISS port, in its packet mode, is a KISS TNC (ADR-0124 §2.3).
- An AGWPE port serves connected-mode programs.
- RadioPost could reach AX.25 through RP-4 §9.4's AGWPE mapping. It is not needed: RadioPost uses
  Aether FM itself.

## 3. What this removes

Nothing on HF. It replaces the roadmap's old plan of an AGW adapter alone.

## 4. What it adds

The crate, the model, the vectors, the two ports' packet modes, and Setup's packet options:
- off;
- 1200 on the voice path;
- 9600 on the flat port;
- FX.25 or IL2P on transmit, both always decoded.

## 5. Criteria (step 10.5)

- **K1 (decoding).** On the WA8LMF TNC test recordings that Dire Wolf's own documentation uses,
  the 1200 baud receiver decodes at least 95 % of the frames Dire Wolf's User Guide reports for
  the same track. The comparison is with its published count, not a copy of its method.
- **K2 (interoperability).** Both ways, with Dire Wolf and with a NinoTNC: UI frames; AX.25
  connected sessions carrying 10 kB; FX.25 (Dire Wolf) and IL2P (NinoTNC) frames decoded by the
  other side.
- **K3 (sharing).** On the harness, a packet frame on the channel holds every Aether FM call, and
  Aether FM's sessions cause no packet frame to be lost to a collision that the reservation should
  have prevented.
- **K4 (bit-exactness).** The port matches the model's vectors bit for bit, as every ported layer
  does.

## 6. Built

- **P-a (2026-12-12).** The 1200 baud receiver, model (`model/aether_model/packet/`) and port
  (`core/aether-packet`), held to `packet_vectors.json`: seven slicers, each with its own clock,
  over noncoherent tone envelopes at 12 kHz. K1: 1005 of Dire Wolf's 1005 frames on track 1, 963
  of 983 (98 %) on track 2. The FM air runs it on every captured block; the KISS port hands each
  frame to every client as type 0.
- **P-b, AFSK (2026-12-12).** On the FM air a KISS client's type 0 frame goes in AFSK, not as a
  datagram: 45 flags, the frame and its FCS, 3 flags, at the station's own data level
  (`Air::packet_audio`). It goes through the datagram queue, so it keeps the client's DCD and
  persistence, the regulatory gate (judged as 600 to 2800 Hz of audio) and ACKMODE. A frame that
  does not read as AX.25 is refused. Dire Wolf's `atest` decodes 200 of 200 frames of
  `aether-packet`'s `afsk_wav` example.
- **P-b, IL2P (2026-12-12).** IL2P after its specification draft 0.6 (TARPN), model
  (`packet/il2p.py`, `packet/rs.py`) and port (`il2p.rs`, `rs.rs`), held to the draft's three
  example packets byte for byte and to `packet_vectors.json`. Every slicer runs an IL2P deframer
  beside HDLC's on the line levels, so the FM air hears IL2P whenever it hears packet, either
  polarity, a sync word with one bit wrong. The header's reserved bit (Max FEC in drafts 0.4 and
  0.5) is set on transmit: Dire Wolf 1.7 reads a clear bit as the older, weaker parity and decoded
  5 of 100 such packets, against 100 of 100 with it set. Measured with Dire Wolf 1.7: its `atest`
  decodes 100 of 100 of `afsk_wav … il2p` (type 0 and type 1 headers, trailing CRC); on its own
  `gen_packets -I 1 -n 50` file the port decodes 43 (atest 45), inverted 44 (atest 44). Not read:
  IL2P's older baseline parity (`-I 0`), modulo-128 control fields (taken as modulo 8), and the
  trailing CRC on receive (a packet is complete at its count). The FM air still transmits AFSK
  with HDLC: a Setup choice between that, IL2P and FX.25 comes once FX.25 is built.
- **P-b, FX.25 (2026-12-12).** FX.25 model (`packet/fx25.py`) and port (`fx25.rs`), held to
  `packet_vectors.json`. The Stensat draft (2006) could not be fetched; the format comes from
  the tag table of the TAPR DCC 2020 paper by JE1WAZ and from Dire Wolf 1.7's transmissions,
  read as an instrument: a 64-bit tag sent least significant bit first, then the block (the
  frame as HDLC sends it, flags to the data size, packed least significant bit first, then the
  parity), all NRZI. The code is RS(255, 255 - check) over `0x11D` with first root alpha^1, its
  zeros between the data and the parity; `rs.py`/`rs.rs` take the first root as an argument (IL2P
  keeps alpha^0). The module's blocks equal Dire Wolf's bit for bit on all 12 it sent
  (`gen_packets -X 16/32/64`); a tag is taken with 5 bits wrong (tags differ in 32 at least).
  Every slicer runs an FX.25 deframer beside HDLC's, and a frame heard both ways counts once: the
  FX.25 copy ends its block's tail after the plain copy, and the receiver matches over that
  reach. On Dire Wolf's noisy files (`gen_packets -X n -n 100`) the receiver decodes 86, 85 and
  88 of 100 for 16, 32 and 64 check bytes (atest 81, 87, 85); its `atest` decodes 100 of 100 of
  `afsk_wav … fx25`, all through FX.25. A frame no block holds (over 239 data bytes stuffed, or
  191 with 64 check bytes) goes as plain AX.25.
- **P-b, the format sent (2026-12-12, the author's choice: FX.25, choosable in Setup).** The FM
  air sends a KISS program's frames as FX.25 with 16 check bytes, as plain HDLC, or as IL2P (Max
  FEC bit set, no CRC, a frame over 1023 bytes as plain HDLC), by `[kiss] packet_format`
  (configuration schema 18, live; default `fx25`; Setup step 5's **Packet format**, shown only
  while the air sends packet: `status.kiss.packet_format`, null on HF). FX.25 is the default
  because a TNC without it still reads the AX.25 frame inside. The air's own receiver hears each
  format once (`fm.rs` and `tests/fm_air.rs`).

## 7. The KISS port as a packet TNC (2026-12-25, roadmap P10-11)

On the FM air the KISS port is a packet TNC (`KissConfig.packet`), for programs that run one, such
as RMS Packet's *KISS ACKMODE* channel. Three rules change there; HF is unchanged.

- **A window in one keying.** Each client's frames carry a group (`kiss:<client>`), and frames of
  one group queued back to back go as one transmission: one preamble, the frames, one postamble,
  up to the datagram keying limit (25 s less the key's lead and tail). Each frame is still reported
  on its own (`datagram-sent`, so ACKMODE answers each). One frame a keying, as before, cost
  RMS Packet's Winlink Express client its sessions at FRACK 2 s (`03-rms-packet.md` §3.3). A
  program hands a window over a frame at a time, each a round trip to the run loop, so packet
  frames of a group wait 0.15 s after the newest of their run (1 s at most after the first)
  before the keying starts; without the wait the first frame left alone.
- **TXDELAY.** A one-byte TXDELAY (units of 10 ms) sets the preamble: its time less the station's
  own key lead, in flags at 150 a second, never fewer than the air's own 45 flags.
- **No Winlink priority.** RMS Packet holds the external programs port without `CHAT ON` and runs
  its packet channel on the KISS port at the same time; Winlink priority had muted that channel
  (`03-rms-packet.md` §3.2). An Aether FM session still holds packet frames at the station, so the
  two doors never transmit over each other.

Tests: `kiss::server` (`a_packet_tnc_sends_beside_a_host_without_chat_on_with_its_txdelay_and_group`),
`tests/fm_air.rs` (`a_kiss_clients_window_goes_in_one_keying_and_each_frame_is_reported`: three
frames in one keying, each heard and reported).

## 8. The AGW port (2026-12-25, roadmap P10-10)

`[agw]` (`enabled` off, `bind` `127.0.0.1:8000`, `trace`; never in a profile; configuration schema
22) opens an AGWPE port on the FM air only. Like the KISS port it is a client of the control API:
frames go out by `datagram.send` (type 0) and come in as `packet` events, so it keys nothing a
script could not, and the gate and an Aether FM session hold its frames as they hold KISS's.

- **AX.25 connected mode runs in the modem.** `agw::links::Links` keeps one listening
  `aether_packet::connected::Link` for each callsign a client registers (`X`), and one `Link`
  for each (callsign, station) pair once a call comes up, so one callsign holds connections to
  several stations at once. A client's `C`, `c` or `v` calls; `D` sends; `d` ends. The client
  hears `C` (`*** CONNECTED With Station X` when it called, `To Station X` when it was called),
  `D` with what arrived, and `d` (`*** DISCONNECTED From Station X`, or `RETRYOUT With X` for a
  call nobody answered), the words Dire Wolf's AGW port uses.
- **A link's frames are one group** (`agw:link:<n>`), so a window goes in one keying (§7).
  Window 4, PACLEN 128, T1 4 s, T2 1.5 s, T3 180 s, N2 10.
- **The modem's queue is part of the link's timing** (found by `12-packet-ports.md` P1 on the
  harness; AX.25 2.2 §6.7.1.1 starts T1 when a frame is sent). The station holds a frame until
  the channel is clear and reports it with `datagram-sent` (`ref` `agw:link:<n>:<k>`); while any
  of a link's frames wait, its timers stand still, and T1 restarts when the last has gone
  (`Link::on_sent`). A link's next frames are made only once its last have gone, and each carries
  the N(R) of that moment, a plain RR made redundant by a later frame left out
  (`Link::take_frames`). T2 is its 1.5 s plus one full I frame's time on the air, restarted by
  every frame from the other station, so an acknowledgement waits for the end of its burst.
  Before, T1 ran out while a SABM still waited, a second SABM after the UA reset the link, and
  RRs made during the other station's burst went late, acknowledging only its first frames.
  Frames a modem never reports count as gone after 120 s.
- **The channel clears sooner after a packet frame** (`12-packet-ports.md` P2). An FM receiver's
  squelch holds the channel 0.5 s after its last loud audio; a decoded FX.25 frame is followed by
  0.6 to 0.7 s of its own tail, so a station answering a poll keyed a median 1.5 s after the other
  released, and a KISS client's FRACK of 2 s ran out first. The loud blocks after a decoded packet
  frame, up to the first quiet block, hold it 0.1 s (`FmSquelch::packet_ended`); the next audio
  has the plain hang, and an Aether FM frame's hold stays the link's.
- **A packet frame waits out a session it heard** (`12-packet-ports.md` P3). An Aether FM session
  is silent between the master's grant and the other station's answer. A packet frame or datagram
  that waits for a clear channel keyed into that quiet, 20 to 22 times in 10 minutes, over the
  answer. It now also waits while the reservation holds (4 s past a frame of another session,
  ADR-0120 §2.3), as calls and probes already did. Removed: nothing.
- **Registration is exclusive**: a callsign one client holds is refused (`X` with 0) to another
  until the first unregisters or closes; a client that closes ends its links with a DISC.
- `R` says 2005.127; `G` lists one port; `g`, `Y`, `y` answer; `M`, `V` send UI frames and `K`
  raw ones; `k` and `m` turn on raw and monitored (AGWPE's `U` text) frames for that client.
  `H` answers an empty heard list.
- The panel's Setup step 5 shows **AGW programs** and **AGW port** on an FM radio; an added
  radio's port is 8000 up by ten a radio (`radios.rs`), as its KISS port is 8100 up by ten.

What it removes: nothing; the KISS port stays for programs that run AX.25 themselves.

Tests: `agw::frame`, `agw::links` (data both ways, two links on one callsign, a call to an
unregistered callsign ends in RETRYOUT, registration exclusive, a window as one group) and
`agw::server` (two ports over a perfect radio: register, connect, 2 000 and 1 500 bytes, frames
outstanding back to 0, the end heard at both; a callsign refused to a second client). It has
not yet run against another AGW implementation or a real program (`12-packet-ports.md` P1, P5,
W1 to W3).
