# 0165: The fast session: agreeing on the dense rungs, and twelve frames a transmission

**Status:** accepted 2026-12-22; built in the model and the port. No link protocol change:
a station of an earlier version connects as before and gets what it had.

## 1. Context

The dense rungs (ADR-0164) are frames no earlier station decodes, so two stations must agree on
them. Raising the link protocol's number would do it, and would cut every station that has not
updated off from every one that has.

An exchange also costs about 2.6 s whatever it carries: the header, the gap, the answer, and the
gap back. Six frames are 6.3 s of data, so that is 29 % of the air. At six frames a transmission
the model's projection cleared ARSFI's slow-fading targets by 1 %; at twelve it clears them by 17 %
or more.

## 2. Decision

**One bit each way.** Bit 7 of the call's capability byte, zero until now in every call, says that
the caller has the dense rungs and reads twelve data frames a transmission (`CAP_FAST`). Bit 7 of
the acceptance's byte 2, zero until now, says the same of the called station, and is set only for a
caller that said it. A session where both did is a **fast session**. A station sends the bit at
2300 Hz only.

**In a fast session:**

- the ladder has 26 rungs; in any other it ends at rung 19, and the rate controller is built on the
  20 rungs that session has;
- a transmission carries up to twelve data frames, 15.9 s with a floor header, inside the 30 s a
  key may last;
- the control frame's `count` takes the reserved bit 3 of byte 6 as its fourth bit;
- the control frame's `n` is an index into 0, 1, 2, 3, 4, 5, 8 and 12 frames. In a header it is the
  room granted. In an answer it is what the sender has queued beyond the frames it is sending.

The sender may be granted eight frames when it asked for six. That costs no air when the answer is
heard, because an answer states its own length.

**The link timeout keeps its length.** It is reckoned on exchanges of six frames, so a link that
dies is noticed as soon as before.

What it removes: nothing. `n`'s table exists only because the field has three bits.

## 3. Evidence

The model's link simulator, 120,000 B on AWGN, B/min:

| SNR | Before | Fast session |
|---|---|---|
| +12 dB | 16,600 | 17,500 |
| +18 dB | 25,700 | 37,000 |
| +20 dB | 29,400 | 42,400 |
| +25 dB | 30,600 | 54,000 |
| +30 dB | 30,600 | 60,000 |

@@HARNESS@@

## 4. Limits

- A frame's own chips and sync blocks still count to three, so a transmission whose header is lost
  has its end placed by one of its last three frames, as before.
- A longer transmission meets more of a fade before its answer. The rate controller hears of a
  change half as often.
- An FM session is not touched: its own wide transmissions are ADR-0151's.
