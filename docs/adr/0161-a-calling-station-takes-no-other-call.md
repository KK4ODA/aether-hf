# ADR-0161: A calling station takes no other call; a session nobody owns can be ended

**Status:** accepted 2026-12-18 (the author's choice on the decision card); built, tested in the
daemon and the panel. Not on the air.

## 1. Context

On 2026-12-18 at 22:15Z KK4ODA-1 (HAM-MiniPC, 0.3.0-beta.11, automatic control) ran the RadioPost
client, which had claimed `KK4ODA` and was calling K4NWX on 14.107 MHz. RadioPost Gateway, which
holds `KK4ODA-1`, was not running. K2MO called `KK4ODA-1`, and Aether answered: the client's call
to K4NWX stopped, a session with K2MO came up as slave, 330 bytes arrived and nobody read them.
The client's **Abort** was refused (`not_owner`) at 22:17:58 and 22:18:08. K2MO disconnected at
22:18:30.

Two gaps let it happen.

- `Station::unanswered` applies the refusals of ADR-0106, ADR-0107 and ADR-0108 (who holds a
  callsign, whether it listens, automatic control) only while the engine is idle. While it calls,
  the engine's `on_request` takes any call to its callsigns, and those are Setup's own plus every
  claim's. Its only exception is ADR-0126's simultaneous call from the station it calls.
- `may_act_on_session` lets a program act only on its own session. A session with no owner (the
  panel's, or one answered for nobody, as here) could be ended only from the panel.

`KK4ODA-1` was both Setup's callsign and the gateway's, so nothing in the header said that calls to
it would not be answered by a program.

## 2. Decision

1. While the engine calls, the daemon refuses every call and every probe except the station it
   calls (whose simultaneous call ADR-0126 settles). The log says *a call from X to Y not answered:
   this station is calling Z*. Nothing changes in the engine or on the air.
2. A called session that no program owns may be disconnected or aborted by any program, as by the
   panel. A session a program owns stays that program's.
3. The header's programs chip names the callsign each listening program answers (*RadioPost
   Gateway · answers KK4ODA-1*, *…* for more, the tooltip listing all), in place of *listening*.
   Whenever the station's first own callsign is held by no program and not answered, the chip
   adds *KK4ODA-1 not answered* in amber, with the reason in the tooltip; it said so before only
   with no program present.

## 3. What it removes

The answering of a call while calling, which no rule asked for. The `not_owner` refusal for a
session no program owns. The word *listening* on the programs chip, which said that a program
answered but not as which callsign.

## 4. Tests

`a_station_calling_out_does_not_take_another_stations_call` (station.rs) fails without rule 1
(checked by planting the old condition) and passes with it; after the call is aborted, the other
station's next try connects. `a_program_may_abort_a_called_session_nobody_owns` holds rule 2.
`tools/manual/panel_check.mjs` has the scenes *the station's own callsign not answered* and *a
listening program names its callsign*.
