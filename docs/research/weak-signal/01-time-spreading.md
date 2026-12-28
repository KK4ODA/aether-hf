# Study 1: data spread over a transmission

Status: candidates registered, 2026-12-28, before any screen run. Method:
[00-method.md](00-method.md). Nothing here changes the released modem or the air protocol.

## 1. Question

A weak OFDM transmission is several data frames of about a second each, each frame its own LDPC
codeword. On MPG (0.1 Hz Doppler) a fade lasts several seconds, so a frame lies inside one fade
and its codeword sees one channel state. If each codeword's symbols were dealt out over the whole
transmission, every codeword would see several channel states (time diversity). A longer codeword
(one LDPC block over the whole transmission) gives the same diversity and a stronger code. The
question is how much steady delivery either gains at ARSFI's 0 dB point on MPG and MPP, net of
what it costs: a spread or long group is resent whole when any part fails, where today only the
failed frames go again.

## 2. Arms

All arms send the same payload bytes in the same frames, at the same rung, power and RV sequence
(0, 0, 2, 3). Tool: [scratch/spread_frames.py](scratch/spread_frames.py), on the shared IONOS frame
tool's channel and noise.

* **plain**: today's frames. A frame's codeword is resent alone until it decodes.
* **spread (S)**: the N codewords of a transmission keep today's length; symbol k of codeword c
  goes in frame (c + k) mod N. A group is resent whole while any of its codewords fails.
* **long (L)**: one LDPC codeword carries the N payloads at the rung's rate, its symbols dealt
  over the N frames (symbol k in frame k mod N). Resent whole until it decodes.

A missed frame (not detected) is an erasure: zero information on its symbols. The frame's mode
and RV are taken as sent; the tool counts how often the chips named them right.

## 3. Points and draws

* Rungs 7, 9 and 11 (BPSK 1/3, QPSK 1/3, QPSK 2/3), the range the baseline uses at the A2 point;
  more rungs if the baseline's rung use asks for them.
* N = 4 and 8 frames a transmission.
* MPG and MPP at 0 dB, A2 reference; then -1.5 and +1.5 dB for the arms that pass.
* 400 frames of payload a point and arm (100 groups at N = 4, 50 at N = 8), in seeds of 20
  groups; up to 6 copies.
* Tone rung 5 at the equal-peak point follows, with the tone codec, once the OFDM screen is read.

## 4. Measure and decision

The measure is payload bytes delivered per frame of air sent, over all copies (`decoded[-1] /
frames_sent`). It converts to B/min with the baseline's share of an exchange per data frame
(§3.5 of the method: the model must first predict the baseline's steady rate within 15 %). The
best rung of each arm is compared with plain's best rung, since the rate controller chooses.

Pass lines are the method's §5: at least +10 % on both MPG and MPP at the A2 point, and not lower
at the equal-peak point; +5 to +10 % goes to the author with its curves; under +5 % on both
channels for both arms, the study stops and reports "no".

Costs weighed with the result, whatever it is: latency (a long or spread group delivers nothing
until the whole transmission is read), short messages (a message shorter than N frames gains
nothing), and what the protocol would need (a group acknowledgement, the count of frames fixed
before the first is sent).
