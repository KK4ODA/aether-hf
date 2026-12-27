# VARA HF 4.9.0 and Aether 0.3.0-beta.26 on ARSFI's Appendix A channels, 2026-12-26

Aether's goodput was higher than VARA HF's at all eleven points. Aether met ARSFI's target at 7 of
11 points; VARA met none. All 110 trials delivered their file whole, every SHA-256 matched.

Our own run on a simulated channel, not ARSFI's, and a separate run from the screening record in
`bench/arsfi/wle/sub26c/`. The method, agreed by Facundo line by line before any trial, is
[`../ARSFI-COMPARISON.md`](../ARSFI-COMPARISON.md). In short: two scratch Winlink Express 1.8.6.0
copies (KK4ODA and WD5EMA) in *Vara HF P2P* at 2300 Hz drive both modems; ARSFI's IONOS firmware
runs WGN, MPG and MPP in real time between four virtual audio cables on one PC (AriFacuPC); the S:N
is A2's, measured in each direction over 300-3300 Hz; five trials a point a modem, the modems
taking turns point by point. Counted from 2026-12-26 04:37Z to 2026-12-27 01:19Z.

Goodput in B/min (bytes over the cell's minutes, Section 3):

| Point | VARA HF 4.9.0 | Aether 0.3.0-beta.26 | Target | Aether / VARA | VARA trial s | Aether trial s |
|---|---|---|---|---|---|---|
| WGN +20 | 31,718 | 37,372 | 44,000 | 1.18 | 223-232 | 190-194 |
| WGN +25 | 36,243 | 45,472 | 44,000 | 1.25 | 195-201 | 152-175 |
| WGN +30 | 35,736 | 47,707 | 44,000 | 1.33 | 195-208 | 144-156 |
| MPG +20 | 19,424 | 26,572 | 23,650 | 1.37 | 342-401 | 248-294 |
| MPG +25 | 21,798 | 33,758 | 31,350 | 1.55 | 285-351 | 207-222 |
| MPG +30 | 23,712 | 39,797 | 41,250 | 1.68 | 276-352 | 172-188 |
| MPP +20 | 14,261 | 25,231 | 24,200 | 1.77 | 476-542 | 266-295 |
| MPP +25 | 15,886 | 30,960 | 26,400 | 1.95 | 416-526 | 229-235 |
| MPP +30 | 15,538 | 34,823 | 37,400 | 2.24 | 444-504 | 191-214 |
| MPG 0 dB | 1,328 | 1,573 | 1,500 | 1.18 | 1363-1509 | 898-1472 |
| MPP 0 dB | 1,458 | 1,489 | 1,500 | 1.02 | 1233-1418 | 1107-1553 |

Aether missed WGN +20 by 15 %, MPP +30 by 7 %, MPG +30 by 4 % and MPP 0 dB by 0.7 %. Each channel
met its target at 2 of 3 speed points, the screen's rule for the speed path; the MPP 0 dB miss means
this run did not meet the weak path. VARA missed every target, by 3 % at MPP 0 dB and by 11 to 58 %
elsewhere.

Measured S:N on the data path (the noise set once from each modem's level with no noise, as the
method then said): the speed points within 0.8 dB of their point for both modems; the weak points
above 0 dB for both, VARA MPG 2.3 to 3.0 and MPP 2.3 to 2.6 dB, Aether MPG 0.3 to 2.8 and MPP 0.3
to 1.1 dB. A trial's figure is in the CSVs (`snr_data_db`, `snr_return_db`).

ARDOP Burst, the method's third modem, has not run: it needs two more scratch copies on Winlink
Express's beta channel. VARA's version is read from its About box (its file version reads 4.09).
Nothing here measures VARA's signal: only the time Winlink Express took to deliver a file.

Files: `results-vara.csv` and `results-aether.csv` (every trial: times, measured S:N each way,
SHA-256, teardown), `RESTARTS.md` (a stop, 8 automation rows removed before they ran, a pause),
`plot_results.py` (draws [`docs/images/arsfi-vara-comparison.png`](../../../docs/images/arsfi-vara-comparison.png)).
The drivers are `../run_comparison.py`, `../cable_drive.py`, `../ionos_cable.py` and
`../../arsfi/wle/batch.py`.
