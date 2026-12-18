# ADR-0159: Chat files in a session, with resume

**Status:** accepted 2026-12-18 (the proposal's step 5; decisions D4 and D5); built, tested in the
chat service and the panel. Not on the air. Broadcast files (D7) are a decision of their own.

## 1. Context

ADR-0154 reserved three record kinds for files: the offer (5), file data (6) and a file's end
(7). It did not say how the receiver agrees to take a file, how a transfer goes on after a
session drops, or how the receiver says the file came whole. On HF a session of a few minutes is
often lost to a fade, and a 20 kB picture at 100 bit/s takes nearly half an hour. A transfer that
starts again from the first byte after each drop may never finish.

The brief's rules apply: a file received is never opened or run by itself, nothing on the air is
hidden, and automatic transmissions are the operator's to stop.

## 2. Decision

### 2.1 The want

The receiver answers an offer with a **want**: file data (kind 6) with no bytes, under the
offer's counter, whose offset says where it wants the bytes from. One record does three jobs:

- at offset 0 it accepts the offer;
- at a later offset it resumes after a session ended;
- at the file's size it says the file came whole and its SHA-256 matched.

No new record kind is needed, and a sender never sends file data without bytes, so the want
cannot be mistaken for data. A refusal is a file's end with code 2 from the receiver.

### 2.2 Pieces

The sender answers a want with records of at most 512 bytes of the file, paced as messages are
(ADR-0157's room: one transmission's worth handed to the link at a time), so a message of higher
precedence written while a file goes goes between two pieces. A piece is a record of its own, so
an emergency message waits at most one piece (about 520 bytes) behind the file. After the last
byte the sender sends a file's end with code 0.

### 2.3 Resume and the check

The receiver keeps what it holds of a file in its chat folder (`files/partial/`) across sessions
and restarts. In each later session it sends a want at the length it holds. When it holds the
whole size it checks the SHA-256 from the offer. On a match it moves the file to
`files/<CALL>/<name>` (the name made safe: no folders, no leading dots, a number added when the
name is taken) and sends a want at the size. On a mismatch it asks again from 0 once; on a second
mismatch it drops what it holds, marks the file corrupt and sends a file's end with code 2.

A sender that sent its end and heard no want at the size before the session ended sends the end
again, once a session, so a lost final want does not leave the sender waiting for ever.

### 2.4 Who takes a file

An offer waits for the operator's **Accept**, unless the sender is on the operator's list of
stations whose files are taken (`chat.files {accept_from}`, at most 50; the conversation `ALL`
never). An offer over 1 MiB is never taken automatically, and the station offers none over
1 MiB. The window shows a picture (PNG, JPEG, WebP or GIF, never SVG) when the operator presses
**Show**; every other file is only saved. Nothing received is ever opened or run.

### 2.5 Suspend

While chat transmissions are suspended, file records go only for the files the operator offered,
accepted or refused in the session under way. A transfer the switch held goes on, from where it
stopped, once the switch is off.

### 2.6 Smaller pictures

The window offers to send a picture at its original size or scaled so its longer side is 1024,
640 (the default) or 320 pixels, as a JPEG. A 12-megapixel photograph of 3 MB becomes about
60 kB at 640 pixels: the difference between hours and minutes on HF.

## 3. What it removes

Nothing: files were reserved and not built. The control API gains `chat.file.send`,
`chat.file.accept`, `chat.file.refuse`, `chat.file.cancel`, `chat.file.get` and `chat.files`.

## 4. Judged

The criterion, set before the work (proposal, *Gates*): a 20 kB file over a session dropped twice
arrives whole, byte for byte, with its SHA-256 checked. The chat service's test
`a_file_over_a_session_dropped_twice_comes_whole` carries it through three sessions whose links
end after 6 000 and 7 000 bytes; the file arrives identical and the sender's message reads
received. Six more tests hold the refusal, a cancel part way, a mismatch (corrupt after two, whole
after one), an emergency message between pieces, the suspend switch and a hostile name
(`../../etc/passwd` kept as `passwd`).

## 5. Not built

Broadcast files to many stations, repaired by erasure-coded pieces (D7). A file larger than
1 MiB. Compression (D9).
