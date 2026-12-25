# The digipeater bench (ADR-0152 step 6)

**Written:** 2026-12-25, before any run. **Where:** HAM-MiniPC once the ARSFI run there ends
(the author's choice), its RadioPost Gateway and Aether stopped for the bench and started again
after. Scratch-copy testing moves to AriFacuPC when the author says so; the list below holds on
either PC.

## Goal

Show that the programs operators will use reach each other through an Aether FM digipeater on
one PC, so that the evening on the air (step 7) tests the air and not the programs.

## Set-up

Three `aetherd` of one build on the FM air, joined by the harness's channel server
(`tools/channel_server.py`, `aetherd --channel`): A and B do not hear each other (`heard = false`
both ways), each hears C at 30 dB CNR on a 12.5 kHz channel. C has `[digipeater] enabled`,
callsign `WD5EMA-5`. A and B have their host ports on (8300 and 8310), KISS off. Two scratch
Winlink Express copies under `C:\Dev\AetherBench\`, their VARA FM path pointed at a stub before
their first session (a scratch copy otherwise launches the real `C:\VARA FM\VaraFM.exe`), PSK
Reporter and updates off, a callsign each (the author's two, as on earlier benches).

## What the PC needs first

Checked when the PC is on, before any trial; anything missing is installed into
`C:\Dev\AetherBench\` only:

- the Claude desktop app open (the session reaches the PC through it);
- on HAM-MiniPC, the live gateway's Aether and RadioPost Gateway stopped first, its own
  configuration and Winlink installs left as they are;
- an `aetherd.exe` of the newest release (the Windows daemon zip), three configurations;
- Python 3.12 with `uv`, and a checkout of this repository for `tools/channel_server.py`;
- Winlink Express installed once and copied twice into scratch folders (never the author's own
  install, mail or ini), each copy's VARA FM path set to a stub before its first start;
- no radio or sound card used: the channel server carries the audio.

## Trials and pass lines

1. **Winlink Express P2P through the digipeater.** A's copy opens a *Vara FM P2P* session to B
   with digipeater `WD5EMA-5`. Pass: the host port at A says `CONNECTED <A> <B> VIA WD5EMA-5
   NARROW`; a message with a 6 kB attachment crosses and its attachment is byte for byte the one
   sent; the session ends on its own (no forced disconnect); C relayed and dropped counts are in
   its log.
2. **The other way.** B's copy sends a message to A, the same pass lines.
3. **A call to a station that is not there.** A calls a callsign nobody holds through C. Pass: no
   session, A's program told `DISCONNECTED`, C keys only relays of A's tries.

Each trial runs three times; all three must pass. Every run, whatever the trial: no two of the
three daemons keying at once (the channel server's radiated overlaps, 0), no daemon fault.

A chat program is left out unless one is found that speaks VARA FM's host commands with `VIA`;
ADR-0152 step 6 named one, and the chat timing is judged on the harness (§7.8).

## What a failure means

A failed trial is reported with the host trace (`[host] trace = true` on A and B) and the three
logs before anything changes. A program behaving outside VARA FM's published commands is
recorded as the program's, not fixed in Aether without the author's word.
