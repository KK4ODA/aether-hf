# ADR-0144: The first grant is counted in the slave's family

**Status:** accepted, 2026-12-01 (report 23, the author: "build both"); passed its criteria on
the harness (§6). Model first,
then the port and the granted vectors. **No wire change:** the header's slot family bit
(ADR-0099 §2.2) already says which family the room is counted in, so a station of 0.2.0-beta.186
reads it as it does now. No configuration key, no schema bump.

## 1. Context

On 2026-12-01 at 22:26Z the mobile (WD5EMA in Winlink Express) called KK4ODA-1 (RMS Trimode) on
80 m at 2300 Hz. Trimode wrote its 222-byte welcome 0.18 s after it was told `CONNECTED`, so the
slave had data before the master's first header. That header granted two frames of room counted
in ordinary frames (2.1 s), the rule until the slave has said what it has. KK4ODA-1's rate
controller, seeded from the reading the header reported (−7 dB), put the welcome in two tone
frames at rung 5 (10.7 s). They did not fit, so KK4ODA-1 answered with only a request for two
tone frames, and the welcome went in the slot the next header granted. That cost an exchange,
5.8 s (22:26:00.8 to 22:26:06.6).

A called station almost always speaks first: Trimode's welcome, a Winlink Express P2P station's
opening, RadioPost Gateway's `WELCOME`. So every session in which the called station's data goes
on the floor paid this exchange.

## 2. Decision

Before the slave has answered, the master counts the slave's room in the family the slave's
rate controller will choose for its first data. The slave seeds its controller from the reading
the header reports (`_peer_reading`) and starts at `safe_first_mode` of it (ADR-0128). The master
has that reading: its own of the slave, rounded as the header carries it. It builds a fresh
controller for the air, prices an exchange in the control families the two stations will use
(the slave's answers in the family this header asks for; this station's headers in the one the
slave's reading of the call asks for, `answer_floor_margin_db` over the ordinary control frame's
threshold), and takes the family of `safe_first_mode(reading)`. The number of frames stays
`first_grant` (2).

The prediction is kept as the master's knowledge of the slave's family until an answer with no
data states it. The master learns the slave's family only from such an answer, and a first answer
that carries two tone frames of three would otherwise leave the third ordinary room it cannot use:
at 500 Hz, where a 222-byte welcome is three tone frames, that cost two exchanges in the model
before this was added.

`GrantConfig.first_grant_predicted` (true) turns it off for comparison.

## 3. What it costs and removes

Room the slave does not use costs nothing when it hears the header: its answer states how many
frames follow, and the master goes on at their end. When the slave does not hear the first header,
the master waits out the larger room: two tone frames and a floor control frame, about 14 s,
where two ordinary frames took about 5 s. A misprediction toward ordinary frames costs the
exchange it costs today; one toward tone frames costs nothing when heard.

Nothing is removed. The ordinary first grant stays for a slave predicted to send ordinary
frames, and when the switch is off.

## 4. Checked

* Model (`model/tests/test_handover.py`, a greeting written as the slave is told it is
  connected, each station hearing the other at its own SNR): at 2300 Hz with the master hearing
  the slave at −6 dB and the slave hearing it at +2, the greeting arrives 5.1 s sooner
  (21.9 s against 27.0 s) and the first header's slot is counted in tone frames; at −2 dB, 5.0 s
  sooner. At +15 dB the first header is unchanged and the session identical. At 500 Hz a
  three-frame greeting takes 32.0 s with the rule and without it.
* Port: `aether-link`'s granted engine follows the model (`slave_sized_floor`), and the granted
  vectors carry `first_grant_predicted`.

## 5. On the harness

The criteria are ADR-0135 §6.4's, registered before the runs and judged on one build with it,
with this one of its own:

* **K5.** In `80m-trimode-weak-welcome-2300` the greeting (`host-greeting`, from the gateway's
  program being told `CONNECTED` to the whole welcome at the client) arrives at least 3 s sooner,
  the median of the three draws.

## 6. Results

beta.186 (`c915db5`) against the build with this rule and ADR-0135 §6 (`5e77def`), 39 runs a
build (report 23 §8). K1, K2 and K4 passed. **K5 passed:** the welcome arrived in 79.6, 27.3 and
19.5 s against 86.8, 21.9 and 35.2, the median 7.2 s sooner. In every draw of the new build the
gateway's first answer carried the welcome's two tone frames; in every draw of beta.186 it asked
for room. The one draw that came out slower (2201) lost the welcome's second frame twice to the
fade, where beta.186 decoded it at its first copy.
