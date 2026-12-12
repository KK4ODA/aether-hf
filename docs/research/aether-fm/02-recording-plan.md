# Recordings of FM radios (step 10.2b)

These recordings decide whether the FM channel model (ADR-0115) can be trusted. Every number in the
FM proposal comes from a model of the radio. A real radio may lose more to its limiter, its
microphone compressor, its filters or its sound card than the model says (the proposal's risks
R1–R4 and R14). So real radios are recorded first, and the waveform is chosen afterwards.

There are two ways to record, and the author chose the first (2026-12-10):
- **Over the air**, between home and the Stone Mountain station, each radio on its own antenna,
  with **Aether FM Bench** (`app/fm-bench/`) at both ends. *Over the air: home and Stone
  Mountain* below is the procedure.
- **On the bench**, one radio transmitting into a dummy load and a second hearing it through an
  attenuator, with `tools/fm_bench.py play`. *The setup* and the sections after it are that
  procedure, kept for a radio that cannot go on the path.

Both produce the same recordings, and `tools/fm_bench.py analyse` reads them the same way.

## What a recording measures

`tools/fm_bench.py` plays a test sequence into one radio and records the other. It then
reports:

| Reading | What it shows | Risk it settles |
|---|---|---|
| SNDR against drive, 24 steps 1.5 dB apart | How good the audio gets, and at what drive, before the limiter bends it over | R1, R2 |
| The band's response, 150–3 500 Hz (voice) or 40–6 500 Hz (flat) | The radio's filters, its emphasis and any tone-squelch high-pass | R3 |
| The floor | The radio's own hum and noise, with a carrier and no audio | R1 |
| Key to audio, release to noise, release to silence | Transmitter attack, squelch opening, squelch closing | R4 |
| Clock offset | The two sound cards' clocks against each other | R14 |

The sequence is 117 s long, in eight transmissions:
1. The first transmission holds a carrier with no audio (the floor), then a wideband probe (the
   band).
2. The next six step a 16-QAM signal through the levels. It has the data's own spectrum and peaks,
   because a tone would mislead the limiter.
3. The last is a marker alone.

Every transmission opens with a marker, so the recording can be lined up and the clocks compared.
The analysis follows the sequence through the recording a quarter second at a time. Where the
timing jumps (a sound card ran dry or dropped audio for an instant), it lists the jump and
measures each step between jumps; a step a jump leaves under 1.5 s of is not measured.

## Over the air: home and Stone Mountain

The path is about 7 miles (11 km), home to the Stone Mountain station, on 145.530 MHz simplex.
Nothing is wired between the radios: each stays on its own antenna.

- **The mountain:** a Yaesu FTM-6000 with a Digirig on a fanless PC, driven over Remote Desktop.
  Its RMS gateway is taken down for the tests, at an hour it is not busy.
- **Home:** the TM-D710 on its Digirig, the same kind of connection as the mountain's. The
  IC-9700 can be measured the same way in a later session.

### The app

Aether FM Bench (`app/fm-bench/README.md`) plays the sequence, keys the radio through the
Digirig, records, and sends the files to the project. It updates itself: a change to a test is
a new version, offered at the app's next start at both stations. Install it at both from the
newest `fm-bench-v…` release on the project's releases page.

At each station, set once:
- **Callsign**, **Place**, **Radio**, and **Audio port** (the jack and its 1200 or 9600 setting);
- **Audio to radio** and **Audio from radio**: the Digirig's sound card;
- **Keying**: RTS and the Digirig's COM port.

Close every other program that uses the Digirig first (the gateway's), or the app cannot open it.

### Identification and the rules

Each run starts and ends with the station's callsign in Morse (MCW, 20 wpm, a 1200 Hz tone), and
the key and tone tests carry it too. MCW that identifies a station counts as phone
(§97.3(c)(5)). A run is under 2.5 minutes, inside the 10-minute rule. The sequence carries no
information: it is a test emission, which §97.305(c) allows on 144.1–148.0 MHz (ADR-0122). The
mountain station identifies with the callsign it is licensed under, set in its own copy of the
app. You are its control operator over Remote Desktop for the session.

### The two audio paths

The FTM-6000's data jack is a 10-pin mini-DIN with a menu setting for 1200 or 9600. Its receive
audio for 1200 and for 9600 comes out on different pins (pin 5 and pin 4 in a third-party
pinout; check the radio's manual). The 1200 pin carries the voice path's audio (the **Voice**
sequence); the 9600 pin carries the discriminator's flat audio (the **Flat** sequence). Find out
which pin the Digirig's cable uses, and write it in **Audio port**. The TM-D710's data jack has
the same choice.

### The levels

The path is strong. Free-space loss at 145.5 MHz over 11 km is 97 dB. At 5 W, with antennas of
no gain, the receiver would see about −63 dBm. The FM threshold is near −116 dBm (a 10 dB
carrier-to-noise ratio in 16 kHz, with a 6 dB noise figure). A real path loses 10–20 dB more
than free space, so the signal is still 30–40 dB above the threshold.

The weak end comes from attenuation in **the home station's antenna line**. It weakens both
directions equally: what home sends and what home hears.

```
  TM-D710 ──► 40 dB power attenuator ──► pads (0 to 70 dB) ──► antenna
            (its input faces the radio)
```

- The 40 dB power attenuator always comes first, its input facing the radio. It is the only part
  rated for the transmitter's power. A pad never goes between the radio and the antenna without
  it.
- Home transmits at its lowest power. The 40 dB attenuator then dissipates almost all of it.
- The settings are no attenuation (the antenna straight on the radio), 40, 50, 60, 70, 80, 90 and
  100 dB. Stop adding pads when Listen at home no longer hears the mountain's ID: the squelch
  stays closed.

**The leak check.** At the deepest setting, take the antenna off the end of the chain and run
Send at the mountain. If Listen at home still hears the sequence, the radio picks the signal up
around the attenuators, through its case or its leads. Write down the deepest setting that still
changed the signal; the settings past it measure the leak.

### A session

1. **Key test** at each station while the other operator listens on an ordinary radio: the
   carrier comes up for two seconds, then the Morse ID.
2. **Tone test** from each station, with **Listen** running at the other for a minute. The
   finished Listen line gives the peak level. If it says *clipping*, turn the receiving radio's
   data-jack audio or the sound card's recording level down.
3. **At each attenuation setting:**
   1. Start **Listen** at home (4 minutes), then **Send sequence** at the mountain.
   2. Start **Listen** at the mountain, then **Send sequence** at home.
   3. Write the setting in **Notes** at both stations before the next run ("40 dB").
4. **Repeat the first setting at the end.** The two runs show whether the path held still during
   the session.
5. **The level test** (ADR-0117), with no attenuation and again at the deepest setting that still
   leaves the signal well above the hiss:
   1. **Answer level tests** at the mountain.
   2. **Start level test** at home with **Start error** 0, then +10 dB, then −10 dB. Each run is
      two ladders and ten probes, about four minutes. Note the level each run ends at: from
      the three starts they should end within a decibel or two of each other.
   3. Swap: **Answer** at home, **Start** at the mountain, the same three starts.
   4. **Stop** the answering station: it sends its closing Morse ID.
6. **Send to the project** at both stations. The upload carries the recordings, the run notes,
   the log and the settings.

A setting takes about six minutes, so a full session of eight settings takes about an hour. Both
sequences (**Voice** and **Flat**) double that, if the jack's wiring offers both.

## The setup

One radio transmits into a box that soaks up nearly all its power, so nothing goes on the air. A
tiny, measured share of the signal goes on, through a second box that takes off as much more as
you choose, into the other radio's antenna jack. One computer plays the test sequence into the
first radio and records what the second one hears.

### The picture

```
mini PC ──DigiRig──► TM-D710 (sends, Low: about 5 W)
                        │
                  PL-259 patch cable
                        │
                 ┌──────┴──────┐
                 │ 40 dB power │  the dummy load and the first 40 dB, in one box
                 │ attenuator  │
                 └──────┬──────┘
                        │  about −3 dBm
                 ┌──────┴──────┐
                 │    Step     │  you choose how much more comes off: 0–120 dB
                 │ attenuator  │
                 └──────┬──────┘
                        │
               IC-9700, 2 m antenna jack (receives only)
                        │
mini PC ◄──USB─── IC-9700
```

For the other direction, swap the two radios' places in the chain. The sending radio is always the
one on the power attenuator.

### Why two boxes

- 5 W is +37 dBm. The receiver should get −60 dBm for a strong signal and about −115 dBm for a
  weak one. So 97–152 dB has to come off.
- **The power attenuator** is a 50 Ω load, a dummy load, that lets out one ten-thousandth of the
  power at its other end (40 dB). It turns the rest into heat. It does the job of a dummy load
  with a sampling port, in one box.
- **The step attenuator** takes off 0–120 dB more, in switched steps. It can take only half a
  watt, which is why it sits after the power attenuator, never on a radio directly.

**Never connect a transmitter straight to the receiver**, or to the step attenuator. Even 5 W
through 40 dB alone is +7 dBm at the receiver, enough to overload it.

### The levels

With 40 dB in the power attenuator (the cables' loss at 2 m is small enough to ignore):

| Level | At the receiver | Step attenuator, TM-D710 sending at 5 W | Step attenuator, IC-9700 sending at 0.5 W |
|---|---|---|---|
| Strong (full quieting) | about −63 dBm | 60 dB | 50 dB |
| Medium | about −103 dBm | 100 dB | 90 dB |
| Weak | about −113 dBm | 110 dB | 100 dB |

For the weak run, go by ear as well: the step where the receiver's audio first gets a hiss.

### What to buy

1. **A 40 dB coaxial power attenuator, rated 100 W continuous or more, DC to at least 1 GHz,
   N connectors.** The 100 W rating is insurance: if a radio is keyed at full power by mistake
   (50 W on the TM-D710, 100 W on the IC-9700's 2 m), it survives. Its output is then still under
   the step attenuator's half watt. 1 GHz covers 2 m and 70 cm. Generic ones are sold widely;
   used Bird, Narda, Weinschel or JFW units are as good.
2. **A step attenuator, 0–110 dB or more, 50 Ω, good to at least 500 MHz.** The best fit is a
   used HP (later Agilent) 8496A: 0–110 dB in 10 dB steps, DC to 4 GHz, with N connectors, so it
   joins the all-N chain below with no BNC adapters. Like every lab step attenuator it takes only
   low power, so it always goes after the 40 dB attenuator. Buy one listed as tested. The other
   classic is the HP 355D, also common used:
   - 0–120 dB in 10 dB steps;
   - DC to 1 GHz;
   - half a watt at most;
   - BNC connectors.

   Its sibling, the 355C (0–12 dB in 1 dB steps), is a nice extra for fine steps, not needed.
3. **Or, cheaper than a step attenuator: fixed attenuator pads**, N male to N female, rated 10 W.
   They chain straight into each other and into the 40 dB attenuator, with no adapters. Three
   30 dB and two 10 dB pads cover every level, after the power attenuator:

   | Level | TM-D710 sending at 5 W | IC-9700 sending at 0.5 W |
   |---|---|---|
   | Strong, about −63 dBm | 30 + 30 | 30 + 10 + 10 |
   | Medium, about −103 dBm | 30 + 30 + 30 + 10 | 30 + 30 + 30 |
   | Weak, about −113 dBm | 30 + 30 + 30 + 10 + 10 | 30 + 30 + 30 + 10 |

   You swap pads instead of turning a knob. **Check them against each other when they arrive**
   (one buyer of a "30 dB" pad found it was 10 dB). At a medium level, swap each 30 dB pad into
   the same place in turn. The receiving radio's S-meter should read the same with each. A pad
   that reads stronger is short.
4. **Adapters.** From your PL-259 patch cable into the power attenuator (UHF to N), from the power
   attenuator to the step attenuator (N to BNC, and a short BNC jumper), and from the step
   attenuator to the receiving radio's jack (BNC to UHF). Check the genders against what you buy.
   For 70 cm later, the IC-9700's 70 cm jack is N, so an N jumper goes straight to it.
5. **Optional:** an inline wattmeter, to check each radio's lowest power once.

### The all-N kit (the parts that are easy to buy new)

New step attenuators sold to hobbyists are push-button units that stop at 90 dB. That is not
enough after 40 dB alone, so a fixed 30 dB pad goes between them. Everything is N, so only three
adapters are needed:

```
sending radio ─ PL-259 patch cable ─ [N female to SO-239 adapter]
  ─ 40 dB, 100 W (N male in, N female out)
  ─ 30 dB, 10 W  (N male in, N female out)
  ─ [N male to N male barrel]
  ─ 0–90 dB push-button step attenuator (N female both sides)
  ─ [N male to SO-239 adapter] ─ PL-259 patch cable ─ receiving radio
```

The fixed attenuators' male end is their input: it faces the sending radio. Many are made to take
their power that way round only.

| Level | At the receiver | Step setting, TM-D710 sending at 5 W | Step setting, IC-9700 sending at 0.5 W |
|---|---|---|---|
| Strong | about −63 dBm | 30 dB | 20 dB |
| Medium | about −103 dBm | 70 dB | 60 dB |
| Weak | about −113 dBm | 80 dB | 70 dB |

A push-button unit loses up to about 3 dB even at 0, and each button is accurate to a decibel or
so. That is fine: the analysis needs the levels roughly, and the weak one is set by ear.

**Check the fixed pad when it arrives** (one buyer of a "30 dB" pad found it was 10 dB). Set the
chain to a medium level and note the receiving radio's S-meter. Take the 30 dB pad out (the
barrel joins the chain without it), add 30 dB on the step attenuator, and key again. The S-meter
should read the same. Start every session with the step attenuator at its maximum, and work down.

### Your station: the TM-D710 and the IC-9700 on the mini PC

A good setup as it is:
- one computer plays and records, so the two sound cards' clocks are compared exactly;
- both radios can send, so each transmitter and each receiver is measured;
- one of them, the TM-D710, has a 9600 data port.

- **TM-D710:** power **Low** (about 5 W), the DigiRig on its data port. It is keyed by the DigiRig's
  serial line, RTS (`--key rts:COMx`, the DigiRig's COM port). Write down its DATA SPEED (1200 or
  9600), and which receive line the DigiRig cable uses: the 1200 audio or the 9600 line. That
  decides whether a recording is the voice path or the flat port.
- **IC-9700:** RF power at its lowest (0.5 W on 2 m), in FM data mode (FM-D) with the USB audio as
  the modulation source. Set its USB SEND to RTS on one of its USB serial ports, so the tool keys
  it with `--key rts:COMy`. Use its 2 m antenna jack.
- **Start on 2 m.** Both radios have SO-239 jacks there. 70 cm comes later.
- **For the weak runs, let the IC-9700 send** if caution 2 below shows leakage. At 0.5 W it leaks
  10 dB less than the TM-D710 at 5 W.
- **A free look at the signal's width:** while the TM-D710 sends, the IC-9700's spectrum scope
  shows how wide its signal is.
- **Close every other program that uses these sound cards or COM ports** during the runs: Aether
  HF, RadioPost, WSJT-X, rig control. They can hold a device or key a radio.

### Three cautions

1. **The receiving radio must never transmit into the chain.** Its power would go backwards into
   the step attenuator (half a watt at most) and burn it.
   - `fm_bench.py` opens only the sending radio's COM port, so the other radio's keying line
     stays unused.
   - Keep the receiving radio's VOX off, and its power at the minimum as a backstop.
   - To change direction, swap the radios in the chain; never just key the other one.
2. **Leakage.** At the weak level, the receiving radio may hear the sending one straight through the
   air, around the cables.
   - Before the weak runs, set the step attenuator to its maximum, and key the sending radio for a
     few seconds with its microphone, saying nothing.
   - If the receiver still shows a signal, it is leaking. Move the radios a couple of metres
     apart, use well-shielded jumpers, and tighten every connector.
3. **Heat.** The sequence keeps the radio keyed for most of two minutes. At Low that barely warms
   a 100 W attenuator, but don't run it at full power.

### If you don't want to buy the step attenuator yet

The sending radio goes into the power attenuator (or a plain dummy load) at its lowest power. The
receiving radio uses a short rubber duck across the room. The leakage alone gives a signal, and you
vary it by distance. You lose exact levels, but it is enough for a first try of the tool.

Use a simplex frequency nobody is using. These runs radiate almost nothing. If anything could be
heard, say your callsign before you start.

## Once, before the first recording

1. **Install the audio extra** (from the repository folder):
   ```bash
   python -m uv sync --extra audio
   ```
2. **List the sound cards** and note the names of the two interfaces:
   ```bash
   python -m uv run python tools/fm_bench.py devices
   ```
3. **Make the sequences.** This writes `voice.wav`, `voice.json`, `flat.wav` and `flat.json`:
   ```bash
   python -m uv run python tools/fm_bench.py make --port voice --out C:\Dev\AetherBench\fm\seq
   ```
   ```bash
   python -m uv run python tools/fm_bench.py make --port flat --out C:\Dev\AetherBench\fm\seq
   ```
4. **Windows sound settings.** For both interfaces, turn off *Audio enhancements* and any
   *Communications* ducking. Write down the playback and recording volumes, and don't change them
   during a radio's recordings.

## For each radio pair

Write down, in a `notes.txt` beside the recordings:
- both radio models;
- the port: the microphone/data jack at 1200, or the 9600 data port;
- the radio menu items that touch the audio: data speed, mic gain, wide or narrow, the tone
  squelch;
- the transmitter's power;
- how the signal reaches the receiver: attenuator setting, or wire distance and the S-meter
  reading;
- the frequency;
- the interfaces.

1. **Set both radios** to the same simplex frequency, wide (25 kHz) if the radio allows it, no
   tone squelch. Set the receiver's squelch where you would use it, and its volume to about half.
2. **Play and record.** Use the sound card names `devices` printed, and the sending radio's COM
   port. The TM-D710 sending, keyed by the DigiRig's RTS, the IC-9700 receiving (the DigiRig is
   usually "USB PnP Sound Device", the IC-9700 "USB Audio CODEC"; COM7 stands for the DigiRig's
   port):
   ```bash
   python -m uv run --with pyserial python tools/fm_bench.py play C:\Dev\AetherBench\fm\seq\voice.json --out C:\Dev\AetherBench\fm\tmd710-to-ic9700\voice-strong.wav --play "USB PnP Sound Device" --record "USB Audio CODEC" --key rts:COM7
   ```
   The other way round, the IC-9700 sending, keyed by RTS on the USB serial port its USB SEND
   names (COM8 here):
   ```bash
   python -m uv run --with pyserial python tools/fm_bench.py play C:\Dev\AetherBench\fm\seq\voice.json --out C:\Dev\AetherBench\fm\ic9700-to-tmd710\voice-strong.wav --play "USB Audio CODEC" --record "USB PnP Sound Device" --key rts:COM8
   ```
   A radio with a VOX interface (a SignaLink) needs no `--key`: the interface keys on the audio.
   A run takes two minutes and writes the recording and a `.keys.json` beside it.
3. **Check the curve straight away:**
   ```bash
   python -m uv run python tools/fm_bench.py analyse C:\Dev\AetherBench\fm\seq\voice.json C:\Dev\AetherBench\fm\tmd710-to-ic9700\voice-strong.wav --out C:\Dev\AetherBench\fm\tmd710-to-ic9700\voice-strong.json
   ```
   The peak must fall inside the steps:
   - If it says *still rising at the top step*, raise the playback volume about 10 dB and repeat.
   - If it says *falling from the first step*, lower it 10 dB and repeat.
   - Write down the volume that worked.
4. **Three signal levels.** Repeat step 2 at a strong signal (about −60 dBm, or the wire close), a
   medium one (about −100 dBm), and a weak one near where the receiver starts to hiss (about
   −115 dBm). Name the files `-strong`, `-medium` and `-weak`.
5. **Once with the squelch open.** Turn the receiver's squelch fully open and repeat the strong
   run, named `-open`. Opening the squelch separates the transmitter's attack from the squelch's
   delay.
6. **The other way round.** Swap the radios and repeat 2–5. Each radio's transmitter and receiver
   are both measured.
7. **The flat port**, if a radio has a 9600 port. Set its data speed to 9600, use `flat.json`, and
   repeat 2–5. The receiving radio's data-port output is usually not squelched; that is fine.

## What to send

- The recordings (`.wav`, about 11 MB each) and their `.keys.json`: in a shared Google Drive
  folder, as the field uploads were.
- The `notes.txt` and the `.json` analyses: in the same folder.

I fit the model to each radio and keep the fit as that radio's profile under
`model/aether_model/fm/radios/`. Gate 2 passes when the model reproduces every recording within
ADR-0115 §3's limits:
- SNDR against drive within 2 dB from 15 dB under the peak to 6 dB over it, at each level;
- the peak's drive within 2 dB;
- the band within 2 dB wherever it is within 20 dB of its peak;
- the floor within 2 dB.

A radio the model cannot fit is a finding: a stage is missing, and it gets added.

## The first session on the air (2026-12-10)

Home (TM-D710 on L, a J-pole 21 ft up, Digirig on COM15, RTS keying) and Stone Mountain
(FTM-6000 at 50 W, Digirig on COM10) on 145.530 MHz, about 7 miles. Windows levels: the D710's
output 30 %, the FTM-6000's input 30 %. The uploads are the session's `fmbench-*` zips of
2026-12-11 01:00-02:35Z.

**The sequence, mountain to home**, by the attenuation in the home antenna line (the 40 dB power
attenuator, a 10 dB pad, or a 30 dB pad), the D710's squelch open from 40 dB down:

| Attenuation | Peak SNDR | At drive |
|---|---|---|
| 0 dB | 12.8, then 12.5 dB | −15.8, −17.5 dBFS |
| 30 dB | 11.7 dB | −19.0 dBFS |
| 40 dB | 9.8 dB | −13.5 dBFS |
| 50 dB | not heard | |

The curve barely moves from 0 to 30 dB and falls off between 40 and 50: FM's threshold on this
path lies there. At 40 dB the carrier still quieted the D710 by 13.7 dB, against 28 dB with no
attenuation.

**Home to mountain** peaked at 12.0 dB at −31 dBFS drive with no attenuation. At 40 dB the
FTM-6000's squelch stayed shut and its data jack gave nothing; it cannot be opened from home, so
the weak end was measured mountain to home only.

**What limits the strong end** is the audio, not the radio link. The D710's limiter acts from
about −30 dBFS drive: from there to −10.5 dBFS the level heard at the mountain rose 5 dB and the
SNDR fell from 12 to 8 dB. The FTM-6000's receive audio has a floor at −40 dBFS in the band, the
same with and without a carrier, which rose with the input gain (−40.2 dBFS at 30 %, −34.5 at
60 %), so it enters before the sound card: hum and hiss from the radio, the Digirig or a ground
loop. Low-frequency thumps hit full scale at the mountain a few times a minute with nothing keyed.

**The level test** (ADR-0117 Stage 1 and 2, two ladders and ten probes, 250 ms steps):

| Caller | Start | Ended at |
|---|---|---|
| Home | −25 dBFS | −30.2 dBFS |
| Home | −15 dBFS | −30.5 dBFS |
| Home | −35 dBFS | −30.4 dBFS |
| Mountain | −25 dBFS | −17.5 dBFS |
| Mountain | −15 dBFS | −18.0 dBFS |
| Mountain | −35 dBFS | −20.2 dBFS |

Five of the six ended within 0.8 dB of each other and of the sequence's peak. The sixth stopped
2.5 dB short: the top step of its second ladder read −3.1 dB against 9.5 dB for the step before,
the ladder was called peaked, and the probes, at half a decibel a round, could not climb back
(Aether FM Bench 0.2.2 leaves such a step out). Every run lost its first report: each station's
first transmission ended with its Morse ID, and the answer keyed over it (0.2.2 sends the ID
first). Six other reports of 72 were lost and sent again.

## The second session on the air (2026-12-11)

The same stations, levels and frequency as the first session, with Aether FM Bench 0.2.2 at both
ends. The mountain PC also ran EchoLink and YAAC on another radio and other sound devices, which
were off the night before. The uploads are the session's `fmbench-*` zips of 2026-12-11
20:40-23:48Z. Times below are UTC (Eastern is five hours behind).

**The 40 dB reference, mountain to home**, opened and closed the session:

| Time | Peak SNDR | At drive | Floor under the peak |
|---|---|---|---|
| 20:40Z, sunny afternoon | 11.6 dB | −16.6 dBFS | −12.9 dB |
| 23:46Z, evening | 9.7 dB | −16.9 dBFS | −12.5 dB |
| 2026-12-11 01:00Z (first session) | 9.8 dB | −13.5 dBFS | |

The two runs of the day differ by 1.9 dB, so they fail ADR-0115's 1 dB repeat. The evening run
matches the first session's evening run within 0.1 dB. Both of the day's runs had the same floor,
the same received level at the peak, the same clock (−53 and −54 ppm) and the same keying times,
so the difference is in the distortion at the top of the curve. Its cause is not known: the time
of day, the mountain's audio or another station on the path would each do it. A model fitted to
one run is off by up to 2 dB at the other, and Gate 2 has to say which run it fits.

**Home to mountain** was heard only with no attenuation. At 20 dB the mountain heard the opening
Morse ID once and then nothing, and nothing at all on a second run; at 10 dB, nothing. The author
heard the D710 transmit on a handheld each time. With no attenuation the sequence peaked at
12.6 dB at −32.2 dBFS drive (12.0 dB at −31 the night before), with two steps lost to dropouts
(at −30 and about −13 dBFS drive) and the first key to audio at 0.30 s, the others about 0.05 s.
So the FTM-6000's fixed squelch leaves under 10 dB of margin home to mountain, against more than
40 dB mountain to home. A level test needs both stations to hear each other, so every level test
ran with no attenuation.

**The level test** with no attenuation (start −25 dBFS, the starting error as shown):

| Caller | Error | Ended at | The night before |
|---|---|---|---|
| Mountain | 0 dB | −20.0 dBFS | −17.5 dBFS |
| Mountain | +10 dB | −18.4 dBFS | −18.0 dBFS |
| Mountain | −10 dB | −17.6 dBFS | −20.2 dBFS |
| Home | 0 dB | −30.0 dBFS | −30.2 dBFS |
| Home | +10 dB | −30.5 dBFS | −30.5 dBFS |
| Home | −10 dB | −30.2 dBFS | −30.4 dBFS |

A separate run from the mountain (start −35, error −10) at the start of the session ended at
−17.4 dBFS with every report answered at its first try: the first session's miss, redone, ended
where the others did, and the Morse ID before the first frame (0.2.2) saved the first report.
Five of the six ended within 1 dB of the first session. The sixth (mountain, error 0) ended 2.5 dB
short: both its ladders read irregular, so the probes started from the starting level and ran out
of rounds climbing at half a decibel a round. That is the first session's miss in another form:
when no ladder can be read, the test can only move at probe speed. Whether a spoiled ladder
should be sent again, or the probes take larger steps, is the author's call.

**At the mountain** low-frequency thumps hit full scale four times across the level tests, as the
night before with nothing keyed. In the home-calling test with error 0 the clip spoiled the first
ladder (every step read 0.0 dB); the test still ended within 1 dB of the others. Whether EchoLink, YAAC or their radio cause
the thumps or the dropouts has not been checked: their logs were not taken.

## The IC-9700 at home (2026-12-12)

The author's decision of 2026-12-11 cut Phase A to three radios: the TM-D710, the FTM-6000, and
the IC-9700, recorded once more from home. Radios the author does not own (a handheld, a
microphone compressor, a SignaLink keyed by VOX) are left to testers' uploads once FM is in a
beta. The session ran from 23:59Z to 00:26Z, and the mountain was unchanged. At home the IC-9700
ran FM-D at 5 W with its USB audio and RTS keying, RF gain at maximum, preamplifier off, into a
Diamond X50 at 40 ft (the D710 used a J-pole at 21 ft). Windows output was 30 %. No attenuation.

**The sequence:**

| Direction | Peak SNDR | At drive | Above the peak |
|---|---|---|---|
| Mountain to home | 13.7 dB | −19.5 to −18 dBFS | 10.3 dB at −10.5 dBFS |
| Home to mountain | 12.6 dB | −33 dBFS | 11.4–11.8 dB to −10.5 dBFS |

Mountain to home gained 0.9 dB over the D710 on the same path (12.8 dB). One step read 15.1 dB
between neighbours at 8.7 and 11.6 dB, and is not taken as the peak. Home to mountain matched the
D710 (12.6 dB) at the peak but stayed flat above it: the IC-9700 has no limiter acting in this
range, where the D710 fell from 12 to 8 dB. The mountain's hum floor sets the cap in both cases.
The mountain's noise read the same with and without a carrier, so its keying times could not be
measured; at home, key to audio was 12–17 ms and the carrier was gone 35 ms after release. The
mountain's card clipped 1 716 samples in the 138 s recording. Neither PC lost capture audio.

**The level test** (start −25 dBFS):

| Caller | Error | Ended at | Reports sent again |
|---|---|---|---|
| Mountain | 0 dB | −18.0 dBFS | 0 |
| Mountain | +10 dB | −17.1 dBFS | 5 |
| Mountain | −10 dB | −17.4 dBFS | 1 |
| Home | 0 dB | −25.5 dBFS | 2 |
| Home | +10 dB | −21.2 dBFS | 1 |
| Home | −10 dB | −35.5 dBFS | 1 |

The mountain's three ended within 0.9 dB of each other and of the sequence's peak. Home's three
spread over 14 dB, all on the plateau, where each gives about 11.5 dB. Three faults of the level
test showed:
- **A dropout counts as overdrive.** A step that reads 0.0 dB because the signal dropped out pulls
  the level down. It did so twice, by 1 dB each time (mountain, error 0; home, error −10).
- **A flat ladder reads as a slope.** In home's error-0 run, ladders scattered by 1.6 dB were
  called rising and then falling, and the level moved +7.5 and then −8.5 dB.
- **The test can stop at a plateau's edge.** Home's error −10 run ended at −35.5 dBFS. The second
  ladder read 9.5 dB at −38.5 and 6.2 dB at −41 dBFS, so a little less drive would cost several
  decibels.

With the first session's case (a spoiled ladder leaves only the probes, at half a decibel a
round), these are one change, made in Aether FM Bench 0.2.3: a probe step more than 6 dB under
its round's best is left out; a ladder within 2 dB is flat; a ladder that rises into a plateau
moves the level to the plateau's middle; an unread ladder is sent again, twice at most.

The mountain sometimes read 15–16 dB for a second or two where it otherwise read 11.5 (round 10
of home's +10 run). The cap comes from the mountain's hum, so those moments are probably the hum
dropping. Not checked yet.

## Checked so far

- The sequence and the analysis are checked on the model (`model/tests/test_fm_bench.py`). The
  model's sound cards were set 60 ppm fast and 90 ppm slow, and the recording started 0.37 s
  early. The analysis found −150 ppm and 0.37 s, and read back the curve, the band, the squelch
  and the times the model was built with.
- The first session on the air (2026-12-10) found jumps of 15 to 100 ms between and inside
  transmissions, at both PCs. One delay and one clock for the whole recording read the curve as
  noise (an SNDR of −16 dB); measured between the jumps, the mountain to home peaked at 12–13 dB.
  The analysis now finds the jumps (`model/tests/test_fm_bench.py` puts 30 ms of silence into a
  step), and Aether FM Bench 0.2.1 queues a second ahead and logs each time its card ran dry.
  With 0.2.1 the session's later runs showed one jump each at most.
- The level test settles where the sequence peaks, from starts 10 dB either side (the session
  above), and did so again on 2026-12-11 in five runs of six. Not yet run with attenuation: home
  to mountain is not heard at 10 dB.
- `play` has not run on real sound cards yet.
- Aether FM Bench keyed both radios on Windows through Digirigs (RTS). Key to audio measured
  4-66 ms on the D710 and 1-27 ms on the FTM-6000; release to the carrier gone 17-23 ms on the
  D710 and 19-45 ms on the FTM-6000 (each heard at the other station).
