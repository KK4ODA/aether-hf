# Aether Chat: design proposal

*Written 2026-12-18 at the author's request, from his brief ([00-brief.md](00-brief.md)): a design for Aether Chat, before any code. Reviewed in a Claude Doc (https://claude.ai/artifact/TZXEbbLmm4KuT7prRwTbWM); the mockups are [mockups.html](mockups.html). The author took the recommended option in all ten decisions on 2026-12-18 (D1 to D10, at the end); nothing is built until he approves starting step 0.*

## Summary

Aether Chat should be a chat service inside the daemon (`aetherd`) with two views of it in the panel: today's Send and Received panes, docked, and a new undocked workspace window. The service keeps every conversation, queue and delivery state on disk, so a closed window, a crash or a power cut loses nothing, and both views show the same state because neither holds any.

The modem already does most of the radio work Aether Chat needs: reliable sessions with granted slots, the stations heard with SNR, bandwidth, position and whether they answer, beacons (manual and repeating), probes that measure SNR both ways, datagrams for one-to-many traffic, a session history, delivery tracking of sent bytes, rate estimates, claims that keep a program's session its own, and the FM digipeater. What is missing is an application layer. Today a session carries a bare UTF-8 byte stream: no message boundaries, no message identifiers, no priority, and the received text is not kept anywhere.

The proposal adds one compact, versioned application protocol, ACP (Aether Chat Protocol), carried inside the existing session stream and inside datagrams. A chat line costs about 4 bytes of overhead. Two small modem changes need ADRs: a capability bit so two stations know before the first byte that both speak ACP, and a new datagram frame type so broadcasts never reach KISS programs as junk. Nothing else on the air changes.

The build runs in six steps, P0 first: persistent conversations, the queue, the delivery lifecycle and duplicate detection, then the undocked workspace. Forms reuse RadioPost's published form templates and encoding, so an ICS-213 sent in chat and one sent by RadioPost mail are the same bytes and print the same way. Eight decisions for Facundo close the document.

## Aether services Aether Chat reuses

Aether already has 15 services Aether Chat can use as they stand; the chat layer adds none of its own radio control. Each row names the service, where it lives and what the chat gets from it.

| Service | Where | What Aether Chat gets |
| --- | --- | --- |
| Sessions with granted slots (protocol 13) | `GrantedEngine`, ADR-0069 | Reliable, in-order delivery of bytes; no collisions inside a session; the caller is the master |
| `send` with `ref` and the `sent` event | control API §5, `Station::send_tracked` | The "transport acknowledged" state: the other station's modem has every byte of a message |
| `session_rate_bps`, `queue_finish_s` | ADR-0135 | The rate measured in this session, and how long what is queued will take |
| Rung table with `width_hz`, rates and thresholds | `capabilities.modes` | A before-the-call estimate from the SNR the station was last heard at |
| Stations heard | `heard.rs`, `heard.list`, `heard` event | Callsign, last heard, SNR, dial, bandwidth, activity, beacons, whether it answers calls (ADR-0140), position (ADR-0142) |
| Session history | `sessions.rs`, `sessions.list` | Every session: start, end, role, bytes each way, SNR both ways, top rungs, how it ended |
| Beacons and the repeating beacon | `beacon`, `beacon.every`, ADR-0139 to 0142 | Manual and periodic beacons, channel-clear waits, the §97.203 refusal under automatic control |
| Probe | ADR-0006, `probe` | A link check that measures SNR both ways in one exchange, without a session |
| Datagrams | ADR-0019, `datagram.send` | One-to-many frames outside a session: up to 16 fragments, the sender's callsign inside, channel access by persistence |
| Busy detector and channel-clear waits | `busy.rs`, `held_for_busy` | Calls, probes, beacons and datagrams wait for a clear channel |
| Claims and ownership | ADR-0106, ADR-0107, ADR-0108 | A host program's session stays its own; the panel's session has `owner` null |
| Regulatory gate and identification | ADR-0018, ADR-0075, ADR-0127 | Every transmission judged before the key; the station identifies at the end of every session |
| FM digipeater | ADR-0152 | Relayed sessions on FM through one digipeater |
| Undocked windows | `signal.html`, `signal.rs`, window-state plugin | The pattern for a second window that remembers its place, follows the theme and survives the main window |
| Several radios | `radios.rs`, ADR-0112 §2.5 | One daemon and one window per radio; the chat window belongs to one radio |

Two things the chat needs are missing. The received text lives only in the panel's `#incoming` element and is gone when the page reloads, and the sent text lives in the browser's `localStorage` (200 lines), so a second view, or a browser on another computer, sees neither. And the session carries a byte stream with no message boundaries: the panel splits received text at newlines and cannot tell one message from the next.

## Comparative assessment

The best idea in the field is Ragtime's seal: on a net, the sender says what it sent and each listener asks only for what it lacks, so nobody acknowledges anything that arrived. The commonest weakness is the opposite: chat programs that copy internet habits (read receipts, presence pings, five-minute beacons) and spend air on them. Aether Chat takes the seal, FLAMP's "anyone may fill a gap" and D-RATS's structured forms, and leaves VarAC's constant beaconing behind.

| Program | Strongest principle | Weakness | What Aether Chat takes |
| --- | --- | --- | --- |
| Aether today (Session tab) | Delivery of each sent line is tracked from the link's acknowledgements (✓ when the other station has all of it) | No message boundaries or IDs; received text not kept; sent text kept only in one browser; one conversation at a time | The tracking, the panes' compact layout, the banner |
| VARA Chat | One window, connect and type: nothing to learn | Closed source; the free VARA is speed-limited; no queue, no forms, no history across sessions (from its published descriptions; not run, by the project's rule) | The simplicity bar the docked view must meet |
| VarAC | A calling frequency and QSY slots; VMail with relay notifications; broadcasts over KISS; an EmComm switch that hides routine features ([EmComm page](https://www.varac-hamradio.com/emcomm)) | Spends air freely: beacons every 5 minutes in EmComm mode, caller ID and SNR exchanges, auto-accepted files; tied to VARA's 500 Hz ecosystem | One switch for EmComm mode; alerts on agreed keywords; group addressing kept local |
| Ragtime (Data2G) | Seals and repair rounds for broadcast chat and files; repair asks for a *count* of pieces, so any repair piece helps every listener; a Ping answered once, never repeated by itself; a Files tab with Stalled shown apart from slow ([plan](https://github.com/arodland/ragtime/blob/main/docs/PLAN.md), [seals](https://github.com/arodland/ragtime/blob/main/docs/HOW_SEALS_WORK.md)) | Seals are a transmission of their own (about 100 bytes over six lines), so plain chat is unsealed by default; tied to Data2G's host | Seal-and-repair for broadcasts and broadcast files; Stalled versus slow; one-shot ping |
| FLAMP | A file in numbered, checksummed blocks; a receiver reports only MISSING blocks; any station that holds a block may fill it; relay by block number ([NBEMS course](https://jrabold.net/ks6m/NBEMS/3.2.flamp.rx.shtml)) | Reports and fills are manual; plain-text base64 framing costs a third more air; no erasure coding | Fill-from-anyone, through erasure coding so one fill helps every station |
| D-RATS | Structured forms with an email gateway; canned messages; online/offline notices; GPS map ([features](https://sites.google.com/site/wcarasite/digital-comm/d-rats)) | Built around D-STAR's slow data; dated interface; presence notices cost air | Forms sent as structured data and rebuilt at the receiver; canned messages |

Aether's advantage is the modem underneath. No other program here knows, before the call, the SNR a station was last heard at, the rate the session is really moving at, or whether a slot went silent. Aether Chat can show that to the operator, which the others cannot.

## Architecture

The chat service runs in the daemon, in a new crate, and the panel only draws it. That one choice answers most of the brief's section 4: closing, minimising or docking a window cannot touch the session, both views share state because neither holds any, and there is still one modem and one keying path.

The parts, from the air up:

1. **The modem** (`aether-link`, `aether-phy`, the station) carries sessions and datagrams as today. It learns one new thing: the capability bit that says a station speaks ACP (see *Protocol changes*).
2. **`aether-chat`**, a new crate with no I/O: the ACP records (encode, decode, test vectors), the conversation store's data model, the queue and its scheduler, duplicate detection, the seal-and-repair logic for broadcasts. It is sans-IO in the way `GrantedEngine` is, so it is tested byte for byte and can be reused by RadioPost or the Android app.
3. **The chat service** in `aetherd` (`core/aetherd/src/chat/`): owns the store on disk, feeds the session's `send` from the queue, reads the session's `data` and the `datagram` events, and publishes `chat` events. It acts only through the station's own methods, so the regulatory gate, the busy detector, claims and identification apply unchanged.
4. **The control API** gains `chat.*` methods (`chat.conversations`, `chat.history`, `chat.send`, `chat.cancel`, `chat.reorder`, `chat.ack`, `chat.broadcast`, `chat.files`, `chat.incident.*`) and a `chat` event. The protocol is documented in `docs/spec/chat-protocol.md`, so a third party can write a compatible client against the API or the air.
5. **The views**: the Session tab's Send and Received panes, rewired to the service (docked), and `chat.html`, a window of the shell's own like the signal window (undocked), named `chat-<radio>` so each radio has its own. Both are clients of the same daemon.

Three alternatives were rejected. A chat kept in the panel alone (localStorage) loses everything on a crash and differs between two windows. A separate chat program beside the modem would need its own connection manager, which the brief forbids. A chat service in the Tauri shell would be lost on a headless Linux station and on a panel opened from another computer.

The daemon stays the modem: the chat crate never calls the PHY or the link engine directly. A station that never opens the chat pays nothing but a few idle threads' worth of memory.

## Persistence and the delivery model

Every message is written to disk and flushed before anything else happens to it, and every state it reaches is proved by something the station heard. The store is an append-only journal of JSON lines, one file per conversation, in `chat/` beside the configuration, compacted at start. Appending one line is the only write, so a power cut leaves at most a half line, which the reader drops. This matches how `heard.json` and `sessions.json` are kept and needs no database library.

**Identity.** Each station's store gets a random 32-bit store number at first start. A message is named by (store number, counter), the counter counting up within one conversation. On the air the store number goes once per session, in the greeting; each record carries only its counter, 1 to 3 bytes. Duplicate detection is a set lookup on that pair, so a message resent after a reconnect is shown once.

**Conversations** are kept by callsign as heard (`KK4ODA-1` and `KK4ODA` apart), and the station list groups them by base callsign. A conversation outlives any number of sessions; a session is only the road its messages travel.

### What proves each state

| State | Proved by | Air cost |
| --- | --- | --- |
| Draft | The operator's text, saved locally every few seconds | None |
| Queued | The journal line is flushed | None |
| Waiting for channel or connection | No session with the station, the channel busy, or a program holds the station | None |
| Sending | Handed to the session (`send` with a `ref`) | The message |
| Transport acknowledged | The `sent` event: the other modem has every byte of it, in order | None (the link's own acknowledgements) |
| Received by the other application | A receipt: the other service's cumulative "I have your messages up to N" | 0 to 4 bytes, see below |
| Acknowledged by the operator | An ACK record the other operator sent with one click: *Received*, *Understood* or *Will do* | One short record, only when asked for |
| Failed or expired | Its time to live ran out, or the operator cancelled it | None |

Receipts cost almost nothing because they ride on traffic that goes anyway. The greeting at every session start carries "I have up to N" for the conversation, so the messages of the previous session are confirmed for free. Inside a session a receipt rides on the next record going the other way. A lone receipt goes only for a message whose sender asked for one or whose precedence is Priority or Emergency. A casual line never draws a transmission of its own.

**Resuming.** When a session drops, everything not yet received stays queued with its state. At the next session the greeting's "up to N" tells the sender what to send again, so nothing is lost and nothing is shown twice. A file resumes from the byte the receiver holds.

**Precedence without corrupting a transfer.** The service hands the session only about one transmission's worth at a time (it reads `queue_finish_s`), and files go in records of at most 512 bytes. An Emergency message written during a file transfer therefore goes in the next transmission, between two file records. The link's byte stream is never reordered; the service decides what enters it next.

## Protocol changes and backward compatibility

The current chat protocol cannot carry these features: it is a bare UTF-8 byte stream with no boundaries, identifiers, types or priority. The proposal adds ACP above the modem and two small, additive changes to the modem; the link protocol (13) and the waveform do not change.

### ACP records

ACP is a sequence of records inside the session stream, and the body of a datagram. Every record starts with one byte: the type in four bits, and four flag bits (precedence in two, *acknowledgement asked*, *refers to an earlier message*). Then the message counter (a varint, 1 to 3 bytes), the length (a varint, 1 to 2 bytes) and the payload. A 30-character chat line is 34 to 36 bytes on the link. No JSON, XML or base64 goes on the air.

| Record | Carries | Typical size |
| --- | --- | --- |
| Greeting | ACP version, store number, "I have up to N" for this conversation, optional tactical callsign and incident tag | 8 to 30 bytes, once a session |
| Text | UTF-8 text; quick messages are text too | header + text |
| Receipt | "I have up to N", cumulative | 3 to 4 bytes |
| Acknowledgement | Which message, and *Received*, *Understood* or *Will do* | 4 to 5 bytes |
| Form | A RadioPost form: the template's 8-byte fingerprint and the values by field number, in CBOR (RP-2 §8) | header + 8 + values |
| File offer, file data, file end | Name, size, SHA-256, type; then pieces of at most 512 bytes with their offset; then the end | offer about 50 bytes |
| Seal, repair request | For broadcasts (P2/P3): what a station sent, and what a listener lacks | 30 to 110 bytes |
| Status, check-in, assignment | EmComm records (P4) | under 20 bytes each |

A receiver skips a record of a type it does not know, by its length. That is how ACP 1 stays readable when ACP 2 adds types. Text compression is left out of version 1: a short line does not compress with deflate, and the link's own compression (off by default since beta.28) is separate. A preset dictionary for long records is measured before it is adopted.

### Two modem changes, each with an ADR

1. **A capability bit in the call and the acceptance: "speaks ACP".** Both stations then know before the first byte whether to send records or plain text. The connect body has two free capability bits (0x40, 0x80; 0x20 is the FM digipeater's). The ADR must confirm the acceptance frame (ADR-0126) carries the same byte and that an older station ignores an unknown bit; if it does not, the bit waits for the next link protocol bump. The same bit in the beacon's capability byte lets the stations heard show who runs Aether Chat.
2. **A datagram frame type 3, "Aether application".** Datagrams today carry types 0 to 2 for KISS programs. An older station drops type 3 silently (`parse_body` returns nothing), and a KISS client never sees a chat broadcast as junk. No link protocol bump.

### Compatibility

| Peer | What happens |
| --- | --- |
| Aether Chat on both ends | ACP records, receipts, resume, files, forms |
| An older Aether, or Aether Chat with the bit absent | Plain text both ways, exactly as today: each message sent as its text and a line end, the received bytes shown as lines. Delivery shows up to *transport acknowledged* |
| A host program's session (VarAC, Winlink Express, RadioPost through the VARA or RPMI port) | Not the chat's: the session belongs to the program, as now |
| KISS clients | Untouched: they never receive type 3 datagrams |

The chat records reach the other operator only through the other station's chat service. A third-party program that wants to speak ACP reads `docs/spec/chat-protocol.md` and its test vectors, generated the way the other layers' are.

## Coexistence with RadioPost and other programs

Aether Chat adds no second connection manager and no second keying path. The station already arbitrates calls, sessions and keying for every program through claims (ADR-0106, ADR-0107, ADR-0108). The chat service is one more client of that arbitration, inside the daemon, and it follows four rules.

**Ownership.** A session belongs to whoever started or answered it. The chat service answers a call only for a callsign no program holds and only while it listens, as the panel's own sessions do today. While RadioPost, Winlink Express, VarAC or linbpq holds a claim or a session, chat neither calls nor answers. Its messages wait in the queue and the conversation says *Waiting: RadioPost has the radio*.

**Automatic transmissions.** Everything chat sends without a click (a receipt, a broadcast ack, a scheduled beacon, a queued message to a station that comes on the air) goes through the same gate as a beacon: the rules check, the busy detector, the closing hold, and ADR-0141's check that the radio is not transmitting for another program. Under automatic control chat sends nothing on its own. A single switch, **Suspend chat transmissions**, in the header and the status bar stops all of it at once, and it survives a restart.

**RadioPost.** RadioPost is store-and-forward mail through gateways and post offices; Aether Chat is a conversation between stations on the air now. They overlap in two places, and I would keep each in its own program:

- RadioPost's P2P mail and Aether Chat both reach a station directly. Mail is for a message that must arrive even if the station is off the air; chat is for the people at both radios now. Chat offers *Send as RadioPost mail instead* when a message waits more than a set time and RadioPost is installed.
- RadioPost's alerts (RP-8) and chat broadcasts both use datagrams. They differ by frame type (RadioPost type 2 with its own header, chat type 3), so each program reads only its own and neither treats the other's as garbage.

Forms are the one thing worth sharing: the same ICS-213 template, fingerprint and print layout in both programs (decision D4).

**Host programs and KISS clients.** The VARA-compatible host port, the KISS port and RadioPost's RPMI port are unchanged. VarAC, Winlink Express and linbpq keep working exactly as now. A VarAC user who calls an Aether Chat user gets plain text both ways (the compatibility table above). KISS clients never see chat's type-3 datagrams.

**Several radios.** Each radio window runs its own daemon, so each has its own chat service, journal and Chat window (`chat-<radio>`). An FM radio and an HF radio can chat at the same time without sharing a queue.

## Feature matrix

Every feature of the brief, classified as it asked. **Class**: A already implemented; B the modem supports it, the app must build it; C needs an extension of the chat protocol (ACP); D needs a change to the modem or what goes on the air; E not appropriate. **Effort** is in developer-weeks, a rough guess. **Air cost** is what the feature adds on the air beyond the user's own words. Effort and air cost are estimates, not measurements.

| Feature | Pri. | Class | Effort | Benefit | Air cost | Protocol |
| --- | --- | --- | --- | --- | --- | --- |
| Persistent conversations | P0 | B | 1.5 | High | None | None |
| Delivery lifecycle to *received by remote app* | P0 | C | 2 | High | Receipt piggybacked, \~3 B | Receipt record |
| Persistent queue, IDs, duplicate detection | P0 | C | 1.5 | High | \~3 B a message | Counter in every record |
| Station discovery, beacons, SNR, bandwidth | P0 | A | 0.5 (show it) | High | None new | None |
| Answering-chat flag in beacon | P0 | D | 0.5 | Medium | 0 (spare bit) | Capability bit 0x40 (ADR) |
| Quick messages | P0 | B | 0.5 | Medium | Same as text | None (sent as text) |
| Incident profiles, exercise mode | P1 | B | 1 | High | \~1 B a message | Incident in greeting |
| Precedence E/P/W/R | P1 | C | 1 | High | 2 bits | Header flags |
| Sitreps and forms (ICS-213, 213RR, 214, Radiogram, custom) | P1 | C | 3 | High | Values only, \~40 % of text | Form record, RadioPost templates |
| Human acknowledgement (received, understood, accepted) | P1 | C | 1 | High | \~4 B each | Ack record |
| Message numbering | P1 | B | 0.5 | Medium | None (from counter) | None |
| Activity log, export TXT, CSV, report | P4→P1 | B | 1 | High | None | None |
| Broadcast to all | P2 | D | 1.5 | Medium | Datagram header | Datagram type 3 (ADR) |
| Directed connectionless message | P2 | C | 1 | Medium | One ack frame | Addressed type 3 |
| Local groups | P2 | B | 0.5 | Medium | None (names kept locally) | None |
| Broadcast acks without storms | P2 | C | 2 | High | One floor frame a station | Roll-call order |
| Connected file transfer, resume | P3 | C | 2 | High | \~1 % | File offer, data, end |
| RF-optimized images | P3 | B | 1.5 | Medium | Saves air | None (panel resizes) |
| Broadcast file distribution with repair | P3 | C | 4 | Medium | 5-20 % parity | Seal, repair, erasure pieces |
| Net control mode | P4 | B | 2 | High | None beyond check-ins | Uses Status record |
| Station status, check-ins, tasks | P4 | C | 2 | Medium | \~10 B each | Status record |
| Relay | P5 | E for chat | - | - | - | FM digipeater (ADR-0152) does it |
| Store-and-forward | P5 | E for chat | - | - | - | RadioPost does it |
| GPS and maps | P5 | A/B | 1 | Medium | None new | Beacon position (ADR-0142) |
| Frequency schedules | P5 | B | 1 | Low | None | None |
| Link-quality summaries | P5 | A/B | 0.5 | Medium | None | Sessions history exists |
| Pings | P5 | A | 0 | Medium | One frame each way | Probe (ADR-0006) |
| LAN access | P5 | A | 0 | Low | None | `[control] token` exists |
| External API | P5 | B | 0.5 | Medium | None | `chat.*` methods are it |
| Encryption or hiding meaning | - | E | - | - | - | Forbidden (§97.113) |
| Auto-run received files | - | E | - | - | - | Never |
| Auto-accept files from anyone | - | E | - | - | - | Ask, or a list of stations |
| Per-message read receipts by default | - | E | - | - | - | Air cost; opt-in only |

Two items are D, and both are small: a spare capability bit and a new datagram frame type. Nothing changes the waveform, the link protocol's slots, or the rate controller. Every C item lives inside the bytes a session or datagram already carries, so the modem never needs to understand chat.

## Interface: docked and undocked

The four views are drawn as mockups in Aether's own panel style: [Aether Chat mockups](mockups.html) (docked, undocked standard, undocked EmComm, net control; each has a link at the top). They are static HTML with sample data, saved in the repository beside this proposal.

**Docked.** The Session tab keeps its two panes where they are. The left pane becomes the conversation with the session's station: each line has its state in words (*queued*, *sending*, *received*), not only a tick, and its head says how much is queued and how long it should take. The right pane is what the station sent. **Undock** opens the workspace. Nothing else moves for a current user.

**Undocked, standard.** A window of its own per radio (`chat-<radio>`), sized and placed as the operator left it. Left: conversations, then the stations heard on this dial with SNR, bandwidth and a *chat* mark for those that answer chat. Centre: the conversation, as large as the window allows, each sent message with its number, its delivery state, and its air time or a time estimate. Under it the quick messages and the composer. The tools panel is closed. The status bar shows the dial, bandwidth, rung, rate and queue, and holds **Suspend chat transmissions**. Closing or docking the window never touches the session: the daemon holds it.

**Undocked, EmComm.** The same window with three additions: the incident bar across the top (striped and reading EXERCISE in words when it is one), precedence on every message as a letter and a word, and the tools panel open (incident, what waits for acknowledgement, forms, log export). The composer carries the precedence and an *Ask for acknowledgement* box, and a short line reminding the operator that everything is in the clear. Switching modes changes what is shown, never what is stored.

**Net control.** One table for the net: each station's tactical name, last heard, SNR, status, assignment and what it did with the last bulletin. It is built from check-ins, beacons and acknowledgements already received, so the table itself costs no air. **Call roll** sends one broadcast and the stations answer in their list order (see *Broadcast acknowledgements* in the build order).

Accessibility and size: every state is a word and a shape as well as a colour; precedence is a letter in a box; the workspace collapses to two columns under 980 px and to one under 680 px, the tools panel going under the conversation; everything is reachable by keyboard, with Enter to send and Ctrl+1 to Ctrl+9 for quick messages. Dark and light follow the panel's own button.

## Where I would change the brief

The brief is sound on what an ARES operator needs. Seven of its points I would change, and four things it leaves out I would add.

**Drop "acknowledged by operator" as a default state.** A human acknowledgement for every message doubles the traffic on a 500 Hz path, where a short exchange costs 10 to 20 s. Keep the lifecycle to *received by the remote app*, which costs a few bytes in the next answer, and make the human acknowledgement something the sender asks for (always on for Emergency and Priority, a box otherwise).

**Move the activity log to P1.** An ICS-214 and an exportable log are what a served agency asks for after an exercise. They cost no air and little code, and they come almost free from the journal.

**Push broadcast file distribution to the end, and keep it modest.** FLAMP-style distribution is valuable but it is the largest single piece (an erasure-coded block format, seals, repair requests and the timing of the repair round). Connected file transfer to one station, with resume, covers most real needs first.

**Replace VarAC-style frequent beaconing with presence that costs nothing.** Aether already lists every station it hears, from any frame. A 5-minute beacon on a shared HF channel is 5.4 s of air every 5 minutes per station, which a busy net cannot afford. Beacon when the operator asks, or at most every 30 minutes, and mark the stations heard in any traffic as present.

**Do not build relay or store-and-forward into chat.** On FM the digipeater (ADR-0152) relays a whole session. Store-and-forward is RadioPost's job. Chat offers *Send as RadioPost mail instead* when a station cannot be reached.

**One app protocol for HF and FM, no FM-specific mode.** The modem already hides the air; the only difference chat sees is the rate. The status bar's estimate handles it.

**Images: resize in the panel, send as a file.** No progressive thumbnail-to-original protocol in the first version. A 160 px WebP thumbnail is about 3 kB, 5 minutes at 86 bit/s; the panel should offer sizes with their time on the air and let the operator choose.

**Added: tactical callsigns.** EOC, SHELTER-2 and NET CONTROL are how an ARES net talks. Each station announces its tactical name in the greeting; the station still identifies by its own callsign at the end, as now (ADR-0075, ADR-0127).

**Added: an incident export a served agency can read.** A plain-text and CSV pack per incident: every message with its number, precedence, times and states, the ICS-213s and the 214. No cloud.

**Added: a plain-language warning against sensitive information.** One line under the EmComm composer, and a stronger one when a form has fields for names or medical details (the 213RR's requestor, for example).

**Added: a privacy line in the regulatory notes.** Everything is in the clear and published (the protocol's spec is public, compression is off in version 1). No field is ever encoded to be unreadable by a listener.

### Recommendations for ARES use

- Run nets at 500 Hz on 80 m and 40 m. The floor rungs carry a 120-character line in about 20 s and survive paths where 2300 Hz does not connect.
- Use connected sessions for traffic to the EOC and broadcasts only for bulletins and roll calls.
- Agree on a net's station list before the exercise. Ordered roll call depends on it, and so does the net control table.
- Practise with exercise mode on: everything is marked EXERCISE on screen and in the export.
- Keep forms short. A form travels as its values; the template is never sent, so the receiving station needs the same templates (RadioPost's published ones, decision D4).

## Build order and gates

Seven steps, each a beta of its own, each gated on criteria written before its tests run, as the rate and link reviews were. A step that fails a gate stops; the failure is explained before anything changes. Effort is a rough total in developer-weeks. The brief's phases 1 to 7 map onto them as noted.

| Step | What ships | Brief phase | Effort |
| --- | --- | --- | --- |
| 0 | ADRs; `docs/spec/chat-protocol.md`; model of the record format with vectors | before 1 | 2 |
| 1 | Chat service, journal, docked view rewired, plain-text fallback | 1 (P0) | 5 |
| 2 | Undocked workspace, stations panel, status bar, quick messages, suspend switch | 2 | 4 |
| 3 | EmComm: incidents, exercise, precedence, forms, human acks, numbering, log export | 3, 4 | 6 |
| 4 | Broadcasts, directed connectionless messages, ordered roll call | 5 | 4 |
| 5 | Files: connected transfer with resume, images; then broadcast files with repair | 6 | 3 + 4 |
| 6 | Net control, station status, tasks | 7 | 3 |

### Gates

**Step 0.** Spec and model agree: every record type has a vector, the port is bit-exact with the model (as the link's vectors are), an unknown type is skipped by a reader of an older version. The capability bit and datagram type 3 each have an accepted ADR.

**Step 1 (the P0 gate).** On the scenario harness, two daemons, 500 Hz and 2300 Hz, 10 draws each:

- G1.1: 0 messages lost or duplicated across 200 messages per draw, including a connection dropped mid-message and both daemons restarted mid-queue (scenarios `*-chat-drop-*`, `*-chat-restart-*`).
- G1.2: every message reaches *received by remote app* or *failed* with a reason; none stays *transmitting* after its session ends.
- G1.3: the chat layer's own bytes are under 5 % of the air of a 20-line conversation at rung 3 (measured from the sidecars).
- G1.4: a chat peer and an old-version peer exchange plain text both ways; VarAC over the host port is unchanged (`80m-varac-chat-and-ping-500` still passes).
- G1.5: undock and dock 10 times during a transfer: no message lost, the session not interrupted.
- G1.6: no radiated overlap and no new invariant fault in the nightly set.

**Step 2.** `panel_check.mjs` checks for each view at 1280, 980 and 680 px wide, dark and light; keyboard-only send, switch conversation and suspend; the suspend switch stops every automatic transmission within one second and survives a restart (a daemon test).

**Step 3.** An ICS-213 sent from one station prints identically at the other and in RadioPost (template fingerprint and print layout shared); an Emergency message queued behind a 5 kB transfer goes in the next transmission (harness, 10 draws); the export of a two-hour exercise scenario opens in a spreadsheet with every message, state and time.

**Step 4.** Ordered roll call with 7 stations on the harness: every station's answer heard by net control in at least 9 of 10 draws at 0 dB, no two answers overlapping on the air; a directed message to a station that does not answer reports *no answer* within its stated time.

**Step 5.** A 20 kB file over a session dropped twice resumes and arrives byte-identical (SHA-256); an image is never opened or run on arrival; broadcast files: 5 receivers at mixed SNR all complete with repair rounds whose air is under 30 % of the file's own.

**Step 6.** A 4-hour exercise scenario with 7 stations (`bench/scenarios/chat/80m-chat-net-4h-500.toml`) runs without growth in memory, open files or threads beyond the harness's limits, and the net table agrees with the journal.

### Tests on the air

Simulation and air are reported apart, as the field reports are. After step 1 and again after step 3, two-sided sessions with audio between the home station and one tester at 500 Hz on 80 m, and one FM session through the mountain station. Each report gives latency per message, delivery success, throughput, the chat layer's overhead, retransmissions and channel occupancy, read from both sidecars with `two_sides.py` and `rung_reading.py`.

## Decisions for Facundo

Each has my recommendation first. Comment on any of them here; nothing is built until you say so.

| # | Decision | Recommended | Alternative |
| --- | --- | --- | --- |
| D1 | Where chat lives | In the daemon, a sans-IO crate `aether-chat` plus `core/aetherd/src/chat/` | In the panel only (dies with the window), or a separate program |
| D2 | How two chat stations recognise each other | Capability bit 0x40 in call, acceptance and beacon | An in-band greeting only (one more exchange per session, and no mark in the heard list) |
| D3 | Connectionless chat on the air | Datagram frame type 3, chat's own | Type 2 with a magic prefix (KISS clients would see it) |
| D4 | Forms | RadioPost's templates, fingerprints and print layouts, through a shared crate | Aether's own templates (two ICS-213s that disagree) |
| D5 | Receipts | *Received by remote app* piggybacked always; human acknowledgement asked per message, on by default for E and P | A human acknowledgement for every message |
| D6 | Calling a station to deliver a queue | Off by default; when on, at most one call per station per 15 minutes, never under automatic control | On by default |
| D7 | Broadcast files | Erasure-coded pieces with repair counts (Ragtime's idea), any station may fill (FLAMP's) | FLAMP-style block lists with MISSING reports |
| D8 | Where the documents go | `docs/research/aether-chat/` for this proposal and the mockups; `docs/spec/chat-protocol.md` for the protocol | A new top-level folder |
| D9 | Compression in version 1 | Off (fewer cases to test; the clear-text rule is plain) | Deflate per message |
| D10 | Name | Aether Chat | Aether Net, Aether Ops |

### ADRs needed

- **ADR, the chat protocol.** The record format, version, types, the receipt rule, duplicate detection and the plain-text fallback. Additive: no change to the link.
- **ADR, the chat capability bit (D2).** Bit 0x40 of the connect and beacon capability byte; old stations ignore it. Touches the model, the port and the vectors.
- **ADR, datagram frame type 3 (D3).** A new type in ADR-0019's datagram body, read only by chat; KISS and RadioPost unaffected.
- **ADR, the chat service in the daemon (D1).** Its ownership rules, its automatic transmissions and the suspend switch, and how it sits beside claims (ADR-0106, ADR-0107).
- **ADR, broadcast acknowledgement by ordered roll call** (step 4). The answer order, timing and what a missed slot means.
- **ADR, broadcast file distribution** (step 5, D7), when it comes.

None of them changes the waveform, the granted slots, the rate controller or the identifier rules.

### In simple terms

Today Aether's chat is a pipe: what you type goes into the session's stream of bytes, and the other side prints whatever bytes arrive. Nothing marks where one message ends, nothing numbers it, and nothing is kept when the window closes. The modem's own acknowledgements already tell the sender that bytes arrived (that is the tick in the Send box), but not which message they belonged to or whether the other program showed it.

Aether Chat adds a thin envelope around each message: a byte saying what kind of record it is and its precedence, a number, and a length. The modem does not look inside; it carries the envelope like any other data, at the same rungs, in the same slots. The daemon keeps every message in a file on disk, so a restart or a closed window loses nothing, and it remembers which numbers it has seen from each station, so a message sent twice shows once. The other station's chat answers with the highest number it has, folded into the transmission it was going to send anyway, so the receipt costs a few bytes, not a turn of the channel. Only two things touch the modem: one spare bit in the call and the beacon saying "I speak chat", and one new kind of datagram for messages sent without a session.
