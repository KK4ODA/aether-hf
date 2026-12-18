"""Aether Chat's records: the reference model (ADR-0154, `docs/spec/chat-protocol.md`).

Two stations that both state the chat capability (ADR-0155) put their conversation in the
session's byte stream as *records*, and a station speaking to every station in range, or to one
without a session, puts the same records in a datagram of frame type 3 (ADR-0156). A record says
what kind of thing it is, which message it is, and how long it is, so a receiver can number,
deduplicate and acknowledge messages, and step over a kind it does not know.

Nothing here hides what a record says: text is UTF-8, numbers are plain, every encoding is
published (Part 97 §97.113(a)(4)).

`records` holds the varints, the record format, a stream reader and the datagram's body.
"""
