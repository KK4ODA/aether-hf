# Restarts and removed rows of the counted run

- 2026-12-26 10:19Z: the Claude session that had started the run ended. Every copy step after
  that failed in its first second (robocopy exit 3221225794, 0xC0000142: the child could not
  start). VARA's MPP+20 trials 2-5 logged 8 automation rows (attempts 1 and 2 each) that never
  ran; the remaining points logged nothing. The 8 rows were removed from
  `count-vara/results.csv` (the file before is `results.csv.before-restart`) so those trials run.
- 2026-12-26 11:45Z: restarted from the same session's background task; it resumed at MPP+20
  trial 2 for VARA. From the next start of `run_comparison.py`, the run stops at the first
  automation fault (commit after c58f6de2, `--stop-on-fault`).

- 2026-12-26 12:57Z to 14:57Z: paused at Facundo's request with the stop file, after Aether's
  MPP+20 trial 5; resumed at MPP+25. No trial was cut.

## VARA version

VARA HF 4.9.0 by its About box (Facundo, 2026-12-26).
