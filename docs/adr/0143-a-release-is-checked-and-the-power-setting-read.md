# ADR-0143: A release is checked, and the radio's power setting read

**Status:** accepted, 2026-11-29 (the author: "it would be good to build the fix", and the power
warning against Setup's **Power**). The daemon: **no wire change, no configuration key, no
schema bump.** Tested against stand-ins; owed on the TS-480HX and the FTDX10.

## 1. Context

On 2026-11-28 KK4ODA-2, the mobile, keyed its TS-480HX by Kenwood CAT (`TX1;` to key, `RX;` to
release) on a Digirig's COM9 at 38 400 Bd, for its first full sessions keyed that way. The radio
was at 200 W into a mobile antenna, with 65 W in Setup step 1. Of 51 releases that day, 8 were
followed within a second by the receive audio 21 to 53 dB down, staying down until a later key
and release or a restart: the radio had stayed in transmit. Six followed the longest
transmissions (both 10 s tuner tones, three of the five data bursts over 20 s), two were call
tries and one a closing identifier. CAT went on working through it: the S-meter was read 107
times in one stuck stretch, every read answered. The release is the one command sent while the
radio transmits, and a Kenwood or a Yaesu answers nothing to it, so a release lost to RF in the
CAT cable went unnoticed. Aether's log said *released* each time: it reports the station's own
state, not the radio's. A restart brought the radio back because opening the port sends a
release.

Then ADR-0141's hold made it look like a lock-up: a call whose next try waited while the radio
said it was transmitting stopped after one or two tries and sat silent for 57 s and 36 s until
the operator aborted it.

The radio can say whether it is transmitting (ADR-0141), and a Kenwood or a Yaesu can say its
power setting.

## 2. Decision

### 2.1 Every release is checked

On the keying thread (`ThreadedPtt`), a release that went out to a backend that can ask the radio
(`reads_transmit`: CAT in every dialect, rigctld, FLRig) is followed by a `ReleaseCheck`:

- 50 ms after it (`RELEASE_SETTLE`: a radio just out of transmit can miss a question asked at
  once, as an FTDX10 did 5 ms after its release, ADR-0129 §13), the radio is asked;
- while it says it is transmitting, or gives no answer, the release is sent again and asked about
  a settle later, `RELEASE_TRIES` (3) releases in all;
- past those, a radio that has said it is transmitting is *stuck*: the release goes again every
  `RELEASE_AGAIN` (2 s) until the radio says it receives, and the thread reads it for nothing
  else meanwhile. A radio that gave no answer to any question is left as before the check;
- a radio that has not yet answered the question in this run gets one question a release, so one
  that never answers costs nothing more; any answer gives it every try.

The run loop never waits for the check: its release returns once the command is sent, as before,
and the check runs between the run loop's requests. A key asked for meanwhile waits at most
behind one question on the wire, as it does behind a background reading (ADR-0141), and ends the
check. A release whose command could not be sent at all (the port failing) is tried again every
2 s too, until one goes.

What the thread found goes to the log under `release`: a release the radio took only when sent
again (*the radio was still transmitting after the release (RX;), and left transmit when it was
sent again (2 sent)*), a radio stuck (*… still says it is transmitting after 3 releases (RX;): the
release goes again every 2 s until it receives*), and its release at last. While it is stuck,
`status.radio_stuck` says so, and the panel's Fault banner says it first, with no **×**.

### 2.2 The power setting is read

`Ptt::power_w` asks a Kenwood or a Yaesu for `PC;`: `PC` and the watts in three digits (Kenwood's
PC control command references, 005 to 200 on a TS-480HX; the FTDX10 CAT manual, 005 to 100). Any
other form is no reading, never a wrong one. An Icom's `14 0A` is a share of its own maximum, and
rigctld's `RFPOWER` a fraction: neither is asked. The station asks in the background every 5 s
while idle (`POWER_EVERY_S`). A setting above `[operator] power_w` (Setup step 1's **Power**, the
power the station is meant to run) by more than half a watt is said in the log under `power`, once
for each pair of readings, and when it comes back within; `status.power` carries `radio_w`,
`setup_w` and `over`, and the panel shows the **Power** banner across every tab, its **×** hiding
it until either changes. With no **Power** in Setup nothing is compared.

## 3. Alternatives considered

- **Checking in `CatPtt::unkey`.** It blocks the run loop for the settle and the question on
  every release, and covers CAT alone; on the thread it costs the run loop nothing and covers
  every backend that can ask.
- **Acting on the background reading.** A radio that says it transmits while the station is idle
  may be its operator on the microphone (ADR-0141), which a release would cut. Only a release of
  the station's own is sent again.
- **A limit of its own** ("warn above N W"). The author chose Setup's **Power**: no new setting,
  and each profile keeps its own.
- **Refusing to transmit above it.** A warning was asked for; the operator decides.

## 4. Consequences

- Each release costs the keying thread one question 50 ms later: 10 to 20 ms at 38 400 Bd for a
  Yaesu or a Kenwood, about 50 ms for an Icom at 9 600 Bd. A radio that missed it gets a second
  release, which does nothing to a radio already receiving.
- The power is one more question every 5 s while idle.
- Tests: the `release_tests` in `ptt.rs` (the check's every outcome, the keying thread against a
  stand-in that ignores releases, the power answers) and
  `a_power_setting_above_setups_is_said_once_and_shown` (station); `panel_check.mjs`'s *power
  above Setup's* and *radio stuck in transmit*.
- Owed: the TS-480HX (Kenwood) and the FTDX10 (Yaesu) on the air, at a power that put RF into the
  CAT cable before.
