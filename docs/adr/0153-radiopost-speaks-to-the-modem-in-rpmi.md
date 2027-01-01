# ADR-0153: RadioPost speaks to the modem in RPMI

**Status:** accepted, built 2026-12-16 (the author accepted native RPMI on 2026-12-10, decision
O11 of the FM review, for after the first FM beta). No wire change on the air, no configuration
key, no schema bump.

## 1. Context

RadioPost's programs (the client and RadioPost Gateway) drive a modem through RPMI, RadioPost's
RP-4: JSON lines over TCP on loopback. Aether had no RPMI of its own. RadioPost carried a
translator, its Aether adapter (`adapters/aether` in `KK4ODA/RadioPost`), which held one
WebSocket to Aether's control API for each RadioPost program and turned each RPMI line into
control-API requests and each Aether event back into RPMI. RadioPost ran it inside its own
programs for an address `ws://…`.

That arrangement had three costs:

- **Two programs had to agree on Aether's control API.** A change to a control-API method, an
  event or a status field reached RadioPost only when RadioPost's adapter was changed and
  released. Phase F found three such gaps (F1's bandwidth on an FM call, the station's dial, the
  modem address of an added radio).
- **A translator per program.** The client and RadioPost Gateway each started their own, so a
  modem with both had two translators, each with its own copy of the rules.
- **One more hop to fail.** RadioPost's November logs show its adapter's WebSocket ending on
  Windows' os error 997 while Aether's side was well; each cost the gateway its claim for 5 s.

RP-4 §1 allows a modem to be its own adapter. Decision O11 chose that for Aether.

## 2. Decision

### 2.1 The port

Every `aetherd` whose control API is on listens for RPMI hosts on loopback at its control port
plus 85 (`rpmi::PORT_OVER_CONTROL`). The first radio's 8515 gives RP-4's own default, 8600; each
added radio's 8525, 8535, … gives 8610, 8620, …. A control port of 0 (a test's free port) gives
0. The port follows the control port, so it needs no setting, no profile entry and no schema
bump, and two radios never ask for the same one.

It listens on 127.0.0.1 whatever the control API's bind: RPMI authenticates nobody (RP-4 §2).
A RadioPost program on another computer reaches Aether through the control API and its token,
by RadioPost's translator, as before.

A port another program holds stops nothing. The daemon logs a warning under `rpmi` and runs
without it, and RadioPost translates through the control API as before.

### 2.2 The translator moves into the modem

The translator's rules move into `aetherd` unchanged: `core/aetherd/src/rpmi/` holds
`bridge.rs` (RadioPost's sans-IO bridge at `1f32420`), `wire.rs`, `base64.rs` and `position.rs`
(its RPMI types), and `server.rs`, the port. Each host gets a thread, its own control-API
connection (`ConnectionKind::Rpmi`, named `rpmi` in `status.claims`) and its own bridge. The
thread reads the host's lines through a `PolledStream` (no read timeout on the socket), hands
them to the bridge, answers the bridge's requests through `ControlHandle::call_and_deliver` in
order, and hands it the modem's events as the WebSocket did. A request is answered before
anything else is read, so the bridge meets the order of answers and events it met over the
WebSocket.

Moving the bridge whole, its 32 tests and RadioPost's `rpmi-lines.json` with it, keeps the
behaviour RadioPost's conformance runs already checked. `tests/rpmi_bridge.rs` replays them in
this repository. The copy of `rpmi-lines.json` is taken again whenever RP-4 changes it.

A host that leaves has its call and links ended as `abort` would (RP-4 §1.1,
`Bridge::host_left`), given at most 2 s. Dropping its connection releases its claims
(ADR-0106), as a WebSocket's close did. A daemon that stops tells each host the modem is
going, then closes it (RP-4 §2.1).

### 2.3 What a program sees

`status.rpmi` is `{listening, address, hosts, error}`. RadioPost reads it to decide whether to
connect straight to the port or translate through the control API. Its claims show in
`status.claims` with `kind` `rpmi` and the `app` its `hello` named, so the window's Setup step 1
still says *In use: N1CALL-10 · RadioPost Gateway*. The log has `rpmi` lines for the port, each
host arriving and each host leaving with why.

## 3. What it removes and adds

Removed from the path between RadioPost and the modem: the WebSocket, RadioPost's copy of the
control API's shapes, and a translator per RadioPost program. RadioPost's adapter stays for an
older Aether and for an Aether on another computer.

Added to `aetherd`: one TCP port on loopback, one thread per RPMI host, about 2 900 lines moved
from RadioPost (the bridge and its RPMI types) and 400 new (the port).

## 4. Checks

- The bridge's 32 tests from RadioPost, run here against the moved code, pass.
- RadioPost's conformance tester (`radiopost-tester adapter --at 127.0.0.1:18600 --far
  127.0.0.1:18610`) against two `[sim]` daemons' own ports: A-01 to A-04 pass (A-02 in 144 s,
  as through the translator). A-06 is skipped: `[sim]` has no dial to scan.
- `two_daemons.rs`
  `a_radiopost_program_carries_a_session_over_the_modems_own_rpmi_port`: a gateway host claims,
  listens, a client host calls, sends a message with a reference, both ends see it delivered and
  disconnected, and `status` names the port and its host.

Not checked: Windows and macOS on a radio, and RadioPost Gateway on the air through the port.

## Amendment, 2026-12-19: a call through a digipeater

RP-4 1.12.0 gave `connect` a `via` and `caps` a `via`, the most digipeaters a call may name. The
port answers `caps.via` 1 on the FM air, where a call goes through one digipeater (ADR-0152), and
leaves it out on HF; a `connect` naming more than that is `unsupported` before the station is
asked, and one naming one is the control API's `connect {via}`. The bridge and its test are kept
as RadioPost's adapter has them (`rpmi_bridge.rs`'s
`a_call_goes_through_one_digipeater_on_the_fm_air`). Asked for by RadioPost for Android, whose
handheld calls reach a station through a digipeater on a hill.

## Amendment, 2026-12-29: changes made in Aether's own window

RP-4 1.13.0 lets an adapter tell a host a `status` without an `id` when the station changes
outside the hosts' requests. The port asks the station's `status` again at each `bandwidth` and
`profile` event and tells a host that has said `hello` when the dial, the bandwidths a call is
answered in, the dials scanned or the repeating beacon moved. A bandwidth or profile picked in
Aether's window had reached RadioPost only at its next ask, every 30 s while it listens. The bridge
and its test are kept as RadioPost's adapter has them (`rpmi_bridge.rs`'s
`a_change_in_aethers_window_is_told_as_status`).
