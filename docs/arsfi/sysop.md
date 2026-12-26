# Running Aether on an RMS Trimode gateway: enable, disable, roll back

A sysop turns Aether on for a Trimode gateway with one tick in Aether's Setup, turns it off with
the same tick, and goes back to an earlier version of Aether from the Help menu. Each step below
is in the operator's manual of 0.3.0-beta.26 (`Aether-Manual-0.3.0-beta.26.pdf` on the release
page), which this page summarises. Aether runs beside VARA: neither is uninstalled.

What Aether is to Trimode: a modem on the VARA HF TCP host port (`127.0.0.1:8300` by default, data
on the next port up). Trimode starts it as its "VARA program" and talks to it with VARA's published
commands. Aether's signal on the air is its own: an Aether gateway serves Aether clients only, and
must not be listed as a VARA gateway.

## Before you start

* Aether installed on the gateway's computer (`aether-hf_0.3.0-beta.26_x64-setup.exe`, which
  installs for the current user and needs no administrator rights).
* The radio's sound card chosen in Aether's Setup step 2, its receive level *Good* on a quiet
  frequency (Setup step 3) and the drive set with **Set drive** on the Session tab.
* Trimode already working with VARA HF.

## Enable

1. Close Trimode. It writes its settings back when it closes, so a change made while it runs would
   be lost.
2. In Aether, Setup step 5, **Winlink programs**. The list shows one row for each Trimode install,
   named for its first channel's callsign.
3. In the row's **Keying**, choose who keys the radio: *RMS Trimode* (it keeps its own PTT and
   radio control, as with VARA) or *Aether* (Aether keys the radio the way Trimode did, and turns
   Trimode's PTT off; on a shared CAT port Trimode's radio is set to *Manual*, so it no longer
   tunes or scans).
4. Tick the row. A window lists every Trimode setting that will change and what the new Aether
   profile holds. Press **Set up**.

   Aether then makes the profile *RMS Trimode* followed by the channel's callsign: that callsign,
   the widest VARA channel's bandwidth (Trimode's 2750 runs as 2300), Control **Automatic** (only
   Trimode answers calls), **Wait for a clear channel** on, and **External programs** on at the
   port Trimode's VARA TNC points at. In Trimode it names Aether's application
   (`%LOCALAPPDATA%\Aether HF\aether-hf.exe`) as the VARA program. Trimode's settings file as it
   was is kept beside it with `.aether.bak` added.
5. Check what the setup leaves to you: the rules' licence class (Setup step 1), the levels and the
   sound card.
6. Start Trimode. It starts Aether, attaches, says `MYCALL`, `BW2300`, `CWID ON`, `PUBLIC ON` and
   `LISTEN ON`, and the gateway listens. A chip in Aether's header says the program is listening.

A Trimode that scans several channels needs **Scans channels** ticked in Setup step 5, so that a
call heard on one channel is not answered on the next.

Setting up by hand, without the tick, is in `docs/user/winlink-gateway.md` §3.

## Disable

Untick the row in Setup step 5 and press **Go back to VARA**. Aether puts back each Trimode setting
it changed, unless you changed it since (those are listed and left as you have them), and keeps
Trimode's file as it was with `.aether-undo.bak` added. Trimode starts VARA again at its next
start. The Aether profile stays, so enabling again is the same tick.

## Roll back to an earlier version of Aether

*Help > Restore the previous version…* in Aether's window. Every version installed is kept on the
computer (`%LOCALAPPDATA%\aether-hf\rollback\` on Windows), so this works without the Internet.
It works on Windows and with the Linux AppImage. With the Linux `.deb` or on macOS, install the
older release from the releases page.

A version that changes the shape of the settings file keeps the old file first
(`station.toml.bak-v20`, named for the shape it was in). Going back across such a change puts that
copy back before installing and keeps the current settings as `station.toml.newer-v21`. The two
numbers here are an example.

Updates come from the release channel the station follows (`beta` for a pre-release such as this
one). Nothing is installed without the sysop's yes in the updates window, and `[update] check =
false` in the settings file stops the question at start, which holds a gateway on one version.

## A headless Linux gateway

The daemon runs without the window under systemd (`deploy/aetherd.service`): enable it with
`systemctl enable --now aetherd`, disable it with `systemctl disable --now aetherd`. The unit
restarts the daemon 5 s after it fails. Roll back by installing the previous release's
`aetherd-<version>-<target>.tar.gz` in its place; its settings file is read as above.

## When something goes wrong

* The **Log** tab shows the daemon's log; with `[host] trace = true` in the settings file it shows
  every line Trimode and Aether exchange.
* **Send files…** on the Log tab gathers the logs, the recordings of the hours chosen and a
  diagnostic bundle into one zip, to send to the project or to e-mail.
* Logs are kept 30 days in `logs\` beside the settings file
  (`%APPDATA%\aether-hf\` on Windows).
* Support: the issues page, https://github.com/KK4ODA/aether-hf/issues (Help, **Report a problem…**
  opens it with the station's facts filled in), or Facundo Fernández, KK4ODA, kk4oda@gmail.com.
