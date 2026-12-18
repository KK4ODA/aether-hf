# ADR-0155: The chat capability bit

**Status:** accepted 2026-12-18 (decision D2); model, port and vectors built. Additive: a station
of an earlier version ignores every bit this sets. No link protocol bump.

## 1. Context

Two stations must know before the first byte of a session whether to send Aether Chat's records
(ADR-0154) or plain text. An in-band greeting alone would cost an exchange per session and would
leave a plain-text peer reading a binary header as garbage. The stations heard list should also
show which stations speak chat, from their beacons.

## 2. Decision

- **The call.** Bit 6 of the connect body's capability byte, `CAP_CHAT` (0x40), says the caller
  speaks chat. Bits 0 to 5 were taken (compression, bandwidth, level, the digipeater's 0x20);
  0x40 and 0x80 were free. A called station of an earlier version reads only the bits it knows
  (`peer_capabilities` masks the level and the digipeater bits and keeps the rest), so the bit
  is ignored there.
- **The acceptance.** The acceptance (ADR-0126) has no capability byte. Its byte 1 was all zero;
  an earlier caller tests only bits 1 to 7 of it (`is_acceptance`: `payload[1] >> 1 == 0`). Bit 0
  of byte 1 is now `chat`. `AcceptFrame::capabilities` reports it as `CAP_CHAT`, so a caller's
  `peer_capabilities` says whether the called station speaks chat.
- **The beacon.** Bit 7 of the beacon's capability byte, `BEACON_CHAT` (0x80), says the station
  speaks chat. Bits 5 and 6 are ADR-0140's answering flags.
- A session carries records only when both stations set the bit; the chat service reads
  `peer_capabilities() & CAP_CHAT` and its own configuration.

The daemon sets the bit in its call, acceptance and beacon once the chat service runs (step 1).
Until then every station sends it clear, so step 0 changes nothing on the air.

## 3. Consequences

- `CAP_CHAT` and `AcceptFrame.chat` are in the model (`link/frames.py`, `link/granted.py`) and
  the port (`frames.rs`, `granted.rs`); `BEACON_CHAT` is in the port (the model has no beacon
  body).
- The link vectors carry an acceptance with the bit set; the granted vectors' sessions
  `chat-called-only` and `chat-both` check that each engine learns the other's bit; the model
  test `test_each_station_learns_whether_the_other_speaks_chat` runs both airs.

## 4. What it removes

Nothing.

## 5. In simple terms

When one station calls another, the call already carries a byte of yes-or-no flags: "I can
compress", "I run 500 Hz". One more flag now says "I speak chat", and the answer says the same.
If both say yes the session carries chat envelopes; if either says no it carries plain text, as
it always did. Older stations never look at the new flag.
