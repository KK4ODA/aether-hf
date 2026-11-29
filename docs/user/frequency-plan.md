# Where to operate, and how not to be a nuisance

**Status: a proposal, not a standard.** Nobody can assign frequencies to an amateur mode by
writing a document. What follows is guidance for choosing one, the reasoning behind it, and a
set of suggested calling frequencies that become real only if operators agree to use them.
`COMMUNITY-CONCERNS.md` §11 is the concern this answers: a new mode "burning over active
VARA HF" is how it earns a bad name in a fortnight.

---

## 1. The rules that are actually rules

These come first and override everything below.

* **Your licence and your national band plan.** Bandwidth limits, permitted segments and
  power limits differ by country and by licence class. Aether's widest signal occupies about
  2.5 kHz (measured by the 26 dB rule of §97.3(a)(8)), which is wider than some segments
  allow.
* **In the United States**, 47 CFR §97.307(f) governs what may be transmitted where, and
  §97.309(a)(4) requires that a digital code be publicly documented — which is why
  `docs/spec/air-interface.md` exists and is public. §97.221 governs a station under
  **automatic control** — a gateway, or a station left listening for calls with nobody at
  it — and confines one to the sub-bands in §3 below unless it is answering, at 500 Hz or
  less. Under the US profile the daemon judges every transmission against these rules before
  it keys the radio and refuses what they do not allow
  ([fcc-regulatory-controls.md](fcc-regulatory-controls.md)); you remain the control
  operator.
* **IARU Region 1, 2 and 3 band plans** each designate segments for data modes of this
  bandwidth. Use them.

Nothing in this document overrides any of that.

---

## 2. The principle

**Aether is a new mode on a crowded band, so it moves.** Not the other way round.

A station that finds itself sharing a frequency with an established mode should change
frequency, not wait the other station out. There are more of them and they were there first,
and the goodwill of the people already using the band is worth more than any particular
frequency.

Concretely:

* **Stay clear of known VARA and ARDOP calling frequencies and of the Winlink RMS channel
  lists.** Those are published and busy. A gateway parked on one will be heard as
  interference by people who have no way to decode what it is.
* **Stay clear of the FT8, FT4 and JS8 segments.** They are narrow, extremely busy, and their
  users are the least able to work around a 2.3 kHz signal sitting on top of them.
* **Stay clear of the digital calling frequencies your band plan names** unless calling is
  exactly what you are doing.

---

## 3. Suggested frequencies

These are proposals, in two lists. They are **dial frequencies for upper sideband**. The
modem's widest signal occupies 240–2760 Hz above the dial, the 500 Hz air's 1140–1850 Hz
(measured, [fcc-regulatory-controls.md](fcc-regulatory-controls.md)).

* **Gateway dials** sit inside the segments where the FCC lets a digital station run under
  **automatic control** (47 CFR §97.221(b)). A gateway belongs on one of these, and so does any
  station left listening for calls with nobody at it: it is under automatic control the moment
  it answers one.
* **P2P dials** are for contacts with both operators at their radios. Each sits inside the band
  plan's data area and outside every §97.221(b) segment, so attended contacts keep off the
  gateways. Each is also clear of FT8, FT4, JS8, WSPR, PSK31 and VarAC's calling frequencies.
  Under automatic control the rules refuse them, except on 6 m, which is all one segment: set
  Setup step 1's *Control* to *Local* to use them.

The panel offers every dial of both lists in the Session tab's dial list, each named for its list:
*40 m gateway, automatic control (proposed)*, *40 m P2P, attended (proposed)*. A radio keyed
over CAT, `rigctld` or FLRig is tuned to a dial when you pick it from the list. All of them are
inside the RTTY/data segments of the Region 2 band plan; check your own national plan, which may
differ.

### Gateway dials

| Band | §97.221(b) segment | Suggested dial (USB) | Signal occupies | Notes |
|---|---|---|---|---|
| 80 m | 3.585–3.600 MHz | **3.590 MHz** | 3.5902–3.5928 | Region 2. 80 m allocations vary more than any other band; check yours. |
| 40 m | 7.100–7.105 MHz | **7.101 MHz** | 7.1012–7.1038 | The segment is 5 kHz wide: a dial from 7.0998 to 7.1022 MHz fits the widest signal with the default 50 Hz margin, and 7.101 is its middle. Away from FT8 (7.074) and JS8 (7.078). |
| 30 m | 10.140–10.150 MHz | **10.141 MHz** at 500 Hz | 10.1421–10.1429 | The IARU plans mark 30 m for narrow modes of 500 Hz or less, so 10.141 is a 500 Hz dial (`[radio] bandwidth = 500`). 2.3 kHz signals are nonetheless in use on the band, Winlink gateways among them; what your own plan and licence allow is yours to check. |
| 20 m | 14.0950–14.0995 and 14.1005–14.112 MHz | **14.107 MHz** | 14.1072–14.1098 | The band most likely to be usable for a first contact. The gap at 14.0995–14.1005 protects the International Beacon Project on 14.100; stay above it. |
| 17 m | 18.105–18.110 MHz | **18.107 MHz** | 18.1072–18.1098 | 18.106 or lower runs into JS8 (18.104); 18.108 spills past 18.110. VarAC's calling dial is 18.107 too: the segment has no room apart from it, so listen first. |
| 15 m | 21.090–21.100 MHz | **21.094 MHz** | 21.0942–21.0968 | |
| 12 m | 24.925–24.930 MHz | **24.926 MHz** | 24.9262–24.9288 | JS8 (24.922) ends just below the segment. VarAC calls on 24.927, inside this signal: listen first. |
| 10 m | 28.120–28.189 MHz | **28.126 MHz** | 28.1262–28.1288 | Wide open when the band is open at all. Keep clear of FT4 at 28.180. |
| 6 m | all of 6 m where data goes, 50.1–54.0 MHz | **50.690 MHz** | 50.6902–50.6928 | Inside the band plan's non-voice area (50.6–50.8 MHz), clear of the 50.62 MHz digital (packet) calling frequency and below the radio-control channels at 50.8–51.0. FM packet channel plans vary by area: listen first. Every class from Technician up holds 6 m. |

Segments from the ARRL's summary of §97.221 ([arrl.org/link-remote-control](http://www.arrl.org/link-remote-control)),
checked against the e-CFR text of 2026-09-23; verify against the current text of the rule
before relying on it.

### P2P dials

| Band | Data area outside §97.221(b) | Suggested dial (USB) | Signal occupies | Notes |
|---|---|---|---|---|
| 80 m | 3.570–3.585 MHz | **3.5825 MHz** at 500 Hz | 3.58364–3.58435 | Only a 500 Hz signal fits. Below it are PSK31 (3.580), JS8 (3.578), FT4 (3.575), FT8 (3.573) and WSPR (3.5686). A 2300 Hz contact on 80 m has no room outside the gateway segment: it shares 3.585–3.600 with the gateways, so listen first. |
| 40 m | 7.080–7.100 and 7.105–7.125 MHz | **7.082 MHz** | 7.0822–7.0848 | Just above JS8 (7.078). The project's testers have used it for P2P since September 2026. RTTY contests also run in 7.080–7.100. |
| 30 m | none | none | | 10.130–10.140 holds JS8 (10.130), VarAC (10.133), FT8 (10.136), WSPR (10.1387) and FT4 (10.140). Use the gateway dial, at 500 Hz. |
| 20 m | 14.070–14.095 MHz | **14.090 MHz** | 14.0902–14.0928 | Above PSK31 (14.070), FT8 (14.074), JS8 (14.078) and FT4 (14.080), in the RTTY area. VarAC (14.105) is in the gateway segment above. |
| 17 m | none | none | | 18.100–18.105 holds FT8 (18.100), and FT4 and JS8 (18.104). |
| 15 m | 21.070–21.090 and 21.100–21.110 MHz | **21.084 MHz** | 21.0842–21.0868 | Above JS8 (21.078). VarAC (21.105) is above the gateway segment. |
| 12 m | none | none | | 24.920–24.925 holds PSK31 (24.920), JS8 (24.922) and WSPR (24.9246). |
| 10 m | 28.070–28.120 MHz | **28.110 MHz** | 28.1102–28.1128 | Above VarAC (28.105), below the gateway segment at 28.120. |
| 6 m | none: all of 6 m is one segment | **50.710 MHz** | 50.7102–50.7128 | In the non-voice area (50.6–50.8 MHz), 20 kHz above the gateway dial. Legal under automatic control too. |

Data areas from the ARRL band plan ([arrl.org/band-plan](https://www.arrl.org/band-plan), read
2026-11-29), as `core/aetherd/data/regulatory/us-fcc-part97.json` holds them. The other modes'
dials are the printable guide's (`tools/make_frequency_guide.py`), and VarAC's are its own
published calling frequencies ([varac-hamradio.com](https://www.varac-hamradio.com/), read
2026-11-29). A test (`every_proposed_dial_carries_its_air_where_its_name_says`) holds every dial
of both lists to the rules: each gateway dial carries every transmission of its air under
automatic control, each P2P dial under local control inside the band plan's data area.

**Before you transmit on any of these, listen.** The busy detector will refuse to start a
session on an occupied channel, but it cannot tell you that the frequency is somebody's net
every Tuesday.

### The 500 Hz allowance, and why Aether does not use it

§97.221(c) lets an automatically controlled station transmit **outside** those segments
only if its bandwidth is 500 Hz or less **and it is responding to a station under local or
remote control** — that is, somebody called it. The 500 Hz waveform was designed with that
allowance in mind, but measured by the 26 dB rule of §97.3(a)(8) its signal is wider than its
name — 690–710 Hz for the OFDM rungs, 610 Hz for the four-tone rungs, 551 Hz for the tone
floor, by the wider of the rule's two readings — so the daemon treats every Aether signal as
more than 500 Hz, and **an automatically controlled Aether station transmits only inside the
§97.221(b) sub-bands above, or on 6 m**, at either bandwidth.

`[radio] answer_only = true` (Setup → Modem settings → *answer only*) is still the setting
for a station left listening: it takes calls and refuses to make one, to beacon, to probe or
to send a KISS datagram (it answers probes, which is a response). A beacon needs a
control operator whatever this says: the daemon sends none under automatic control — not a
single one, not a repeating one, not one a host program asks for (§97.203(d) allows an automatically controlled beacon only in a few segments, 28.20–28.30 MHz
the only one on HF).

If the mode gets enough operators for these to matter, they should be agreed publicly and
recorded here with whoever agreed them — not asserted by the software's authors.

---

## 4. What the modem does on its own

These are on by default and should stay that way.

* **Busy detection.** The channel is measured two ways. Its *level* is compared with a
  noise floor the detector learns — the median of the last ten seconds' quiet, steady blocks,
  held while a signal stays, since an HF noise floor moves by tens of dB between bands and
  hours — and is busy when it stands `busy_threshold_db` (6 dB) above it for half of the last
  400 ms. The floor is learned against the noise across the radio's whole audio passband, so
  when the radio's AGC turns everything down for a strong signal, the floor goes down with it
  and comes back with it (ADR-0078). Its *shape* catches what a receiver's AGC hides from the level: a narrowband peak
  well above the rest of the passband (FT8, CW, PSK, RTTY, a voice) marks it busy, as long as
  the peak stands near the learned floor — a station's own faint spur does not. A station will
  not *start* a session, a probe or a beacon on an occupied channel. One already in session
  answers regardless — the peer is waiting for that acknowledgement, and staying silent would
  only make it retransmit into the same channel.
* **A decoded frame marks the channel busy outright** — it is there whatever the level says.
  A merely *acquired* preamble does not: on a real band acquisition false-alarms many times a
  minute, and only a decode is evidence a phantom cannot produce.
* **It does not key over the other station's identifier.** At a session's end the station that
  answers the goodbye sends its Morse ID right behind its answer, in time the goodbye gave it,
  and the other station sends its own after that. A station that has to identify without that
  exchange listens for a clear channel first, for up to 15 s (ADR-0075).
* **A key-time watchdog**, 30 seconds by default. It bounds a stuck transmitter, and the trip
  latches so a runaway cannot re-key by asking again. Every burst is sized to finish inside it,
  so on a working station the watchdog never fires (ADR-0017). The Morse ID goes on its own or
  behind a single short frame, never inside a burst.
* **The rules before the key.** Under the US profile every transmission — a burst, a tune
  tone, a Morse ID — is judged against Part 97 at the dial the radio is on, and what the rules
  do not allow is not sent (ADR-0018).

### What it does not do yet

**The busy detector does not recognise VARA or ARDOP specifically.** It measures the
passband's level and shape and knows the Aether frames it decodes. A signal well above the
noise floor reads as busy whatever it is, and a narrowband one even behind an AGC, which
covers the cases that matter — but a wideband signal is as flat as noise, so a *weak* VARA
station, below the level threshold and invisible to Aether's acquisition, will not be seen. Recognising other modes' preambles is an
open item (`COMMUNITY-CONCERNS.md` §11), and until it is done, **listen before you call.**

---

## 5. Automatic and unattended operation

A gateway transmits without anybody watching, and most jurisdictions regulate that separately:

* In the United States, automatically controlled digital stations are restricted to the
  §97.221(b) sub-bands in §3 above — outside them only at 500 Hz or less, and only to answer
  (§97.221(c)), which no Aether signal is narrow enough for — and the control operator
  remains responsible for everything the station transmits. Tell the daemon: Setup step 1's
  *Control* is **Automatic** (`[regulatory] control = "automatic"`) whenever nobody is at the
  radio; it is never worked out for you.
* Many national plans require a station under automatic control to be in a designated segment
  regardless of bandwidth.

"Unattended" includes the ordinary case of leaving the daemon listening so friends can try
to reach you: it answers a call to its callsign whether or not you are in the room (with a host
program attached, only once the program says `LISTEN ON`, `CQ` or `CHAT ON`), and with
`[record] auto = true` it records each session, from connect to disconnect, with the
standing `[record] notes` and — under CAT, `rigctld` or FLRig keying — the dial frequency written
into the sidecar. Park it on one of the gateway dials in §3 and it is where the rules allow it
to answer. A P2P dial is not: the rules refuse it under automatic control. Debug mode (Setup
step 5, on by default) also sends every session a program runs through it, audio included, to the
Aether project; turn it off there if you would rather not.

If you are running a gateway, find the rule that applies to you before you leave it running.
The software will not know.
