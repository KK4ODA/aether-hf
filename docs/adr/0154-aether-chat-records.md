# ADR-0154: Aether Chat's records

**Status:** accepted 2026-12-18 (the author's decisions D1 to D10 on the Aether Chat proposal,
`docs/research/aether-chat/01-proposal.md`); model, port and vectors built. No change to the
link protocol, the waveform or the rate controller.

## 1. Context

The Session tab's chat writes what the operator types into the session's byte stream and shows
whatever bytes arrive. Nothing marks where one message ends, nothing numbers it, and nothing is
kept when the window closes. The author's brief (`docs/research/aether-chat/00-brief.md`) asks
for persistent conversations, a delivery lifecycle that reaches "received by the other
application", duplicate detection after a reconnect, precedence, forms, acknowledgements by a
person, files, broadcasts and net control. None of that fits a bare byte stream.

## 2. Decision

### 2.1 Records

Aether Chat speaks in records, inside a session's byte stream and inside a chat datagram
(ADR-0156). A record is

```text
header (1) | counter (varint, 1-3 bytes) | length (varint, 1-2 bytes) | payload (length)
```

The header's high four bits are the kind, its low four the flags: bits 0 and 1 the precedence
(routine, welfare, priority, emergency), bit 2 "an acknowledgement by a person is asked", bit 3
"refers to a message", in which case the payload starts with that message's counter. Varints are
unsigned LEB128 and minimal, so every value has one encoding and the model and the port agree
byte for byte. A record carries at most 16 383 bytes; a counter reaches 2 097 151.

A 30-character line costs 33 bytes on the link: one header byte, one counter byte, one length
byte.

### 2.2 Kinds

| Kind | Name | Counter | Payload |
| --- | --- | --- | --- |
| 0 | Greeting | 0 | version, store number (4 bytes), "I hold up to N", optional items |
| 1 | Text | message | UTF-8 |
| 2 | Receipt | 0 | "I hold every message of yours up to N" |
| 3 | Acknowledgement | message | refers to the message; kind (received, understood, will do, unable) and a comment |
| 4 | Form | message | template fingerprint (8 bytes) and values in CBOR, as RadioPost's RP-2 §8 |
| 5 | File offer | message | size, SHA-256, media type, name |
| 6 | File data | the offer's | offset and bytes |
| 7 | File end | the offer's | complete, cancelled or refused |
| 8, 9 | Seal, repair | | reserved for broadcast files (step 5) |
| 10 | Status | message | a status code and words |
| 11 | Check-in | message | flags (traffic, priority traffic) and words |
| 12 | Task | message | a task state and words |
| 13-15 | | | reserved; stepped over |

`docs/spec/chat-protocol.md` gives every field.

### 2.3 Identity and duplicates

Each station's chat store draws a random 32-bit store number once. A message is named by the
store number and its counter, which counts up from 1. The store number goes once a session, in
the greeting (and in every chat datagram's header); each record carries only its counter.
A receiver keeps, per conversation, the highest counter it holds with nothing missing below it,
and the counters above it it holds. A record whose counter it holds already is not shown again.

### 2.4 Receipts

A receipt says "I hold every message of your store up to N". It is what the link's own
acknowledgement cannot say: the link acknowledges bytes, and a station that restarted holds only
what its journal kept. The greeting carries the same number, so the messages of the last session
are confirmed by the next one's first record. Inside a session a receipt goes with the next
record the station sends anyway. A receipt goes alone only for a message that asked for an
acknowledgement or whose precedence is priority or emergency (decision D5).

### 2.5 Later versions

A reader steps over a record whose kind it does not know, by its length. A greeting's items are
tag, length and value, and an unknown tag is stepped over too. That is how version 1 stays
readable when version 2 adds kinds or items.

### 2.6 Fallback to plain text

A session carries records only when both stations said they speak Aether Chat in the call and
the acceptance (ADR-0155). Otherwise each message goes as its text and a line end, and what
arrives is shown as lines, exactly as before. If a session that should carry records delivers
bytes that are not records (a malformed varint, a record that refers to counter 0), the reader
stops for that session and shows the rest as text. It never guesses where the next record
begins.

### 2.7 No compression, nothing hidden

Version 1 compresses nothing (decision D9): a short line does not compress, and every byte on
the air stays readable with the published specification. No field is encoded to hide its
meaning (§97.113(a)(4)).

## 3. Consequences

- The model is `model/aether_model/chat/records.py`, the port the crate `core/aether-chat`, and
  `tools/make_chat_vectors.py` writes `core/aether-chat/tests/data/chat_vectors.json`, which the
  port replays (varints, every kind, malformed records, a stream cut at random places).
  `tools/check_vectors.py` regenerates it in CI.
- The crate does no I/O, so RadioPost or the Android app may read the records too.

## 4. What it removes

Nothing yet. Step 1 retires the panel's `localStorage` copy of sent lines (`aether.sent`) once
the daemon keeps conversations.

## 5. In simple terms

A record is an envelope around one message: a byte saying what kind of message it is and how
urgent, a number, and a length. The modem carries the envelopes like any other bytes. The
number lets the other station say "I have everything up to 41", which confirms delivery and lets
a reconnect send only what is missing.
