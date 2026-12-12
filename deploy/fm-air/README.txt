Aether FM for the Phase E sessions (not a release)

This folder runs the FM modem on its own. It installs nothing and leaves Aether HF,
VARA FM, Soundmodem and RMS alone.

1. Unzip it to C:\Dev\AetherFM\ on both computers.
2. At home, double-click start-fm-home.cmd. At the mountain, start-fm-mountain.cmd.
   The first start copies station-home.toml or station-mountain.toml to station.toml.
3. The panel opens at http://127.0.0.1:8525/. In Setup, pick the radio's sound card
   and the keying port, then save.
4. To stop it, close the black window (or press Ctrl+C in it).

Every session is recorded under recordings\. After the session, the Log tab's
Send files... sends the last two hours with audio to the project.

The plan, the sessions and what passes: docs/research/aether-fm/09-on-air-plan.md in
KK4ODA/aether-hf, on the Phase D branch.
