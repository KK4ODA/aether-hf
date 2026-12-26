# The 99 % occupied bandwidth at the radio (Part B)

Part A measured the 99 % occupied bandwidth of everything the submitted build (0.3.0-beta.26)
keys, at the modem's audio output: the widest 2300 Hz state is 2,261.7 Hz against ARSFI's
proposed 2,400 Hz ceiling (`obw-beta26.json`). Part B measures the same sequence after the
transmitter: a radio keyed into a dummy load, a second receiver picking up its signal, that
receiver's audio recorded and measured by `obw_rf.py`.

## What is measured, and the pass line

- **Measure**: the ITU's 99 % occupied bandwidth (Radio Regulations 1.153, 47 CFR 2.202(a)):
  the band outside which 0.5 % of the mean power lies on each side. Welch spectrum, Hann
  window, 8192 points (5.86 Hz).
- **What is sent**: every OFDM rung of the 2300 Hz air (rungs 6 to 25), four frames of random
  payload each, and the tone floor's fastest kind (rung 5), each burst followed by 1 s of
  silence, after a 1 s marker tone at 1000 Hz. 146 s in all.
- **Pass**: every valid OFDM burst at 2,400 Hz or less.
- **A valid burst**: in-band S:N of 30 dB or more over the receiver's own noise, and the
  receiver's noise flat within 1 dB from 100 Hz below the burst's lower edge to 100 Hz above
  its upper one. A flagged burst is reported and not counted. With no valid OFDM burst there
  is no verdict, and the recording is made again with the receiver set wider or the level
  raised.
- The receiver's noise is taken off each burst's spectrum. The transmitter's own noise and
  distortion while keyed stay in: they are part of its emission.

## Tried on synthetic recordings

The sequence passed through a simulated receiver (sixth-order Butterworth band-pass, noise
added, the recording starting 0.37 s late) gives back Part A's figure exactly:

| Receiver passband | Noise | Widest OFDM burst | In-band S:N | Verdict |
|---|---|---|---|---|
| 100-3500 Hz | -65 dBFS | 2,261.7 Hz | 50.9 dB | pass |
| 100-3500 Hz | -45 dBFS | 2,261.7 Hz | 30.9 dB | pass |
| 300-2700 Hz | -65 dBFS | 2,261.7 Hz | 49.3 dB | flagged: filter near an edge |
| 200-2900 Hz | -30 dBFS | 2,261.7 Hz | 14.9 dB | flagged: S:N and filter |

An ordinary 2.4 kHz SSB filter is too narrow for this measurement: the signal runs from about
370 to 2630 Hz of audio, so the receiver needs its widest filter, 3.5 kHz or more.

## What you need

- The transmitter used for the qualification, in DATA-U (or USB) with its audio from the
  computer, at the power you would run (50 W is plenty), into a **dummy load** rated for that
  power at about 70 % duty for 2.5 minutes.
- A **second receiver** on the same dial, USB, with its widest receive filter, AGC off
  (with AGC on, the gain moves between the quiet stretch and the bursts, the noise taken off is
  wrong, and the width reads narrow), the attenuator on, RF gain down. Its antenna can be a short wire near the dummy load.
  Its audio goes to a computer that records at **48 kHz, 16-bit, mono**.
- The two files `obw-rf.wav` and `obw-rf.json` (below), and Audacity or any player and
  recorder.

## Steps

1. Make the sequence from the submitted build's model (once; both files go together):

   ```
   git worktree add C:/Dev/aether-b26 v0.3.0-beta.26
   $env:PYTHONPATH = "C:/Dev/aether-b26/model"
   python -m uv run python bench/arsfi/obw_rf.py make --out obw-rf.wav
   ```

2. Set the drive as in ordinary use: with Aether's **Set drive** on the transmitter, note the
   playback volume that gives the ALC reading you run with. Close Aether, so that nothing else
   keys the radio or uses the sound card.
3. Tune both radios to the same dial inside a data segment (7.101 MHz, for instance).
4. Start recording on the receiver's computer. Wait at least 5 s with the transmitter unkeyed:
   the script takes the receiver's own noise from this stretch.
5. Key the transmitter (MOX, or its data VOX) and play `obw-rf.wav` at the volume from step 2.
   Release the key when the file ends. Stop the recording a few seconds later.
6. Check the recording's peak: it should be between -20 and -6 dBFS with nothing clipped.
   Adjust the receiver's RF gain or attenuator and record again if not.
7. Measure:

   ```
   python -m uv run python bench/arsfi/obw_rf.py measure rec.wav --layout obw-rf.json --out obw-rf-beta26.json
   ```

   It prints each burst's edges, width and in-band S:N, any flags, and the verdict. Commit the
   recording, `obw-rf-beta26.json` and a note of the radios, power, dial, filters and drive.

## Not covered

The receiver's own linearity: a receiver overloaded by the transmitter adds intermodulation
that widens the measured spectrum, which errs toward a fail. If a burst reads wider than
Part A's 2,261.7 Hz, record again with 10 dB more attenuation before reading anything into it.

## The runs of 26 December 2026

Five recordings were measured, all in `obw-rf/` with their results (`run1.json` and so on) and
a note of each run's settings (`obw-rf/README.md`). The validity checks above (30 dB S:N, a flat
receiver within 1 dB) were set on the synthetic recordings before any radio trial. No run met
them: with the receiver hearing only the dummy load's leakage on a wire antenna, over the band's
noise, the in-band S:N stayed between 8 and 23 dB in the four runs the script could measure
(run 2, measured by hand because its recording started late, reached about 30 dB), and the FT-710's data filter cut its noise
below about 450 Hz in every run. So the radio runs give no verdict by this procedure. Where the
S:N was over 20 dB and the channel clear, they read Part A's 2,261.7 Hz exactly: all 20 OFDM
bursts at 9 W, 16 of 20 at 15 W. The submission reports Part A's figure as the measurement and
these runs as a check.
