# ADR-0157: The chat service lives in the daemon

**Status:** accepted 2026-12-18 (decisions D1, D5, D6); built in steps 1 to 6 of the Aether Chat
plan (`docs/research/aether-chat/01-proposal.md`, *Build order and gates*).

## 1. Context

The brief asks that closing, minimising or docking a window never interrupts a session, that
unsent messages survive a restart, that both views show the same state, and that there be no
second connection manager or keying path. A chat kept in the panel dies with the window; a
separate chat program would need its own connection manager.

## 2. Decision

### 2.1 Where it runs

The chat service runs in `aetherd` (`core/aetherd/src/chat/`), on top of the sans-IO record
crate `aether-chat` (ADR-0154). The panel's docked panes and the undocked window are clients of
its control-API methods (`chat.*`) and its `chat` event; neither holds state of its own. The
service acts only through the station's own methods, so the regulatory gate, the busy detector,
claims, the closing hold and identification apply to it unchanged.

### 2.2 The journal

Every conversation is a file of JSON lines in `chat/` beside the configuration, one line a
change (a message written, its state moving, a receipt). Appending a line and flushing it is the
only write, so a power cut leaves at most a half line, which the reader drops. A message is in
the journal before anything is sent. `chat/store.json` keeps the store number (ADR-0154 §2.3),
drawn once.

### 2.3 Which sessions are the chat's

A session is the chat's when it belongs to the station itself (`owner` null, ADR-0106): the
panel's call, or a call answered for a callsign no program holds. A program's session (VarAC,
Winlink Express, RadioPost, linbpq) is never the chat's: the chat neither reads nor writes it.

The station offers the chat bit (ADR-0155) in its calls and acceptances only while no program
holds a claim. Under ADR-0108 every call answered while a program holds a claim is that
program's, and a call the panel places then goes as plain text. So a program on either end never
receives records.

### 2.4 Records or text

In a chat session where both stations set the bit, the side that has something to say first
sends a greeting, then its records. A station that receives a greeting answers with its own.
Nothing goes unprompted: a session in which nobody writes carries no chat bytes at all, so the
harness's and the programs' raw `send` traffic is untouched.

What arrives is read as records only when its first two bytes are a greeting (kind 0, counter
0); anything else is read as text lines. Once records flow in a session, the control API's raw
`send` is refused for it (`chat_session`); once raw bytes went first, the chat sends text in that
session. In a session with a station that does not speak chat, each message goes as its text and
a line end, and its last state is *transport acknowledged*.

### 2.5 States

*Queued* (in the journal), *sending* (handed to the session with a reference), *transport
acknowledged* (the station's `sent` event: the other modem has every byte), *received* (a
receipt or a greeting covers it), *acknowledged* (a person's acknowledgement came back),
*failed* (cancelled, or its time ran out). A session that ends before a message is acknowledged
puts it back to *queued*, and the next session's greeting decides what goes again.

### 2.6 Automatic transmissions

The chat calls a station on its own only when the operator turned **Deliver my queue by calling**
on (off by default): at most one call a station in 15 minutes, never under automatic control,
never while a program holds a claim (decision D6). Receipts ride in records already going; one
goes alone only for a message that asked for an acknowledgement or whose precedence is priority
or emergency (D5). **Suspend chat transmissions** stops every transmission the chat would make
without a click (calls to deliver, lone receipts, roll-call answers, automatic acknowledgements),
and survives a restart. A message the operator sends by hand is never suspended.

### 2.7 Files

A file received is written under `chat/files/` with a name that cannot leave that folder, kept as
data, never opened or run, and offered to the operator only after its SHA-256 matches the offer.

## 3. Consequences

- The panel's `aether.sent` copy in `localStorage` goes; both views read the daemon.
- Each radio's daemon has its own chat service and journal.

## 4. What it removes

The panel's own chat state.

## 5. In simple terms

The program that runs the modem also keeps the chat: it writes every message to a file before
sending it, so nothing is lost if a window closes or the computer restarts. The windows only show
what it holds. It speaks the new chat envelopes only in sessions that are its own and only with
stations that said they understand them; with anyone else it sends plain text, as before.
