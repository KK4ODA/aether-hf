# KISS programs: APRS, packet and VarAC's broadcasts

Aether HF has a **KISS port** that answers the way VARA HF's does, so a program set up to use
VARA's KISS port can use Aether without being changed: point it at the same address and port.
Every frame the program hands over goes out on the air as its own transmission, and every frame
Aether hears from another station goes to every program connected to the port.

This is for programs that send **frames**, not sessions: APRS clients, packet programs, and
VarAC's broadcast messages. Winlink Express and VarAC **sessions** and Pat
use the VARA-compatible *host* interface instead (Setup → *External programs*; port 8300), which is
Aether's ARQ link with retransmissions and rate control. A packet program *can* run its own
AX.25 connected sessions over the KISS port, but at HF datagram speeds that is slow — see
*Limitations*.

## Turning it on

In the panel, **Setup → 5. Application settings → KISS programs**:

1. Tick **KISS programs — APRS and packet programs, on**.
2. Leave the address at **127.0.0.1** and the port at **8100** unless you have a reason not to.
   8100 is VARA HF's KISS port. If VARA HF or a soundmodem (UZ7HO uses 8100 too) is running on
   the same computer, one of them has to move; the panel says *not listening* and why, and Aether
   tries the port again every ten seconds, so closing the other program is enough.
3. **KISS frames go at**: rung **1 — tone-36** is the default and the right choice for most
   uses: it is the tone floor, which stations of *either* bandwidth decode (a 500 Hz station and
   a 2 300 Hz station both hear it). Rung 0 (tone-24) is the most robust and slowest. A faster
   rung carries more, sooner — but only to stations running the same bandwidth, on a path good
   enough for it.
4. **Wait for a clear channel** (on by default) holds a frame until the busy detector says the
   channel is clear, then waits a random number of slots (the program's KISS *P* and *SLOTTIME*,
   0.25 and 100 ms unless it sets them), as a KISS TNC does.
5. **Save** (Setup step 6). The port opens, moves or closes at once — no restart. A new rung,
   *Wait for a clear channel* or client limit takes effect at once and the programs connected
   stay connected. A new address closes the port and opens it there, and each program has to
   connect again: RMS Packet's KISS driver does not, so restart RMS Packet after moving the port.

The line under the settings says whether the port is listening, where, and which programs are
connected, with a **Disconnect** button for each and one for all. The header shows a small chip
while a host or KISS program is using the station; the Diagnostics tab has a *KISS* reading with
the frames in and out.

The equivalent `station.toml`:

```toml
[kiss]
enabled = true
bind = "127.0.0.1:8100"
rung = 1              # tone-36: heard by stations of either bandwidth
wait_for_clear = true
max_clients = 4
trace = false         # log each frame's type, length and fate (never its contents)
```

**Security.** The KISS port asks no password: whoever can connect to it can make your station
transmit. Keep it on 127.0.0.1 unless the program runs on another computer of yours, on a
network you control. The panel warns about any other address, and so does the log when the port
opens.

## Setting up programs

Menu names differ between programs and versions; the setting to look for is always a KISS TNC
reached over **TCP/IP** — the choice a program offers for Dire Wolf or a soundmodem — with the
host `127.0.0.1` and the port `8100`. Of these, VarAC has been tried against Aether on the
bench; the others have not (see *Status*).

### VarAC

VarAC uses both of Aether's ports: its sessions and pings go through the host interface (8300),
and its **broadcast messages** through the KISS port (8100).

1. In Aether: turn on **External programs** (port 8300) and **KISS programs** (port 8100). Setup
   step 4's bandwidth can stay as you use it most: VarAC's `BW500` moves the station to 500 Hz
   while VarAC is attached, and KISS frames at the default rung are heard at either bandwidth.
2. In VarAC's VARA HF modem settings: the command port 8300 and the KISS port 8100 — its
   defaults. VarAC can start Aether (its VARA path set to Aether's `aether-hf.exe`, see
   [host-programs.md](host-programs.md)), or leave that off and start Aether first.
3. VarAC says `CHAT ON` when it starts, which is what allows the KISS port to transmit while it
   holds the host interface (see *Winlink priority* below), and `IGNOREKISSDCD ON` — at every
   start, whatever its *Ignore DCD* box says. VarAC senses the channel itself from the `BUSY`
   lines Aether sends it: with the box clear it keeps a broadcast in its own queue until the
   channel has been clear for a few seconds ("Broadcast remains in the queue until the frequency
   is cleared" in its log), and with the box ticked it hands the frame over at once and Aether
   keys at once, over whatever is on the air — VarAC's choice, as with VARA. Ticking the box
   sends nothing to the modem.

VarAC's broadcasts are AX.25-shaped frames with eight-byte address fields, sent as KISS frame
type 1: the destination (`ALL`, or a callsign for a reply) and the sender as eight-byte address
fields, a control byte, a PID and the text — 18 bytes before the message, so its 81-character
dialog limit makes a frame of up to 99 bytes, four fragments and 21 s of air at tone-36 (a
short one is two fragments and 11 s). Aether sends them to the receiving VarAC as type 1, byte
for byte, which is what it reads. The SNR VarAC shows beside a broadcast comes from the `SN`
line Aether sends on the host interface for every frame it decodes — one per fragment.

**Verified on the bench (2026-10-07, two VarAC 15.0.18 copies over two daemons joined by the
simulated channel at 500 Hz, 15 dB):** broadcasts to *ALL* both ways, a *Broadcast reply* to a
callsign with *Ask for SNR report* ticked and the receiving VarAC's automatic `<R+13>` report
back, every one shown intact at the other end with its SNR (+13); a frame written to the port
while a session was up waited in the queue and went out four seconds after the session ended
(VarAC itself greys its *Broadcast* button during a session); with *Ignore DCD* clear VarAC held a
broadcast through the other station's 21 s transmission and handed it over five seconds after
`BUSY OFF`; with it ticked, both stations transmitted at once and both broadcasts were lost, as
the setting asks. **The next morning (2026-10-08):** *Re-Broadcast* sends the same frame again,
byte for byte, and the other VarAC shows it twice. A VMail relayed through the connected station
parks there (*Relay now through connected station* from the outbox, off the calling frequency;
the other copy's *Parking* count went to 1). VarAC sends the relay notification only when it
*hears the addressee's beacon*, and no beacon came that day, so the notification was not
reached that day (it passes now: below). VarAC's own debug log (`DebugMode=ON` in its INI) shows every KISS packet it sends in
hex; Aether's `trace` shows type, length and fate only.

**VarAC's beacons do not use the KISS port.** *Send beacons* sends `CQFRAME <call>-9 500` on the
host port, and Aether carries it as a beacon under that name: VarAC at the other end lists it
under BEACONS (2026-11-17, [host-interfaces.md](../spec/host-interfaces.md) §7). The 2026-10-08
finding that VarAC sends Aether nothing for a beacon was wrong. VarAC holds its beacon back while
Aether says `BUSY ON`, and for five minutes after a *Call CQ* (its button reads *BEACON PAUSED*),
and logs nothing while it waits. Either hold matches what was seen that day.

**VarAC's relay notifications do use the KISS port (2026-11-18).** On the bench, KK4ODA connected
to WD5EMA, wrote a VMail for N0CALL and answered *Yes* to VarAC's *relay this VMail through
WD5EMA?*; WD5EMA's *Parking* count went to 1. When WD5EMA's VarAC heard N0CALL's beacon, it waited
for a clear channel and then wrote a 23-byte type-1 frame to its KISS port: `<SMP>`, addressed to
N0CALL, 10 s after the beacon. Aether sent it as a datagram, N0CALL's station heard it at 12.9 dB,
and N0CALL's VarAC showed *VMail relay notification: WD5EMA has VMails waiting for you. Connect
WD5EMA to collect them* and lit its RELAY indicator. N0CALL then connected to WD5EMA, which sent
the parked VMail by itself 13 s after the connect; both ends said it was delivered. So **a relay
notification needs the KISS port at both stations**: *KISS programs* on in Setup step 5 and VarAC's
KISS interface on. The VMail itself, and its collection, go over ordinary sessions on the host port.

### APRS programs

APRS over HF is AX.25 UI frames: a position, a status or a message, each one transmission. Set
the program's TNC or port to **KISS over TCP/IP**, host `127.0.0.1`, port `8100`:

* **APRSIS32**: a new port of type **KISS**, configured for **TCP/IP** with the host and port.
* **YAAC**: a port of type **KISS-over-TCP**.
* **PinPoint APRS**: a KISS TNC over TCP/IP.
* **APRSdroid** (on a phone, with Aether on the same network — so not on 127.0.0.1; read the
  *Security* note): the connection protocol **TNC (KISS)** over **TCP/IP**, the computer's
  address and 8100.
* **Xastir** has no KISS-over-TCP interface of its own: bridge a pseudo-terminal to the port with
  `socat` and give Xastir a *Serial KISS TNC* on the pseudo-terminal —
  `socat pty,link=/tmp/aether-kiss,raw,echo=0 tcp:127.0.0.1:8100`.

Keep beacons infrequent. At tone-36 a typical position report (60–70 bytes) takes three frames,
about 16 s of air, and on HF a channel carries one transmission at a time.

### Winlink Express

For Winlink, use a **Vara HF** session in Winlink Express (Setup → *External programs*): that is
Aether's ARQ link, and it is far faster than AX.25 over datagrams. The KISS port is there for
Winlink Express's **Packet** sessions only if you want to try them:

1. Open a *Packet Winlink* or *Packet P2P* session and, in its TNC settings, choose a KISS TNC
   reached over TCP/IP (the same choice as for Dire Wolf or a soundmodem), host `127.0.0.1`,
   port `8100`.
2. Aether honours **ACKMODE**, which Winlink Express uses to learn when a frame has actually left
   the radio: the acknowledgement comes back after the last burst carrying the frame has been
   played, so its AX.25 timers start from the real end of the transmission.

In its TNC settings that is TNC type **KISS**, model **ACKMODE**, serial port **TCP**. On the bench
(2026-11-19) a *Packet Winlink* session to an RMS Packet gateway on another Aether passed at rung 12
and failed at rung 1 with Winlink Express's default timers (FRACK 2 s, 5 retries): every AX.25 frame
is a transmission of its own, so the answers wait behind the other station's window.

### QtTermTCP

QtTermTCP's KISS ports take the same host and port, `127.0.0.1` and `8100`. It may use ACKMODE,
which Aether honours.

### RMS Packet

Winlink's VHF/UHF gateway runs AX.25 connected mode itself over a KISS TNC: *Site Properties ›
Use direct access to TNC*, then *Packet Channels*, TNC type **KISS ACKMODE**, serial port **TCP**
(127.0.0.1:8100; another port only by editing `TCP Port=` in `RMS Packet.ini`). On the bench
(2026-11-19) a client's AX.25 session reached its welcome and B2F prompt and back through the KISS
ports of two daemons: 212 s at rung 1, 43 s at rung 12. Its users are on VHF and UHF, which
Aether HF does not reach: [RMS Packet with Aether](rms-packet.md) says what works today and what
waits for Aether FM. On HF, with RMS Packet's *Vara FM* door on Aether's host port as well,
Winlink priority (below) holds every frame it writes here: use one door at a time. On an FM radio
it does not, and an FM radio also has an **AGW port** (Setup step 5, *AGW programs*, port 8000)
where Aether runs the AX.25 connections for RMS Packet ([the manual](../manual/manual.md#agw-programs)).

## What Aether does with a frame

* A frame from a program is joined, as a **datagram**, by the sending station's callsign — so
  every transmission identifies the station, whatever the program's frame holds — and its type,
  split into fragments of the chosen rung (33 bytes each at tone-36, at most sixteen), and sent in
  bursts that each fit the key limit and key the radio for 25 s at most, since VarAC turns its
  PTT off after 25 s. A 168-byte broadcast goes as two keyings.
* It waits while a session is up (the session's turn-taking has no room for it), then for a clear
  channel, then for its p-persistence slot.
* It goes through the same **regulatory gate** as everything else (`fcc-regulatory-controls.md`):
  as a transmission your station originates. An automatically controlled station sends datagrams
  only where it may originate, and an **answer-only** station (`[radio] answer_only`) sends none
  — a datagram starts an exchange; what it hears still goes to its programs.
* A station that decodes every fragment hands the frame to its KISS programs with the type it was
  sent with. A fragment lost is not retransmitted: the datagram is dropped after two minutes, and
  the program's own protocol (APRS's repeats, AX.25's retries) does what it does on any lossy
  channel.
* Nothing waits forever: sixteen datagrams can wait at most; past that the port stops reading the
  program until there is room, so a fast program is slowed down, not cut off.

**On Aether FM's air** a frame is not a datagram: it goes as 1200 Bd AFSK packet, which any packet TNC and APRS digipeater on the channel
hears, and every packet heard on the channel goes to the KISS programs (ADR-0125). Setup step 5's
**Packet format** (`[kiss] packet_format`) chooses how it goes: `fx25` (the default: FX.25 blocks
with 16 check bytes, which a TNC without FX.25 still reads as plain AX.25), `hdlc` (plain AX.25)
or `il2p` (IL2P with its Max FEC bit set and no CRC, as Dire Wolf 1.7 reads it; a frame over
1023 bytes goes as plain AX.25). Aether hears all three whatever it sends. A change takes effect
with the next frame. There the port is a packet TNC: frames a program writes together go in one
transmission (up to 25 s), its TXDELAY sets the preamble, and Winlink priority does not apply
(ADR-0125 §7).

**Winlink priority** (HF only). While a program holds Aether's host interface without having said
`CHAT ON`, frames from KISS programs are **not sent** — so APRS beacons cannot key the radio in
the middle of a Winlink station's listening, as VARA does it. Winlink Express never says
`CHAT ON`; VarAC always does. Frames heard still go to the KISS programs. The KISS line in Setup
says *holding frames* while this is in force.

## Commands and frame types

The byte after the opening `FEND` is read the way VARA's KISS port reads it, and standard KISS
parameters are told apart from VARA's frame types by their length:

| Byte | What it means here |
|---|---|
| `00` + frame | send it (an AX.25 frame) |
| `01` + one byte | TXDELAY: ignored (Aether keys with its own lead) |
| `01` + frame | send it, type 1 (AX.25 with eight-byte addresses: VarAC) |
| `02` + one byte | P: the program's p-persistence |
| `02` + frame | send it, type 2 (unformatted data) |
| `03` + one byte | SLOTTIME: the program's slot, 10 ms units |
| `04` + one byte, `05` + one byte, `06` | TXTAIL, FULLDUPLEX, SETHARDWARE: ignored (a TXTAIL or FULLDUPLEX that does not carry exactly one byte is refused) |
| `0C` + two bytes + frame | ACKMODE: send it; the two bytes come back once it has gone |
| `FF` | RETURN: ignored |
| any other port nibble | refused (Aether has one port, 0) |

## Diagnostics

* **Setup** shows the port's state, each program (what it seems to be, where from, its frames in,
  out and dropped) and why frames are being held.
* **Log**: lines tagged `kiss` — the port opening and closing, programs connecting and leaving,
  malformed or refused frames (once a minute per kind, not per frame), a datagram heard.
* **`trace = true`** logs every frame's type, length and fate. Frame **contents** are never
  logged, with or without it.
* `tools/kiss_test_client.py` is a KISS client for trying the port by hand, with no other
  software: `listen`, send an AX.25 UI frame (`ax25 N0CALL APZAET ">hello"`), raw bytes,
  escapes, a burst of frames, and the parameter commands.
  `python tools/kiss_test_client.py --port 8100 --listen 30 ax25 N0CALL APZAET ">test"`.

## Limitations

* **Only other Aether stations hear it.** The frames go on Aether's waveform; a VARA station, a
  300-baud packet station or an APRS digipeater does not decode them. Aether is compatible with
  the *software*, not the air.
* **Slow.** tone-36 carries 54 bit/s; a 60-byte frame is 16 s of air. AX.25 connected-mode
  sessions (packet BBSes, Winlink Packet) work in principle but need long timers and patience;
  use the host interface for sessions.
* **No datagrams during a session.** A frame waits until the session ends.
* **No repeats.** A lost fragment loses the frame; the program repeats what needs repeating.
* **One port.** A frame for KISS port 1–15 is refused.
* **A one-byte type-2 frame** is read as the P parameter — the price of serving VARA's frame types
  and standard KISS on one port.
* **On the air: VarAC's broadcasts only** (2026-11-19). On the bench: VarAC's broadcasts
  (2026-10-07) and relay notifications (2026-11-18), RMS Packet's AX.25 sessions (2026-11-19),
  Winlink Express's *Packet Winlink* to it (2026-11-19, at rung 12), the test suite's own clients
  and `kiss_test_client.py` between two daemons; not yet the APRS programs.

## Status

| Program | Status |
|---|---|
| Aether's test suite (framing, escapes, partial and joined reads, the type bytes, ACKMODE, backpressure, several clients, a stress run of four clients at once, Winlink priority, two daemons over `[sim]`) | passing |
| `tools/kiss_test_client.py`, two daemons over `[sim]` | passing (2026-09-25) |
| VarAC 15.0.18 broadcasts, two scratch copies over two daemons on the simulated channel at 500 Hz (to *ALL* both ways, a reply to a callsign with the automatic SNR report back, *Re-Broadcast*, a frame held through a session, VarAC's own channel sensing with *Ignore DCD* clear and ticked) | passing (2026-10-07/08) |
| VarAC 15.0.18 relay notifications, the same bench (a VMail parked at a relay, the addressee's beacon heard, the `<SMP>` notification over KISS, the VMail collected) | passing (2026-11-18) |
| VarAC 16.1.8 broadcasts on the air between two stations, 7.082 MHz at 500 Hz (to *ALL* and to a callsign, both ways) | passing (2026-11-19) |
| RMS Packet 2.2.4.0, *KISS ACKMODE* over TCP, against a scripted AX.25 client on the other daemon (connect, welcome, B2F prompt and answer, disconnect; rung 1 and rung 12) | passing (2026-11-19) |
| Winlink Express 1.8.5.0 *Packet Winlink* (KISS, ACKMODE, TCP) to RMS Packet on another daemon | passing at rung 12, failing at rung 1 with its default timers (2026-11-19) |
| QtTermTCP, APRSIS32, YAAC, PinPoint APRS, APRSdroid, Xastir | not yet tried |

Reports are welcome — what the program sent, what it expected, and a log with `trace = true`.
