# VARA HF, Aether and ARDOP Burst on ARSFI's channels: the method

Agreed by Facundo line by line on 2026-12-26 (03:30Z to 03:49Z), before any run; the ARDOP Burst line
at 03:50Z. A result is
read only against this text; a change to it is a new decision, written here with its date.

- **Goal.** Goodput of each modem on ARSFI Appendix A's channels, through the same client, channel
  and S:N, so the three can be set side by side: VARA HF, Aether and ARDOP Burst (agreed as the
  third by Facundo on 2026-12-25, under this same method).
- **ARDOP Burst (agreed 03:50Z).** ARDOP Burst ships only in Winlink Express's beta
  channel, from 1.8.6.7 (Winlink's announcement, 2026-12-14), as the ARDOP_Win bundled with it; both
  ends need it. So its trials use a third and fourth scratch copy (`wle-a-beta`, `wle-b-beta`) on the
  beta channel, with the Winlink Express and ARDOP_Win versions recorded per trial. That client is a
  different version from the 1.8.6.0 that drives VARA and Aether, and the results say so beside the
  ARDOP cells. Terms: the 1.8.6.0 licence (`Winlink Software License.rtf`) says nothing of benchmarks
  or publishing results; the announcement names no separate licence or fee for Burst; no beta terms
  were found online. Facundo reads whatever the beta shows when it is turned on, and accepts it or
  not. If Burst is not ready when VARA and Aether are, the report covers two modems and says why;
  it does not run as three.
- **Modems and versions.** VARA HF 4.09 (two scratch copies of `C:\VARA`, both registered: KK4ODA,
  WD5EMA). Aether: the daemon built from master, `0.3.0-beta.29` (`21c59021`), or the release named
  at run time. Winlink Express 1.8.6.0 for VARA and Aether. Each run records the versions.
- **Client.** Two scratch Winlink Express copies (1.8.6.0 after their first-start autoupdate), KK4ODA (A) and WD5EMA (B), *Vara HF P2P*,
  2300 Hz, no rig control. The same client drives both modems.
- **Channel (agreed by Facundo, 2026-12-26 03:30Z).** ARSFI's IONOS firmware (`bench/arsfi/ionos-stream`), profiles WGN,
  MPG, MPP, run in real time between the cables: A into cable A, out of cable B to station B; B into
  C, out of D to A, through `bench/ab/ionos_cable.py` (built 2026-12-26: a steady tone through
  WGN at 20 dB measured 19.99 dB, no audio dropped).
- **S:N (agreed by Facundo, 2026-12-26 03:47Z).** A2's: mean-square signal (noise off) over mean-square noise (signal
  muted), 300-3300 Hz, each direction apart, the signal over the blocks its sender radiated whole.
  Each modem's level is found once by a short transfer on WGN with no noise (the receiver's
  measured signal), the noise set from it for that modem's trials, and every trial's measured S:N
  recorded; a trial more than 1 dB from its point is reported as measured, not dropped.
- **Points (agreed 03:49Z, with the lines below).** Speed: 120,000 B within 10 minutes at +20, +25 and +30 dB on WGN, MPG and MPP. Weak:
  32,000 B within 40 minutes at 0 dB on MPG and MPP. One incompressible `.dat` attachment per size,
  the same file for every trial.
- **Trials (agreed by Facundo, 2026-12-26 03:48Z).** Five per point per modem: ARSFI's five, since its pass rules count five (all five deliver at a speed point; four of five at the weak point).
- **Timing.** From the sender's connect to the message whole at the receiver, from Winlink Express's
  session log; the attachment checked against the original.
- **Order.** The modems rotate point by point, each taking the first slot in turn. VARA and Aether
  may start before ARDOP Burst is ready (agreed 03:50Z); Burst's trials then run at each point
  once it is, and the report gives each cell's dates; the sender
  alternates between A and B.
- **Result.** Section 3's goodput per cell: verified bytes over all the cell's minutes, a failed
  trial counting no bytes and its whole deadline; the ratios between the modems per cell. A trial is rerun
  only when the channel tool reports over/under counts (the PC fell behind).
- **Not judged.** The radio path (no AGC, ALC or keying delay on cables).

## Amendments

- 2026-12-26 16:19Z: VARA HF's About box reads 4.9.0 (its file version reads 4.09); Facundo confirmed
  both modems ran through one chain and one level method. Aether ran the v0.3.0-beta.26 release's
  daemon (SHA-256 checked against the release's SHA256SUMS). Results: `vara-2026-12-26/`.
- 2026-12-27 03:15Z: ARDOP Burst runs on two beta copies (`wle-a-beta`, `wle-b-beta`), Winlink Express
  1.8.6.13 with ARDOP_Win 1.9.5.622 (file versions; Facundo read 1.8.6.13 in the program). The licence
  file the beta installed is identical to 1.8.6.0's.
- 2026-12-27 03:48Z: ARDOP's level, by the same rule (WGN, no noise, each station sending once,
  `runs/levels-ardop-2`): A -13.10 dBFS, B -14.35 dBFS. A first single run (`runs/levels-ardop`)
  read A at -14.29, so ARDOP's level moves by about 1 dB from trial to trial; every trial's
  measured S:N is recorded and a trial more than 1 dB off its point is reported as measured.
- 2026-12-27 04:15Z, before ARDOP's first counted trial (Facundo left the choice open; the
  coordinator advised A2's text): **ARDOP's noise is calibrated at every point.** ARDOP's mean
  power moves with the mode it sends (its pilot at MPG +20 met 21.2 dB on the data path and 23.2 on
  the return, with the noise from the level run). So before each point's five trials one trial at
  that point, with the noise from the level run, measures the mean square at which the sender's
  **data frames** arrive (A sends it; the profile's calibrated mean gain is taken back out); that
  level sets the noise for both directions of the point's five trials. Calibration trials go to
  `runs/calib-ardop/` and are never counted. A counted trial more than 1 dB off its point is still
  reported at its measured S:N, not dropped or rerun. Every trial also records the sender's peak
  and mean level at the cable (`tx_peak_dbfs`, `tx_rms_dbfs`, `tx_papr_db` in its
  `channel.json`), so the results can be read at equal peak power as well as at A2's mean square.
- 2026-12-27 04:15Z, found while writing the line above: under the level-run rule VARA's and
  Aether's weak trials also ran above 0 dB on the data path (VARA MPG 0 dB 2.3 to 3.0 dB, MPP
  2.3 to 2.6; Aether MPG 0.3 to 2.8, MPP 0.3 to 1.1). Their speed trials were within 0.8 dB.
  Whether their weak points are run again under the calibration rule is Facundo's decision.
- 2026-12-27 13:09Z, Facundo's decisions: (1) VARA HF's and Aether's weak points (MPG and MPP at
  0 dB) are run again under the calibration rule above, one uncounted calibration trial and five
  counted trials a point and modem; the weak trials already run stay in the record as run under
  the level-run rule, labelled so. (2) Order on the PC: a no-noise split test for ARDOP (through
  the channel tool, then with the cables patched straight through) to find whether its burst
  failures come from ARDOP_Win or from the bench's audio path; ARDOP's weak points; then the rerun.
  (3) ARDOP's results are not published until the split test explains the failures; by Section 3
  its trials, failures included, count as run.
- 2026-12-28 03:50Z, the split test (no noise, WGN, two trials each way, not counted; the TNCs'
  debug logs counted): through the channel tool (`runs/split-channel`) 42 of 117 data bursts did
  not decode whole; with each TNC's capture set straight to the other's playback cable, no
  channel tool in the path (`runs/split-patch`, the templates' TNC files patched for the test and
  put back after), 19 of 80. The failed bursts read -0.3 to 8.4 dB in ARDOP's own S:N on a path
  with no noise. So the failures are not the channel tool's: they come from ARDOP_Win 1.9.5.622 on
  this PC through the virtual cables, which carried VARA HF's and Aether's trials too. By Section 3
  ARDOP's trials count as run; its results stay unpublished as decided at 13:09Z on 2026-12-27.
  A first attempt at the patched run was not patched (the batch restores each copy from its
  template) and is kept as `runs/split-patch.not-patched`.
- 2026-12-29 02:03Z, Facundo's decision (a decision card, relayed): **0 dB is set from the clean
  path, before the test**, for every modem. It replaces the per-point calibration of 2026-12-27
  04:15Z and the three-draw proposal of 2026-12-28. Read here as the rule of 2026-12-26 03:47Z:
  each modem's level measured once with no noise (its level run), the noise set from it and held
  fixed for all its trials; the equal-peak figures are published beside the results. So:
  VARA HF's and Aether's trials of 2026-12-26 (speed and weak) count as run; their weak-point
  reruns of 2026-12-28 (`count-vara-calib`, `count-aether-calib`) used the replaced rule and are
  kept in the record, not used. Every ARDOP trial (`count-ardop`) used the replaced rule, its noise
  set 0.15 to 3.06 dB away from what its level run gives (A -13.10, B -14.35 dBFS, mean -13.73),
  so ARDOP's eleven points run again under this rule into `count-ardop-clean`, weak points first.
- 2026-12-29 09:23Z: ARDOP's eleven points under the clean-path rule are done (`count-ardop-clean`,
  55 counted trials, 52 delivered; the three not delivered each ran their whole deadline). Not
  published, as decided on 2026-12-27: its bursts fail with no noise and no channel tool in the
  path (2026-12-28 03:50Z).
