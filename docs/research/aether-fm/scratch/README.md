# The Aether FM proposal's scratch study

Frozen evidence for `../00-proposal.md` and `../01-measurements.md`, written on 2026-11-13 before
any design was agreed. It is not the model: Phase 2a writes the FM channel model properly in
`model/aether_model/`, model first, with tests, and these scripts are not maintained. Like the
other research code they are outside lint (`pyproject.toml`'s `extend-exclude` names `research`).

| File | What it measures |
|---|---|
| `fmchain.py` | The waveforms (CP-OFDM, DFT-spread OFDM, single carrier, 4-CPFSK, Aether HF's own frames) and a voice-path or flat-port FM radio: emphasis, limiter, splatter filter, IF noise and filter, discriminator, receive filters; SNDR and the information rate from coherence |
| `run_papr.py` | Peak-to-average of each waveform as real audio |
| `run_sweep.py` | Every waveform through the radio, 20 drive levels by 4 CNRs; writes `sweep.json` |
| `summarize.py` | Best drive, peak rate and the 90 % drive window from `sweep.json` |
| `distortion_probe.py` | Whether one transmission tells clipping from noise (it does not, reliably) |
| `slope_probe.py` | The two-level probe: ΔSNDR at the drive ±1.5 dB, 40 trials a point |
| `fde_gap.py` | A linear MMSE equaliser against per-frequency coding, over the flat band |
| `session_time.py` | RP-3 §12's session over a granted-slot link, and large transfers |

Run them from this directory with the model's environment, for example:

```
python -m uv run python run_papr.py
python -m uv run python run_sweep.py     # about two minutes; then summarize.py
```

`sweep.json` is the run behind the proposal's tables, kept so they can be checked without rerunning.

## Gate 2 (`gate2/`, 2026-12-12)

The fit behind `../04-gate2-fit.md`. `runs/` holds each heard run's manifest (from the sender's
`*_send-voice.json`) and `analyse` result; the recordings themselves stay in the git-ignored
`field/inbox/fmlv/`. `fit-A4`, `fit-B4`, `fit-C` and `fit-D` are the first judging's numbers;
`fit-A7` to `fit-D7` the second's, with the filter orders and the IC-9700's tone stage, and
`judged2.json` its result.

| File | What it does |
|---|---|
| `pairs.py` | Pairs each `*_listen` recording with its sender's manifest |
| `floor.py` | In-band power of the floor, the no-carrier stretch and the best step |
| `fitlib.py` | One direction as an `FmLinkConfig`; the model run and its steps against a recording |
| `fit.py` | Nelder-Mead on SNDR, heard level and floor (`RESP=1` adds the response) |
| `fitresp.py` | The filters alone, on the response |
| `judge.py` | A run against a fit, criterion by criterion (the first judging's rules) |
| `judge2.py` | Every run against its direction's fit, on ADR-0115 §3's amended rules (writes `judged2.json`) |
| `cnr.py` | The mountain-to-home CNR offset against the attenuated runs |

```
python -m uv run python judge.py 20261212-000350Z_WD5EMA_listen fit-D.json
python -m uv run python judge.py 20261211-014552Z_KK4ODA_listen fit-A4.json '{"cnr": 6}'
```

`python -m uv run python judge2.py --jobs 4` judges all thirteen heard runs in about 40 s.
A model run takes about 8 s; a fit 40 to 110 of them.
