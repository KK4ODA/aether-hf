# ADR-0156: Datagram frame type 3 is Aether Chat's

**Status:** accepted 2026-12-18 (decision D3); model, port and daemon built. No link protocol
bump.

## 1. Context

Aether Chat sends broadcasts, directed messages without a session and, later, roll calls and
broadcast files as datagrams (ADR-0019). A datagram's body names its sender and a frame type;
types 0 to 2 carry KISS programs' frames (AX.25, AX.25 with VarAC's addresses, raw data). If chat
used one of those, every KISS client (VarAC, RMS Packet, linbpq) would receive chat's records as
a frame of its own, and RadioPost's alerts (which use type 2 with their own header) would meet
them too.

## 2. Decision

- Frame type 3 carries Aether Chat (`CHAT_FRAME_TYPE`). `FRAME_TYPES` is (0, 1, 2, 3) in the
  model and the port. A station of an earlier version refuses type 3 in `parse_body` and drops
  the datagram, which is what it should do with a message it cannot read.
- The daemon publishes a heard type-3 datagram as a `chat-datagram` event, never as `datagram`.
  The KISS port and the RPMI bridge read only `datagram`, so neither ever sees chat.
- The control API's `datagram.send` refuses frame type 3 (`bad_params`): only the chat service
  sends it, through the station directly. A KISS client cannot ask for it (its type byte names
  types 0 to 2; command 3 is SLOTTIME).
- A chat datagram's body, after the datagram's own sender and type, is the callsign it is for (a
  length byte, then up to 10 ASCII characters; none for every station), the sender's store
  number (4 bytes) and one or more records, never a greeting (ADR-0154,
  `docs/spec/chat-protocol.md` §5).

## 3. Consequences

- The datagram tests now use type 4 as the type that does not exist.
- `frame_type_3_is_left_to_aether_chat` holds the control API's refusal.

## 4. What it removes

Nothing.

## 5. In simple terms

A datagram is a short message sent to everyone listening, without a connection. Each one has a
label saying which program it is for. Labels 0 to 2 belong to the programs that use Aether's
KISS port; label 3 now belongs to Aether Chat. Older stations do not know label 3 and drop it,
and KISS programs are never shown it.
