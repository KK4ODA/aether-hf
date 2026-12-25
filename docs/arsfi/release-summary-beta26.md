# Aether HF 0.3.0-beta.26: the build submitted

Aether HF 0.3.0-beta.26 is a pre-release published on 2026-12-23 at 16:57 UTC from commit
`1f29712` (tag `v0.3.0-beta.26`). Every trial of the screening record and of Section 4 ran on its
Windows daemon, unchanged: `aetherd.exe` SHA-256
`70dc396724d08ce352e2b89d9638590556b949816f061063dd559ddec0f847f8`, from the zip listed below.
The run scripts refused any other file.

Release page: https://github.com/KK4ODA/aether-hf/releases/tag/v0.3.0-beta.26

| Item | Value |
|---|---|
| Link protocol on the air | 13 (stations of another protocol do not connect, and each says so) |
| Settings file shape | schema 21 (older files are brought forward on first start, the old file kept) |
| Bandwidths | 2300 Hz (26 rungs, 0 to 25) and 500 Hz (15 rungs) |
| 99 % occupied bandwidth, audio | 2,261.7 Hz at the widest 2300 Hz state (`bench/arsfi/obw-beta26.json`) |
| Host interface | VARA HF's published TCP commands, port 8300 and 8301 by default (`docs/spec/host-interfaces.md`) |
| Licence | MIT or Apache-2.0, at the user's choice (`LICENSE-MIT`, `LICENSE-APACHE`); the open-source parts it is built from, each with its own licence, in `THIRD-PARTY-LICENSES.txt` inside every installer |
| Manual | `Aether-Manual-0.3.0-beta.26.pdf`, also installed with the program (Help, *Operator's manual*) |
| Source | https://github.com/KK4ODA/aether-hf at the tag |

## Files

From the release's `SHA256SUMS`. The `.sig` files are the updater's signatures.

| File | Bytes | SHA-256 |
|---|---|---|
| `aether-hf_0.3.0-beta.26_x64-setup.exe` (Windows installer) | 22,280,591 | `66e029a8cf289482c8fa78af6705eb1f0e9e3777b147d39bc18ad5b5b0050044` |
| `aether-hf_0.3.0-beta.26_amd64.deb` | 28,652,806 | `7108c1f6faed543730ec36fa42f328aa4f228f0404bf3be264290ad208d6b732` |
| `aether-hf_0.3.0-beta.26_amd64.AppImage` | 105,368,056 | `de80a346edf097032c8ac509a6cb294cd0b86c8b6b5f07ec0ae2642a71cd7263` |
| `aether-hf_0.3.0-beta.26_aarch64.dmg` (macOS, Apple Silicon; unsigned, not tried with a radio) | 25,562,427 | `1323b18ae515cec9ab2decdd960e39fef080b11c45180b1c63d248b9045991e2` |
| `aetherd-0.3.0-beta.26-x86_64-pc-windows-msvc.zip` (the daemon the trials ran) | 13,101,904 | `3ab0a796d0884a453d2053f5c6136c47e1409360da4c6fd17b12363f6ab2a0d2` |
| `aetherd-0.3.0-beta.26-x86_64-unknown-linux-gnu.tar.gz` | 13,736,696 | `816e4d5e48e88350f1e003d8659e1c09814f4dee1edfc5c1e9c8a2b146a89e95` |
| `aetherd-0.3.0-beta.26-aarch64-unknown-linux-gnu.tar.gz` | 13,032,310 | `5ccdae3f6adf7e4c52e5631eccca7bcf91c3d61aa8ccd77767eef5f8b0a77de2` |
| `aetherd-0.3.0-beta.26-aarch64-apple-darwin.tar.gz` | 12,621,638 | `473fbfb2f2032455cef428b3938473c123601bde29843adfe0f64fbec71ef883` |
| `Aether-Manual-0.3.0-beta.26.pdf` | 9,848,165 | `57526e9aad639519be1d16821878e4dd7a40ca06b8213917ad96f012473269d8` |
| `aether-hf-0.3.0-beta.26.spdx.json` (software bill of materials) | 3,524,172 | `1daa8d127bb9a7baf0bd41a379c7f15f57301e54aeea85a18587a8a9ec045fff` |

The Windows installer and the daemon are not Authenticode-signed, so Windows SmartScreen may warn on
first run.

## Changes since 0.3.0-beta.24

0.3.0-beta.24 is the build of the earlier speed measurements. Two changes reach the program;
the rest are bench and harness files.

* 0.3.0-beta.25: in the program's own session, a `DISCONNECT` that Winlink Express sends on its
  inactivity timer is held while what is queued could arrive within 40 minutes at the rate the
  session has delivered (ADR-0134 §6). `docs/spec/host-interfaces.md` §3 still says 15 minutes,
  the figure before this change.
* 0.3.0-beta.26: the host port judges a scanning program's step rhythm again after the program
  holds its scan for a call (ADR-0138 §10). It acts only with **Scans channels** on, which was off
  in every trial.

## Known limitations of this build

* Busy-channel deferral fails on the harness in 9 of 9 draws
  ([requirements-map.md](requirements-map.md)).
* On Windows a daemon that crashes is not restarted by the desktop application.
* The 99 % occupied bandwidth has been measured on the audio only, not yet at the radio's RF
  output.
