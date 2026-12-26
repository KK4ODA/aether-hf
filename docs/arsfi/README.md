# Aether HF for ARSFI's HF modem acceptance standard

This folder is the documentation part of Aether's submission under ARSFI's *Winlink HF Modem
Acceptance Standard* (3 December 2026). The build submitted is **Aether HF 0.3.0-beta.26**,
unchanged and with fixed settings throughout, as the standard asks. It was submitted to ARSFI on
2026-12-26, for acceptance on both paths. The figures are from our own runs: ARSFI has not tested
Aether.

The developer's software screen (Appendix A) was run on that build: 92 valid trials, every
message delivered, and both paths passed. The record, Appendix A and Section 4
together, is [`bench/arsfi/SUBMISSION.md`](../../bench/arsfi/SUBMISSION.md); every trial's row,
the invalid ones included, is under `bench/arsfi/record-beta26/`.

| Document | What it holds |
|---|---|
| [claim.md](claim.md) | The paths claimed (both) and the known limitations |
| [release-summary-beta26.md](release-summary-beta26.md) | The build: its files, checksums, what changed since the previous build tested, its licence |
| [requirements-map.md](requirements-map.md) | Each Section 4 requirement, how Aether meets it, the host-interface lines a Winlink program sees, and the evidence |
| [sysop.md](sysop.md) | How a gateway's sysop enables, disables and rolls back Aether, and what to send when asking for help |
| [host-resources.md](host-resources.md) | The computer the trials ran on, what the modem used, and what was not measured |
| [configuration.md](configuration.md) | The settings every trial ran with, as the station's own file ([station-beta26-screen.toml](station-beta26-screen.toml)) |

## Results in this package

| Test | Result | Where |
|---|---|---|
| Appendix A screen, speed path (45 trials) | All delivered; each channel meets the target at 2 of 3 points | `bench/arsfi/record-beta26/speed.csv` |
| Appendix A screen, weak path (5 + 5 trials, extended to 20 + 20) | All delivered; MPG 1,689 and MPP 1,582 bytes a minute over 20 trials each | `bench/arsfi/record-beta26/weak.csv` |
| WGN at 0 dB (5 trials) | All delivered, 4,068 bytes a minute | `bench/arsfi/record-beta26/wgn0.csv` |
| Section 4, B2F through an isolated test RMS (35 sessions) | 33 delivered; 2 not delivered with no loss and no duplicate; all 36 ended cleanly | `bench/arsfi/record-beta26/section4*` |
| 99 % occupied bandwidth, audio | Widest 2300 Hz state 2,261.7 Hz, under the 2,400 Hz ceiling | `bench/arsfi/obw.py`, `bench/arsfi/obw-beta26.json` |
| 99 % occupied bandwidth, check at RF (5 runs into a dummy load) | 2,261.7 Hz for all 20 OFDM bursts in two runs and 16 of 20 in a third; the rest read 2,238 to 3,205 Hz in noise. A check, not the measurement | `bench/arsfi/obw-rf/` |
| Key-time watchdog | Released at exactly the 8.0 s limit set | `bench/arsfi/gateway/` |
| Winlink program dies mid-session, gateway side and client side | Session closes in order, station idle, next call answered | `bench/arsfi/gateway/` |
| Busy-channel deferral | Fails in 9 of 9 draws; reported as a limitation | `bench/arsfi/gateway/` |

## Support

Issues: https://github.com/KK4ODA/aether-hf/issues. The developer: Facundo Fernández, KK4ODA,
kk4oda@gmail.com.
