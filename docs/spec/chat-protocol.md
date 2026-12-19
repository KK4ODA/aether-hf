# Aether Chat protocol — specification v1

Status: **draft**, version 1 of the record format. Implemented in `model/aether_model/chat/`
(the reference) and `core/aether-chat/` (the port), held together by
`core/aether-chat/tests/data/chat_vectors.json`, which `tools/make_chat_vectors.py` writes from
the reference. Where this text and the vectors disagree, the reference is wrong.

Decisions behind it: ADR-0154 (the records), ADR-0155 (the capability bits), ADR-0156 (datagram
frame type 3), ADR-0157 (the service in the daemon), ADR-0158 (chat outside a session and the
roll call), ADR-0159 (files in a session), ADR-0160 (files to every station), ADR-0162 (net control). Companion documents: `air-interface.md`,
`control-api.md`.

Nothing in this protocol is encrypted, compressed or encoded to hide its meaning. Every byte on
the air can be read with this document.

---

## 1. Where records travel

Aether Chat's records travel in two places:

- **A session's byte stream**, when both stations set the chat bit in the call and the acceptance
  (§6). The modem delivers the stream in order and whole; records are laid end to end in it, and
  the link may cut the stream anywhere, including inside a record.
- **A datagram of frame type 3** (§5), for messages sent without a session.

## 2. Encodings

**Varint.** Unsigned LEB128: seven bits a byte, least significant group first, the high bit set
on every byte but the last. An encoding must be minimal: a last byte of zero after a byte with
the high bit set is malformed. Each varint has a largest size:

| Field | Bytes at most | Largest value |
| --- | --- | --- |
| Counter, "up to" | 3 | 2 097 151 |
| Length | 2 | 16 383 |
| File size, offset | 5 | 34 359 738 367 |

A varint longer than its largest size is malformed.

**Integers** that are not varints are big-endian. **Text** is UTF-8; a reader shows bytes that
are not UTF-8 as replacement characters and does not refuse the record. **Callsigns** in a
datagram's address are ASCII.

## 3. The record

```text
header (1) | counter (varint) | length (varint) | payload (length bytes)
```

**Header.** Bits 4 to 7 are the kind (§4). Bits 0 to 3 are flags:

| Bits | Meaning |
| --- | --- |
| 0-1 | Precedence: 0 routine, 1 welfare, 2 priority, 3 emergency |
| 2 | An acknowledgement by a person is asked (0x04) |
| 3 | The record refers to a message (0x08): the payload starts with that message's counter, a varint of at most 3 bytes, at least 1 |

**Counter.** A message (kinds 1, 3, 4, 5, 10, 11, 12) has a counter of 1 or more, counting up
within the sender's store from 1 for each station it writes to: each conversation counts on its
own, so a receiver sees the counters of what was written to it with none missing. A greeting, a receipt, a seal, a repair and a piece have counter 0. File data and a file's end
carry the counter of the offer they belong to, which is 1 or more.

**Reading.** A reader takes the header, the counter, the length, then waits until the whole
payload has come. Only then does it check the counter's rule and, with bit 3, read the referred
counter. A record that breaks a rule is malformed; so is an acknowledgement (kind 3) without
bit 3.

**Malformed bytes.** A reader that meets a malformed record stops reading the stream as records
for the rest of the session and shows what follows as text (ADR-0154 §2.6). It never searches
for the next record.

**Unknown kinds.** Kind 15 is reserved. A reader steps over a record whose kind it does
not know, by its length, and goes on.

Example: the text "Hi" as message 1, routine, nothing asked:

```text
10 01 02 48 69
```

## 4. Kinds

| Kind | Name | Counter | Payload |
| --- | --- | --- | --- |
| 0 | Greeting | 0 | §4.1 |
| 1 | Text | message | UTF-8 text |
| 2 | Receipt | 0, refers | "up to", a varint; in a datagram it also names the message it answers |
| 3 | Acknowledgement | message, refers | ack kind (1 byte), then a comment in UTF-8 |
| 4 | Form | message | template fingerprint (8 bytes), then the values |
| 5 | File offer | message | §4.2 |
| 6 | File data | the offer's | offset (varint), then the bytes |
| 7 | File end | the offer's | one byte: 0 complete, 1 cancelled, 2 refused |
| 8 | Seal | 0 | §4.6 |
| 9 | Repair | 0 | §4.6 |
| 10 | Status | message | status code (1 byte), then UTF-8 words |
| 11 | Check-in | message | flags (1 byte: 0x01 traffic, 0x02 priority traffic), then UTF-8 words |
| 12 | Task | message | task state (1 byte), then UTF-8 words |
| 13 | Roll call | message | §4.5 |
| 14 | Piece | 0 | §4.6 |

### 4.1 Greeting

```text
version (1) | store (4) | up to (varint) | items
```

- **version** is 1.
- **store** is the sender's store number, drawn at random once by each station's journal. A
  message is named by its store and its counter.
- **up to** is the highest counter of the *other* station's store this station holds with
  nothing missing below it.
- **items** are tag (1 byte), length (1 byte), value (that many bytes, UTF-8), to the end of the
  payload. Tag 1 is the station's tactical call, 2 the incident or net, 3 "this is an exercise"
  (the value names it, or is empty). A reader steps over a tag it does not know. An item that
  runs past the payload is malformed.

Example: store 0x12345678, holding nothing of the other station's:

```text
00 00 06 01 12 34 56 78 00
```

### 4.2 File offer

```text
size (varint, 5 bytes at most) | SHA-256 (32) | media type length (1) | media type (ASCII) | name (UTF-8)
```

The receiver keeps a file as data under a name of its own making, never opens or runs it, and
treats it as complete only when its SHA-256 matches.

A file's end with code 2 (refused) is sent by the receiver and carries the counter of the offer
it refuses, in the sender's store. Codes 0 and 1 are sent by the sender.

A **want** is file data (kind 6) with no bytes, sent by the receiver under the offer's counter in
the sender's store. Its offset is where the receiver wants the bytes from. A want at offset 0
accepts the offer; a want at a later offset resumes it after a session ended; a want at the
file's size says the file came whole and its SHA-256 matched. A sender never sends file data
without bytes.

### 4.3 Codes

| Acknowledgement | Status | Task state |
| --- | --- | --- |
| 1 received | 1 available | 1 assigned |
| 2 understood | 2 busy | 2 accepted |
| 3 will do | 3 on assignment | 3 done |
| 4 unable | 4 away | 4 cancelled |
| | 5 needs assistance | 5 unable |
| | 6 closing (leaving the net) | |

A reader keeps a code it does not name as the number that came.

Two flags ride in the code byte's top bit; the code is the low seven bits.

- **An acknowledgement of a broadcast** (0x80 in the ack kind): `refers` names a message the
  receiver sent to every station (to ALL), by its counter in the receiver's broadcast series,
  not one of its messages to the sender. It goes in a datagram to the broadcast's sender.
- **A task change by the assigner** (0x80 in the task state): `refers` names a task the
  *sender* assigned, by its counter in the sender's own series to the receiver. Without the
  flag, a task record that refers names a task the *receiver* assigned to the sender. A task
  record with no `refers` is a new task; its state is 1 (assigned).

Status and task records go to one station in a session or in a datagram (§5.1). A status may
also go to every station. A task to every station is refused: a task has one station to do it.

### 4.4 Forms

A form is RadioPost's (RP-2 §8, `KK4ODA/RadioPost`): the template's fingerprint is 8 bytes of
SHA-256 of the template's CBOR. The template is never sent; both stations hold it. After the
fingerprint comes one deterministic CBOR map (RFC 8949 §4.2.1):

| Key | Value |
| --- | --- |
| 1 | the values, a map by field number as RP-2 §8.2 has them; no value for a field bound to the subject, date or time |
| 2 | the subject, text, when the template binds a field to it (left out when empty) |
| 3 | when the form was written, Unix seconds, which fills the fields bound to the date and time |

A reader shows the form as RadioPost shows a form in a message whose subject is key 2 and whose
date is key 3, so the same values read the same text at both programs. A form whose template the
reader does not hold is shown by field number. A body that is not such a map is shown as the
fingerprint alone. A station that does not offer chat gets the form's text as a line of text.

### 4.5 Roll call

```text
gap (1) | slot (1) | n times: length (1, 1-10) | callsign (ASCII)
```

A roll call names 1 to 32 stations in the order they answer. Station *i* (from 0) keys its answer
`gap + i × slot` tenths of a second after the roll call's datagram ends as it heard it, and may
start up to 1 s late. A slot of 0 is refused. The answer is a check-in (kind 11) whose referred
counter is the roll call's counter; its words are at most 16 bytes, so the slot holds it. Net
control sizes the slot from the air one check-in takes at the datagram rung, plus 1.5 s for the
keying's lead and tail, the receiver's deafness after its release, and clocks a few tenths apart.

### 4.6 Files to every station

```text
seal:   file id (4) | pieces (varint, 2) | piece size (varint, 2) | sent (varint, 5) | window (varint, 2)
repair: file id (4) | needs (varint, 2)
piece:  file id (4) | index (varint, 5) | bytes
```

The file id is the first 4 bytes of the file's SHA-256. A seal states 1 to 256 pieces of 1 to
4096 bytes and a window of 1 to 3000 tenths of a second. A repair asks for 1 to 256 pieces. A
piece holds 1 to 4096 bytes.

A file of `size` bytes is cut into `k = ceil(size / P)` pieces of `P` bytes, the last padded with
zeros. Piece `i < k` is own piece `i`. Piece `i >= k` is the sum over GF(256) (polynomial 0x11d)
of the `k` own pieces, own piece `j` multiplied by coefficient `c_j`. The coefficients come from
SplitMix64 with state `i`: each draw gives 8 bytes, taken least significant first; a zero byte is
skipped. A receiver that holds `k` pieces with independent coefficient rows solves for the own
pieces and takes the first `size` bytes.

## 5. Datagram body (frame type 3)

A chat datagram is a datagram (ADR-0019) whose frame type is 3. Its frame, after the datagram's
own sender callsign and type, is

```text
to length (1, 0-10) | to (ASCII) | store (4) | records
```

- **to** is the callsign the datagram is for; empty means every station.
- **store** is the sender's store number, so a datagram's records need no greeting.
- **records** are one or more records (§3), none of them a greeting.

A station of an earlier version refuses frame type 3 and drops the datagram. The KISS port and
the RPMI port never pass a type-3 datagram on.

### 5.1 Rules outside a session

1. A datagram to every station (a broadcast) carries messages of the sender's broadcast series:
   a counter series of its own, kept under the empty `to`. It asks no receipt and goes once. A
   receiver keeps each broadcast message once, by sender, store and counter.
2. A datagram to one station carries messages of that station's counter series, the series a
   session uses, so a message sent outside a session and one sent in it never share a counter.
3. A station that receives a datagram with a message to it answers with a receipt datagram: a
   receipt (kind 2) whose "up to" is what it holds of the sender's series with nothing missing,
   and whose referred counter names the message that arrived. A receipt asks no receipt.
4. A sender with no receipt sends the message once more at half the time the operator allowed
   (60 s unless said, 600 s at most). At the full time the message is unanswered and goes in the
   next session with that station, by §7 rule 4.
5. A roll call (§4.5) is a broadcast. Each station it names answers with a check-in in its slot.
   A check-in asks no receipt and is not answered. Net control marks a station answered when its
   check-in arrives, and missing when every slot and 4 s more have passed.
6. A station that heard a roll call keeps its own datagrams off the air until every slot has
   passed, whether or not it is named, so the answers are not stepped on.
7. Receipts and check-ins are the station's own automatic transmissions: none goes while chat
   transmissions are suspended or the station is under automatic control. A message the operator
   sends goes whatever the switch says.
8. Every datagram waits for a clear channel, as any datagram does (ADR-0019), and while a frame
   the receiver announced is arriving, except a check-in, which keys in its slot.
9. A file to every station goes as §7.2 says.

## 6. Capability bits

| Where | Bit | Meaning |
| --- | --- | --- |
| Call (connect body's capability byte) | 0x40 | The caller speaks Aether Chat |
| Acceptance | byte 1, bit 0 | The called station speaks Aether Chat |
| Beacon (capability byte) | 0x80 | The station speaks Aether Chat |

A session carries records only when the call and the acceptance both set the bit. A station
offers the bit only while no program holds a claim on it (ADR-0157 §2.3).

## 7. A session

1. Nothing chat-related goes until a station has something to say. Then it sends its greeting,
   then its records.
2. A station that receives a greeting answers with its own greeting before anything else of its
   own. A greeting's "up to" is a receipt.
3. A receiver reads the stream as records only when its first two bytes are a greeting's (kind 0,
   counter 0); otherwise it reads text lines.
4. A message is resent in a later session when the other station's greeting does not cover it. A
   receiver that holds a message's store and counter already does not show it again. A message
   the link delivered in the session under way is not sent again in it.
5. Messages go in precedence order, emergency first, and in counter order within a precedence.
   A receiver keeps the counters it holds above a gap; its "up to" is the highest counter held
   with nothing missing below it, and it shows no counter twice. A sender with messages the link
   delivered but no receipt confirmed sends nothing new in a later session until the other
   station's greeting has said what it holds. A sender keeps at most one of its transmissions'
   worth of records handed to the link and not yet sent, so a message of higher precedence
   written later goes before every record not yet handed over. A master hands records over only
   in the last 1.5 s before it cuts its next transmission, so what is handed goes in that
   transmission and a message written before the cut goes in it too. What it hands is the new
   data that transmission carries: its frames less those that go again (sent and not yet
   acknowledged). A record is not cut: one transmission's worth at most goes before it.
6. A greeting from another store than the one last heard (a journal started afresh) holds
   nothing yet: the receiver's "up to" for that station starts again from 0.
7. A stream that does not start with a greeting, from a station whose session did not set the
   chat bit, is read as lines of text, each ended by a line feed. A message to such a station
   goes as a line of text; it is delivered when the link has all of it, and no receipt follows.
   A record that breaks a rule ends the records: what came before it stands, and what follows is
   not shown as chat.
8. A receipt goes with the next record a station sends. It goes at once, alone, for a message
   that asked for an acknowledgement or whose precedence is priority or emergency. For any other
   message it goes alone once 4 s have passed since the message arrived with nothing of the
   station's own to carry it, so the last lines of a conversation are confirmed in their session.
9. A person's acknowledgement (kind 3) is a message of its own, with its own counter, at the
   precedence of the message it answers, which it names by that message's counter in its
   referred counter. It is never asked to be acknowledged, and nothing acknowledges it. A message
   that came as a line of text cannot be acknowledged.
10. A message of a kind the receiver does not show still takes its counter, so the receipts after
    it are not held at a gap.

### 7.1 Files in a session

1. An offer is a message: it takes a counter, goes in precedence order and is resent until a
   receipt covers it. Nothing of the file goes until the receiver's want arrives.
2. A receiver sends a want only when its operator accepts the offer or the sender is on its list
   of stations whose files it takes. An offer over 1 MiB is not taken automatically.
3. The sender answers a want with file data from the offset asked, each record at most 512 bytes
   of the file, paced as messages are (rule 5): a message of higher precedence written while a
   file goes is sent between two of its records. After the last byte it sends a file's end with
   code 0.
4. The receiver keeps what it holds of a file across sessions. In each later session it sends a
   want at the offset it holds, and the sender goes on from there.
5. When the receiver holds the file's size, it checks the SHA-256. On a match it sends a want at
   the size and keeps the file. On a mismatch it sends a want at 0 once; on a second mismatch it
   drops what it holds and sends a file's end with code 2.
6. A sender that sent a file's end with code 0 in an earlier session and has heard no want at the
   size since sends the end again, once in each session.
7. A file's end with code 1 from the sender, or with code 2 from the receiver, ends the transfer
   for good. The receiver drops what it holds of a cancelled file.
8. While a station's chat is suspended, file records go only for files its operator offered,
   accepted or refused in the session under way.

### 7.2 Files to every station

1. The sender sends, each in a datagram to every station, the offer (kind 5, of its broadcast
   series), `k + ceil(k/10)` pieces, then a seal with the offer again. A piece's datagram fits
   two fragments at the datagram rung, which sets `P`; a file is at most 256 pieces.
2. A listener keeps every piece of the file it hears, from any station.
3. A listener short of pieces at a seal sends a repair with the number it needs, at a random
   moment in the first 70 % of the seal's window, unless it heard a repair asking as many or more
   since the seal. Listeners draw their moments independently. One that heard pieces and no
   seal sends one repair 60 s after the first round should have ended (`k + ceil(k/10)` pieces
   at the pace of those it heard). A repair nothing answers within 102 s is sent again, at a
   random moment in the next 21 s. A listener sends at most 4 repairs a file.
4. After the window and 12 s more, the sender sends `n + ceil(n/4) + 1` new pieces (`n` the
   largest need heard) and a seal. A file goes in at most 4 rounds.
5. A listener that holds the file checks its SHA-256 against the offer and keeps it. It is never
   opened or run.
6. A station that holds the whole file and hears a repair that no seal or piece answers within
   the window, 12 s and 30 s more, sends up to 12 pieces with indexes from 2^16 upward and a seal
   stating 0 pieces sent.
7. Rounds after the first, repairs and fills are the station's own automatic transmissions: none
   goes while chat is suspended, and repairs and fills not under automatic control.

## 8. Change log

| Version | Date | Change |
| --- | --- | --- |
| 1 (draft) | 2026-12-18 | First version: records, kinds 0-12, datagram body, capability bits |
| 1 (draft) | 2026-12-18 | §3 counters per station written to; §7 messages in counter order, a new store, text lines, a malformed record |
| 1 (draft) | 2026-12-18 | §7 rules numbered in order; a message delivered in the session is not resent in it (rule 4); a routine message's receipt goes alone after 4 s quiet (rule 8) |
| 1 (draft) | 2026-12-18 | §7 rule 5 precedence order, gaps held, one transmission's worth handed at a time; rule 9 acknowledgements; rule 10 kinds not shown |
| 1 (draft) | 2026-12-18 | §4.4 the form's body: values, subject and time written in one CBOR map |
| 1 (draft) | 2026-12-18 | Kind 13 roll call (§4.5); a receipt in a datagram names its message; §5.1 rules outside a session (ADR-0158) |
| 1 (draft) | 2026-12-18 | §4.2 the want (file data with no bytes); §7.1 files in a session: pieces, resume, the SHA-256 check and one retry, the end said again (ADR-0159) |
| 1 (draft) | 2026-12-18 | Kinds 8 seal, 9 repair and 14 piece (§4.6); §7.2 files to every station; §5.1 rule 8 datagrams wait for a frame arriving (ADR-0160) |
| 1 (draft) | 2026-12-18 | §4.3 the flags: an acknowledgement of a broadcast, a task change by its assigner; status and task records sent (ADR-0162) |
| 1 (draft) | 2026-12-19 | §7.1 rule 5 a master hands records over in the last 1.5 s before its cut, only the new data that transmission carries; §7.2 rule 3 listeners draw their own moments, the no-seal repair waits out the first round, an unanswered repair goes again (ADR-0157 §7, ADR-0160 §3.1) |
