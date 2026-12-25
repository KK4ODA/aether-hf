# Claimed path and known limitations

Aether HF 0.3.0-beta.26 claims both of the standard's paths: Path A (speed) and Path B (weak
signal). Both passed our own run of the Appendix A screen
([bench/arsfi/SUBMISSION.md](../../bench/arsfi/SUBMISSION.md)), and the formal test can accept the
modem on either.

## The claim

| Path | Our screen | Margin |
|---|---|---|
| A, speed | Each of WGN, MPG and MPP meets its target at two of three S:N points; 45 of 45 trials delivered | The three points under target miss by 12.2 % (WGN +20), 3.0 % (MPG +30) and 6.0 % (MPP +30) |
| B, weak signal | MPG 20 of 20 at 1,689 B/min, MPP 20 of 20 at 1,582 B/min, against 1,500 | 5.5 % (MPP) and 12.6 % (MPG) over the aggregate; the first five trials of each, the screen itself, 1,621 and 1,753 B/min |

## Known limitations and how each is addressed

Each item has a known remedy, and none needs a change to the waveform or the link protocol. Six
of them cannot change the screen's figures: none acts while a session carries mail. The other two concern how the test bench is set up, and ARSFI's own
test on its hardware settles them. For the weak path, the record states exactly how our bench set
0 dB.

| Limitation | Remedy | Effect on the results |
|---|---|---|
| Busy-channel deferral: on the harness the station did not reliably hold a new call while another mode was on the frequency (9 of 9 draws). The detector's 0.75 s hangover is shorter than other modes' turnarounds, a far station under its 6 dB margin goes unseen, and a long transmission is learned as the noise floor ([requirements-map.md](requirements-map.md)) | Detector settings and rules in a later build, work already started: a hangover longer than a turnaround, a lower margin, and no floor learning during a transmission. Each is checked on the same harness scenarios | None. The detector only holds a call before a session; the screen's channel carries no other station |
| On Windows the desktop application does not restart a daemon that crashes; it shows a dialog. The Linux service already restarts it after 5 s | The application restarts the daemon on any unexpected exit, as the Linux service does | None. No daemon crashed in any trial |
| The weak path's S:N during traffic: at 0 dB the link falls back to tone frames, which carry 5.5 dB more power than OFDM frames under the same noise, so our trials' S:N, measured over the data, read 0.5 to 4.4 dB | Our bench set 0 dB as Appendix A's A2 describes: the noise against the mean square of the modem's transmit audio, measured at each receive input with the noise off, then held fixed. Every trial also records the S:N measured over the data, so ARSFI can compare its own setting with ours | None on speed. On the weak path ARSFI's 0 dB would be harder than ours only if it set the noise against the signal during traffic |
| The channel ran in software: the IONOS firmware's own code on the PC, through two resamplers, in place of a SIM box between two sound cards | ARSFI's formal test runs on its hardware IONOS, which measures it directly | Settled by that test. Ours ran the same firmware code, and no trial lost or starved audio |
| Occupied bandwidth measured on the audio: 2,261.7 Hz at the widest state, 138 Hz under the 2.4 kHz ceiling | The same measurement at the radio's output into a dummy load, planned | None |
| The builds are not code-signed, so Windows SmartScreen may warn on first run. The macOS build is unsigned and has not been tried with a radio | Code signing through SignPath Foundation's free signing for open-source projects | None |
| Section 4 had two sessions not delivered, k7-2 and k7-5, with no message lost or doubled: the bench's driver did not call again after a failed recall | Fixed in the driver during the run; every later recall session delivered | None on Appendix A. Section 4 still had no failure |
| `docs/spec/host-interfaces.md` §3 says a held `DISCONNECT` is kept while the transfer can finish within 15 minutes; the build allows 40 | A one-line correction | None |
