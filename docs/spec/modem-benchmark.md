# Open modem benchmark: specification

Status: **draft 0.3**, written 2026-12-30. No figure has been measured under it yet. Its rules
are fixed before any run, and a run is judged only by the version of this text it names.

This is a method for measuring how much data an amateur radio data modem delivers over a
simulated path, written so that anyone can repeat it with any modem. It covers HF modems and FM
(VHF/UHF) modems. It is published by the Aether project, which also builds one of the modems it
measures. Sections 1.2 and 7 say how that stake is kept out of the numbers.

Companion documents: `../../bench/ab/ARSFI-COMPARISON.md` (the earlier comparison of Aether and
VARA HF, run under ARSFI's Appendix A, which this method replaces for Aether's own figures),
`../research/aether-fm/00-proposal.md` and ADR-0115 (the FM channel model).

---

## 1. Purpose and principles

### 1.1 What is measured

One number, at each point of a grid of paths and signal levels: **goodput**, the bytes a
receiving program gets, in order and intact, per minute, during a fixed window that starts when
the calling program asks its modem to call. It counts everything a user waits for: the call,
the protocol's acknowledgements and retries, and every change of mode the modem makes by
itself.

### 1.2 Principles

1. **Fixed first.** The method, the seeds, the pass lines of any comparison and what makes a
   trial invalid are written down before the runs. A result changes only when a measurement
   changes, never because the reading of the method changed.
2. **Every modem alike.** Every modem meets the same channel, the same seeds, the same driver
   and the same window. No modem is tuned per point.
3. **Everything published.** Every trial goes into the results file, failures and invalid
   trials included, with the reason. A modem that delivers nothing scores zero.
4. **Anyone can repeat it.** The channel simulator, the driver and the seeds are open. A trial
   run twice with the same seed meets the same noise and the same fading.
5. **Versioned.** Each result row names the version of this method, the modem and its version,
   and the mode. Old rows are never removed.

---

## 2. HF

### 2.1 Channel

The channel is the open-source port of the IONOS SIM firmware in Ion HF (`ion_dsp::ionos`,
Apache-2.0, `github.com/jesseforkum/ion-hf` at commit
`f063c1b64881f3649b461c533176a9c30ed0794e`), run in real time between sound-card interfaces
(virtual audio cables or a lockstep audio server) by `bench/arsfi/ionos-stream`. Each direction
has its own simulator, seeded on its own.

Paths, as the firmware names them:

| Path | What it is |
|---|---|
| WGN | Additive white Gaussian noise only. |
| MPG | Multipath good: two paths 0.5 ms apart, 0.1 Hz Doppler spread. |
| MPM | Multipath moderate: 1 ms, 0.5 Hz. |
| MPP | Multipath poor: 2 ms, 1 Hz. |

The delay and Doppler spreads of MPG, MPM and MPP are those of ITU-R F.1487's mid-latitude good,
moderate and poor conditions. The fading itself is the firmware's own gain generator, updated
every 156.25, 31.25 and 15.625 ms, not a Watterson model with a Gaussian Doppler spectrum, so
its fading statistics may differ from another F.1487 simulator at the same numbers. Figures
from this channel are compared only with figures from this channel.

### 2.2 Signal levels

S:N points: −10, −5, 0, +5, +10, +15, +20, +25 and +30 dB on each path, 36 points a mode.

### 2.3 The S:N reference

S:N is **mean signal power over noise power, both in 3 kHz**, measured as ARSFI's published
Appendix A2 does (300–3300 Hz): the signal with the noise turned off, the noise with the signal
muted. MIL-STD-188-110C states its performance figures the same way ("both signal and noise
powers are measured in a 3-kHz bandwidth"). The fixed 3 kHz applies to every mode, so a 500 Hz
mode is not charged for its narrower bandwidth.

The mean is taken over **everything the sending station transmitted during the trial**:
every keyed second, whatever frames or waveforms the modem chose. A modem that switches between
waveforms (tone frames and OFDM frames, for example) has no single peak-to-average ratio, so
its S:N is measured, not computed from one.

The noise power is set before each trial and held fixed through it. It is set from the sending
modem's mean level in that mode in 300–3300 Hz, the band the S:N is measured in, on a clean
path (no noise, the same path profile) before the campaign, so that the nominal point is met on average. Each trial records the S:N it
actually ran at, by the definition above. The curve of a mode is drawn with each point at the
**median measured S:N** of its trials, so a modem whose mix of waveforms changes with the path
is placed where it really ran.

A point is never rerun or its noise moved to meet the nominal S:N. A modem whose mean power
rises on a weak path (Aether's tone frames are steadier than its OFDM frames, so at one drive
level their mean is higher) runs its low points above their nominal S:N, and its curve shows
them there: in the pilot, Aether's -10 dB MPP point ran at -4.7 dB. The noise of a real band does
not follow a station's power, and the same-radio view (§2.4) charges the higher mean.

### 2.4 Two views of the same runs

Two curves are published for each mode, both from the same trials.

**Receiver view (primary).** Goodput against the measured mean S:N of §2.3. It compares
waveforms and receivers on the energy the receiver was given.

**Same-radio view.** Goodput against the S:N the same trial would have had through a reference
transmitter with two limits:

* a peak limit, its PEP, and
* a continuous-power limit **3 dB under PEP** (half power), as transceivers are commonly rated
  for digital modes held keyed.

Each keyed transmission's power is limited by whichever of the two binds first: its peak
(taken as the 99.9th percentile of instantaneous envelope power over the transmission) at or
under PEP, and its mean at or under the continuous limit. The operator has one drive control,
so the trial's whole transmit audio scales by one gain, set by the transmission that binds
hardest. From the recorded transmit audio:

    g      = min over transmissions k of  min( PEP / peak_k ,  C / mean_k )
    x_same = S:N_measured + 10·log10( PEP / (g · mean_trial) )

where `mean_trial` is the trial's mean transmit power (§2.3) and `C = PEP / 2`. `x_same` is
"PEP over noise in 3 kHz" for a station whose drive is set to use the radio fully without
exceeding either limit. A high-peak waveform is held back by the peak limit, a steady carrier
by the continuous limit, as on a real radio.

Some comparisons use **equal peak power** alone (every modem's peak set to one level). That
gives a steady-envelope waveform its full peak as continuous power, which most transceivers do
not allow for long, so it favours tone modems over OFDM modems. The same-radio view keeps what
is right in it (the peaks cost something) and adds the limit it leaves out.

### 2.5 Peak-to-average report

Envelope power is the power of the RF envelope an SSB transmitter makes from the audio: the
squared magnitude of the audio's analytic signal (the audio and its Hilbert transform), halved,
so that its mean equals the audio's mean square. A steady tone's envelope is flat, so its peak
reads 0 dB over its mean, as its PEP does; its audio samples alone would read 3 dB.

For each mode, the complementary cumulative distribution (CCDF) of instantaneous envelope
power over mean power, over all keyed audio of all trials, and its 99.9 % and 99.99 % points.

### 2.6 Modes and bandwidth

Every mode a modem offers is measured as a separate modem (for example 500, 2300 and 2750 Hz).
Each mode's occupied bandwidth (99 % power, from the recorded transmit audio) is published
beside its curves. Modes are compared within a bandwidth, never across.

---

## 3. FM

### 3.1 Channel

The channel is the published FM channel model (`model/aether_model/fm/`, conventions in
ADR-0115 §2.2): 48 kHz audio, the transmitting radio's audio path, pre-emphasis, limiter and
deviation, the RF path, the receiving radio's discriminator, de-emphasis, squelch and audio
path.

### 3.2 Signal axis

The axis is **carrier-to-noise ratio (CNR) at the receiver's RF input, in a fixed 16 kHz**,
the FM counterpart of §2.3's S:N in 3 kHz: a property of the path, the same for every modem,
whatever audio the modem feeds the radio. Each modem sets its own audio level into the modelled
radio by its own documented procedure; the level it chose is recorded.

### 3.3 To be fixed before the first FM run

This draft does not yet fix: the FM paths (static, and one or more mobile fading profiles), the
CNR grid, the modelled radio profiles, and whether a peak view applies (an FM transmitter's
power does not follow its audio, so §2.4 has no direct counterpart). They are settled and
written here, as a new version of this text, before any FM figure is measured.

---

## 4. The trial

### 4.1 Driver

An open driver (in this repository, `bench/open/`) runs both stations' programs. It talks to
each modem through that modem's own published host interface: the VARA TNC command set for
modems that speak it, ARDOP's host interface, Aether's control API, or KISS. No mail program is
in the loop, so a client's limits are not counted against the modem.

### 4.2 Sequence

1. Both modems start in the mode under test, idle, listening.
2. The channel starts with the trial's seeds (§4.4).
3. At time 0 the driver asks the calling modem to call. The connect time (time 0 to the
   modem's report that the link is up) is recorded.
4. The sending program writes pseudo-random bytes from a stream fixed by the seed, more than
   any modem can send in the window, keeping the modem's buffer full as its interface allows.
5. At 600 s the window closes. **Goodput = bytes received in order and matching the stream,
   × 60 / 600**, in bytes per minute.
6. The driver disconnects and the next trial waits until both modems report idle.

A call that never connects is a trial with zero goodput. The disconnect is not timed.

### 4.3 Direction

Data flows one way. The sender alternates by seed: on odd seeds station A calls and sends, on
even seeds station B, so that any difference between the two stations' set-ups falls on every
modem alike.

### 4.4 Seeds

Five seeds a point. Seed `k` at a point gives the forward channel seed `1000·k + 1` and the
return channel seed `1000·k + 2`; the same seeds are used at every point and for every modem.
The data stream is the output of SplitMix64 seeded with `k`.

### 4.5 Validity

A trial is invalid only for a fault outside the modem: the driver or channel stopping, an audio
device lost, samples dropped by the bench's audio path (counted by the channel), or a host
running out of CPU. An invalid trial is recorded with its reason and run again with the same
seed. A modem's own failure (it stops answering, it crashes, it keys forever) is a valid trial
and scores what it delivered.

### 4.6 Modem configuration

Each modem runs its published defaults, except the mode under test and the settings needed to
connect two stations on the bench (callsigns, ports, sound devices). Every setting changed is
published with the results. Transmit audio is set so that the modem's 99.99 % peak sits 6 dB
under the sound card's full scale, with no clipping.

### 4.7 Two routes

**Audio bench (real time).** Each station's modem plays into and records from sound devices
(virtual audio cables), and the channel runs between them in real time. Every published table
that compares modems comes from this route, for every modem in it.

**Lockstep harness.** A modem whose program can take its audio from a channel server directly
(Aether's `aetherd --channel`) may run two stations in lockstep with the same channel and seeds,
faster than real time and several at once. It has no sound-card latency or jitter, so its
figures can differ from the audio bench's. It is used only to compare two builds of one modem
(§5.1), both builds on this route, and its rows are marked `lockstep`. They never appear in a
table beside another modem's.

### 4.8 Pilot

Before a campaign's counted trials, a pilot runs one seed at four points (WGN +30, MPG +10,
MPP 0 and MPP −10) for each mode, to check the driver, the channel, the S:N measurement and the
results file. Pilot trials are recorded and marked as such, and are not counted.

---

## 5. Results

Each campaign writes one CSV row per trial, with at least: method version, modem, modem
version, mode, path, nominal point, seed, sender, valid, invalid reason, connect time, bytes,
goodput, measured S:N (or CNR), `x_same`, transmissions, and the bench's dropped-sample count.

Published per mode and path: the median goodput of each point's five trials (a failed trial
counting as zero), every trial's value, both views' curves, the peak-to-average report and the
occupied bandwidth.

### 5.1 Comparing two builds of one modem

Two builds are compared point by point, paired by seed: the ratio of their medians at each
point, and the five per-seed ratios. A gain claimed for a build names the points it holds at.

### 5.2 Republishing

A modem is measured again at each new version: Aether at each stable release, other modems when
a new version ships. New rows are added; old rows stay. A change to this method that would move
any number is a new major version, and figures under different major versions are not mixed in
one table.

---

## 6. Cost

At 600 s a trial plus set-up, one mode is about 30 hours (36 points × 5 seeds). A modem with
three modes is about 90 hours. Points may be run in any order and on several benches at once,
provided each bench meets §4.5.

---

## 7. Keeping the author's stake out

The Aether project builds one of the modems measured here. The channel simulator was written
outside the project. The rules above apply to every modem without exception, are fixed before
the runs, and the results files carry every trial. Anyone who doubts a figure can rerun its
seeds with the published driver and simulator and should get the same channel, trial for
trial.

---

## Change log

| Version | Date | Change |
|---|---|---|
| 0.1 | 2026-12-30 | First draft. |
| 0.2 | 2026-12-30 | Two routes (§4.7) and the pilot (§4.8). |
| 0.3 | 2026-12-30 | Peaks are of the envelope (§2.4, §2.5); the driver is `bench/open/`; a point is placed where it ran, never rerun to meet its nominal S:N; its noise is set from the clean-path mean in 300–3300 Hz (§2.3). |
