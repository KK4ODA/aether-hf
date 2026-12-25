# The Aether box: a Raspberry Pi at the radio, a phone in charge

An Aether box is a Raspberry Pi beside the radio that runs Aether and the RadioPost client. You
work it from a phone's web browser, Safari on an iPhone included: Aether's window on one address,
RadioPost's on the next port. Nothing is installed on the phone.

The box suits a station where the computer cannot sit at the operating position: a mobile, a
portable station, an emergency kit. The radio and the Pi stay together; the phone goes where you
go within Wi-Fi range.

## What you need

- A Raspberry Pi that runs 64-bit Raspberry Pi OS: a Pi Zero 2 W, 3, 4 or 5. The first Pi Zero
  (one core, 32-bit) does not run Aether.
- A microSD card of 8 GB or more, with **Raspberry Pi OS Lite (64-bit)** written by Raspberry Pi
  Imager. In Imager's settings turn SSH on, set a user and password, and give your home Wi-Fi
  network so you can reach the Pi the first time.
- A radio interface: a DigiRig Lite or DigiRig Mobile, or the radio's own USB sound card and CAT.
- A phone with a web browser.

## Setting it up

1. Start the Pi and reach it over SSH from a computer on the same network:
   `ssh <your user>@raspberrypi.local`.
2. Run the install command:

   ```
   curl -fsSL https://raw.githubusercontent.com/KK4ODA/aether-hf/master/deploy/box/install.sh | sudo bash
   ```

   It asks for a **passcode** (8 characters or more) and your **callsign**. It downloads the
   newest Aether and RadioPost releases, checks each file against its release's SHA-256 list,
   and installs them. At the end it prints the box's address and its own Wi-Fi network's name
   and password. Write the password down; it is also kept in `/var/lib/aether-box/wifi.txt`.
3. Plug the radio interface in.
4. On the phone, open `http://aether-box.local/` and sign in with the passcode. The box's page
   links **Aether** and **Mail**.
5. In Aether's **Setup**, set the callsign, the sound card, the keying and the radio, as on a
   desktop (the manual's [Setup](../manual/manual.md#7-setup)). In the **Mail** window, sign in
   to RadioPost as on a desktop (RadioPost's manual).

Run the same install command again at any time to update Aether and RadioPost. Your settings,
mail and passcode stay. To change the passcode, run it with `AETHER_BOX_NEW_PASSCODE=1` before
`bash`: `... | sudo AETHER_BOX_NEW_PASSCODE=1 bash`.

## Wi-Fi

The box joins a network it knows when one is in range: your home network, or your phone's
Personal Hotspot once you have added it (`sudo nmcli device wifi connect "<hotspot name>" password
"<password>"` while the hotspot is on). With none in range it makes its own network,
`Aether-<callsign>`; join it from the phone and open `http://10.42.0.1/`.

The box looks for known networks when it starts. Once it has made its own network it keeps it
until the next restart, even if a known network comes into range.

## Signing in

Both windows are behind the one passcode. A phone that signed in stays signed in for 30 days.
Five wrong passcodes lock sign-in for 30 seconds, then twice as long after each further wrong one.
**Sign out** on the box's page ends it on that phone.

The passcode keeps other people on the same network from using your radio. The box speaks plain
HTTP, so do not open its ports to the Internet.

## When the phone goes away

A session or call in progress always finishes: the phone is not needed for it, and Aether's key
watchdog limits every transmission.

When no signed-in phone has been heard from for 10 minutes, the box stops the station answering:
RadioPost stops listening for calls and its repeating beacon, Aether's repeating beacon stops,
and Aether no longer answers calls to its own callsigns. The box's page then reads **Paused**.
When a phone signs in or opens a window again, everything that was on comes back on. A gateway
scan or a call already under way is not touched.

## If the box stops

If Aether stops for any reason, even a crash, the box takes the radio out of transmit as it
stops, and again before Aether starts. A DigiRig Lite holds its keying line where it was last set,
so without this a crash could leave the radio transmitting. The same check is
`aetherd --config /etc/aetherd/station.toml --release-ptt`, which you can run by hand.

## What runs on the box

| Program | Listens on | Runs as |
|---|---|---|
| `aetherd` (the modem and Aether's window) | 127.0.0.1:8515 only | `aetherd` |
| `radiopost panel` (RadioPost's window) | 127.0.0.1:8620 only | `radiopost` |
| `aether-box` (the passcode door) | port 80 (Aether) and 8080 (Mail), every network | `aether-box` |

Only `aether-box` can be reached from the network. It checks the passcode and passes each request
to the program behind it. `journalctl -u aether-box -u aetherd -u radiopost-panel` shows their
logs.

Untried so far: power use, a Pi Zero 2 W's load while receiving, and keying on the air from a
box. They are the next bench.
