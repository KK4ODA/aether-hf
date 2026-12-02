# linbpq and Aether

linbpq (G8BPQ's node and BBS for Linux) talks to Aether through its VARA driver, the same way it
talks to VARA HF: Aether answers on VARA's published host interface. On the bench (two Aether
daemons joined by a simulated channel, linbpq 6.0.26.1, 2026-12-02) calls in reach the node, a
node user calls out with `ATTACH` and `C`, and linbpq's interlock keeps Aether quiet while another
modem has a session. Not yet tried: a real radio, and a BBS forwarding session.

On the air Aether talks only to other Aether stations. A station calling your node through Aether
needs Aether too.

## The port in bpq32.cfg

```
PORT
 PORTNUM=2
 ID=Aether HF
 DRIVER=VARA
 INTERLOCK=1
 CONFIG
 ADDR 127.0.0.1 8300 PTT FLRIG
 BW2300
ENDPORT
```

- `ADDR` names Aether's external programs port: Setup step 5, **External programs**, on, at
  127.0.0.1:8300 (`[host] enabled = true`, `bind`). The data port is the next one up, 8301. If a
  VARA instance already uses 8300, give Aether another pair and change the line to match.
  `PTT FLRIG` lets linbpq hold its scan while Aether transmits
  ([A node that scans](#a-node-that-scans)).
- `INTERLOCK` puts Aether in the same group as the other modems on the radio. While one of them
  has a session, linbpq tells the rest `LISTEN OFF`, and Aether answers no call and no probe.
- `BW2300` or `BW500` sets Aether's bandwidth, as for VARA HF. A scan entry's `VW` or `VN` does
  the same at each step.
- linbpq gives Aether the node's callsign and up to four application callsigns (`MYCALL`).
  Aether answers to those while linbpq is attached, and Setup step 1's callsign shows them.

## Aether's settings

- **Keying.** With a SignaLink, the audio keys the radio. Set Setup step 2's radio control to
  **None** (`[ptt] kind = "none"`): Aether keys nothing itself. Set step 4's **Turnaround** to the
  SignaLink's delay time plus 100 ms, so the other station waits for your radio to hear again.
- **The rules check** (step 1) judges each transmission at the radio's dial, which Aether cannot
  read with VOX keying while linbpq moves the radio. Set it to **None**, as with VARA: you check
  every frequency in the scan list yourself.
- **Calls out from the node** go under the node's callsign. linbpq asks for the logged-in user's
  callsign (`CONNECT <user> <call>`), and Aether calls only as a callsign the program registered
  with `MYCALL`. The far station sees the node's callsign, and the closing identifier names it.
- **The identifier after a probe or a call that came to nothing** waits while linbpq has turned
  Aether's answering off since, nine minutes at most (ADR-0055 §5). On a SignaLink it would
  otherwise key over the modem that holds the session.

## A node that scans

linbpq steps the radio through flrig (`RIGCONTROL`, a scan list) and tells each modem
`LISTEN OFF` and `LISTEN ON` around every step. Two settings make Aether work with it:

- **Setup step 5, Scans channels: on** (`[host] scans = true`). Aether then says `PENDING` as a
  call starts arriving, which stops linbpq's scan until the call is answered and the session
  ends, and it does not answer a call it heard partly on another frequency. On the bench, with
  linbpq stepping every 5 s, three calls in three connected, and the radio did not move from the
  `PENDING` to the end of each session.
- **A PTT method on the `ADDR` line**: `ADDR 127.0.0.1 8300 PTT FLRIG`. linbpq's VARA driver holds
  its scan while it keys the radio itself, not when a modem only says `PTT ON`. Without it, the
  bench's radio moved in the middle of 5 of 6 of Aether's own transmissions (answers to probes,
  and the identifier after them); with it, in none. With `PTT FLRIG` linbpq also keys the radio
  through flrig whenever Aether transmits, beside the SignaLink's VOX. Check once that the radio
  still sends the SignaLink's audio when it is keyed that way: on some radios a CAT-keyed
  transmission takes the microphone input.

While another modem in the `INTERLOCK` group has a session, linbpq stops scanning and keeps
Aether at `LISTEN OFF` until it ends.

## Sharing the sound card

Every modem that listens for calls keeps its sound card open the whole time it runs, Aether
included. Several modems can hear one SignaLink at once only if all of them open the same
sharing layer. One modem that opens the hardware directly (`hw:CARD=CODEC` or
`plughw:CARD=CODEC`) holds it alone, and every other modem's open fails. On Linux a device
another program holds also disappears from `aetherd --list-devices`, and Aether says there is no
device of that name.

Pick the layer your other modems already use, and name it in Setup step 2's modem devices
(`[audio] input` and `output`). Aether needs 32-bit float samples at 48 kHz; both layers below
convert for it.

**A sound server (PipeWire or PulseAudio).** Most desktop systems run one. Every modem goes
through the server, and the server holds the SignaLink. Give the SignaLink a name of its own in
`~/.asoundrc`, so every ALSA program can pick it whatever the desktop's default device is:

```
pcm.signalink {
    type asym
    playback.pcm { type pulse device "alsa_output.usb-Burr-Brown_from_TI_USB_Audio_CODEC-00.analog-stereo" }
    capture.pcm { type pulse device "alsa_input.usb-Burr-Brown_from_TI_USB_Audio_CODEC-00.analog-mono" }
    hint { show on description "SignaLink, shared through the sound server" }
}
```

`pactl list short sinks` and `pactl list short sources` print the two names on your system (the
ones above are a SignaLink's usual names, not yours). This needs the ALSA plugin for the sound
server (`libasound2-plugins` on Debian and Ubuntu; PipeWire's `pipewire-alsa` serves it too).
Then pick `signalink` for both devices. Run aetherd as your own user: the gateway kit's service
unit runs it as a system user, which cannot reach your desktop's sound server.

Tried with PulseAudio and a stand-in sink and source (2026-12-02): Aether played and captured
through `signalink` while `aplay` and `arecord` did the same, both programs on the server at
once. Not tried with PipeWire, whose `pipewire-pulse` takes the same commands.

**ALSA alone (no sound server).** `default:CARD=CODEC` is ALSA's own sharing for a USB codec:
dmix for playback and dsnoop for capture, with format conversion. Every modem has to name it, or
another name built on the same dmix and dsnoop. It cannot be mixed with a sound server: dmix
opens the hardware, so it fails while PipeWire holds it, and the other way round.

## Known limits

- Not tried with a real radio, PipeWire, or dmix and dsnoop on a real codec.
- A node user who calls out is seen under the node's callsign.
- `CLEANTXBUFFER`, which linbpq sends at a session's time limit, is not in VARA's published
  command list: Aether answers `WRONG`, linbpq ignores it, and the `DISCONNECT` after it ends the
  session.
