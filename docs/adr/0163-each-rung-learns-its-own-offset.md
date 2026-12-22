# 0163: Each rung learns its own offset

**Status:** accepted 2026-12-22 (Facundo's choice after rate review 5); built in the model and the
port. Judged on the harness only, not on the air. No wire change; a station that runs it talks
to one that does not.

## 1. Context

C1 (ADR-0099) guesses how a rung it has not measured would do from a prior: the AWGN curve read
under the station's SNR reading. On the 2300 Hz air that is 1 dB (ADR-0111). It also subtracts an
offset learned for the rung's family, floor or OFDM. Every frame of the family that is not
combined moves the offset by `gain × (p − decoded)`, where `p` is the prior's chance for that
frame.

Rate review 5 (`docs/research/rate-control-5/`) built a harness path that fades as the field's
strong 2300 Hz paths did (`bench/scenarios/rate5/80m-strong-qsb-mail-2300`). It decodes first
copies at 0.79, 0.78 and 0.60 at rungs 11, 12 and 14, against the field's 0.77, 0.79 and 0.56.
On it the controller's climb to rung 14 was right: rung 14 held throughout was 13 % faster than
the controller.

The loss was elsewhere. In 4 draws of 10 the session stayed at rung 11 to its end and took
190–209 s, against 150–182 s for the others. Each dip failed frames at rung 11 and moved the
one OFDM offset up by 5–7 dB. Rung 12's guess sank with it, though rung 12 had decoded through
the same dips. A try of rung 12 then could not win against a prior worth two frames that said
it would fail. One number stood for twelve rungs, and the rung failing most set it.

## 2. Decision

Each rung keeps its own offset beside the family's.

- A rung's offset starts at its family's offset the first time one of its frames is observed.
- After that it moves only with that rung's own frames, by the same rule and gain the family's
  uses: `gain × (p − decoded)`, with `p` read under the rung's own offset, clamped to −5…20 dB.
- A rung's prior reads its own offset once it has one, and its family's until then.
- The family's offset is kept and updated as before, from every frame of the family, with `p`
  read under the family's offset. It is the guess for a rung never sent at.

The model is `RateController._rung` and `_prior_p(mode, snr, offset)` in
`model/aether_model/link/rate.py`; the port is `RateController::rung_offset`, `offset` and
`prior_p_at` in `core/aether-link/src/rate.rs`. The four channels' mean prior
(`safe_first_mode`, `path_prior`) reads the same offset. Only fresh controllers call it, so for
them it is still the family's.

What it removes: nothing. It adds one value per rung. A per-rung offset that only replaced the
family's would leave every unmeasured rung at 0 dB, which ADR-0099 §3.4 showed walks a failing
path down through unmeasured OFDM rungs.

## 3. Evidence

All results are from the harness, with paired draws against `eccaaac` (0.3.0-beta.22). No run
had a radiated overlap. The details are in `docs/research/rate-control-5/01-results.md`.

| path | draws | before | after | paired median |
|---|---|---|---|---|
| quick fades, field-matched | 20 | mean 178.9 s | mean 170.8 s | ×0.987, 10 faster, 4 slower |
| slow deep fades | 20 | mean 177.5 s | mean 176.9 s | ×1.006, 6 faster, 8 slower |
| seven everyday 2300 Hz paths | 10 each | | | nothing slower; 40 m Good mail ×0.983, 20 m DX file 922 to 952 bit/s |

Three of the five stuck draws were freed (190 to 169 s, 209 to 168 s, 198 to 181 s). The other
two stayed at rung 11. The survival scenarios and the 500 Hz air are in §4.

## 4. The survival set and the 500 Hz air

The rule applies on both airs, so the 500 Hz air was run too: eight scenarios, four draws each,
paired (`80m-steady-mail`, `-strong-moderate`, `-weak`, `-qsb-dropout`, `-nvis-evening`,
`-winlink-exchange`, `-agc-carrier-outside` and `20m-dx`, all at 500 Hz). The mean air was
300.3 s before and 300.2 s after, the paired median ×1.000, and no run had a radiated overlap.
The 20 m DX file was faster in three draws of four (209 to 162 s at best). One draw of
`80m-agc-carrier-outside-500`, the scenario that sits at its budget's edge, failed with this
change. It passed both reruns at 276.6 s, against 271.1 and 285.9 s for the build before. A
second draw failed on both builds.

The seven hostile 2300 Hz scenarios, three draws each, are a survival test: each completes, no
overlap, no scenario's median more than 25 % longer. All 21 runs passed on both builds, with no
overlap, and the total air was 3795.6 s before and 3794.7 s after. Five scenarios ran the same.
On the VARA-class QRM two draws of three were 11 % and 17 % longer, the scenario's median
257.7 to 284.9 s. On the RTTY contest one draw was 20 % longer and two were 17 % and 18 %
shorter, its median 268.5 to 320.9 s. Both stay inside the bound. Under QRM that comes and goes,
a rung's own offset follows the QRM's bursts more closely than the family's did, and that can
cut either way.

## 5. Limits

The gain is 4.5 % in the mean on one path, and only on draws a fade had pushed off course. The
harness's fading is a model. Whether field sessions show the same stuck-at-rung-11 stretches,
and whether they end sooner, is for the daily session reviews to read once a release carries
this: K2MO's and KK4ODA-1's strong 40 m and 80 m sessions are the cases.
