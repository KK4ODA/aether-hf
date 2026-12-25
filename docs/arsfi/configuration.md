# The settings every trial ran with

Every trial of the screening record and of Section 4 ran both daemons with the same settings
file, written by the bench before the first trial and never changed:
[station-beta26-screen.toml](station-beta26-screen.toml). It holds nothing secret. The copy here
is the file as the daemon kept it after its first start (schema 21); only the recording folder is
replaced by a placeholder. The two stations' files differ in their callsign and ports alone.

| Station | Callsign | Control port | Host port (data port +1) |
|---|---|---|---|
| Appendix A, sender of odd trials | KK4ODA | 8550 | 8350 |
| Appendix A, sender of even trials | WD5EMA | 8551 | 8370 |
| Section 4, client | KK4ODA or WD5EMA, as above | 8550 | 8350 or 8370 |
| Section 4, gateway | KK4ODA-10 | 8551 | 8340 |

The bench writes the file from `tools/session_matrix.py` (`STATION_TOML`) through
`bench/arsfi/wle/drive.py`, at commit `1293c0e`, the tree the record ran from.

## The settings that matter on the air

| Setting | Value | What it does |
|---|---|---|
| `[radio] bandwidth` | 2300 | The 2300 Hz air. Winlink Express's `BW2750` runs as 2300 |
| `[radio] max_mode` | 25 | The fastest rung allowed: all 26 rungs of the 2300 Hz air |
| `[radio] wait_for_clear` | true | A call waits for a clear channel (see the busy-channel result in [requirements-map.md](requirements-map.md)) |
| `[radio] busy_threshold_db` | 6.0 | The channel reads busy 6 dB over the learned noise floor |
| `[radio] max_key_s` | 30.0 | The key-time watchdog |
| `[radio] call_tries` | 2 | A call's tries when the program does not say `RETRIES` |
| `[radio] answer_gap_ms`, `turnaround_ms` | 0, 0 | No extra wait for a slow radio's turnaround |
| `[radio] compress` | false | Aether's own compression off; B2F compresses its messages itself |
| `[radio] cw_id` | false | The setting; both callsigns are US callsigns, which identify at the end of every session whatever it says |
| `[radio] identify_by` | morse | The closing identifier in Morse, 20 words a minute |
| `[audio] tx_level` | 0.25 | The transmit level, a sine's amplitude as a share of full scale |
| `[host] enabled` | true | The VARA-compatible host port, which Winlink Express and RMS Trimode use |
| `[host] scans` | false | The program does not move the radio between channels |
| `[host] trace` | true | Every host line logged |
| `[record] auto`, `send_to_project` | true, false | Every session recorded; nothing uploaded |
| `[update] check` | false | No update question during the runs |

## The settings that belong to the bench

| Setting | Value | On a radio |
|---|---|---|
| `[ptt] kind` | none | The bench's channel software keys nothing and needs no keying. A radio needs CAT, a serial line, a CM108 pin, rigctld, FLRig, or the host program keying it |
| `[regulatory] profile` | "" | No rules profile: the bench is not on the air. A gateway sets its country's rules profile and Control **Automatic**; the Winlink programs' setup in Setup step 5 sets the control |
| `[sim] snr_db` | 30.0 | Not used: the daemons took their audio from the channel software (`aetherd --channel`) |
| `[audio]` devices | none named | The channel software in place of a sound card |
