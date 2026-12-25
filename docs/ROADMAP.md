# Aether HF — Development Roadmap

**Version:** 0.1 (2026-09-13), revised to v0.2.0-beta.68 (2026-09-26); P9-12 and rate review 5 updated 2026-12-25 (v0.3.0-beta.28) · **Companion document:** [`AUDIT.md`](AUDIT.md) (detailed evidence)
**Goal:** turn Aether HF into a robust, open-source, VARA-HF-class ARQ modem for amateur HF,
shipped as professionally maintained Windows-first desktop software, with an architecture
that later carries an Aether FM PHY without duplicating the application.

---

## 1. Executive assessment

*The assessment at the audit, 2026-09-13, kept as the starting point; §13 records what has been
done since.*

- **State of the repository:** 3 863 lines of Python across 26 files, 4 commits, no build
  system, no license file, no CI, no spec document. Every signal-chain layer is present as a
  module and every one of them is non-functional on a real channel (audit §2). No end-to-end
  path exists from bytes to audio and back. Nothing has been on the air.
- **Test evidence:** none. The 7/7 "conformance" result was produced by relaxing thresholds
  (e.g. FER < 0.10 → < 0.95) and by asserting detection without correctness. Both FEC
  encoders emit invalid codewords 100 % of the time; the HARQ test shows FER = 1.00 at
  every round and still passes.
- **Can it evolve into the target product?** The *design intent* can; the *code* mostly
  cannot. The right move is a **reference-model rewrite** in Python (keeping the module
  decomposition, the channel-simulator skeleton, the mode-table data structure, the
  constellation code), followed by a **production core** in a compiled language driven by
  golden test vectors from the model. There is very little working code to preserve, so
  this is cheaper than incremental patching.
- **Biggest strategic risks:** (1) shipping unverified performance claims again;
  (2) picking waveform parameters without a calibrated simulator; (3) building a GUI before
  a headless modem works; (4) FEC and sync — the two hardest DSP pieces — being under-scoped.
- **Biggest opportunities:** a *public* air-interface specification (also an FCC §97.309(a)(4)
  requirement in the US), a VARA-compatible host API that lets Winlink Express / Pat / VarAC
  work day one, real HARQ-IR via 5G-NR rate matching, and a web-technology UI that
  serves both the desktop app and remote/headless operation.

---

## 2. Architecture at the audit (2026-09-13)

```mermaid
flowchart TB
  classDef broken fill:#fde2e1,stroke:#c0392b,color:#000
  classDef partial fill:#fff3cd,stroke:#b7791f,color:#000
  classDef skel fill:#e2e3e5,stroke:#6c757d,color:#000
  classDef missing fill:#fff,stroke:#999,stroke-dasharray:4 3,color:#666

  subgraph HOST["Host interface"]
    VARA["host/vara_compat.py<br/>8 of ~30 commands, not wired"]:::skel
  end
  subgraph PROTO["Protocol"]
    SESS["protocol/session.py<br/>dict frames, no timers/CRC/retx"]:::skel
    FRAME["frame format / CRC / ACK frames"]:::missing
  end
  subgraph FEC["FEC"]
    L1["fec/ldpc.py<br/>invalid codewords"]:::broken
    L2["fec/ldpc_5gnr.py<br/>invalid codewords, fake BGs"]:::broken
    IL["fec/interleaver.py<br/>block permutation only"]:::broken
  end
  subgraph DSP["DSP"]
    MAP["dsp/modulation.py<br/>Gray labeling wrong"]:::partial
    OFDM["dsp/ofdm.py<br/>window ICI 18.7% EVM, no tracking"]:::broken
    PRE["dsp/preamble.py<br/>6-12 kHz wide, wrong timing/CFO"]:::broken
    WIE["dsp/wiener.py"]:::partial
    NB["dsp/noise_blanker.py"]:::partial
    TXF["dsp/tx_filter.py<br/>drops 63 samples"]:::partial
    SYNC["timing / CFO / SRO / phase tracking"]:::missing
    CH["dsp/channel.py<br/>simulator, 6 dB SNR offset"]:::partial
  end
  subgraph HW["Hardware"]
    AUD["audio/soundcard.py<br/>real() of DC baseband"]:::broken
    PTT["PTT / CAT / rig control"]:::missing
  end
  GUI["GUI / config / logging / packaging / CI"]:::missing

  VARA -.-> SESS
  SESS -.-> FRAME
  FRAME -.-> L2 --> IL --> MAP --> OFDM --> TXF --> AUD
  PRE -.-> OFDM
  WIE --> OFDM
  NB --> OFDM
  CH -.-> OFDM
  GUI -.-> VARA
```

Solid arrows are the only connections that exist in code (and only inside individual test
functions). Dashed arrows are connections the design implies but the code does not make.

---

## 3. Major technical deficiencies and risks

Ranked by impact on the goal, with the audit reference.

| # | Deficiency | Impact | Audit ref |
|---|---|---|---|
| 1 | No working FEC (both encoders invalid; decoder ~1 s per short block) | Nothing below ~10 dB SNR is possible; HARQ, rate adaptation and all low-SNR claims are void | §2 `fec/*` |
| 2 | No synchronization (timing, CFO, SRO, phase) and a preamble 4× wider than the channel | Cannot acquire a real signal | §2 `preamble.py` |
| 3 | Audio path collapses the complex baseband; no passband placement | Cannot go on the air at all | §2 `soundcard.py` |
| 4 | OFDM window self-inflicts 18.7 % EVM | Caps the link at ~QPSK regardless of everything else | §2 `ofdm.py` |
| 5 | No frame format, CRC, ACK frames, ARQ timers, retransmission | No protocol exists to test | §2 `session.py` |
| 6 | Simulator mis-calibrated (SNR ref, Doppler σ, per-block normalization, no continuity, no CFO/SRO) | Every future number would be wrong by 3–6 dB | §4 |
| 7 | Test suite asserts nothing meaningful | Regressions invisible; false confidence | §3 |
| 8 | README claims unmeasured performance | Credibility risk for an open-source project | §2 README |
| 9 | Host API implements a fraction of VARA's public command set with wrong `CONNECT` syntax | Winlink Express / Pat cannot connect | §2 `vara_compat.py` |
| 10 | No build/packaging/license/CI | Cannot be installed, contributed to, or released | §2 missing |
| 11 | Pure-Python per-element DSP | Not real-time even for a prototype (150 s test run) | throughout |
| 12 | Mode table not derived from waveform (rates off by 2–2.5×; 3 000 Hz vs 2 300 Hz) | Spec/implementation inconsistency | §2 `constants.py` |

---

## 4. Recommended target architecture

### 4.1 Layering

```mermaid
flowchart TB
  classDef reuse fill:#e6f4ea,stroke:#2e7d32,color:#000
  classDef phy fill:#e3f2fd,stroke:#1565c0,color:#000
  classDef hw fill:#f3e5f5,stroke:#6a1b9a,color:#000

  subgraph APPS["External applications"]
    WE["Winlink Express / RMS Trimode"]
    PAT["Pat / VarAC"]
    WEB["Browser (remote monitor)"]
    GUI["Aether desktop GUI"]
  end

  subgraph API["Application-facing adapters (PHY-agnostic)"]
    VADP["VARA-compatible TCP adapter<br/>(cmd + data port)"]:::reuse
    KISS["KISS port (HF, ADR-0019)<br/>AGWPE (FM phase)"]:::reuse
    CTRL["Native control API<br/>JSON over WebSocket + REST<br/>(status, config, diagnostics stream)"]:::reuse
  end

  subgraph LINK["Link layer (PHY-agnostic)"]
    SESSION["Session manager<br/>connect / disconnect / ISS-IRS / timers"]:::reuse
    ARQ["ARQ engine<br/>selective repeat, HARQ-IR RVs, ACK bitmaps"]:::reuse
    RATE["Rate controller<br/>RX-recommended mode, hysteresis"]:::reuse
    DGRAM["Datagram service<br/>beacon / CQ / ping / UI frames"]:::reuse
  end

  subgraph MODEM["Modem framework (PHY-agnostic)"]
    SCHED["Frame scheduler & T/R sequencer<br/>PTT lead/tail, guard, busy detect"]:::reuse
    CODEC["Frame codec<br/>header, CRC, LDPC (5G NR BG2) + rate matching,<br/>interleaver, BICM"]:::reuse
    METRICS["Metrics bus<br/>SNR, EVM, CFO, timing, LLR margin, FER"]:::reuse
    PHYIF["PHY interface (trait)<br/>modulate() / demodulate stream / mode table / sync"]:::reuse
  end

  subgraph PHYS["PHY plug-ins"]
    HF["HF PHY<br/>OFDM (DFT-spread option), pilots,<br/>S&C + UW sync, tracking, equalizer"]:::phy
    FM["FM PHY (future)<br/>single-carrier PSK/GMSK, flat channel"]:::phy
  end

  subgraph HAL["Hardware abstraction"]
    AUDIO["Audio backend<br/>WASAPI/ASIO/ALSA/CoreAudio, WAV file, loopback"]:::hw
    PTTB["PTT backend<br/>CAT, RTS/DTR, CM108 GPIO, VOX, rigctld, flrig"]:::hw
    CAT["Rig control<br/>frequency read/set, mode, via Hamlib/rigctld or native"]:::hw
    SIM["Channel simulator backend<br/>(Watterson, AWGN, CFO, SRO, impulsive)"]:::hw
  end

  WE --> VADP
  PAT --> VADP
  GUI --> CTRL
  WEB --> CTRL
  VADP --> SESSION
  KISS --> DGRAM
  CTRL --> SESSION
  CTRL --> METRICS
  SESSION --> ARQ --> SCHED
  RATE --> ARQ
  DGRAM --> SCHED
  SCHED --> CODEC --> PHYIF
  METRICS --> RATE
  PHYIF --> HF
  PHYIF --> FM
  HF --> AUDIO
  FM --> AUDIO
  SCHED --> PTTB
  SESSION --> CAT
  AUDIO --> SIM
```

Green = reused unchanged by Aether FM. Blue = per-PHY. Purple = hardware.

### 4.2 Process model

- **`aetherd` — headless modem daemon.** Owns audio, PTT, PHY, link layer, and the two
  network surfaces (VARA-compatible TCP; native WebSocket/REST). Runs as a console process,
  a Windows service, or embedded in the desktop app. Real-time threads: audio callback →
  lock-free ring → DSP worker; separate protocol thread; network threads.
- **Desktop GUI — separate process** (Tauri shell around a web front-end) talking to
  `aetherd` over the native API. The same front-end is served by `aetherd` for remote/headless
  monitoring. A GUI crash can never stop a transmission mid-frame or leave PTT keyed.
- **Python reference model — not shipped.** Bit-exact model of the PHY/codec used to design
  the waveform, generate golden vectors, and run the benchmark suite.

### 4.3 Language and stack (decision required — see ADR-0001 in Phase 0)

| | Python-only product | **Recommended: Python model + Rust core + Tauri GUI** | C++ core + Qt |
|---|---|---|---|
| Time to first on-air modem | fastest | model in Python first (same speed), port later | slower |
| Real-time robustness on Windows | fragile (GIL, GC, PyInstaller AV false positives) | excellent | excellent |
| Installer size / start-up | 150–250 MB, slow | ~10–20 MB, instant | ~30 MB |
| Signed auto-update | tufup (TUF), works but DIY | Tauri updater plug-in (Ed25519-signed, NSIS/MSI) built in | WinSparkle / Velopack |
| Cross-platform later | yes | yes (cpal, serialport, hidapi, Tauri) | yes |
| Contributor pool (ham DSP) | largest | growing; DSP crates (rustfft, num-complex) mature | large |
| Reuse of current code | design only | design + model | design only |

**Decision (2026-09-13, ADR-0001): Rust core + Tauri GUI, Python reference model.**
Keep Python as the *reference model and benchmark harness* (Phases
0–2 do all DSP design there), and build the shipped product as a **Rust workspace**
(`aether-fec`, `aether-phy-hf`, `aether-link`, `aether-modem`, `aether-hal`, `aether-api`,
`aetherd`; as built: `aether-fec`, `aether-phy`, `aether-link` and `aetherd`, which holds the
audio, the keying and both network surfaces) with a **Tauri v2** desktop shell. Port
module-by-module against golden vectors
so the two never diverge. If you prefer to stay Python-only, the model *is* the product:
add a C/Rust extension for the LDPC decoder (PyO3), PySide6 for the GUI, PyInstaller +
Inno Setup for packaging and `tufup` for updates — the roadmap phases are identical;
only Phase 4/5 tooling changes. This is the one decision to confirm before Phase 1
implementation starts; Phase 0 is unaffected by it.

### 4.4 Proposed repository layout

```
aether-hf/
  docs/            spec/ (air-interface, control-api, host-interfaces), adr/, dev/, user/
  model/           Python reference model + benchmarks (evolves from aether_hf/)
  core/            Rust workspace (crates above)
  app/             Tauri desktop app (plain ES modules, no build step — ADR-0005; the daemon
                   serves the same files)
  vectors/         golden test vectors (bits ↔ audio, per mode, versioned)
  tools/           benchmark runner, vector generator, audit probes
  .github/         workflows (ci, release, nightly), ISSUE_TEMPLATE, PULL_REQUEST_TEMPLATE
```

---

## 5. DSP / modem assessment and recommendation

### 5.1 Is OFDM the right waveform?

| Criterion | OFDM (pilot-aided) | Single-carrier serial-tone (MIL-STD-188-110-style, DFE) | DFT-spread OFDM / SC-FDE |
|---|---|---|---|
| Multipath 2–6 ms | CP absorbs it; per-carrier 1-tap EQ | needs 10–15-tap adaptive DFE at 2 400 Bd | CP + FD equalizer, same as OFDM |
| Doppler 1–2 Hz (Poor) | ICI ≈ fd/Δf ≈ 2–5 %: acceptable | best (no ICI concept) | same as OFDM |
| Flutter 10 Hz | poor (ICI 20–30 %) | degraded but usable | poor |
| PAPR / average TX power at fixed PEP | 8–10 dB → ~3–4 dB less average power than SC | 3–5 dB with RRC | 5–7 dB |
| Channel estimation | trivial (pilots) | training-sequence + tracking | pilots/UW, same as OFDM |
| Implementation & test complexity | lowest; open references (codec2 OFDM modes) | highest | moderate |
| Open prior art | codec2/FreeDV, FreeDATA | MIL-STD-188-110, STANAG 4285/4539 (public standards) | LTE uplink (public) |

**Recommendation:** keep OFDM for v1 — it is the fastest path to a working, benchmarkable,
publicly documented link and there are open on-air-proven references to compare against.
Two deliberate hedges: (a) run a **PAPR study in Phase 2** (clip-and-filter, tone
reservation, and DFT-spreading through a saturating-PA model) and adopt DFT-spread OFDM
if it buys ≥ 2 dB of average power; (b) keep the PHY behind a trait so a serial-tone PHY
could be added as "HF PHY v2" if benchmarks under Poor/flutter show a real gap. The
current code's *strategy* was defensible; its *parameters and implementation* were not.

### 5.2 Waveform starting point (to be finalized by simulation in Phase 1)

| Parameter | Proposal | Rationale |
|---|---|---|
| Audio I/O | 48 kHz (accept 44.1/96) | universal on Windows |
| Internal baseband | complex, 8 kHz, centre 1 500 Hz (configurable) | 6:1 integer resampling; 3 kHz channel; VARA-like placement |
| Subcarrier spacing | ≈ 40 Hz (N=200 at 8 kHz), Tu = 25 ms | ICI ≤ 5 % at 2 Hz; symbol long enough for cheap CP |
| Cyclic prefix | 6 ms (48 samples) → Ts = 31 ms, 32 Bd | covers ITU Poor (2 ms) and NVIS (up to 7 ms with extended CP option) |
| Carriers | 2 300 Hz: 57 (2 280 Hz); 2 750 Hz: 68; 500 Hz: 12 | US bandwidth limit now 2.8 kHz; VARA offers 500/2300/2750 |
| Pilots | comb every 4th carrier incl. both edges + full pilot symbol every 8th symbol | 2-D interpolation with no extrapolation |
| Preamble | 2 identical PN OFDM symbols on even carriers (Schmidl–Cox timing + fractional CFO) + 1 PN unique-word symbol whose index is the header (integer CFO, frame type, mode) — PN, never Zadoff–Chu (chirps confuse time and frequency) | ±250 Hz acquisition without CAT; deterministic frame timing |
| Windowing | proper raised-cosine with overlap-add (symbol extended by taper) + polyphase TX filter | spectral mask without ICI |
| Modulations | BPSK, QPSK, 8-PSK, 16-QAM, 64-QAM (Gray-labelled, BICM) | 32/128/256-QAM are not realistic on HF fading channels |
| FEC | 3GPP TS 38.212 LDPC **BG2** (K ≤ 3 840, rates 1/5 … 8/9) with circular-buffer rate matching, RV0–3 | one public code family covers all rates *and* gives HARQ-IR for free; Sionna/py3gpp as oracles. Fallback: IEEE 802.11n codes (648/1296/1944) + a PEG-designed low-rate code |
| CRC | CRC-16 header, CRC-24 payload before LDPC (5G style) | decode verification + false-decode floor < 1e-7 |
| Interleaver | row/column across the whole frame (time × frequency) + BICM bit interleaver | real burst/fade spreading |
| Low-SNR modes | BPSK R=1/5; BPSK R=1/5 + 4× spreading ("robust") | honest floor: ≈ −5 dB (3 kHz, Poor) at ~300 bps, ≈ −8 to −10 dB at ~80 bps. Drop the DSSS/FSK "emergency" concept. *Superseded: the floor is a
steady-envelope 16-FSK family (ADR-0013; rungs 0–1 of both ladders, 36–54 bit/s, 2 300 Hz
sessions to −14 dB) — FSK as the floor, not an emergency mode* |
| Sync tracking | SRO from pilot phase slope; phase from pilots per symbol; timing re-lock per frame | sound cards differ by ±100–200 ppm |
| TX envelope | preamble PAPR ≤ data PAPR; constant average power across preamble / data / ACK; soft ramp-up and ramp-down; no level step between frame parts | field complaint about Mercury: ALC spikes at TX start (see `COMMUNITY-CONCERNS.md` #8) |

Raw-rate sanity, computed by `model/aether_model/waveform.py` from these defaults (57 carriers,
15 comb pilots, 42 data, 32.3 Bd, one pilot symbol in eight): QPSK ½ ≈ 1.19 kbps,
16-QAM ¾ ≈ 3.6 kbps, 64-QAM ⅚ ≈ 5.9 kbps before framing/ARQ overhead (×1.19 for 2 750 Hz) —
the same rate class as VARA's public figures. The 25 % comb-pilot overhead is deliberate
for Poor-channel tracking; a sparser scattered grid is a Phase 2 experiment.

### 5.3 Protocol (link layer)

- **Roles:** ISS/IRS with explicit `BREAK` turnaround; deterministic slot timing per mode
  so ACK expectations are exact.
- **Connect:** `CONNECT_REQ(src, dst, session-id, capabilities, bandwidth)` →
  `CONNECT_ACK(level, guard)`; callsigns in clear in every connect/ID frame (regulatory ID).
- **Data:** selective-repeat window 4–8 frames, 8-bit sequence numbers, per-frame CRC,
  ACK carries a bitmap + **receiver-recommended level** (receiver measures LLR margin /
  EVM / SNR — it knows best) + HARQ hint (NAK-near-miss → send RV1/RV2 rather than RV0).
- **Rate control:** hysteresis on RX-recommended level; step-down fast, step-up after N
  consecutive clean frames; never oscillate more than one level per ACK.
- **Robustness:** ACK frames use the most robust mode with a short preamble; connect
  attempts escalate mode; link-loss after M consecutive timeouts; idle keep-alive.
- **Datagram service:** beacon / CQ / ping (link-quality report) / UI frames — needed for
  VarAC-style workflows, busy-channel etiquette, and KISS/AX.25 — built on HF as datagrams
  (ADR-0019, beta.61).
- **Compression:** negotiated payload compression (zstd or LZMA dictionary) as a Phase 3
  option; Winlink traffic is text-heavy.

---

## 6. Protocol / API recommendations

Three independently versioned documents, each with its own conformance vectors:

| Document | Scope | Consumers |
|---|---|---|
| `docs/spec/air-interface.md` | PHY (waveform, preamble, pilots, modes), frame formats, FEC/rate matching, ARQ state machines, timers. **Public** (FCC §97.309(a)(4)). | other implementers, regulators |
| `docs/spec/control-api.md` | Aether-native JSON over WebSocket (+ REST for one-shots): `status`, `config get/set`, `connect`, `disconnect`, `send`, `metrics` stream (SNR, CFO, constellation, spectrum), `devices list`, `ptt test`, `audio calibrate`, auth token for non-loopback binds. PHY-agnostic; HF/FM differ only in the mode table. | GUI, remote web UI, third-party tools, tests |
| `docs/spec/host-interfaces.md` | Adapters: **VARA-compatible TCP** (command + data ports; full public command set: `MYCALL`, `LISTEN`, `CONNECT src dst [via]`, `DISCONNECT`, `ABORT`, `COMPRESSION`, `BW500/2300/2750`, `VERSION`, `PUBLIC`, `CWID`, `CHAT`, `CQFRAME`, `TUNE`, `WINLINK SESSION`, `P2P SESSION`; events `OK/WRONG/BUFFER n/CONNECTED/DISCONNECTED/PENDING/CANCELPENDING/PTT ON|OFF/BUSY ON|OFF/IAMALIVE/REGISTERED`), the **KISS** port (§8; ADR-0019, beta.61), and later **AGWPE** for the FM/packet use-case
(no `PING`: VARA publishes none — P7-1; `BW2750` refused until P9-3). | Winlink Express, RMS Trimode, Pat, VarAC |

Rig control is *not* an application-facing API; it is a HAL backend (Hamlib `rigctld`
client, `flrig` XML-RPC, native CAT for a few very common radios, serial RTS/DTR, CM108,
VOX). Virtual COM/serial host interfaces are not needed for HF (nothing in the Winlink
ecosystem uses them for VARA-class modems); the KISS port is TCP, and a serial-only client
goes through `socat` (`docs/user/kiss.md`); revisit for FM.

---

## 7. Testing and benchmarking strategy

Principle: **every DSP or protocol change must move a number on a committed curve, or it
does not merge.**

### 7.1 Test tiers

| Tier | Tool | Runs | Examples |
|---|---|---|---|
| Unit | pytest (model), `cargo test` (core) | every push, < 2 min | LDPC encode → H·c = 0 for 1 000 random blocks; Gray property; CRC vectors; interleaver bijection; resampler passband ripple; frame codec round-trip; ARQ state machine transitions |
| DSP regression | pytest + golden vectors in `vectors/` | every push | bit-exact TX waveform per mode; RX from recorded WAV yields expected bits; sync timing error ≤ 1 sample and CFO error ≤ 0.5 Hz at 0 dB across ±250 Hz and ±200 ppm SRO |
| Protocol | two in-process modems over the simulator | every push | connect / transfer 10 kB / disconnect on Good/Moderate/Poor at fixed SNRs; no PTT stuck; retransmission counts bounded |
| Benchmark | `tools/bench` → CSV + plots, committed baselines | nightly + on demand | FER-vs-SNR per mode per channel; throughput-vs-SNR; connect probability; latency |
| Hardware loop | virtual audio cable / two sound cards / SDR loop | manual, pre-release | real audio path, PTT timing, level calibration |
| Field | recorded on-air sessions saved as WAV + metadata | per milestone | replayable into the regression tier |

### 7.2 Impairment set (all in the simulator, all seedable)

AWGN · ITU-R F.1487 mid-latitude Good/Moderate/Poor (0.5 ms/0.1 Hz, 1 ms/0.5 Hz,
2 ms/1 Hz) · Flutter (0.5 ms/10 Hz) · NVIS (7 ms/1 Hz) · Rician K=10 dB · CFO ±250 Hz
static and ±5 Hz/s drift · SRO ±200 ppm · phase noise · Middleton class-A impulsive ·
adjacent-channel interferer (SSB voice/CW carrier at −6 … +20 dB) · saturating PA / ALC
model · deliberate packet loss & corruption at the frame layer · audio clipping / DC offset.

### 7.3 Metrics (definitions live in `docs/dev/metrics.md`)

BER · FER (after CRC) · packet success rate · connection-establishment probability vs SNR ·
effective throughput (bytes/s incl. ACKs and turnarounds) · latency (first byte, ACK
round-trip) · retransmissions per kB · **minimum usable SNR** (SNR at FER = 10 % per mode)
· robustness vs CFO/SRO (SNR penalty at 0.5 dB steps) · PAPR / average-power efficiency ·
CPU time per second of audio. **All SNRs referenced to 3 kHz noise bandwidth.**

### 7.4 Acceptance gates (initial targets; revised as data arrives)

- QPSK R=½ AWGN: FER < 1 % at ≤ +3 dB. BPSK R=1/5 AWGN: FER < 10 % at ≤ −7 dB.
- ITU Poor: at least one mode with FER < 10 % at 0 dB; throughput ≥ 300 bps at +5 dB.
- Sync: acquisition probability > 99 % at the lowest mode's threshold, CFO ±250 Hz.
- Protocol: 10 kB transfer completes on Poor at +5 dB in ≤ 1.5× ideal air time.

---

## 8. UI / UX improvements

- **Setup wizard** (first run): callsign → audio devices (auto-suggest by name: Digirig,
  SignaLink, IC-7300/7610/705, FT-891/991, "USB Audio CODEC") → PTT method with a **test
  key** (measures actual TX-on delay via audio loop when possible) → rig control probe
  (scan COM ports, try Hamlib backends / rigctld / flrig) → **level calibration**
  (RX: show headroom/clipping meter while user adjusts; TX: transmit tune tone, user sets
  drive for ALC zero, wizard stores level) → loopback self-test → done.
- **Main window:** connection panel (my call, remote call, bandwidth, connect/disconnect/
  abort), state banner (Listening / Connecting / Connected ISS/IRS / Busy channel /
  Device error), live meters (RX level, SNR, CFO, mode, throughput, retries, buffer),
  waterfall/spectrum with the passband marked, constellation, TX/RX activity LEDs.
- **Diagnostics view:** LLR-margin history, timing/SRO estimates, PTT timeline,
  frame log (type, seq, mode, CRC ok), "Save diagnostic bundle" (config with secrets
  scrubbed, last 10 minutes of log, last 30 s of RX audio, version/OS/device info).
- **Error messages** written for operators ("The sound device *USB Audio CODEC* was
  unplugged. Reconnect it or choose another in Settings → Audio."), never stack traces.
- **Settings profiles** per radio/site (portable JSON), import/export.
- **Accessibility:** full keyboard navigation, labelled controls, high-contrast theme,
  no information conveyed by colour alone.
- **Logging:** structured (JSON lines), rotating, levels; correlation IDs per session.

---

## 9. Build, installer, CI/CD and automatic updates

| Concern | Recommendation |
|---|---|
| Versioning | SemVer; `vX.Y.Z` tags; Conventional Commits; `git-cliff` (Rust) / `release-please` for changelog |
| CI | GitHub Actions matrix (windows-latest, ubuntu-latest, macos-latest): lint (ruff/clippy), unit + DSP regression, protocol tests, benchmark smoke; cache `cargo`/`pip` |
| Reproducible builds | pinned toolchains (`rust-toolchain.toml`, `uv.lock`/`requirements.lock`), locked npm deps, SBOM via `cargo auditable` / `cyclonedx` |
| Installer | Tauri bundler → NSIS `.exe` (per-user install, no admin) + MSI; Linux `.deb`/AppImage; macOS `.dmg` (Apple Silicon, unsigned until there is an Apple Developer certificate — 2026-09-16). Clean uninstall keeps `%APPDATA%\AetherHF` unless user opts to remove |
| Settings migration | `config.json` with `schema_version`; ordered migration functions; backup previous file on every upgrade |
| Signing | Ed25519-signed update manifests (Tauri updater / minisign) from day one; Windows Authenticode via **SignPath.io free OSS signing** or Azure Trusted Signing when eligible; until then document the SmartScreen warning |
| Auto-update | Tauri v2 updater plug-in: checks `https://…/releases/<channel>/latest.json`, verifies signature, downloads, prompts, installs, restarts. Python alternative: `tufup` |
| Rollback | keep previous installer in `%LOCALAPPDATA%\AetherHF\rollback\`; "Restore previous version" in Help menu; updater refuses to install if post-install self-test (daemon starts, audio enumerates) fails |
| Channels | `nightly` (every main commit, prerelease, 7-day retention), `beta` (`vX.Y.Z-beta.N` tags), `stable` (`vX.Y.Z`); channel selectable in Settings; stable never auto-jumps to beta |
| Release gate | tag → CI must pass all tiers incl. benchmark regression check (no curve worse by > 0.3 dB) → build → sign → GitHub Release with notes + SHA-256 + SBOM |

---

## 10. Documentation and open-source development

- `README.md` rewritten to state actual status; performance claims only with a link to the
  benchmark page that generated them.
- `docs/spec/` (three specs above) versioned with the code; `docs/adr/` (architecture
  decision records; ADR-0001 = language/stack, ADR-0002 = waveform parameters,
  ADR-0003 = FEC family); `docs/dev/` (build, test, benchmark, metrics definitions,
  coding standards); `docs/user/` (install, wizard, Winlink/Pat setup, troubleshooting).
- `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue templates (bug report
  with diagnostic bundle attachment, feature request, on-air report with WAV), PR template
  with a "benchmark delta" section.
- Branching: trunk-based — `master` under a ruleset (no deletion or force-push; pull requests
  need CI green), short-lived branches, **rebase merges only, never squash**: git-cliff writes
  the release notes from the commits (`docs/MAINTAINING.md`). Releases cut from tags; hotfix
  branches from tags when needed.
- Standards: ruff + mypy (model), clippy + rustfmt (core), eslint/prettier (app),
  pre-commit hooks, `cargo deny` for licenses.
- License: pick the dual **MIT OR Apache-2.0** the README already claims and add both files.
  Implement FEC from public standards (3GPP/IEEE) rather than importing LGPL code.
- `CLAUDE.md` at repo root describing layout, how to run tests/benchmarks, and the rule
  "no threshold changes in tests without an ADR".

---

## 11. Architecture for eventual Aether FM

*2026-11-13: the plan is now [`docs/research/aether-fm/00-proposal.md`](research/aether-fm/00-proposal.md) and Phase 10 below. Items 1, 3, 4 and 5 stand; the PHY sketch at the end is replaced by the proposal's SC-FDE through the voice path or the flat data port, with the level calibrated by the far station.*

The layering in §4.1 already isolates the PHY. Decisions to make **now** so FM is cheap later:

1. **PHY trait, not PHY constants.** `Phy::modes()`, `Phy::modulate(frame, mode)`,
   `Phy::feed(samples) -> events`, `Phy::sync_state()`. No global `FFT_SIZE`; the link layer
   reads frame durations and turnaround from the mode table.
2. **Sample-rate-agnostic HAL.** FM PHYs via a 9 600-capable data port want 48 kHz
   processing and ±6 kHz bandwidth; the HAL must not assume 8 kHz baseband.
3. **Timers from the mode table.** ACK timeouts, guard, max frame length are per-PHY data.
4. **Datagram service in the link layer** so an FM PHY can carry AX.25/KISS UI frames —
   built on HF as the `DATAGRAM` kind (ADR-0019); an FM PHY reuses it unchanged.
5. **Separate crates** (`aether-phy`, later `aether-phy-fm`) with identical test
   harness contracts (golden vectors, simulator backend).
6. **Channel simulator with pluggable impairments** — FM needs flat channel + FM
   deviation/pre-emphasis models, not Watterson.

Aether FM PHY sketch: single-carrier QPSK/16-QAM (or GMSK for narrow) at 4.8–19.2 kBd
through the data jack, RRC pulse shaping, simple training-based equalizer, same preamble
philosophy (repeated block + UW), same 5G-NR LDPC/rate matching. Everything above the PHY
is reused, including the VARA-compatible adapter (with the FM command variants) and KISS.

---

## 12. Additional features worth considering

| Feature | Value | Phase | State (2026-09-26) |
|---|---|---|---|
| Headless daemon + web UI (already implied by §4.2) | remote stations, Raspberry Pi gateways, RMS operators | 3–4 | ✅ P3-3, P4-1 |
| Built-in channel simulator as an audio backend | test Winlink/Pat end-to-end with no radio; demo mode; CI | 1 | ✅ `[sim]`, P6-3 |
| Session audio capture + replay (`.wav` + JSON metadata) | every field failure becomes a regression test | 1 | ✅ P6-1, P6-2 |
| Standard diagnostic bundle | supportable software | 4 | ✅ P4-5 |
| Link-quality ping / beacon with SNR report both ways | VarAC-style QSO tools, propagation checks | 3 | ✅ the probe (ADR-0006), every control frame (ADR-0021), beacons on a timer (beta.67) |
| Busy-channel detector (energy + structure) | etiquette, required by Winlink Express (`BUSY`) | 3 | ✅ P3-3; the passband's shape since beta.39 |
| CW ID option and clear-text callsigns in headers | regulatory compliance, no-argument identification | 3 | ✅ P3-6, ADR-0017, ADR-0022; at most 20 wpm under the US profile |
| Digirig / CM108 / IC-7300-class auto-detection profiles | zero-config for the most common hardware | 4 | ✅ P4-4; CM108 keying beta.23; the Icom CAT preset beta.62 |
| Portable profiles (JSON) | club stations, emcomm go-kits | 4 | ✅ ADR-0011, beta.43 |
| Winlink gateway mode notes (RMS Trimode compatibility) | more Aether-capable gateways = more usable network | 3/6 | ✅ P3-8; the Trimode bench still owed |
| PAPR-aware "average power" meter | operators see the real advantage of drive settings | 2 | open: the panel shows the last peak |
| Spectrum occupancy log | choosing frequencies; emcomm planning | 4+ | open |
| Modem-to-modem telemetry (SNR both ways in ACKs) | already part of ARQ design; expose in UI | 2 | ✅ `peer_snr_db` (beta.14); every control frame since ADR-0021 |
| Public gateway registry + beacon/CQ discovery frames | answers "where are the RMSs?" — the top adoption concern in the Mercury thread | 3 | frames ✅; the registry open |
| Packaging for ham Linux distros (`.deb`, ARM64, LiaisonOS/DragonOS inclusion) | gateways run on Pis; distros are a free distribution channel | 3–5 | `.deb`, AppImage and the aarch64 daemon ship; distro inclusion open |

Not recommended now: encryption (illegal on amateur bands in most jurisdictions), mesh/relay.
(A phone application is Phase 8, on the back burner.)

---

## 13. Prioritized implementation roadmap

Dependencies are listed by task ID. "Files" in Phase 0 are the layout before the move to
`model/`.

### Phase 0 — Audit and stabilization (weeks 1–3)

| ID | Task | Depends on |
|---|---|---|
| P0-1 ✅ | Repo hygiene: `pyproject.toml` (uv/pip), `requirements.lock`, `LICENSE-MIT` + `LICENSE-APACHE`, `ruff`, `mypy`, `pre-commit`, `pytest` config, `.editorconfig` | – |
| P0-2 ✅ | GitHub Actions CI (Windows + Linux): lint + pytest; badge in README | P0-1 |
| P0-3 ✅ | Replace test suite: convert both test files to strict pytest; mark known-broken behaviour `xfail(strict=True)` with the audit finding as reason; delete relaxed thresholds | P0-1 |
| P0-4 ✅ | Rewrite README honestly; move audit + roadmap under `docs/`; add `CLAUDE.md`, `CONTRIBUTING.md`, issue/PR templates | – |
| P0-5 ✅ | ADR-0001 language/stack decision; ADR-0002 waveform parameter targets; ADR-0003 FEC family | P0-4 |
| P0-6 ✅ | Fix channel simulator: continuous low-rate fading with state, Doppler 2σ, no per-block normalization, correct F.1487 table, 3 kHz SNR reference, add CFO/SRO/adjacent-channel/PA-clip impairments; statistical unit tests (Rayleigh amplitude CDF, Doppler spectrum width, SNR calibration) | P0-3 |
| P0-7 ✅ | Delete `fec/ldpc.py`, stream-of-consciousness comments; regenerate `constants.py` from ADR-0002 | P0-5 |

Risks: scope creep into Phase 1. Acceptance: CI green on a suite where every assertion is
meaningful; simulator calibration tests pass; README makes no unmeasured claim.
Files: everything under `aether_hf/tests`, `dsp/channel.py`, `constants.py`, README, new `docs/`, `.github/`.

### Phase 1 — Core HF modem (weeks 3–12)

| ID | Task | Depends on |
|---|---|---|
| P1-1 ✅ | **FEC:** TS 38.212 BG2 LDPC encoder (double-diagonal + back-substitution), circular-buffer rate matching RV0–3, vectorized layered min-sum decoder (numpy; numba/Rust later); validate against Sionna/py3gpp; BLER curves for K ∈ {200, 500, 1 000, 2 000, 3 800} at rates 1/5…5/6 | P0-6 |
| P1-2 ✅ | **Constellations:** correct Gray labels, vectorized max-log LLR demapper with noise-variance input; tests for Gray property and LLR sign | P0-3 |
| P1-3 ✅ | **Frame codec:** header/CRC-16/CRC-24, row-column interleaver + BICM, mode table derived from waveform; spec §frames drafted alongside | P1-1, P1-2 |
| P1-4 ✅ | **OFDM TX:** carrier map with edge pilots, scattered pilot grid, windowed OLA, TX filter, passband placement, 8 k → 48 k polyphase; noiseless EVM test = 0 | P0-7 |
| P1-5 ✅ | **Preamble & sync:** band-limited S&C pair + UW; detector with fine timing (±1 sample) and CFO (fractional + integer) to ±0.5 Hz at 0 dB across ±250 Hz; SRO estimation; false-alarm rate test on noise/voice | P1-4 |
| P1-6 ✅ | **OFDM RX:** streaming demodulator with timing/CFO/SRO/phase tracking, LS + 2-D interpolation equalizer, noise-variance estimate feeding LLRs | P1-5 |
| P1-7 ✅ | **End-to-end PHY loopback:** bytes → WAV → bytes at every mode through the simulator; benchmark runner producing FER/throughput-vs-SNR CSV + plots; baselines committed | P1-3, P1-6 |
| P1-8 ✅ | **Audio HAL (model):** sounddevice backend + WAV backend + simulator backend, ring-buffered streaming, device enumeration, level metering; loopback via virtual cable on Windows | P1-4 |
| P1-9 ✅ | **Golden vectors v0:** per-mode TX waveforms and RX expectations in `vectors/` | P1-7 |

Risks: LDPC decoder speed in Python (mitigate: vectorize, numba); sync under Poor+CFO+SRO
combined. Acceptance: gates in §7.4 for AWGN; Poor channel FER curves exist for every mode.
New: `model/aether_model/{fec,phy,frame,hal}`, `tools/bench`, `vectors/`.

**Status (2026-09-13): Phase 1 complete in the model.** AWGN thresholds (FER < 5 %, 3 kHz,
with random CFO/SRO): BPSK ½ −1 dB, QPSK ½ +2, 16-QAM ½ +7, 64-QAM ⅚ +17 dB
(`bench/baselines/phy_fer_phase1_uw.csv`, summarised in `bench/README.md`). Acquisition
was reliable to ≈ −2 dB with the Phase 1 preamble; P2-3 (branch `phase-2`) replaced it
with a matched-filter bank and chip-signalled mode — acquisition is now 100 % at −5 dB and
87 % at −7 dB, and the BPSK 1/5 code (≈ −6 dB) is the floor. ADR-0002 carries the
amendments (PN preamble sequences, layouts, mode table, P2-3 air interface).

### Phase 2 — Link robustness and performance (weeks 10–20)

| ID | Task | Depends on |
|---|---|---|
| P2-1 ✅ | ARQ engine + session FSM (PHY-agnostic, event-driven `aether_model/link/`): selective repeat, ACK bitmap, RX-recommended mode, HARQ-IR combining with the RV carried in the pilot chips and the sequence number inferred for failed frames, connect/turn/disc handshakes, timers, BREAK, keep-alive. Two harnesses: a lossy-pipe discrete-event sim and a two-modem harness over the **real PHY + channel simulator** (bit-exact transfer; real LLR HARQ rescue below the mode threshold) | P1-7 |
| P2-2 ✅ | Rate controller with hysteresis (`link/rate.py`: inner loop on measured thresholds, adaptive outer-loop margin, fast-down/slow-up state machine — settles with zero oscillation at a mode boundary, absorbs a 14 dB collapse in ≤ 3 bursts); `tools/bench_link.py` goodput-vs-SNR benchmark on AWGN/Good/Moderate/Poor plus ±8 dB fade ramps, both backends (`bench/README.md`) | P2-1 |
| P2-2a ✅ | Start-of-frame signal from PHY to link layer (`PhyTiming.preamble_detect_s`, `LinkEngine.on_preamble`): the IRS holds its ACK as soon as it hears the next frame begin instead of waiting a whole data frame of silence. **+13 % throughput**; steady-state efficiency 0.67 → 0.75. The real receiver has emitted it since P3-3 (the run loop → `on_preamble`); the tone floor announces its own arrivals (`floor_preamble_detect_s`, ADR-0013) | P2-2 |
| P2-2c ✅ | Rate-controller threshold table measured for **all 14 modes** (`phy_fer_awgn14.csv`, `tools/update_rate_table.py`); the interpolated guesses it replaced were optimistic by up to 1.4 dB on the 64-QAM modes | P2-2 |
| P2-2b ✅ | The margin learns the channel: a failed burst at a known mode and SNR sets the implied penalty directly (capped 3 dB/burst) instead of creeping in fixed steps, and is held for three clean bursts before decaying. **+29 % on Moderate at +16 dB, +23 % on Good at +20 dB**; the controller now settles lower on fading channels and delivers more, because it no longer overshoots | P2-2 |
| P2-3 ✅ (acquisition) | Low-SNR acquisition: PMF-FFT matched-filter bank, type-by-preamble-sequence, chip-signalled mode (ADR-0002 amendment) — 100 % at −5 dB, 87 % at −7 dB. Since: below −6 dB, ADR-0009's floor and then the tone floor (P9-8, ADR-0013: 2 300 Hz sessions to −14 dB); connect probability, `tools/bench_calls.py` (`calls.csv`, ADR-0016) | P1-1, P2-1 |
| P2-4 ✅ | PAPR study & decision (ADR-0004): iterative clip-and-filter in the transmitter, 5 dB target for BPSK/QPSK/8-PSK and 7 dB for 16-QAM/64-QAM. **+1.0…+1.7 dB delivered power** (more on a harder ALC), PAPR 10 → 5.7/7.3 dB, splatter unchanged. Tone reservation and DFT-spreading measured and rejected. `tools/bench_papr.py`, `phy/papr.py` | P1-7 |
| P2-5 ✅ | Impulsive-noise defence: median-of-medians blanker ahead of band-limiting (`phy/blanker.py`, on by default) plus per-symbol noise variance so damaged symbols become erasures. Class-A bursts 25 dB above noise take the link from a **total loss at 1 % of samples to zero frame errors up to 10 %**, and cost nothing when there is nothing to blank. `tools/bench_impulsive.py` | P1-6 |
| P2-6 ✅ (measured, **not adopted**) | MMSE/Wiener channel estimation built (`phy/wiener.py`, with cross-validated design selection) and benchmarked against linear (`tools/bench_chanest.py`). Matched to the delay spread it wins on raw interpolation error by 1.3–5.3 dB, but the gain does not reach frame error rate and it is worse on every fading channel, so the default stays linear. Reason and reopening conditions in `bench/README.md` | P1-6 |
| P2-7 ✅ | `docs/spec/air-interface.md` v0.1 — public, FCC §97.309(a)(4), with every number generated from the model by `tools/make_spec.py` and a test that fails if it drifts — and `docs/spec/control-api.md` v0.1 | P2-1 |

Acceptance: §7.4 Poor-channel and protocol gates met; ADR-0004 recorded; specs published.

### Phase 3 — Application integration (weeks 16–26)

| ID | Task | Depends on |
|---|---|---|
| P3-1 ✅ | Rust workspace (`core/`) per ADR-0001, with `aether-fec` ported first: TS 38.212 CRCs, LDPC BG1/BG2 encode + layered decode, rate matching with HARQ-IR. Base-graph tables are generated at build time from the model's JSON, so both implementations share one source of truth; `tools/make_fec_vectors.py` + `tests/model_vectors.rs` prove them **bit-exact**. CI runs fmt, clippy `-D warnings`, tests on Linux + Windows, and fails if the vectors drift from the model | P1-9, P0-5 |
| P3-2 ✅ | Port PHY + frame codec + ARQ to core, cross-validated against the model. `aether-phy`: waveform, constellations, mode table, frame codec, OFDM, preamble, transmitter, receiver and acquisition — a frame can be built, found in a stream, demodulated and decoded entirely in Rust. `aether-link`: frame formats, rate control, the ARQ engine and session state machine, plus a lossy-pipe two-station simulator that exercises the protocol without DSP. Cross-validation found one real interoperability bug (SNR tie-rounding differs between Python and Rust), now fixed in both and pinned in the public spec | P3-1 |
| P3-3 ✅ | `aetherd`: audio via cpal (bounded queues, so a modem that falls behind drops audio rather than the machine), PTT via serial RTS/DTR or Hamlib's `rigctld` over TCP, the key-time watchdog (a trip latches until the key is released), a busy detector that learns the noise floor by minimum statistics, and the run loop that ties them to the link engine. Two stations complete a session over real 48 kHz audio in the test suite. Deferred then: CM108 keying, flrig and native CAT — CAT keying came in beta.11 and tuning over it in beta.26, CM108 keying in beta.23 (untested on hardware); flrig is still not built. The busy detector is now a median over quiet, steady blocks with a passband-shape path (betas .17, .37–.40, .46) | P3-2 |
| P3-4 ✅ | Native control API to `control-api.md` v0.1: JSON over WebSocket at `ws://127.0.0.1:8515/v1`, `POST /v1/<method>` for one-shots, `status`, `capabilities`, `connect`, `disconnect`, `abort`, `send`, `listen`, `devices.list`, and `state` / `metrics` / `data` / `ptt` / `log` events. Loopback needs no token; any other bind requires one and the daemon refuses to start without it rather than leaving a transmitter open. No async runtime: one thread per connection, commands passed to the modem over a channel so its single-threadedness stays a fact. Since: `config.get`/`config.set` (P4-2), `ptt.test` and `audio.level` (P4-4); constellation and spectrum are polled methods by decision (beta.14). What v1.0 still lacks is `control-api.md` §7 | P3-3 |
| P3-5 ✅ (unverified in the field) | VARA-compatible TCP adapter: command port and the data port beside it, the published command set, and the session notifications, built as a *client of the control API* so it has no privileged access to the modem. `VERSION` answers with Aether's name, not VARA's, and `BW2750` is refused; `BW500`/`BW2300` are `OK` only for the bandwidth the station runs (P7-0, beta.15). Off by default. Verified against the test suite's own host client, by hand against the running daemon, and — in Phase 6 — **with Pat 1.0.0 at both ends over the simulated channel**: a P2P B2F session with a 6 kB incompressible attachment, byte-identical on arrival, which found and fixed the called side's `CONNECTED` order. Winlink Express 1.8.5.0 has passed the same bench (2026-09-14) and VarAC 15.0.18 at 500 Hz (P7-0d); every program on the air is tracked in `docs/spec/host-interfaces.md` §7 | P3-4 |
| P3-6 ✅ | **Compression**: deflate on the payload byte stream above the ARQ (not per frame — a 26-byte frame with no history gets *bigger*), negotiated by the connect handshake's capability byte, used only if both stations offer it. Measured 27 % off a short message, 44 % off a 1.5 kB one. **Morse identification**: raised-cosine keying so it does not click, PARIS timing, off by default because only the operator knows what their licence requires. **Beacon**: a `BEACON` unproto frame carrying one callsign, sent at the most robust mode, reported with its SNR and never answered on the air. Since: compression off by default (beta.28 — one lost frame desyncs the session's stream; an integrity check is open); beacons on the tone floor (ADR-0016) and on a timer (`beacon.every`, 10–240 min, beta.67); the end of every session identified (ADR-0017), at most 20 wpm under the US profile, said since beta.67 | P3-5 |
| P3-7 ✅ | `docs/spec/host-interfaces.md` v0.1: the transport, the command set, the notifications, and an explicit table of what is accepted, what is merely recorded and what is refused — so a client can tell the three apart. Says plainly that this is software compatibility only and that an Aether gateway must not be advertised as a VARA gateway | P3-5 |
| P3-8 🔁 | **Adoption & ecosystem track** (from `COMMUNITY-CONCERNS.md`). Done: the daemon releases the transmitter on `SIGTERM` — a gateway killed mid-burst would otherwise stay keyed; a hardened systemd unit (`deploy/aetherd.service`); `docs/user/gateway-kit.md` (headless build, cross-compiling for ARM64, install, checking on it over SSH, Pat/RMS Trimode notes, and the instruction not to list an Aether gateway as a VARA one); `docs/user/frequency-plan.md` (coexistence rules, suggested calling frequencies marked explicitly as a proposal rather than a standard, and an honest note that the busy detector does not yet recognise VARA or ARDOP specifically). Open: bundled Hamlib with an override path, the public gateway registry page, and contacting the Winlink Development Team once there is field data to show them | P3-3, P3-5 |

Risks: Winlink Express quirks (auto-launch path, `REGISTERED`, timing); a gateway advertised
as "VARA" but running Aether would strand real-VARA clients, so listing/coordination with
Winlink is a tracked dependency — build usage first where no central listing is needed
(VarAC, Pat P2P, BBS). Acceptance: Pat, VarAC and Winlink Express complete a P2P message
exchange over the simulator and over a virtual audio cable; a Raspberry Pi runs `aetherd`
as a service for 72 h unattended. Status: over the simulator, met (P6-6, P7-0d); over a
virtual audio cable and the 72 h Pi run, not yet recorded.

### Phase 4 — Production desktop application (weeks 24–36)

Tauri app (or PySide6): setup wizard, main window, diagnostics view, profiles, structured
logging, diagnostic bundle, accessibility pass, Digirig/IC-7300 auto-profiles, error-message
review. Acceptance: a new user installs and completes a Pat/Winlink session with only the
wizard; usability test with 3 external hams.

| ID | Task | Depends on |
|---|---|---|
| P4-1 ✅ | **The station panel, served by the daemon.** Plain HTML, CSS and ES modules with no build step (ADR-0005), served by `aetherd` at `http://127.0.0.1:8515/` with a path-traversal guard, so a headless gateway can be watched from a browser over an SSH tunnel and the desktop shell shows the same files. Status (state, mode, signal above the learned noise floor, a two-minute level chart, counters), Session (connect, disconnect, abort, beacon, send, received text), Log. Dark by design since beta.9, whatever the system setting; light only on request (`data-theme="light"`) | P3-4 |
| P4-2 ✅ | **Settings over the API.** `config.get` / `config.set` with dotted keys, a merge on a copy that is validated before it replaces what is running, an atomic file replace, and `live_keys` so the panel can say which changes take effect now and which need a restart. The Setup panel's hand form (devices, keying port, callsign, copy as TOML) uses them | P4-1 |
| P4-3 ✅ | **The desktop shell** (`app/src-tauri`, Tauri v2): a window around the panel and a supervisor for the daemon. Starts `aetherd`, waits for the control port, attaches instead if one is already running, and on close asks it to stop over the control API — a killed process never runs its release path, and with `rigctld` keying that is a rig left in transmit. First run writes a receive-only configuration. Verified on real hardware on Windows | P4-2 |
| P4-4 ✅ | **The setup wizard.** Five steps with a radio in front of you: callsign; interface profile (Digirig, Icom and Yaesu USB audio, SignaLink) that pre-selects the devices from what the machine reports; a receive-level meter (`audio.level`: RMS and peak in dBFS, clipped fraction, and a sentence saying what to do); a keying test (`ptt.test`, keys with no audio at once — an SSB transmitter keyed with no audio radiates nothing) and a tune tone (`tune`, 1500 Hz at the configured drive, refused rather than deferred while the channel is busy); save. A serial profile saved without a port says so instead of silently writing a receive-only station. The host interface's `TUNE` now does something | P4-2 |
| P4-5 ✅ | **Structured logging and the diagnostic bundle.** Every line carries a UTC timestamp, level, event name, detail and the modem's state; `[log] format = "json"` for a journal or a shipper; `[log] file` because a packaged desktop daemon has no terminal. `diagnostics` returns version, platform, configuration with the token taken out, status, capabilities, devices, audio health and the last few hundred log entries, and never any traffic; the panel has a one-button copy. `config.get` no longer returns the token | P4-1 |
| P4-6 ✅ | **Accessibility pass and error-message review.** A real tab list (one tab stop, arrow keys), lamps that say their state in words and shape as well as colour, live regions where they help and `role="log"` where a live region would read every line aloud, labels on every field, a header that wraps on a phone. Daemon errors at the places a new user hits — missing or misnamed audio device, a device that will not run at 48 kHz, a serial port held by another program, `rigctld` not answering, a port already in use — say what went wrong and what to do | P4-1, P3-3 |
| P4-7 🔁 | **Acceptance.** Open, and not something this repository can close on its own: a new user installing and completing a Pat/Winlink session with only the wizard, and a usability test with three external hams. Done since: CM108 keying (beta.23, untested on hardware), real icons (`tools/make_icons.py`, beta.9), the daemon and panel packaged with the shell (P5-2). Open: a new user's Pat/Winlink session with only the wizard — Setup's numbered flow since beta.10 — and three external hams (W4TGA, ND1J and KE4QCM have run betas on the air, which is not the usability test) | P4-4, P3-5 |
| P4-8 ✅ | **Profiles** (ADR-0011, beta.43): a station's settings as one portable file under a name (`profiles/<name>.aetherprofile`), projected through a settings registry that states every key's scope, bounds and reason (`settings.rs`, `config.schema`); applied key by key with a report (unknown, ignored, invalid, missing hardware — suggested, never chosen); `profile.*` and the Profile bar at the top of Setup | P4-2 |
| P4-9 ✅ | **The panel since P4-1.** The instrument look and artwork (beta.9); Setup as one numbered flow, which a first run opens on (betas .10, .25); the dashboard, Stations and Diagnostics tabs, Compact (beta.14); dial memories, Tune, and a tooltip on every control (beta.26, a rule since); the session banner and chime (beta.46); the Test's progress, the session history and the question before closing a busy modem (beta.58); the Send box — time, ✓ once the other station has all of it (beta.59); the design system, the undockable signal card, Help / About, the rules badge (beta.60); KISS programs in Setup (beta.61); every tab a console — boxes titled inside, help behind a "?", the main thing given the spare height (betas .65, .67); unsaved Setup changes said on every tab, and *Stop calling* (beta.68) | P4-1…P4-6 |

Risks: the wizard's device profiles match on the names Windows and ALSA give USB audio
devices, which vendors change; "Something else" is always offered. Acceptance is human and
external, and the field verification P3-5 still needs is the same session.

### Phase 5 — Release infrastructure (weeks 30–40)

Tag-driven release workflow, NSIS/MSI, Ed25519-signed update manifests, nightly/beta/stable
channels, settings migration tests, rollback, SBOM, code signing (SignPath/Azure), benchmark
regression gate. Acceptance: an upgrade from N−1 to N with settings preserved and a
forced-failure rollback both demonstrated in CI.

| ID | Task | Depends on |
|---|---|---|
| P5-1 ✅ | **One version number.** `tools/release.py check` fails when the daemon, the shell, the installer and the model disagree; `bump X.Y.Z` rewrites all five files and both lockfiles. CI runs the check; the release pipeline runs it against the tag | — |
| P5-2 ✅ | **The installer bundles the daemon and the panel.** `tools/stage_daemon.py` puts `aetherd` where Tauri's bundler picks it up as a sidecar; the panel is a bundled resource the shell locates through Tauri's own resolver. Per-user NSIS installer (no administrator), `.deb`, AppImage. Verified end to end on Windows: install, run, the sidecar starts and serves the bundled panel, uninstall. The first packaged run found the 44.1 kHz trap (a USB codec's Windows default format), so `devices.list` reports sample rates, the wizard warns before saving, the daemon's refusal names the device and the setting, and a daemon that fails to start is explained in a message box instead of a panel that says "not connected" for ever | P4-3 |
| P5-3 ✅ | **The release pipeline** (`.github/workflows/release.yml`): from a tag, the daemon for x86_64 and aarch64 Linux (built on Ubuntu 22.04 so it runs on a Raspberry Pi's Debian 12) and Windows, the desktop application for Windows, Linux and — since beta.22, unsigned — macOS on Apple Silicon (`dmg` and the updater bundle), the daemon for macOS too, an SPDX SBOM, SHA-256 sums, and release notes from Conventional Commits (`cliff.toml`). `vX.Y.Z` is stable, `vX.Y.Z-beta.N` a prerelease, and a nightly runs on a schedule from the default branch into one rolling prerelease. Signed for the updater when `TAURI_SIGNING_PRIVATE_KEY` is set; a branch push saying `[dry-run]` builds everything without publishing (two dry runs green on all five targets) | P5-1, P5-2 |
| P5-4 ✅ | **Settings migration.** The configuration names its schema; an older file is brought forward through an ordered chain on load, backed up beside itself first, and rewritten; a newer file is never read with keys dropped: the daemon starts from the newest copy it can read (`station.toml.bak-v<n>`), keeps the newer file as `.newer-v<m>` and says so (`status.config_note`, beta.57), and refuses only when there is none. `core/aetherd/tests/data/config/` holds files as each released version wrote them, and a test loads every one and checks no key or value is lost — the upgrade promise CI demonstrates from now on | — |
| P5-5 ✅ | **Signed updates and a way back.** The shell checks on start (on the channel `[update] channel` names, set from the panel) and asks before installing; stable never sees a prerelease; every installer it installs is kept locally and *Help > Restore the previous version* runs the kept one without a network. The Ed25519 public key is in `tauri.conf.json`; the private key is on the maintainer's machine and in the `TAURI_SIGNING_PRIVATE_KEY` secret — every release from beta.2 is signed. Since: the updates window (beta.14); an unset channel follows the build, so a beta follows the betas (beta.56; configuration schema 5 turned a beta's `stable` into `beta` once); a restore across a configuration schema puts back the settings the older version reads (`SCHEMA_HISTORY`, beta.57); the uninstaller asks before removing settings, profiles, logs or recordings, keeping them by default (beta.58); Help / About shows the updater and runs its check (beta.60) | P5-3 |
| P5-6 ✅ | **Benchmark regression gate.** `tools/bench_gate.py`: a seeded AWGN sweep of four modes compared with `bench/baselines/gate_awgn.csv` at the 10 % frame-error point; the release pipeline refuses to publish if any mode lost more than 0.3 dB. Measuring the baseline showed QAM16-1/2 0.4 dB behind the pre-ADR-0004 table; a re-sweep of modes 6–10 found it to be two frames in thirty on a grid point, with the other 16-QAM modes unchanged to 0.02 dB (`bench/README.md`) | P5-3 |
| P5-7 🔁 | **Open.** Windows Authenticode through an open-source signing service (`docs/user/install.md` explains SmartScreen meanwhile); Apple signing and notarization (needs a developer account; the `dmg` ships unsigned, untested on a Mac with a radio); the first stable `vX.Y.Z` — every release so far is a `-beta.N` pre-release, so `releases/latest` stays empty by design; an MSI if anyone asks; §9's post-install self-test (not built). Done: the first tagged release (beta.2, 2026-09-14, signed), real icons (beta.9). **The first stable release (the author's decisions, 2026-11-25):** it is `v0.2.0`, cut once two things hold — no change to what goes on the air for four weeks (link protocol 13 has stood since 2026-11-16), and two to three weeks of ordinary use on the air (Winlink Express P2P, a Trimode gateway, VarAC, RadioPost, both bandwidths) with nothing found that needs a code change (speed findings for the rate review do not count). The strangers' install test (P4-7) is not a condition. A stable build answers `VERSION` with `-stable` glued to its number (`Aether HF 0.2.0-stable`: VarAC refuses a plain number). Windows: the author applies to SignPath Foundation's free signing for open-source projects; the stable release does not wait for it, and the install guide keeps explaining the SmartScreen warning until then. macOS ships in it, its notes saying unsigned and not yet tried with a radio. After it, a change to the air protocol goes out as a stable release and a beta at the same time, never to betas alone | P5-5 |

Acceptance as written asks for an N−1 → N upgrade and a forced-failure rollback demonstrated
in CI. The upgrade half is the fixture test in P5-4, with files as released versions wrote
them (beta.53, .55, .60, .61); going back across a schema is the shell's restore (beta.57). The rollback half is exercised by hand — the kept-installer path is a native
installer run, which a runner without a desktop cannot drive — and stays a release-checklist
item in `docs/user/install.md` until it can be automated.

### Phase 6 — Field validation (weeks 36–48, overlapping; in progress: P6-1 … P6-5 done, P6-6 and P6-7 open — the scenario harness, ADR-0042, is where a field report is reproduced before it is fixed)

Local audio-cable tests → two stations ground-wave → NVIS → 500–2 000 km paths → RMS
gateway trial. Every session recorded (WAV + metadata) and folded into the regression
tier. Compare measured throughput to simulator predictions; recalibrate the simulator.
Acceptance: ≥ 20 logged sessions across ≥ 3 channel classes; simulator-vs-air throughput
within 20 %.

| ID | Task | Depends on |
|---|---|---|
| P6-1 ✅ | **Session recordings.** A 48 kHz WAV of what the radio delivered and a JSON sidecar of what the modem made of it — every frame with mode, RV, SNR, offset, decoded or not, control frames described; every event; keying; counters; the operator's notes. `record.start/stop/notes` on the API, a Record button on the panel, `[record] auto = true` for every session on its own. Header and sidecar refreshed every five seconds so a crash leaves files that play | P4 |
| P6-2 ✅ | **Replay and the field regression tier.** `aetherd --replay` runs a recording through the same front end and receiver a live station uses, muted where the transmitter was keyed, and fails if fewer frames decode than did on the day. `field/sessions/` holds the recordings worth keeping; `core/aetherd/tests/field.rs` replays every one on every test run | P6-1 |
| P6-3 ✅ | **The simulated channel and what it found.** `[sim]` joins two daemons over a socket with noise at a set SNR, paced by the clock — the bench reference and the way host software is driven with no radio. `tests/two_daemons.rs` runs two real daemons through a session. Its first run found two engine bugs the deterministic simulator could not: the engine waited for replies from when it handed a burst over rather than when it left the sound card (`PhyTiming.tx_latency_s`), and an acknowledgement accepted during a re-poll was dropped and never retried (`on_tx_done` now tries). Fixed in the model first, then the port, with tests in both that fail without them | P3-3 |
| P6-4 ✅ | **Measured against predicted.** `tools/compare_air.py`: per-mode frame error rate and session goodput beside the benchmark curves' prediction at the same SNR, per channel class, with the 20 % verdict. Calibrating it showed `tx_level` documented 3 dB wrong (the waveform's RMS is the level over √2); the documentation, a test and the simulated channel's noise now agree with the receiver to within 0.5 dB | P6-1 |
| P6-5 ✅ | **The protocol.** `docs/user/field-test.md`: bench first, then the cable, then the air; what a session should carry; how to name the channel class; what to keep. `field/LOG.md` is the twenty rows | — |
| P6-6 🔁 | **The air.** Audio cable → ground wave → NVIS → 500–2 000 km → RMS gateway trial; twenty sessions across three classes; recalibrate the simulator on the disagreements. Human, and not something this repository can do for itself. Bench row 0 is in `field/LOG.md`: the Pat session measured 686 bit/s against 1 059 predicted for the same session size with a real station's latency — the rest is B2F's own round trips, which the simulator's single transfer does not model. VarAC 15.0.18 was tried over `[sim]`: it talks to the adapter (three of its start-up commands were `WRONG` and are now heard; its `VERSION` parser wants three words, which the reply now is) but its ecosystem is 500 Hz — it disables its interface until `BW500` is `OK` and refuses to call at 2300 Hz on a calling frequency — so VarAC needs a 500 Hz waveform — P7-0, with which VarAC pings and connects over `[sim]` (P7-0d, beta.18); on the air, not yet. **Winlink Express 1.8.5.0 passes the bench too**: two instances over `[sim]`, a P2P message with a 6 kB incompressible attachment byte-identical on arrival, 854 bit/s measured against 1 049 predicted (0.81). It found the bug the Pat bench could not: Pat's `MYCALL` happened to match the daemons' configured callsigns, Winlink Express's did not, and `MYCALL` had never reached the modem — now it does, in the model and the core (`callsigns.set`, `connect` with `callsign`). Both benches are rows in `field/LOG.md`. **The first radio-to-radio test ran 2026-09-17** (40 m, 500 Hz, mobile ↔ home): the link established and carried data both ways, but held a clean session only once in six — a compression-stream desync on the lossy path (compression off by default since beta.28; an integrity check is open) is the finding — the large frequency offset on the mobile's frames proved a noise-trigger artefact (beta.27 stops reporting it) — with the action list and the next-test protocol in `field/OTA-FOLLOWUPS.md`. **The ND1J Test sessions (2026-09-25, ND1J in Senoia ↔ KK4ODA near Northlake Mall, Atlanta; 40 m and 80 m)** found the tone bursts overrunning the key watchdog — the cut frame pinned the link to the floor — and the Test's ladder never reached: ADR-0017 (beta.58). On the air since (analyses in `field/` and the ADRs): the FTDX10's scope, 2026-09-14 — the key released before the card's last quarter second, retries in pairs (betas .7, .8); an idle band through the rig's AGC (beta.17); OTA-2, 300 ft on 40 m, 2026-09-17/18 (`field/OTA-2-FINDINGS.md`: control-frame confidence and the sent-frame record, beta.32; the busy detector reworked, betas .35–.41); the scope during *Set drive*, 2026-09-19 (a hole early in every burst: ADR-0010, beta.42); the first 10-mile test and W4TGA, 2026-09-23 (a spur latching busy, the receiver's bank rows computed once, the session banner and chime: beta.46; the weak-signal plan); ND1J's 7.082 MHz Test and chat, 2026-09-25 (ADR-0020, beta.63; ADR-0022, beta.66); seven sessions with KE4QCM on 7.082 and 3.590 MHz, 2026-09-25 (ADR-0023, beta.68). The count: 22 air rows in `field/LOG.md` beside three bench rows — the 2026-09-17 mobile test, and 21 sessions with W4TGA, KE4QCM and ND1J from 2026-09-23 to 26 folded in with `field_ingest.py` on 2026-09-26, classed by the author (Good, Moderate, Poor: all three classes). Still owed: the simulator-against-air comparison (`tools/compare_air.py`) for the 20 % criterion, and recordings in `field/sessions/`, which holds none, so the field tier passes empty | P6-1…P6-5 |
| P6-7 🔁 | **On-air crowdsourcing.** *2026-09-16: (b), (c) and (d) built in one commit (beta.23) — the Test session, `[operator]` in Setup and every sidecar, the path length, `pin_mode` and stranded-frame re-encoding (model first), the Contribute link, `tools/field_ingest.py` and `bench_link.py --replay`, which has since priced a real path (ADR-0020: ≈ 350 bit/s where the link ran 73–86). The loopback's short 64-QAM rungs (OFDM modes 12, 13; rungs 18–19 now) remain P9-1's. 2026-09-25: the Test runs probe → call → message → **ladder** → file → disconnect, the message sized from how the other station hears this one (ADR-0017, beta.58), and its pinned rungs no longer teach the receiver's controller (ADR-0020, beta.63). Open: (a) as amended, (e), and the volunteers' sidecars — ND1J's Tests are not yet in `field/paths.csv`.* The one thing no bench can give is how each mode behaves on real paths, per channel class, and what the receiver's SNR estimate means there — so every volunteer contact should leave a sidecar the bench can replay, with no effort from the volunteer. (a) The author's station unattended — `[regulatory] control = "automatic"`, `answer_only`, auto-recording on — at agreed times inside a §97.221(b) sub-band (the frequency plan's 3.590, 7.101, 10.141 (500 Hz), 14.107 MHz …) or on 6 m (50.690 MHz). Not on a 500 Hz calling frequency outside them — every Aether emission is over 500 Hz by the wider reading (ADR-0018), so §97.221(c)'s answer is not available — and no beacon schedule: `beacon.every` is refused under automatic control (§97.203(d)) and on answer-only. (b) A **Test session** — one control-API method and a panel button — that runs a fixed sequence and records it: Probe (both directions' SNR, ADR-0006), a 2 kB message, a 16 kB file, and a **mode ladder** of short bursts pinned at each mode from the floor up until three fail: real FER against measured SNR per mode on a real path; the sidecar gains the volunteer's grid, rig, power and antenna, and the path length from the two grids. (c) A submission path with no infrastructure at first: the diagnostics bundle grows a *Contribute this session* action (sidecar always, audio opt-in) that opens a pre-filled GitHub issue or an email; `tools/field_ingest.py` folds submissions into `field/LOG.md` and a per-path CSV; a hosted collector only when the volume asks for it. (d) The use: `bench_link --replay <sidecar>` runs the model's engines against the recorded SNR trace and failure pattern, so every controller change is judged on real paths; per-class penalties fitted from real ladders (the on-air equivalent of `channel_thresholds`); the SNR estimator checked against what the ladder decoded; acquisition misses and false-busy on real noise; and the open question of ADR-0008 (a 64-QAM first burst on a clean loopback) answered with hundreds of first bursts. (e) Honest and safe: volunteers run the beta through the wizard (which is also the three-hams item), the sequence sends only test bytes, and the aggregated curves and a heard map are published back to them | P6-6, P7-1 |

### Priorities from 2026-09-15 — done or overtaken

*Overtaken 2026-09-23 by the weak-signal plan below, and since 2026-09-24 by field testing of
the daemon as it is.*

Decided with the author after beta.14. **Aether FM and the phone are on the back burner** (Aether FM taken off it on 2026-11-13: Phase 10);
the modem itself comes first, and the 500 Hz waveform comes first of all, because it is the
bandwidth P2P contacts are made in — VarAC's calling frequencies are 500 Hz and it refuses
anything else there — so on-air testing with other stations needs it before it needs
anything else. Every item is model first, benchmark curve second, port third; the air
(P6-6) runs alongside all of it and each item wants a row in `field/LOG.md`.

| Order | Item | Why now |
|---|---|---|
| 1 | ~~**P7-0** the 500 Hz waveform~~ | done 2026-09-15 (betas .15, .18) |
| 2 | ~~**P7-1** the link probe~~ | done 2026-09-15 (ADR-0006, beta.16) |
| 3 | ~~**P9-2** a faster start from the connect frames' SNR~~ | done 2026-09-16 (ADR-0007, ADR-0008, beta.19) |
| 4 | ~~**P9-4** modes below 200 bit/s~~ | done 2026-09-16 (ADR-0009, beta.20); superseded 2026-09-24 by the tone floor in both bandwidths (ADR-0013, beta.52) |
| 5 | **P9-1** the A/B bench against registered VARA at the audio level | tool built 2026-09-16 (beta.24); `bench/ab/results.csv` still empty — the author's runs |
| 6 | **P9-3** sparser pilots, a short prefix, 2 750 Hz | open; after the P9-1 runs |
| 7 | ~~**P9-5** time diversity~~ | paused 2026-09-24 (an experimental opt-in if built) |
| — | **P6-6** the air | continuous; P7-0 is out, VarAC on the air not yet |

Small things for the gaps between: ~~CM108/GPIO keying~~ (done 2026-09-16: `[ptt] kind =
"cm108"`, the DRA/URI/RA-40 class by their USB ids, untested on hardware), three hams through the wizard
(human), Authenticode signing (needs a certificate) and Apple signing/notarization (needs a
developer account; the macOS dmg ships unsigned and untested on hardware), ~~the panel's SNR
history surviving a reload~~ (done 2026-09-16, beta.23). **Host benches (human, scratch copies
under `C:\Dev\AetherBench`), both done 2026-10-07:** ~~Winlink Express P2P again at 500 Hz and
on the engine as it is now~~ (`host-interfaces.md` §7: `BW500` from its bandwidth setting
comes back `OK`, three 6 kB messages byte-identical, a 2300 Hz station moved to 500 for the
program's session; Winlink Express proposes nothing to an SSID, so the two ends need two plain
names); ~~**RMS Trimode with RMS Relay over `[sim]`**~~ (§7: a Winlink Express client completes
a B2F session through an Aether-fed Trimode; ADR-0051 came out of it). Still true: a *public*
RMS gateway on Aether is the Winlink Development Team's call, not ours — the bench proves the
modem side; the policy conversation is separate. **Back burner:** Phase
8 (the phone); Phase 10 (Aether FM) until 2026-11-13.

### The weak-signal plan from 2026-09-23 — what is left, in order

Decided with the author after the first 10-mile test and the sessions with W4TGA. Those
sessions ran their data at mode 0 — the slowest 2300 Hz mode — at −4 to +2 dB and still lost
about 40 % of the frames: the session had not started too high, the table has nothing below
mode 0, and mode 0 needs about +2 dB on ITU Good against −5.2 on AWGN (the per-class 10 %
crossings `bench_link.channel_thresholds` reads from `phy_fer.csv`; +1.2 Moderate, −0.3
Poor; the 500 Hz floor's mode 0 −2.0 on Good). VARA HF's published v4.3 speed-level table
puts narrowband noncoherent FSK at the bottom (18–175 bit/s; the two lowest levels the same
in every bandwidth), a few carriers in the middle and the full band only at the top.
Aether's frames, as transmitted with ADR-0004's peak reduction, measure 5.9 dB (PSK) and 7.5 dB (QAM) at their
highest sample (`bench/baselines/peak_to_average.csv`, `tools/bench_peak.py`; 10.6 without
the reduction): a steady tone would put about 6 dB more average power on the air from the
same peak. The benches compare modes at equal *average* power while a transmitter's ALC
limits *peak* power — the author's 50 W setting gave 8–10 W average — so neither
concentrating the power nor a steadier envelope has ever been counted.
On the link bench, starting lower changed no 2300 Hz outcome and cost time; at 500 Hz a
margin sized for fading carried the marginal cases (Moderate 0 dB 2/20 → 19/20, Good 3 dB
13/20 → 20/20) at 2–3× the time on a clean channel, and starting at mode 0 alone made Good
worse (7/20) — the lever is knowing the channel, not the first mode.

The rule stands: VARA is a black box; its public documents describe an architecture, not
numbers to copy. Every design below comes from public standards and open literature, is
built in the model first, and ships only with its curve on Good, Moderate and Poor.

| Order | Item | Done when |
|---|---|---|
| 1 | ~~**P9-6** trustworthy benches~~ | done 2026-09-23: the floor bug fixed, the fading pipe within a fifth of the real modem at six spot checks, every curve readable at equal peak power. Open (ADR-0020 §4, ADR-0043): the pipe decodes any redundancy version alone, where through the real modem RV 1 and 2 decode alone at no SNR and RV 3 only where it carries every systematic bit — so the bench cannot price a lost acknowledgement; the sender's order is now 0, 0, 2, 3 |
| 2 | ~~**P9-7** a start that assumes a fading path~~ | done 2026-09-24 as **holding the link** (ADR-0012): the start was not the problem on the calibrated bench; the link timeout, silence and a trampled ACK were. 500 Hz from 0 dB up 30/30 on every channel, −4 dB 27–30/30 (10/30 before); 2300 Hz unchanged. Marginal paths have been on the air since (ND1J on 80 m, ≈ 0 dB one way, 2026-09-24/25; KE4QCM, control frames at −1 to −9 dB, 2026-09-25) and lost sessions two ways the fading pipe cannot show — the key watchdog cutting tone bursts (ADR-0017) and a TURN repeated over a tone-floor answer (ADR-0023). Owed: such a path with beta.68 |
| 3 | ~~**P9-8** the tone floor~~ | done 2026-09-24 (ADR-0013, model then port): the gate passed by 7.7 and 8.5 dB on Good and Moderate (6.0 AWGN, 11.5 Poor) at 36 bit/s; 2 300 Hz sessions complete down to −14 dB on the fading pipe, where nothing below −4 did. On the air since 2026-09-24/25 in both bandwidths (ND1J): six 5.36 s tone frames outran the 30 s key watchdog until ADR-0017 (beta.58). Owed: logged rows and a replay. Open: one two-daemon run on a macOS CI runner had the receiving station acknowledge four seconds into a tone burst and trample its second frame (1 of 2 runs there; not reproduced in 6 local runs or the re-run) — CI now keeps the audio of a failed two-daemon run, which is what it takes to replay it |
| 4 | ~~**P9-9** middle modes — **fast tones** on the 2 300 Hz air~~ | done 2026-09-24 (ADR-0014, model then port, beta.53): the floor's frame with its data at 50 and 100 Bd — 76, 112, 157 and 228 bit/s as rungs 2–5 of the wide ladder, one detector for every kind; the gate passed by 5.2 and 5.5 dB on Good and Moderate at a higher rate than BPSK ⅕, and sessions on the fading pipe run two to three times faster from −6 to −2 dB, nothing slower. On the air 2026-09-24/25 (ND1J, 80 m): rung 2 decoded 9 of 9; rung 3 (tone50-75) failed at ≈ 0 dB on the NVIS path — open (ADR-0017 §4). What was planned: the curves show the gap (tone-36 at 54 bit/s, −17.3 dB; the first OFDM rung at 197 bit/s, −5.1 dB) and a candidate that more than fills it: the tone floor's 16-FSK at 50 and 100 baud (800 and 1 600 Hz wide). Genie timing, 40 frames a point: 72, 108, 143 and 215 bit/s at −15.6, −14.7, −13.1 and −11.2 dB on AWGN; the 215 bit/s kind beats BPSK ⅕ by 6.1 / 6.3 / 5.2 / 3.7 dB on AWGN / Good / Moderate / Poor. Gate: through the detector, ≥ 3 dB over the OFDM rung it displaces at equal rate on Good and Moderate, and session throughput on the fading pipe up from −10 to 0 dB with no class worse elsewhere |
| 4b | ~~**P9-10** middle modes on the 500 Hz air — **four tones at 100 Bd**~~ | done 2026-09-24 (ADR-0015, model then port, beta.54; asked for ahead of P9-5, because P2P contacts and VarAC's calling frequencies are 500 Hz): the floor's frame with four data symbols a slot on four tones 100 Hz apart, inside the floor's 400 Hz — 76 and 112 bit/s as rungs 2–3 of the narrow ladder; the gate passed by 4.2 and 6.9 dB on Good and Moderate against QPSK ⅓ at its rate, and 500 Hz sessions on the fading pipe run 1.3–1.7 times faster from −8 to 0 dB, nothing slower; no floor-boundary cap at 500 Hz. Found on the way and fixed on both airs: a strong frame of one air's middle kinds was taken by the other air's detector for a frame of another kind — a sync symbol holding another strong tone now contradicts a frame. On the air 2026-09-25 in ND1J's fifteen-rung Test ladder on 7.082 MHz (ADR-0020); its rungs are in that sidecar, not yet in `field/ladders.csv` |
| 4c | ~~**P9-11** calls, probes and beacons on the tone floor~~ | done 2026-09-24 (ADR-0016, model then port, beta.55; the author asked whether the start was still optimistic — it was, before anything is known of the path): a call's first try, every probe and every beacon go out on the tone floor, 14 dB below the OFDM robust mode they used; a call alternates families from there, a probe is answered in its own family. On the fading pipe a probe is answered down to −12 dB on every class (none below −4 dB before), a weak path connects in 11 s instead of 20, and a strong path's handshake costs 11 s instead of 3. The floor's SNR reading tops out near +17 dB (+5 on ITU Poor), so a session seeded from it starts again from its first ordinary burst. On the air in every session since beta.55; on ND1J's 7.082 MHz path the floor's readings sat 1–3 dB under the OFDM ones (ADR-0020 §4); a TURN now waits long enough for a floor answer (ADR-0023) |
| 4d | ~~**P9-13** the 500 Hz rung between the four-tone kinds and OFDM~~ | done 2026-10-20 (ADR-0080, ADR-0081, model then port, beta.117; report 12 §18.4 sized it, the author asked for it as the change that adds most speed on the testers' paths): not spread tones or an interleaver but a receiver — the four-tone kinds read each tone's level from the data, which moves rung 3 by 0.4–1.5 dB on the fading classes — and `tone4x100-93` at rung 4 in the place of QPSK ⅓: 134 data bit/s from −2.2 dB on Moderate and −3.8 on Poor (the target was −1 and −2). Link protocol 10. On the fading pipe nothing is slower than beta.116 and 500 Hz sessions from 0 to +2 dB on the fading classes run 8–20 % faster |
| 4e | ~~**P9-14** fast fading and partial failures~~ | done 2026-10-20 (ADR-0082, ADR-0083, ADR-0084, model then port; the three items ADR-0081 left open): the OFDM receiver weighs its pilots' neighbours by how fast the channel moves, so on ITU flutter the SNR reading follows the path and 16-QAM ½ decodes at +10 dB at 500 Hz (6 → 18 of 20); the tone detector no longer refuses a frame all three of whose sync blocks hold it for contradictions under half its own level (four-tone frames on flutter at +3 … +9 dB 52–58 → 60 of 60); and the rate controller weighs a burst that lost fewer than half its frames by the share lost — thresholds per channel class, measured with the class known, lost 5–47 %. The harness A/B found one more (ADR-0085): a stranded frame is re-encoded at the most robust rung of its new family, not at the recommendation. On the harness, all 56 scenarios × 2 draws against beta.117: 112 of 112 pass, air −6.5 %, Tests' file rate ×1.14. No wire change |
| 4f | ~~**P9-15** a stuck frame in pieces~~ | done 2026-10-21 (ADR-0086, model then port, link protocol 11; what P9-14 left open, the author's request): a stranded frame whose body fits no rung up to the recommendation goes in pieces — a DATA frame's `FRAGMENT` flag and two header bytes (offset, last) — at the rung of the recommendation's family that cuts it into the fewest, the most robust of those; only below the other station's own last recommendation and after the copy the receiver combines with every one it holds. Pieces go in transmissions of their own at RV 0, and the receiver acknowledges the block once whole. `80m-agc-carrier-outside-500`'s own draw, which failed beta.118's release CI: 12 of 12 runs (ADR-0085 11 of 12); the model's path refusing rungs 3 and up delivers 1 kB in 430 s where nothing arrived; harness 112/112, air +0.3 %; the link bench identical |
| 4g | ~~**P9-16** the rate controller on an NVIS path~~ | done 2026-10-21 (ADR-0087, model then port, no wire change; the author's request): the floor's SNR reading cannot tell a dispersive path from a quiet one at a few decibels, so the tone receiver reads the echo on the floor's own frames — the neighbouring symbols' tones inside a symbol — and the controller keeps off the rungs it breaks (500 Hz rungs 3–4 above 0.0038, 2 300 Hz rung 5 above 0.0073, measured by `tools/bench_echo.py`). ITU disturbed NVIS through the real modem: 1 kB at 500 Hz −17 %, 4 kB −3/−4 %, 4 kB at 2 300 Hz −8/−10 %; paths without a long echo unchanged; a bin another signal holds is left out (an RTTY station in the span had read as an echo); harness 112/112, air −1.1 %, the NVIS scenarios −4.4 % |
| 5 | ~~**P9-5** time diversity~~ **paused** | paused 2026-09-24 by the author's decision: a nice-to-have, built — if at all — as an **experimental mode an operator turns on**, off by default, once the daemon as it is has been tested on the air. The first look is recorded in the P9-5 row below |
| 6 | **P9-1** the A/B against VARA through the channel cable | the tool is built (2026-09-16, beta.24) and P9-8 is in; `bench/ab/results.csv` holds no run yet — the author's runs, four virtual cables |
| dropped | **P9-12** a spread-tone floor — **dropped** | dropped by the author on 2026-12-25 (the sweep of items discussed but not built). It had been an option since 2026-09-24: built only if the air shows the 400 Hz floor losing to selective fading, or to a carrier parked on it, where a wider signal would have got through. The P9-12 row below has the design space and the gate |
| — | **P9-3** the top end after these; **P6-6** the air throughout | |

Dropped by decision: making the 500 Hz floor frames the bottom of the 2300 Hz table. The tone
floor does that job better and in both bandwidths, and the 2300 Hz receiver would pay about
three times its CPU for the narrow floor's detector (0.32× against 0.09–0.10× real time on the
author's mini PC). Folded into P9-8: sturdier acknowledgements — they travel in the tone floor
when the link is weak; if P9-6 finds two decibels or more for free in lower-peak control
frames, that small step joins P9-7. P9-8 shipped in beta.52 and took ADR-0009's OFDM floor off
the 500 Hz air; weak paths use the tone floor in either bandwidth.

---

### Phase 7 — The 500 Hz waveform and the link probe (done 2026-09-15, betas .15–.18)

The bandwidth P2P contacts are made in, and the probe those contacts start with. The FM
foundation this phase was first named for is Phase 10 now.

| ID | Task | Depends on |
|---|---|---|
| P7-0 ✅ | **The 500 Hz waveform**, ahead of FM. ADR-0002 anticipated it (12 carriers); VarAC's ecosystem runs on it and refuses to operate at 2300 Hz on a calling frequency, so VarAC support is this and nothing else (`host-interfaces.md` §7). Model first: numerology, modes and benchmark curves; then the core, the mode table in the air-interface spec, `BW500` accepted, and the bandwidth carried in the connect handshake so the two stations agree. One rule shapes it: in the US an automatically controlled station may use 500 Hz *outside* the §97.221(b) segments only to **answer** (§97.221(c)), so the daemon needs an unattended, answer-only mode — no calls, no beacons — and `docs/user/frequency-plan.md` §3 says why | — . **2026-09-15: a–c done** — model (`frame/modes.py` `NARROW`, ten modes from QPSK ½, 32 chips at 0.25, threshold 0.56, bandwidth bits in the handshake; `bench/baselines/phy_fer_500.csv`: −5.2 dB floor on AWGN, the wide floor's, ≈ 2 dB worse on ITU Good), port (`aether-phy` tables per waveform, bit-exact vectors; `aether-link` thresholds from `PhyTiming`; `aetherd` `[radio] bandwidth = 500`, `answer_only`, `BW500`, recordings and replay know the waveform; two daemons complete a 500 Hz session). **d done 2026-09-15**: VarAC pings and connects over `[sim]` at 500 Hz; the air with a VarAC station remains, with P6-6. Since ADR-0018 (beta.60) the gate measures each emission and takes the wider reading of §97.3(a)(8) — the narrowest, the tone floor, is 551 Hz — so no Aether emission is a §97.221(c) answer, and an automatically controlled station runs only inside the (b) sub-bands and on 6 m. `answer_only` stays the switch for no calls, probes, beacons or tests; `[regulatory] control` says whether a station is automatic (schema 6 set it once for files with `answer_only = true`). The narrow table is now a fifteen-rung ladder (ADR-0009, 0013, 0015) |
| P7-1 ✅ | **A link probe.** The one user-facing thing the VARA HF / VARA Chat benchmark found that the dashboard could not give without a new air frame: a short unproto exchange that reports the SNR in *both* directions without a session — the caller sends a probe addressed to a station, the station answers with the SNR it heard, and the caller's panel shows both. It is a beacon with a destination and an answer, so the rule that shapes P7-0 holds for it too (an automatically controlled station answers only where the gate allows — inside the (b) sub-bands, ADR-0018). Model first, an ADR for the frame, `probe` in the control API, and a Probe button beside Beacon on the Session tab. **2026-09-15: done** (ADR-0006; `PROBE`/`PROBE_ACK`, sixteen-byte body, one frame and one answer, answered only when idle; model first, then `aether-link`, `aetherd` (`probe` in the control API, `probe`/`probe-answer` frames, the stations heard), and the panel's Probe button beside Beacon with the answer, or its absence, beside it). Not in the VARA adapter: VARA's published command set has no `PING` (the `PING`/`PINGACK` vocabulary is ARDOP's), and VarAC's ping is a short session over `CONNECT`, which the adapter already serves | P7-0 |

---

### Phase 8 — Aether on a phone (back burner, by decision on 2026-09-15; the box before the app)

VARA's other limit besides its licence is that it lives on a Windows PC. The obvious analogy
— a phone talking to a KISS TNC the way APRS apps talk to a Mobilinkd — does not apply: KISS
is a *frame* interface to a modem that makes its own sound, and Aether **is** the modem. So a
mobile Aether puts the modem in one of two places, and the first is mostly built already.

The two share one design rule: **the phone application talks to the control API of
`docs/spec/control-api.md`, wherever the modem runs.** Built for the box, the same
application works unchanged when the modem later runs inside the phone.

| ID | Task | Depends on |
|---|---|---|
| P8-1 | **The Aether TNC box.** `aetherd` headless on a Raspberry Pi Zero 2 W / Pi 4 (the gateway kit's target already) with a Digirig or the rig's USB codec and keying, on a battery, and the phone as the *application*: the panel is already served by the daemon and already works at phone width, and the VARA-compatible port is what the mobile Winlink clients that speak to a networked VARA modem connect to. Deliverables: a Pi image as a release target (the daemon archive plus first-boot configuration and the wizard over the panel), a **Bluetooth transport** for the control and host interfaces (RFCOMM/SPP beside TCP, so no Wi-Fi is needed in the field — this is what makes it feel like a Mobilinkd), power measurements, and `docs/user/mobile.md` | P6-6, P3-8 |
| P8-1 status | **Step 1 built 2026-12-25 (the author's design review, his nine answers): no Bluetooth and no Pi image.** An iPhone has no Bluetooth serial and Safari cannot open a socket, so the phone side is the panels in the phone's browser over Wi-Fi (the box's own network unless a known one is in range). `core/aether-box` is the passcode door (PBKDF2, a 30-day cookie, port 80 to Aether's panel and 8080 to the RadioPost client's, both on loopback) and the phone watch (10 minutes without a phone: stop answering and beaconing, back on when one returns); `deploy/box/install.sh` installs from the releases on Raspberry Pi OS Lite (64-bit); `aetherd --release-ptt` runs before start and after any stop. Owed: the Pi 3 / Zero 2 W bench, power, and the air. `docs/user/box.md` | |
| P8-2 | **A phone application for the box.** Thin: the panel's screens as a native or Tauri 2 mobile app over the control API — connect, session, setup, log, recordings — plus what a phone adds: a station list, notifications when a call comes in, and hand-off to a mail client. Android first; iOS follows once the Bluetooth transport is settled, since iOS constrains what a browser tab may hold open | P8-1 |
| P8-3 | **The modem inside the phone.** The Rust core already cross-compiles (it is built for aarch64 Linux); the DSP is well within any current phone. What is new is the I/O: audio through USB-C to a Digirig Mobile or an IC-705/FTDX10 codec (Android's USB audio class; `cpal` over Oboe/AAudio, with the latency and backgrounding behaviour measured, not assumed), keying through a USB-serial driver in user space or VOX, and the same application from P8-2 talking to the daemon in-process. Android is achievable; iOS has no user-space serial, so keying there is VOX or CAT over Bluetooth, and that decides whether it is worth doing at all | P8-2 |

Acceptance: a Winlink session from a phone with no PC involved — first with the box, then
with the phone alone on Android — logged in `field/LOG.md` like any other.

---

### Phase 9 — The modem's second rung (in progress, in the weak-signal plan's order: P9-2, P9-4, P9-6…P9-11 done — P9-4 superseded by P9-8 —; P9-5 paused; P9-1's runs and P9-3 open; P9-12 dropped 2026-12-25)

The first modem was built to be *comparable*: robust choices everywhere ADR-0002 had a choice
(25 % pilot overhead, a 6 ms cyclic prefix, mode 0 for every first burst). Each of those was
a deliberate deferral with a measurement named as the condition for revisiting it. This phase
is those measurements and what they license — after Phase 6 has said how the first modem
does on the air, because a second rung built on the simulator alone would be built on the
same guesses.

Measurement comes first: nothing below is adopted without a committed curve that shows it
paying for itself on **ITU Good, Moderate and Poor**, not only on AWGN (`bench/README.md`
records why P2-6 was measured and *not* adopted; the same standard applies).

| ID | Task | Depends on |
|---|---|---|
| P9-1 🔁 | **The A/B bench: VARA HF through the same channel, black box.** *2026-09-16: the tool and the protocol are built — `tools/channel_cable.py` (the model's channel between four virtual cables, 3 kHz-referenced SNR, `--auto-level`), `bench/ab/README.md`, `results.csv`, `tools/ab_summary.py`; the runs need the author's evening and three more VB-Audio cables. `bench/ab/results.csv` holds no run yet.* The one way to settle "comparable or better" before the air does: the same calibrated channel, the same SNRs and ITU profiles, the same Winlink messages, at the **audio level**, for both modems. A real-time channel tool (`tools/channel_cable.py`: the model's streaming simulator between virtual audio cables (four: two per direction), with the noise set by the same 3 kHz-referenced SNR the benches use) so that either modem's transmit audio passes through the identical impairment and out the other side. Aether is measured the same way rather than over `[sim]`, so the comparison shares every step of the path. The author runs their registered VARA copies at both ends; this repository holds the tool, the protocol and the results, never a byte of VARA. Goodput per SNR per profile for both, in `bench/ab/`, then the same two modems **alternated on one on-air path within minutes of each other**, logged in `field/LOG.md` | P6-4 |
| P9-2 ✅ | **A faster start** — done 2026-09-16 (ADR-0008; the faster *climb* ADR-0007 the same day)**.** Every session begins at mode 0 and climbs (0→2→4→6→9→10 in six bursts on the bench): ten seconds of a short message spent proving what the connect frames already measured. The CONNECT_ACK carries the SNR the called station measured on the request (a byte, 3 kHz-referenced, as `metrics` reports it), the caller starts at the rate controller's recommendation for it less two steps (`first_mode_back`; one step cost +17 % on Poor at 8 dB narrow — ADR-0008), and the request's own SNR is measured on the acknowledgement for the called station's first burst. Model first (`engine.py`, `rate.py`), the frame format in `air-interface.md`, then the port; the gain is a bench number before it is a claim. Amended by ADR-0016: a seed from a floor call is a lower bound, re-seeded upward once from the first clean ordinary burst | P9-1 |
| P9-3 | **Peak throughput: the deferred ADR-0002 experiments.** (a) **Sparser pilots** — every 8th carrier and a pilot symbol every 4th, ~13 % overhead instead of ~34 %, which ADR-0002 deferred until Poor-channel curves existed to compare against; they exist now. (b) **A shorter cyclic prefix** for everyday paths — the 6 ms prefix covers ITU Poor with 3× margin and NVIS's 7 ms is already the extended-CP option; a short-CP option for Good/Moderate paths, negotiated at connect. (c) **2 750 Hz** — 68 carriers, the bandwidth Winlink Express asks for first and VARA's widest, ~20 % more air; the handshake's bandwidth bits exist (P7-0b); `BW2750` accepted. Under ADR-0018's wider reading the 2 300 Hz air occupies 2 496–2 520 Hz, so 68 carriers would measure ≈ 2.95 kHz, over the 2.8 kHz §97.307(f) allows for HF data: it must be measured with `make_occupancy.py` and fit inside the gate first (fewer carriers, a steeper edge), or it is not a US waveform. Each is an ADR amendment with its curves, and each is a separate mode-table entry so that nothing already fielded changes underneath a station | P7-0 |
| P9-4 ✅ | **The floor: modes below 200 bit/s** — done 2026-09-16 (ADR-0009) — **superseded 2026-09-24 by the tone floor** (P9-8, ADR-0013, beta.52), which took this family off the 500 Hz air. The narrow air gained a *floor frame family*: two layouts behind an eight-symbol preamble of their own twelve-carrier PN sequences (136 symbols, 4.2 s, for data and connect; 72, 2.2 s, for control) and three modes below the former table — QPSK 1/10 and ⅕ on the floor frame (19 and 41 bytes), QPSK ⅓ on the ordinary one — with control frames on the floor layout while the link runs a floor mode, a connect request that alternates families after two unanswered tries, one family per burst, HARQ buffers that remember their mode, the all-zero block refused, session 0 never assigned. Measured through the real modem: the floor frame is acquired 19/20 at −12 dB where the two-symbol detector stopped at −9, decodes 20/20 at −11 (16/20 at −12), and a session completes at −10 dB AWGN where nothing connected before (−5.5 dB); on ITU Poor the floor frame decodes 14/20 at −8 dB against the old mode 0's 18/20 at +2. Curves in `bench/baselines/floor_500.csv` and `phy_fer_500.csv`. Not built, by decision: the DSSS/FSK "emergency" concept of the first design — a JS8-class mode (2–5 bit/s below −20 dB, thirty-second frames, non-coherent MFSK) is a different waveform, not a mode of this table, and stays a question for the field. Of what was left for later: re-encoding a stranded frame was built 2026-09-16 (`frames_reencoded`, beta.23); the floor's session grid and a wide floor family are moot; P9-5 is paused | P7-0, P9-1 |
| P9-6 ✅ | **Trustworthy benches** — done 2026-09-23 (`bench/README.md` has the numbers): the pipe's floor bug fixed in both pipes with a test each, the control frames judged at their own measured thresholds (`floor_500.csv` gained Moderate, `floor_2300.csv` is new); the fading pipe (`aether_model.link.fading`, `tools/calibrate_fading.py`, `bench_link.py --fading`) within about a fifth of the real modem run with one continuous fade per session (`--backend phy --continuous`) at six points, where the logistic pipe had been two to three times pessimistic at low SNR — it also centred each 10 % point as a 50 % one; and the equal-peak-power view (`tools/bench_peak.py`, `peak_to_average.csv`: PSK 5.9 dB, QAM 7.5 dB as transmitted; `bench_link.py --peak`). What was planned: (a) The link bench's lossy pipe never set a delivered frame's family, and the engine rightly drops a floor-mode frame whose flag disagrees with its mode, so every simulated 500 Hz session that reached the floor failed — found 2026-09-23; ADR-0009's session numbers came from the real modem and stand — and it judged every control frame at mode 0's threshold rather than its own. Fixed in the model and in the port's pipe, with a test each. (b) **A fading pipe**: the SNR each frame sees drawn from a Watterson two-path process per ITU class, so a lucky reading on the connect frame and a fade lasting several frames happen as they do on the air, each frame judged at its effective SNR through a mapping calibrated to the measured per-class FER curves, and spot-checked against `--backend phy`. (c) **Equal peak power**: every frame family's peak-to-average ratio as transmitted, and the benches able to report thresholds and sessions at the same transmitter peak power — the ALC's view — beside the average-power one | — |
| P9-7 ✅ | **Holding the link on a fading path** — done 2026-09-24 (ADR-0012, model then port). Measured on the fading pipe, starting lower buys no reliability on either air and costs time, so ADR-0008's start stays; every failed session ended in a link timeout, from three causes, each fixed: the timeout spans four whole exchanges at the family in use (113 s on the floor), an unanswered burst steps the sender's mode down two, and the acknowledgement waits for the frame its preamble announced instead of trampling a floor frame it took for an ordinary one. What was planned: Sessions start at the margin a fading path needs (the measured per-class penalty over AWGN) and relax toward today's only once the frame-to-frame SNR shows a steady channel; the learned margin of ADR-0007 takes over after that. A shorter first burst is measured again beside it. Model first, the fading pipe and the real modem as judges, then the port and a beta | P9-6 |
| P9-8 ✅ | **The tone floor** (ADR-0013) — done 2026-09-24, model then port: 16-FSK at 25 Hz, 40 ms symbols, a constant envelope at the OFDM frames' peak, three Costas sync blocks naming kind and RV; `tone-24` and `tone-36` are rungs 0–1 of both ladders and `tone-control` the floor's control frame. On the air (ND1J, 2026-09-24/25) six 5.36 s tone frames made a 32 s burst against the 30 s key watchdog; the cut frame counted as a failure and held the link on the floor from beta.52 until bursts fit the key (ADR-0017, beta.58). What was planned: a steady-envelope multi-tone FSK frame family, the same in both bandwidths, carrying calls, answers, acknowledgements and the slowest data — tens of bit/s to about 200. Designed from public sources: MIL-STD-188-141's 8-FSK automatic link establishment, the published FT8/FT4 design and its synchronisation on a fixed tone pattern, and textbook noncoherent FSK detection with soft decisions into Aether's LDPC. A call in the tone floor is heard by a station of either bandwidth, which then negotiates. Model, then the equal-peak-power curves (the gate in the plan above), then the link layer, then the port within the receiver's CPU budget on a modest PC, then a beta and the air | P9-6 |
| P9-9 ✅ | **Middle modes: fast tones** (ADR-0014) — done 2026-09-24, model then port, beta.53: not frames of their own, as planned below, but the floor's frame — its sync blocks, its 5.36 s, its code rates — with two or four data symbols a slot, so the floor's detector finds every kind and the link layer keeps one floor frame length; link protocol 3, configuration schema 3. Planned 2026-09-24: built because the equal-peak-power curves of P9-6 and P9-8 show the gap: the tone floor at 50 and 100 baud on the 2 300 Hz air, between tone-36 and the OFDM modes. Model first — numerologies per kind, a detector per numerology, frame lengths per rung in the link layer (one frame length per burst) — then the curves and the link bench (the gate above), then the port. The narrow air keeps its two 25-baud kinds: 800 Hz does not fit in 500 | P9-6, P9-8 |
| P9-10 ✅ | **Middle modes at 500 Hz** (ADR-0015) — done 2026-09-24, model then port, beta.54: `tone4x100-51` and `tone4x100-75`, the floor's frame with 440 data symbols on four tones at 100 Bd (±50, ±150 Hz, the floor's 32-sample glide), eight more sync patterns from the same seeded search (now batched and vectorised); rungs 2–3 of a fifteen-rung narrow ladder; link protocol 4, configuration schema 4, sidecars `/4`; and the contradiction rule in the tone detector's confirmation (both airs). Candidates measured and set aside: sixteen tones at 25 Bd with a lighter code, eight tones at 50 Bd, a four-tone kind at rate 0.85 | P9-9 |
| P9-11 ✅ | **Calls, probes and beacons on the tone floor** (ADR-0016) — done 2026-09-24, model then port, beta.55: a call starts on the tone floor and alternates with the ordinary family; probes and beacons go out on the floor and a probe is answered in its own family; the ISS waits for an acknowledgement in the longer of its burst's family and the one the IRS last heard it in; a caller or prober waits out a frame it hears arriving; a rate controller seeded from a floor frame — whose SNR reading is a lower bound on a strong path, 17.5 dB at most on AWGN and 5 on ITU Poor (`tone_snr_reading.csv`) — starts again from its first clean ordinary burst. `tools/bench_calls.py`, `tools/bench_tone_snr.py`, `bench_link.py --floor-cap`. Not taken: answering a floor call in the ordinary family on a strong path (it would halve the strong path's 11 s handshake; an asymmetric path is its risk) | P9-8 |
| P9-13 ✅ | **The 500 Hz rung between rungs 3 and 5** (ADR-0080, ADR-0081) — done 2026-10-20, model then port, beta.117: the four-tone receiver reads each tone's level from the data (where each tone was probably sent, over a quarter second, pulled toward the sync blocks' level as far as the two disagree beyond the estimate's noise), and `tone4x100-93`, ADR-0015's rate-0.87 frame it had dropped for its fading cliff, takes rung 4 from QPSK ⅓, which the link had not offered since ADR-0073. Sync patterns 33–36 from the search carried on (21.3 million draws). Measured: through the detector −11.1 / −0.7 / −2.2 / −3.8 dB on AWGN / Good / Moderate / Poor; the link bench 8–20 % faster at 0 and +2 dB on the fading classes, nothing slower than beta.116, Poor at −6 dB 2 % slower than the receiver alone (the climb by AWGN thresholds). Not done: a per-class threshold; the receiver for the sixteen-tone kinds (each tone too seldom sent to read) | P9-10 |
| P9-14 ✅ | **Fast fading and partial failures** (ADR-0082, ADR-0083, ADR-0084, ADR-0085) — done 2026-10-20, model then port, no wire change: (1) the OFDM receiver's three-symbol pilot average becomes `[w, 1 − 2w, w]` with `w = 2·noise / D2`, the noise read across frequency on the full pilot symbols and the motion from the pilots' second difference in time (median over symbols), used when the motion is a tenth of the pilots' power and `w` ≤ 0.2 — steady frames are received bit for bit as before; 500 Hz flutter +10 dB: 8PSK ½ 13 → 20, 16-QAM ½ 6 → 18 of 20, the reading −3.2 → +2.0 dB; 2 300 Hz flutter +26 dB 8PSK ⅔ 0 → 16; new OFDM receive vectors. (2) A tone frame all three of whose sync blocks hold it (5 of 8) counts only contradictions at half its own sync level or more: four-tone frames on flutter 52–58 → 60 of 60, no new false frame in 1 152 strong transmissions. (3) A burst that lost fewer than half its frames widens the margin by the share lost and keeps its rung, except on the 500 Hz air's first OFDM rung: link bench up to +15 % (1 kB) and +30 % (8 kB) at 500 Hz, +11 % and +59 % at 2 300 Hz, AWGN unchanged; thresholds per channel class (the class's 10 % FER points, the class known) lost 5–47 %, a per-rung offset did nothing, and a ladder priced by the exchange lost 12 % on AWGN at 0 dB. (4) A stranded frame goes at the most robust usable rung of the recommendation's family that its body fits (every data frame of a family is as long as the others): `80m-agc-carrier-outside-500`'s own draw 6/8 → 11/12 runs delivered (beta.117 9/10); link bench identical. Harness, 56 scenarios × 2 draws against beta.117: 112/112, no radiated overlap, air −6.5 %, file rate ×1.14; a third draw 56/56; `scenarios.csv` refreshed. Open: the Poor −6 dB 1 kB cap gain (+7 % at rung 3), the exchange's price at the 500 Hz floor/OFDM edge, and a body that fits no slower rung, stranded at a rung the path does not carry (P9-15 split it) | P9-13 |
| P9-15 ✅ | **A stuck frame in pieces** (ADR-0086) — done 2026-10-21, model then port, **link protocol 11**: a DATA frame's flags gain `FRAGMENT` (0x02) with two header bytes (offset 12 bits, last 1 bit); a stranded frame is re-encoded whole only up to the recommendation, and a body that fits no rung there goes in pieces at the rung of the recommendation's family up to it that cuts it into the fewest pieces (the most robust of those: every frame of a family is as long); only below the rung the other station itself last recommended (not on silence alone: OFDM frames split onto the floor with the band gone outlasted the timed-out slave's reckoning) and only after `max_combines` + 1 copies unless hopeless (split after four, a rung-4 frame's fifth, decoding copy never went). Pieces go in transmissions of pieces alone, RV 0, each once before any again; the receiver places them by offset, acknowledges the block once whole and infers no sequence number while pieces are in flight. Measured: the model's 500 Hz path refusing rungs 3 and up, 1 kB in 430 s (nothing in 900 s before); `80m-agc-carrier-outside-500` seed 31, 12 of 12 runs, median 266 s (ADR-0085 11 of 12, 259 s; splitting after four copies lost 6 of 24); link bench identical at every point, both airs, 1 kB and 8 kB; harness 56 × 2 against beta.118's code 112/112, no radiated overlap, air +0.3 %, whole re-encodes 39 → 7, one block split, nothing outside the baseline's ranges | P9-14 |
| P9-16 ✅ | **The rate controller on an NVIS path** (ADR-0087) — done 2026-10-21, model then port, no wire change: on ITU's disturbed NVIS (7 ms, 1 Hz) the floor carries and the 100-baud four-tone kinds and the 500 Hz OFDM rungs do not, whatever the SNR, and the floor reads about −3 dB, as a quiet path at −3 dB does; the controller started at rung 4 and paid for it on short sessions (1 kB 256 s against 206 s held at rung 2). The tone receiver now reads the echo on every frame of the floor's own kinds (`echo_share`: the neighbouring symbols' tones inside a symbol window, both sides, two bins or more away, over its own tone), the engine feeds it from the call or the acceptance on, and the rate controller keeps off the rungs whose measured limit it exceeds: 500 Hz rungs 3–4 above 0.0038, 2 300 Hz rung 5 above 0.0073 (`bench/baselines/echo.csv`, 704 points; a rung refused where a slower one delivers more at every SNR, drawn on ITU-R F.1487's conditions and the 1 Hz delay sweep). Measured through the real modem: 500 Hz 1 kB 256/254/253 → 213/211/210 s at 5/10/15 dB, 4 kB −2.6/−4.0 %, 2 300 Hz 4 kB −8.4/−10.0 %, every session delivered; the fading pipe identical. The harness A/B found an RTTY station inside the floor's span read as an echo (the RTTY contest's message 310 → 183 bit/s): a bin holding energy where no tone of the frame was, 0.01 of the tones' energy above the median bin, is left out (`interfered_bins`), and the message is back at 310. Harness, 56 × 2 against beta.118's code: 112/112, no radiated overlap, air −1.1 %, the NVIS scenarios −4.4 %, the Tests ×1.35/×1.45 on the four-draw NVIS set, nothing outside the baseline's ranges. Rejected on the way: refusing a rung from its failures (too late for a short session), a measured-worth filter (nothing at 4 kB, no evidence at the start), and a timing search by the data's energy (no better than the detector). Open: a receiver that undoes the echo, and the Doppler dependence the 0.1 and 10 Hz probes show | P9-15 |
| P9-5 ⏸ | **Time diversity for slow fading — paused 2026-09-24**, by the author's decision: a nice-to-have, to be built (if at all) as an **experimental, opt-in mode** — a setting both stations turn on, off by default, so that nothing fielded changes underneath a station — after the field testing of the daemon as it is. **The first look** (2026-09-24, the fading pipe's calibrated EESM, scratch scripts, nothing committed but the numbers): spreading each codeword over the *k* frames of a burst moves the single-frame 10 % point by ≈ 0.3 dB on the 2 300 Hz air on ITU Good at *k* = 6 (Good fades more slowly than a burst lasts), 1.6–1.8 dB on Moderate and 1.3–1.4 on Poor; 1.8–2.7 dB for the 500 Hz OFDM rungs; and 1.6–1.8 dB on Good for the tone kinds already at *k* = 2. At session level (16 sessions a point, −8 to +8 dB), a burst interleaver was 10–40 % faster in most fading regimes and up to twice as fast at the bottom of the 2 300 Hz ladder on Good — an upper bound, the pipe's β applied to the union of a burst's frames. **What it costs:** the burst, not the frame, becomes what a receiver decodes (nothing decodes before the burst's last frame), a link-protocol version, the IRS's acknowledgement timing reworked (the first session-level model tripped it), and HARQ across interleaved bursts. The other candidate, shorter frames with HARQ at the low modes, is not measured. Original plan: ITU Good and Moderate fade slowly compared with a frame, and a frame that falls entirely into a fade is lost however low its rate. Two candidates, measured: coding spread across frames (an interleaver spanning a burst, so one fade costs part of several codewords instead of all of one), and shorter frames with HARQ at the low modes, so a retransmission lands in a different fade | P9-4 |
| P9-17 (parked) | **The 2 300 Hz fading paths' lost speed** — parked 2026-11-04 by the author's decision, from the second rate review (`docs/research/rate-control-2/04-results.md` §3). On the harness's 2 300 Hz fading paths the controller stays at or near the floor while a middle OFDM rung carries far more (median regret against the best fixed rung: equatorial flutter +232 %, the polar path +92 %, the VARA QRM +48 %). The cause is information, not a rule: the floor's SNR reading undersells fast fading (about 1 dB on a 10 dB flutter path), so nothing the controller sees tells these paths from those where OFDM fails. A climb that tried faster rungs sooner gained 13–17 % on them and lost 10–25 % on weak, echo and clean paths. **What would settle it:** a reading of the path that fast fading does not drag down (the floor's SNR estimator on flutter), or a way to test OFDM cheaper than a whole transmission. **Gate:** the oracle (`.github/workflows/oracle.yml`, ten draws), faster on these paths and not slower on any, paired by seed | the second rate review |
| P9-18 (later) | **The harness's steps on the air's clock** — added 2026-11-04 by the author's decision, after the second rate review (`docs/research/rate-control-2/04-results.md` §4.3): `tools/session_matrix.py` takes a scenario's steps (`at`, `clear`, `connect`, …) by polling the air clock every 20 ms of wall time while the air runs several times faster, so a call lands a few blocks earlier or later from one run to the next and the session meets another stretch of the simulated fading: the same daemon on the same AGC draw delivered 34 bit/s one run and 48 the next. Two builds on one seed are then a fresh draw, not a pair, and a ten-draw median regret moves by ten points between runs. **To do:** the channel server holds the air at each step until the runner has taken it (the in-band command the Step 0 notes call for), so every step lands on a chosen block. **Gate:** one build run twice on every scenario's draws repeats each run to the block. After the rate controller's decision record is built | the second rate review |
| P9-19 (done 2026-11-13) | **The rate controller's guess** — the third rate review (`docs/research/rate-control-3/`), decided by ADR-0111: on the 2 300 Hz air the prior is read 1 dB under the reading (was 3) and a frame moves its family's offset 1 dB (was 0.5); the 500 Hz air keeps today's. The strong 2 300 Hz paths went from 22–23 % under the best single rung to 6.5 %, six fading 2 300 Hz paths 7–60 % faster, both NVIS echo tests kept, the 500 Hz air unchanged; three narrow misses accepted (20 m DX Moderate −3 %, the link bench at 0 dB on Moderate and Poor, one RTTY-contest draw). The try candidate (G3–G5) fixed the 2026-11-12 near miss but not the gap and was not taken; the same 1 dB on both airs lost the NVIS gateway tests. Owed: long steady 2 300 Hz sessions on the air, a rung's own failures under narrowband interference (the next review), the nightly's baseline | the third rate review |
| P9-20 (done 2026-11-16) | **The capped call** (ADR-0126, link protocol 13, beta.160) — the author's call bench (`docs/research/calling/`): a call is a set number of tries (2 by default; 6, 8, 10 or 15 in Setup), each the connect request in the robust OFDM frame, tone-24 or both, chosen by how well the station called was last heard, with no random wait but a 15 s pause and a random part before the last, the last at the top gap level; the acceptance is a control frame with the called station's capabilities; a both-ways try heard again is accepted on the floor. A call nobody answers is over in about 40 s and holds the channel about 24 s, against today's 205 s. Harness A/B (§8, §9): first calls 11 s against 15 s, the hidden-caller start 11 s against 22 s; accepted with what it costs (a 2 300 Hz station no longer reaches an unheard 500 Hz one on two tries; a lost OFDM acceptance costs the pause; a hidden loser's tries and identifier over the winner's start). Removed: the alternating eight tries, their growing random wait, `connect_retries`, the CONNECT_ACK data acceptance and ADR-0056's ordinary-call margin | P9-11, P9-18 |
| P9-21 (waiting for the air) | **The rate controller on the paths operators use** — added 2026-11-17 by the author's decision, after the third review and the oracle breakdown (`docs/research/first-burst/02-oracle-breakdown.md`: median regret +14 %, 57 % of the controller's data air below the best fixed rung, fast fading and QRM too low, NVIS too high). The harness reviews could not settle it: their noise was as large as the effects, and hostile scenarios from bug hunting had a veto over the common case. Nothing changes in the controller until on-air sessions say which paths matter. **To do:** collect two-sided sessions with audio — mail and P2P as well as Tests, on 40 m and 80 m, day and night, both bandwidths (`docs/user/field-test.md` §3b); class each path from what it measured; read each with `rung_reading.py` and `c1_replay.py`. **Gate to reopen:** the same common-case loss in several sessions. A review then optimizes the typical paths weighted by the field's mix, holds the hostile ones to survival only, and runs enough paired draws to see the smallest gain it cares about. *2026-12-04: reopened for the start of a weak 2300 Hz session (`docs/research/rate-control-4/`) and closed the same day with no change (ADR-0145): KG9NI's path, read from KK4ODA-1's audio, had no 7 ms echo and delivered less than ITU Poor at its readings, which no harness path reproduces. It reopens on two-sided recordings with audio of such a path; ADR-0128's switch is deleted. 2026-12-22: review 5 (`docs/research/rate-control-5/`) read the weak rung-5 opening and the strong climb to rung 14 on harness paths that fade as the field's did; its one change, a learned offset for each rung (ADR-0163, judged on the harness only), shipped in v0.3.0-beta.24. Its candidate H, a floor guess for rungs 0–9 that shortened the weak opening and made one mid-strength draw in ten 2.7 times slower, was not shipped and was dropped by the author on 2026-12-25: a future review of the weak opening starts afresh from field recordings.* | P9-19, P9-18 |
| P9-12 (dropped) | **A spread-tone floor** — dropped by the author on 2026-12-25, in the sweep of items discussed but not built; the design space below is kept as a record. It had been an option, not scheduled (added 2026-09-24 at the author's request). The tone floor keeps its sixteen tones inside 400 Hz, which is what lets a constant envelope carry the transmitter's whole peak power, and also what puts the whole frame inside one fade on a frequency-selective path — a two-ray path has a notch every 1/τ: 2 kHz on ITU Good, 1 kHz on Moderate, 500 Hz on Poor — and under any carrier parked on it. Since beta.55 every call, probe and beacon starts there, with a call's OFDM tries the only other way through (ADR-0016). The option, on the 2 300 Hz air only (500 Hz has no room): the same frame with its tones spread across the passband, still one tone at a time with continuous phase, so the envelope stays constant and a notch or a carrier costs the symbols on its tones instead of the whole frame. Candidates, from public designs: wider tone spacing (MIL-STD-188-141's ALE spaces its eight tones 250 Hz apart from 750 to 2 500 Hz); the 400 Hz tone set hopped across sub-bands on a known pattern, as the sync blocks' Costas patterns are known; each symbol sent in two sub-bands at half the rate. **What it would cost:** glides between distant tones (a longer glide, or splatter); a floor that is no longer the same frame on both airs, so the two bandwidths stop hearing each other's beacons unless a receiver looks for both floors; the detector's work; a link-protocol version if it replaces the 400 Hz floor at 2 300 Hz; the KISS datagrams, sent on the floor because both bandwidths decode it (ADR-0019 §2.1); and the narrow floor near a segment edge, where the gate holds a link to the rungs that fit (ADR-0018). **Evidence first:** beta.55 recordings in which a call's floor tries fail while its OFDM tries get through, or floor frames are lost at an SNR that should carry them (`bench_link.py --replay`). **Gate**, as P9-9's: at equal peak power and through the detector, 2 dB or more over the 400 Hz floor at the same rate on Moderate and Poor and nothing worse on AWGN and Good (`bench_tone.py`), then sessions on the fading pipe with the spread frame's own shape (`fading.py`) | P9-8, P9-11 |

Acceptance: the A/B table in `bench/ab/` and the alternated on-air sessions in `field/LOG.md`
say where Aether stands against VARA HF, per profile and per SNR, in numbers anybody can
reproduce with the tool; every adopted change has its curve committed and its ADR amended.

---

### Phase 10 — Aether FM (started 2026-11-13; off the back burner by the author's decision)

The plan is [`docs/research/aether-fm/00-proposal.md`](research/aether-fm/00-proposal.md),
written 2026-11-13 at the author's request, with the scratch model's numbers in
[`01-measurements.md`](research/aether-fm/01-measurements.md) (estimates, not committed
benchmarks: Phase 10.2 replaces them). The author answered its eleven decisions the same day
(its Decisions table): one repository and one application; HF's daemon reworked behind a PHY
boundary now, proven unchanged; the voice path and the flat data port both simulated, the voice
path first on the air; the callsign in the digital signal, no Morse; no relaying in the first
release; the repeater profile off by default; legacy packet (1200 AFSK, 9600 G3RUH, FX.25, IL2P,
AX.25 connected mode) from the start; comparisons with VARA FM against its published figures
only. RadioPost's two spec changes it needed are merged there (the `aether-fm` modem name, FM
channels, RP-7's VHF rows). What it proposes: SC-FDE (one carrier, a known guard word,
frequency-domain MMSE with ADR-0104's per-bin noise) over the NR LDPC of `aether-fec`, to be
run against CP-OFDM and a 4-FSK floor on the calibrated model before it is chosen (step 10.2c,
ADR-0116); granted
slots (ADR-0069) and the rate controller (ADR-0099) carried over with FM's numbers; the far
station measuring the level in two stages; RadioPost through RPMI. It replaces this phase's
first plan (a single-carrier QPSK/GMSK PHY and an AGW adapter, §11's sketch).

Each step has a gate with a measurable criterion; a failing one stops the step and is explained
before anything changes, as ADR-0069's steps were.

| Step | Work | Gate |
|---|---|---|
| 10.1 | The ADRs below; Aether HF's daemon behind a `Phy` trait, no wire change. *The boundary done 2026-11-14 (ADR-0113 §7): the station holds one `Air`, proven unchanged by `core/aetherd/examples/air_identity.rs`* | HF's suite and a harness A/B unchanged |
| 10.2a, 10.2b | The FM channel model in `model/`, beside recordings of 5–10 radios (SNDR against drive, the band's response, turnaround, sound-card clocks) through a dummy load and an attenuator. *The model and the bench (`tools/fm_bench.py`, `docs/research/aether-fm/02-recording-plan.md`) built 2026-11-14, ADR-0115 §7. The recordings are made over the air (the author's choice, 2026-12-10): home and the Stone Mountain station on 145.530 MHz, attenuation in the home antenna line, Aether FM Bench (`app/fm-bench/`, a Windows app that updates itself) at both ends; ADR-0115 §3 amended for it* | The model reproduces the recordings within 2 dB |
| 10.2c, 10.3 | The waveform decided (SC-FDE, CP-OFDM and a 4-FSK floor on the calibrated model, criteria registered first), beside calibration on the model (the ladder and the probe, both loops together) | FM-4 and FM-5 accepted on their criteria (the proposal's E.7 for FM-5). **Passed 2026-12-12**: ADR-0116 and ADR-0117 accepted (`05-waveform.md`, `06-calibration.md`); SC-FDE at 2 000 Bd with the rate stated in the call; C7's rung clause carried to Phase D |
| 10.4 | The Rust port bit-exact with the model; granted slots with FM's numbers; the daemon's FM air; legacy packet; RadioPost's conformance tester (A-01 to A-04) over two FM daemons | No radiated overlap on the harness; RadioPost conformance passes |
| 10.5 | Real radios: the bench, simplex, then repeaters (with their owners' leave); three radio models, both audio profiles; packet against Dire Wolf and a NinoTNC | Calibration converges on radios as on the model |
| 10.6 | RadioPost end to end on the air: client to gateway, station to station, intermittent links, a repeater | The proposal's J.2 criteria met |
| 10.7, 10.8 | Performance against published figures (VARA FM by its published table only); release: installers, the manual, calibration diagnostics, the beta channel. The shell supervises one daemon per radio, a window each with its own Setup, Diagnostics and waterfall, and the application is renamed "Aether" (ADR-0112, the author's decisions of 2026-12-10), the updater carrying installed copies across | — |

The ADRs, written before any FM code and numbered from ADR-0112 as they are written (the
proposal's §L has what each needs): FM-1 product structure (ADR-0112, accepted), FM-2 the PHY
boundary (ADR-0113, built 2026-11-14), FM-3 the FM
channel model (ADR-0115, proposed; its model built, step 10.2a), FM-4 the waveform (ADR-0116,
proposed), FM-5 calibration (ADR-0117, proposed), FM-6 learned profiles (ADR-0118), FM-7 the FM
link protocol (ADR-0119), FM-8 channel access (ADR-0120), FM-9 the repeater profile (ADR-0121),
FM-10 VHF/UHF rules (ADR-0122), FM-11 identification on FM (ADR-0123), FM-12 host interfaces
(ADR-0124), FM-13 legacy packet (ADR-0125), all proposed 2026-11-14. Step 10.2b's equipment
(the proposal's risk R18) is in hand since 2026-12-10: a 40 dB power attenuator and fixed pads,
used in the home station's antenna line on the over-the-air path.

**Level tolerance** (added 2026-10-24 at the author's request). From the author's experience
of VARA FM: a link fails unless both stations' audio levels are right, and getting them right
is hard, because an FM radio shows the operator no meter for their own deviation. On HF the
drive is set against the ALC; on FM only the other station's receiver sees what was sent.
Aether FM is built so that a wrong level costs speed, not the contact, and so that the far
station does the measuring. P10-7 and P10-8 are not FM-specific and can come to HF at any
time.

*2026-11-13: the items below are kept for their history; where each went is in the last column.*

| ID | Task | Depends on | Since 2026-11-13 |
|---|---|---|---|
| P10-1 | **An FM channel with the radio in it.** The simulator's FM channel models what makes levels matter: the transmitter's deviation limiter, the receiver's IF filter (12.5 and 25 kHz channels), pre-emphasis and de-emphasis at either end or neither (a flat 9600 data port against an emphasized 1200 one), a tone-squelch high-pass under 300 Hz, and sound-card clipping at both ends. Each station's level is a scenario key, so the harness can set it wrong on purpose | §11 item 6 | FM-3, step 10.2a, calibrated by 10.2b's recordings; the harness's impairment keys (proposal J.2) |
| P10-2 | **A level-tolerant ladder.** The robust rungs are constant envelope and continuous phase (GMSK, or multi-level FSK decoded by energy like HF's tone rungs), so a level error changes the deviation and leaves the limiter nothing to distort. Rungs whose constellation depends on amplitude, such as §11's 16-QAM, are used only once the link has shown it is linear (P10-4) | P10-1 | FM-4, step 10.2c. A constant envelope is no longer the premise: a single carrier's peaks sit 2.4–3.9 dB under OFDM's (01-measurements). The floor is π/2-BPSK, with a 4-FSK floor a candidate |
| P10-3 | **The far station says how it heard you.** The probe (ADR-0006), the connect acknowledgement and the session's control frames carry the receiver's reading of the sender's audio: its level against the receiver's clipping point, compression, and the tilt across the audio band in dB, both ways, as ADR-0021's reports are. The panel names the side at fault ("ND1J hears you compressed, about 4 dB"; "your receive audio is clipping") in place of one level bar | P10-2 | FM-5, step 10.3: Stage 1, a level ladder in the call and in the acceptance, reported both ways with no extra transmission (proposal E.2) |
| P10-4 | **Level control in the loop.** The receiver tells distortion from noise: noise does not change with the sender's level, compression does (outer constellation points pulled in, the preamble's peaks flattened). It marks a burst compressed in its acknowledgement, and the sender steps its own level down 2 dB, or up when the signal is clean but weak, within a window the operator sets around the calibrated level. Backing off also keeps an over-deviated signal out of the next channel | P10-3 | FM-5, step 10.3: Stage 2, a two-level probe on the data frames (proposal E.3); one transmission at one level does not tell clipping from noise (01-measurements) |
| P10-5 | **A level check with another station.** A panel button and control-API method shaped like the Test session's ladder, stepping level instead of rung: a short burst at about eight levels 2 dB apart, each way. The other station reports where the signal became too weak and where it began to distort, and both stations keep the middle of the good range as their calibrated level | P10-3 | Folded into FM-5's Stage 1, which runs in every call; the Test session keeps a one-time pre-emphasis check per radio (proposal E.2) |
| P10-6 | **The audio band measured and matched.** The receiver estimates the band's response from the preamble (emphasis mismatch, a radio's voice filters, a tone-squelch high-pass) and equalizes it; the handshake tells the sender, which can tilt its own audio to match | P10-2 | FM-4: the receiver's frequency-domain equaliser with ADR-0104's per-bin noise (proposal E.4); pre-compensation tried once per radio |
| P10-7 | **The sound card guarded** (HF too). The daemon remembers each device's operating-system volume from the last good session and says when it changes (Windows resets a USB codec's level after an update or a replug), restoring it on the operator's OK. It recognises clipped receive audio (runs of full-scale samples) and says how far to turn it down | **Built 2026-12-25** (`core/aether-volume`, `levels.rs`, `levels.restore`/`keep`/`set`, the panel's Sound-card volume banner, `clipping::turn_down_db`); Windows only, untried on a radio | FM-6 and the proposal's E.1/E.5; HF too, at any time |
| P10-8 | **Radio presets** (HF too). Known-good settings per radio (the data port mode and its menu items, a starting level) shared as profiles (ADR-0011), beside Setup's interface presets | **Built 2026-12-25** for the TM-D710, FTM-6000 and IC-9700 only, from the Phase A recordings (Setup step 2's **Radio** on the FM air: transmit level, Windows' volume, menu notes); no HF radio yet | The proposal's E.1 (a starting value, never moved by the loop); HF too, at any time |
| P10-9 ✅ | **RMS Packet's VARA FM door.** *Built 2026-12-16 (0.3.0-beta.5): on the FM air the host port says `CONNECTED … NARROW`, answers `BW` `WRONG`, reads and says `CQFRAME` in its FM form and `VERSION Aether FM` (`host-interfaces.md` §5a). Not yet benched with a real program over two FM daemons (ADR-0124 H1, H2).* The VARA-compatible host port on the FM air answers what RMS Packet (`MYCALL`, `LISTEN ON`, `DISCONNECT`, `IAMALIVE` kept), Pat's VARA FM driver and Winlink Express's *Vara FM* sessions send. Against VARA FM's published command list: `CONNECT … via` refused (done on HF too), `CONNECTED … NARROW|WIDE`, no `BW` commands, `CQFRAME` in its FM form. Added 2026-11-19 from the packet bench ([03-rms-packet.md](research/aether-fm/03-rms-packet.md) §3.1: it already carries a Pat session on HF) | FM-12 | ADR-0124 §2.2; step 10.5's H3 bench |
| P10-10 | **An AGW port with AX.25 connected mode in the modem.** The AGW protocol as SV2AGW publishes it (one callsign registered, the port list, connections, data, disconnects, frames outstanding, unproto beacons), port 8000 by default: RMS Packet's own help, the NS7C dual-mode guide and the author's gateway use it for packet. Added 2026-11-19. **Built 2026-12-25** (ADR-0125 §8): `[agw]`, schema 22, the FM air only; benches in `12-packet-ports.md` | FM-13 | ADR-0125 §2.4; step 10.4, bench 10.5 |
| P10-11 | **The KISS port as a packet TNC.** Real AX.25 on 1200/9600 baud; ACKMODE acknowledged when the frame has left the radio; `TXDELAY`, `P`, `SLOTTIME` honoured as a packet TNC does (RMS Packet's *KISS ACKMODE*, Winlink Express's *Packet*). Added 2026-11-19. **Built at 1200 Bd 2026-12-25** (ADR-0125 §7: a window in one keying, TXDELAY); 9600 Bd not built | FM-13 | ADR-0124 §2.3, ADR-0125; step 10.4 |
| P10-12 | **Both of RMS Packet's doors on one radio.** Its VARA FM and packet channels run at once: Winlink priority must not mute the packet door while the VARA door's program has no session up, packet heard holds an Aether FM call and an Aether FM session holds packet. Today on HF it does mute it (03-rms-packet.md §3.2). Added 2026-11-19. **Winlink priority off on the FM air 2026-12-25** (ADR-0125 §7); the both-doors bench (W3) waits for a Windows PC | P10-9, P10-11 | ADR-0120, ADR-0125 K3; step 10.5 |

Acceptance (level tolerance): on P10-1's channel, a session completes with either station's
transmit level, or both, 10 dB above or below its best setting, and with the two stations'
data-port emphasis mismatched; the curve of session time against level error is committed
under `bench/baselines/`, as every performance claim is. Since 2026-11-13 step 10.3 also holds
calibration to the proposal's E.7 (from −15 to +15 dB off, the call connects in 99 % of trials
at 12 dB CNR or more, and a session started 10 dB off takes at most 1.15 times as long).

### Phase 11 — Aether Chat (approved and built 2026-12-18/19: P11-0 to P11-6 on master, in 0.3.0-beta.14 to beta.16; on the air on FM since 2026-12-18)

The design is [`docs/research/aether-chat/01-proposal.md`](research/aether-chat/01-proposal.md),
answering the author's brief ([`00-brief.md`](research/aether-chat/00-brief.md)), with mockups
of the four views in [`mockups.html`](research/aether-chat/mockups.html). Aether Chat is a chat
service inside the daemon, its conversations and queue kept on disk, shown docked in the Session
tab and undocked as a workspace window, speaking a small versioned record format (the chat
protocol) inside the session stream and inside a new datagram type. Its steps, each a beta gated
on criteria written before its tests run (the proposal's *Build order and gates*). Every gate
passed on the harness (`docs/research/aether-chat/02-step3-gate.md` to `04-gates-5b-6.md`); the
four-hour net ran its first 75 minutes clean and was not run whole (the channel server's speed).
Left: Aether Chat on HF on the air, and more on-air use before a stable release.

| Step | What ships |
|---|---|
| P11-0 | ADRs (the chat protocol, the capability bit 0x40, datagram type 3, the service in the daemon); `docs/spec/chat-protocol.md`; the record format in the model with vectors |
| P11-1 | The chat service and journal, the docked view rewired, the plain-text fallback for older stations and VarAC (the P0 gate: no message lost or duplicated across drops and restarts) |
| P11-2 | The undocked workspace, stations panel, status bar, quick messages, **Suspend chat transmissions** |
| P11-3 | EmComm: incidents and exercise mode, precedence, forms shared with RadioPost, human acknowledgements, numbering, log export |
| P11-4 | Broadcasts, directed connectionless messages, ordered roll call |
| P11-5 | Files: connected transfer with resume and images, then broadcast files with repair |
| P11-6 | Net control, station status and tasks |

---

## 14. Next concrete tasks for Claude Code (in order, from 2026-09-15)

The Phase 0–5 list this section used to hold is done; the history is in the commits.

1. ~~**P7-0a** The 500 Hz numerology in the model~~ — done 2026-09-15 (`c4af0c2`,
   `3dae512`): twelve carriers, ten modes from QPSK ½, curves on all four channels.
2. ~~**P7-0b** The bandwidth in the connect handshake~~ — done: capability bits 1–2,
   stated and checked, both engines.
3. ~~**P7-0c** The port~~ — done (`8c0d351`, `0f1fcb9`): tables per waveform in
   `aether-phy`, thresholds from `PhyTiming` in `aether-link`, `[radio] bandwidth = 500`
   and `answer_only` in `aetherd`, `BW500` `OK`, the panel's Setup, recordings and replay.
4. ~~**P7-0d** VarAC through the adapter at 500 Hz over `[sim]`~~ — done 2026-09-15
   (`host-interfaces.md` §7: ping and connect pass; six adapter details VarAC needed,
   found one attempt at a time). On the air with a VarAC station: with P6-6.
5. ~~**P7-1** The link probe~~ — done 2026-09-15: ADR-0006, model, port, `probe` in the
   control API, the Probe button beside Beacon with both SNRs beside it. No `PING` in the
   VARA adapter (VARA has none; VarAC pings by connecting).
6. ~~**P9-2** The faster start and the faster climb~~ — done 2026-09-16 (ADR-0007, ADR-0008).
   The acceptance carries the SNR the request arrived at; both controllers start from the
   connect frame they decoded; the first burst goes out two steps below what that SNR
   supports. 2 kB sessions: −24 % total time over the wide grid, −9 % over the narrow, no
   point worse than +3.7 %; on the real modem at 12 dB, 29 s → 15 s. Not taken: a short
   first burst (no help where it mattered), one step in hand (+17 % on Poor at 8 dB over
   500 Hz), and `burst_frames` 6 → 12 — still its own lever, with its own curve.
7. **P6-7** On-air crowdsourcing — *(b)–(d) built 2026-09-16 (beta.23) — the Test session, the
   Contribute link, `field_ingest.py`, `bench_link --replay`; reordered by ADR-0017 (beta.58):
   probe → call → message → ladder → file. Open: (a) inside the rules, (e), the volunteers'
   sidecars folded in*: the Test session (probe, 2 kB, 16 kB, the mode ladder)
   as a control-API method and a panel button, the sidecar fields it fills, *Contribute
   this session*, `tools/field_ingest.py`, and `bench_link --replay <sidecar>` — so every
   volunteer contact leaves a sidecar the bench can replay. Placed here on 2026-09-16 as
   the item that multiplies the value of every on-air minute after it; order open.
8. ~~**P9-4** The floor~~ — done 2026-09-16 (ADR-0009): the floor frame family at 500 Hz,
   −12 dB acquisition and −11 dB decode through the real modem, a session at −10 dB;
   superseded 2026-09-24 by the tone floor (ADR-0013, beta.52).
9. **P9-1** ~~`tools/channel_cable.py` and the A/B protocol~~ (built 2026-09-16); the runs when the author can.
10. **P9-3**, with its curve on Good, Moderate and Poor, after the P9-1 runs; **P9-5** paused
    2026-09-24 (item 12).
11. Between any two of the above: ~~CM108 keying; the panel's SNR history across a reload~~
    (both done 2026-09-16);
    whatever the air finds. ~~Host benches owed: Winlink Express P2P at 500 Hz, RMS Trimode
    + Relay as a gateway over `[sim]`~~ (both done 2026-10-07; `host-interfaces.md` §7).
12. **The weak-signal plan** (from 2026-09-23; its section above Phase 7 has the evidence and
    the gates): ~~**P9-6** trustworthy benches~~ (done 2026-09-23), ~~**P9-7**~~ (done
    2026-09-24: holding the link, ADR-0012), ~~**P9-8**~~ (done 2026-09-24: the tone floor,
    ADR-0013, beta.52; on the air since 2026-09-24/25 — ADR-0017), ~~**P9-9**~~ (done 2026-09-24:
    fast tones, ADR-0014, beta.53; on the air on 80 m, rung 3 open — ADR-0017 §4),
    ~~**P9-10**~~ (done 2026-09-24: the 500 Hz middle kinds, ADR-0015, beta.54; on the air in
    ND1J's 500 Hz ladder — ADR-0020),
    ~~**P9-11**~~ (done 2026-09-24: calls, probes and beacons on the tone floor, ADR-0016);
    **P9-12**, a spread-tone floor on the 2 300 Hz air, was dropped by the author on 2026-12-25.
    It had been an option, built only on field
    evidence. **Now:
    the field testing of the daemon as it is.** **P9-5** is paused (2026-09-24: a nice-to-have,
    an experimental opt-in if built); the **P9-1** runs when the author can; **P9-3** after them.
13. **Regulatory compliance** (done 2026-09-25, ADR-0018, beta.60; configuration schema 6): every transmission is judged
    against a regulatory profile before the radio is keyed — FCC Part 97 first (data segments,
    2.8 kHz, the whole occupied signal inside the segment with a margin, license classes,
    automatic control under §97.221, 60 m — and 6 m since beta.68: 50.1–54.0 MHz data,
    Technician and up, all of it an automatic-control segment, 2.8 kHz under §97.307(f)(2),
    (5); the dial list proposes 50.690 MHz) — from the spectrum each waveform measures; the
    link is capped to the rungs the rules allow; the control mode is the operator's to say.
    Owed: another administration's profile when somebody asks for one; an operator's report of
    LEGAL / WARNING / TX BLOCKED on a real dial — the gate has been in the path of ND1J's and
    KE4QCM's sessions on 7.082 and 3.590 MHz since beta.60. The panel's redesign (the
    same beta): a token design system, the signal-analysis card that undocks into a window of
    its own, Speed as the Status tab's first chart, Keying and drive always in reach, the log
    as one entry a row with filters, and Help / About with the updater's status — reworked as
    consoles in betas .65 and .67 (P4-9).
14. **The KISS port** (done 2026-09-25, ADR-0019, beta.61; configuration schema 7): programs set up for VARA HF's KISS port —
    VarAC's broadcasts, APRS clients, packet programs — work with Aether unchanged: KISS over
    TCP on 127.0.0.1:8100, VARA's frame types (0 AX.25, 1 eight-byte addresses, 2 data) told
    apart from the standard parameters by length, ACKMODE, several clients, backpressure,
    Winlink priority and `IGNOREKISSDCD` from the host interface. On the air each frame is a
    **datagram** — a new DATA kind outside sessions, at the tone floor's tone-36 by default so
    stations of both bandwidths hear it, through the regulatory gate. Owed: VarAC, Winlink
    Express Packet and the APRS programs on the bench, then the air.
15. **Rate control on a real path** (done 2026-09-25, ADR-0020, beta.63): from ND1J's 7.082 MHz Test,
    where the link ran at a quarter of what the path carried — the receiving station now learns
    only from frames that could tell it something: SNRs of frames that decoded or were acquired
    with confidence, failures of frames that could have decoded (RV 0 or 3, or combined), and
    not the Test ladder's pinned rungs. Owed: a Test on a workable path with this build —
    KE4QCM's sessions on betas .63–.65 ran where data seldom decoded (ADR-0023); the link bench's
    pipe decoding retransmissions as the PHY does (P9-6); whether 40 m wants a gentler margin
    step.
16. **A burst fits the key; a session ends on the air** (done 2026-09-25, ADR-0017, beta.58;
    ND1J's Tests): a burst carries only what fits `max_key_s` less lead, tail and a second — a
    tone burst is five frames — and the identifier when it rides; Abort cuts the burst; every
    session's end is identified once; a stopping daemon ends the session on the air, and the
    shell asks before closing; the Test climbs its ladder before the file. With it: the session
    history (`sessions.json`, `sessions.list`), the Sent pane — the Send box in beta.59, with ✓
    once the other station has all of it (`send {data, ref}`, the `sent` event,
    `tx_undelivered_bytes`, model first) — and the uninstaller's questions. Open: the 80 m
    rung-3 failures at ≈ 0 dB.
17. **Heard there, both ways** (done 2026-09-25, ADR-0021, beta.64): every control frame but an
    acknowledgement carries the SNR of the last frame its sender decoded from the other
    station; a station that only received learns from the caller's DISC how it was heard
    (`ended_peer_snr_db`, which the history takes first), and the history says *none sent* /
    *not said* where a direction had no traffic.
18. **The end of a session waits out the identifier** (done 2026-09-25, ADR-0022, beta.66;
    ND1J's chat on 7.082 MHz): a leaving station takes no data frames and moves its DISC retry
    past a frame heard arriving; a DISC_ACK is a response and never waits for a clear channel;
    DISC, DISC_ACK and the closing identifier wait out the other station's Morse ID (≤ 15 s); an
    identifier appended to a burst moves the engine's timers. Open: the ten-minute identifier
    mid-session (a frame field; a protocol change). *Since ADR-0075 (2026-10-15) there is none:
    each station identifies once, at the end, its identifier the last thing it sends, and the
    waits are gone.*
19. **Beacons on a timer, and the identifier's speed said** (done 2026-09-25, beta.67; ND1J's
    questions): `beacon.every {minutes}` (10–240, runtime only; each waits for an idle station
    and a clear channel and is skipped, not caught up, after two minutes; refused under
    automatic control — §97.203(d) — and on answer-only); beacons logged sent and heard and
    counted per station (the Stations tab's Beacons filter), `status.beacon`; the Morse
    identifier's speed as sent — at most 20 wpm under the US profile (§97.119(b)(1)) — in
    `status.identifier` and Setup, the `cw_id` keys live.
20. **Leaving, handing over, and 6 m** (done 2026-09-25, ADR-0023, beta.68; KE4QCM's sessions on
    7.082 and 3.590 MHz): a receiving station's Disconnect sends its DISC between bursts
    (`status.closing`; Disconnect reads *Stop calling* while a call is made); the TURN waits for
    the longest first frame — the tone floor's — and past a frame heard arriving; a called
    sender that hears a POLL yields and the caller keeps the turn; WANT_TX counts frames in
    flight. 6 m under the US profile (item 13). Owed: the air for both.
21. **The documentation brought up to beta.68** (2026-09-26): README, user guides, the three
    specs, this roadmap, the contribution and maintenance guides; and the 21 on-air sessions
    since 2026-09-17 folded into `field/LOG.md` with the author's channel classes (P6-6).
22. **Aether as a drop-in for VARA HF — Tier 1** (done 2026-09-26, beta.69; the author's first
    VarAC tests and a review against VARA's published TNC commands): `DISCONNECTED` for every
    call a host placed that ends without a session, and `DISCONNECT` while calling stops the
    call; a heard beacon reaches the host as `CQFRAME <name> <bandwidth>`, and a beacon carries
    the name the host gave it and its sender's bandwidth (ADR-0024); no beacon under automatic
    control; `BW2750` on a 2300 Hz station; `LINK REGISTERED`, `MISSING SOUNDCARD`; the host
    program can own the radio and key it on `PTT ON`, with the rules at None (ADR-0025,
    configuration schema 8), saved as a profile of its own; one app window; the setup guide
    `docs/user/host-programs.md`. **Tier 2, next:** the bandwidth follows the host's
    `BW500`/`BW2300` and a call in either bandwidth is answered, as VARA's *Accept 500 Hz
    connections* does (an ADR: the daemon switches its waveform at runtime while idle);
    chat-mode turn-taking under `CHAT ON`, measured first (done: ADR-0027, then in every session,
    ADR-0044). **Evidence first:** VarAC's
    `DRIVELEVEL` scale, `CLEANTXBUFFER`, callsigns longer than nine characters (VarAC's `-T`
    alias on an SSID), and reading the dial from a host program's Hamlib or FLRig server so the
    rules can run with a host-owned radio.
23. **The drop-in, Tier 2** (2026-09-26, after beta.69). VARA's published command list (EA5HVK,
    13 Feb 2022) read in full: `BW<n>` sets the modem's mode, `LISTEN OFF` is the default,
    `CHAT ON` includes `LISTEN ON`; `CLEANTXBUFFER`, `DRIVELEVEL` and `CWID` are not in it, and its
    callsign grammar excludes VarAC's `KK4ODA-1-T` as well — the SSID ping is VarAC's limit, not
    Aether's. **Done — ADR-0026:** the bandwidth follows a host program's `BW` commands between
    sessions; a 2300 Hz station answers a 500 Hz call at 500 Hz and goes back (never the other
    way); `[radio] bandwidth` is live; `LISTEN` decides whether calls are answered while a
    program is attached; recordings replay across a move. A program that tunes through
    `rigctld` shares the radio with Aether keying there, so the rules check keeps its dial
    (`docs/user/host-programs.md`). **Measured, then built — ADR-0027:** under the host's
    `CHAT ON` (in every session since ADR-0044) the receiving station asks for the turn
    (`tools/bench_chat.py`: −36 % median, −28 % p90 latency per line on the fading classes, 7 %
    less keying, no more drops; handing the turn over after each burst was faster still and lost
    four times the sessions). **Measured, proposed — ADR-0029 (its §7(2)):** a station holding
    the turn answers a TURN heard again, the turn is taken back only on evidence, and an
    acknowledgement is not acknowledged — on ADR-0027's engine the handover candidates' lost
    sessions 72 → 17 and 66 → 18 of 1 800; with ADR-0030 on master the drop run's "no response"
    10 → 2, none of the six two-sender sessions left; latency and keying unchanged. The handover
    candidates are overtaken by ADR-0047: the turn offered at the end of a burst, the default
    since protocol 7. FLRig keying, the dial and tuning shipped in beta.70 (schema 9; item 24). Answered by VarAC's own command logs
    (2026-10-07, both benches, 16 connects): it never sends `CLEANTXBUFFER` or `DRIVELEVEL`, so
    `DRIVELEVEL`'s scale is moot; its vocabulary is in `host-interfaces.md` §7.
24. **From the air, the bench, and the turnaround** (2026-09-26 … 10-07, betas .70–.85). FLRig
    keying (schema 9); the host program told only of its own sessions; the devices listed off the
    run loop; files from the other side (`share.prepare`, the Log tab's *Send files…*); the answer
    gap for VOX-keyed stations (ADR-0036, schema 10); the turnaround measured on video
    (ADR-0037); ND1J's sessions (ADR-0038–0040: hopeless frames re-encoded sooner, Disconnect that
    leaves, both sides of a session read together). **The burst countdown** (ADR-0041, link
    protocol 5; in pairs since protocol 6, ADR-0046), announced as *Update required*. **The
    scenario harness** (ADR-0042): two real daemons through simulated bands in lockstep, the
    stress set; it found narrowband QRM trusted (per-carrier noise, ADR-0043) and the RV order.
    **The turnaround** (the author: "VARA never waits that long"): the turn request in every
    session (ADR-0044), the answer a turnaround after a burst said to be over (ADR-0045), and the
    turn offered at the end of a burst and taken in the acknowledgement (ADR-0047, protocol 7) —
    Winlink-shaped sessions 13.5 % (40 m) and 10 % (80 m, 500 Hz) shorter on the harness, which
    also found and fixed four faults on the way. **Files by upload** (beta.85): a
    request link that names the asking station's upload script, and *Send to <call>* on the other
    panel (`tools/drive_upload/`). A Test on a slow path now sends the file it can carry, and its
    ladder keeps the file's time. **Open, in order:** a file transfer that stalls after the
    ladder on the 80 m asymmetric scenario, one run in three, with or without the offer; the
    October air sessions (ND1J 10-05 and 10-06, KE4QCM's answer-gap sessions) folded into
    `field/LOG.md` once their sidecars are in hand; per-session counters in the sidecar
    (`field/OTA-FOLLOWUPS.md` item 4); the compressed stream's own integrity check
    (compression stays off by default until then).
