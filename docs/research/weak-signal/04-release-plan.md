# Building ADR-0170 for release (link protocol 14): the plan and where it stands

The bench build (`docs/research/weak-overhead/bench/combined-beta40.patch`, on beta.40; a local
commit `792dcc68` in the `ws4` worktree) is the reference: the release build does the same things
with no switch, model first. Gates are ADR-0170's.

## Steps, in order

1. **Model frame tables** (`model/aether_model/frame/modes.py`): `FrameLayout.every/step/plain`,
   `GRID12`, `NARROW_GRID`, `GRID_TWINS` (indices 20–29), `NARROW_TWINS` (13–22 twins of modes 3–12,
   23–24 the 256-QAM ¾ and ⅞ top rungs), `AirInterface.grid/grid_modes/grid_twins/top_rungs`,
   `grid_twin`, `is_grid`, `rung_of`, ladder with the top rungs. **Done.**
   Rate tables: `NARROW_*` extended to rungs 15–16 (thresholds estimated). **Done.**
2. **Model fading pipe entries** for modes 23–24 at 500 Hz (`bench/baselines/fading_pipe.csv` via
   `tools/calibrate_fading.py`), once step 3 can send and receive them. Open.
3. **Model PHY**: transmit a grid frame (its chips on symbols 0 and 16: the port's `grid_chips`,
   SplitMix64 seed 20 261 230, bound 0.45, 0.5 for 16-chip sequences, drawn against the ordinary
   sequences' parts 0 and 2 and the dense ones); receive it (`DenseReceiver` on the grid layout,
   naming among twin sequences only when the station asked, `rx.rs::name_grid`); the Doppler pick
   on LONG frames (`rx.rs::doppler_pick`); R1, `tone100-control` (7 bytes, 56 data symbols at
   FAST100's numerology, pattern 25). **Done.**
4. **Model link** (`link/frames.py`, `link/granted.py`, `link/rate.py`): protocol 14; R1 for every
   session floor control frame on the wide air but identification frames and the acceptance;
   rooms 15 (wide) and 12 (narrow) with `with_long_rooms`; the wish bit and the capacity swap
   (`take_wish`, `decide_wish`, `LAYOUT_DOPPLER_HZ` 3); top rungs' capacity 0 until the wish;
   `with_floor_jump` and `with_floor_room(6)` at 500 Hz; a left session's terms (`left_long`, the
   fast format). **Done.**
5. **Model tests**, then the vectors: `make_phy_tables.py`/`make_phy_vectors.py` (R1, twins at both
   airs, top rungs), `make_link_vectors.py` (frames, rate tables), `make_granted_vectors.py`
   (sessions: reply, long rooms, grid at both airs, a leaving station). **Done.**
6. **Port**: the bench code with its switches removed and protocol 14, replayed against the
   vectors; `PROTOCOL_VERSION` 14, the shell's `LINK_PROTOCOL` 14; configuration schema (500 Hz
   `max_mode` 14 → 16) with the shell's `SCHEMA_HISTORY`; the harness's default 500 Hz
   `max_mode` 16; occupancy table regenerated. **Done** but the occupancy table (step 7): PHY,
   link and daemon ported (`5f9f654c`, `01ed4033`), master's beta.44 merged and the vectors
   regenerated on it (`1c9b2d8f`), schema 24 (`narrow_grid_rungs`) and the shell (`b149f47a`).
   The core workspace's tests and clippy pass, two-daemon sessions at 500 Hz included. The shell
   passes but `every_release_is_known_by_the_settings_it_reads`, which waits for the package
   version to read beta.45 (the release bump).
7. **Docs**: `tools/make_spec.py` tables, the manual (rung tables, change log), ADR-0170 accepted
   with its gates' results. **Done.**
8. **Gates 2–8** on the harness against the current release, then PR, CI, beta. Gates run
   (ADR-0170 *Results*): 500 Hz MPP 0 and MPP −10 missed, the author accepted both on
   2027-01-01. PR, CI and beta.45 under way.

PR 91 (ADR-0169) merged as beta.44 and is merged into this branch.
