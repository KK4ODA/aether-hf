# Aether operator's manual

**Aether HF and Aether FM: an open-source data modem for amateur radio.**

| | |
|---|---|
| **Status** | Current |
| **Version** | 1.122.0 |
| **Updated** | 2027-01-02 |
| **Describes** | Aether 0.3.0-beta.51 |
| **Licence** | CC BY 4.0 |

This manual shows you how to set up Aether, make contacts with it, and use it with Winlink
Express, Pat, VarAC, RadioPost and packet programs. It is written for licensed amateurs. You do
not need to know how a modem works inside.

RadioPost, the email program that runs on Aether, has
[its own manual](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md). This
manual points to it wherever RadioPost is the place to set something, and RadioPost's manual
points back here for the modem.

## Contents

<!-- toc -->

**[Part 1. Getting started](#part-1-getting-started)**

- [1. About this manual](#1-about-this-manual)
- [2. What Aether is](#2-what-aether-is)
- [3. What you need](#3-what-you-need)
- [4. Installing Aether](#4-installing-aether)
- [5. Your first contact, in brief](#5-your-first-contact-in-brief)

**[Part 2. The window](#part-2-the-window)**

- [6. The window at a glance](#6-the-window-at-a-glance)
- [7. Setup](#7-setup)
- [8. The Session tab](#8-the-session-tab)
- [9. The Status tab](#9-the-status-tab)
- [10. The Stations tab](#10-the-stations-tab)
- [11. The Diagnostics tab](#11-the-diagnostics-tab)
- [12. The Log tab, and sending files](#12-the-log-tab-and-sending-files)
- [13. Help and updates](#13-help-and-updates)

**[Part 3. On the air](#part-3-on-the-air)**

- [14. Making a contact, step by step](#14-making-a-contact-step-by-step)
- [15. How a session works](#15-how-a-session-works)
- [16. Speeds: the rungs](#16-speeds-the-rungs)
- [17. Bandwidth: 2300 or 500 Hz](#17-bandwidth-2300-or-500-hz)
- [18. Probes, beacons and the Test session](#18-probes-beacons-and-the-test-session)
- [19. The rules](#19-the-rules)

**[Part 4. Aether with other programs](#part-4-aether-with-other-programs)**

- [20. The programs and their ports](#20-the-programs-and-their-ports)
- [21. Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac)
- [22. A Winlink gateway](#22-a-winlink-gateway)
- [23. RadioPost](#23-radiopost)
- [24. KISS programs](#24-kiss-programs)
- [25. Several programs on one station](#25-several-programs-on-one-station)

**[Part 5. Aether FM](#part-5-aether-fm)**

- [26. Aether FM in beta](#26-aether-fm-in-beta)

**[Part 6. Help](#part-6-help)**

- [27. What the readings mean](#27-what-the-readings-mean)
- [28. Troubleshooting](#28-troubleshooting)
- [29. Reporting a problem](#29-reporting-a-problem)
- [30. Glossary](#30-glossary)
- [31. Quick reference](#31-quick-reference)

**[Appendix](#appendix)**

- [Where to read more](#where-to-read-more)
- [Keeping this manual current](#keeping-this-manual-current)
- [Change log](#change-log)

<!-- /toc -->

---

# Part 1. Getting started

## 1. About this manual

### Which version this is

Two numbers at the top of this manual tell you what you are reading:

- **Version** is this manual's own version. It goes up each time the manual changes. The
  [change log](#change-log) at the end says what changed.
- **Describes** is the Aether release the manual is written for. It moves with every release.

The copy in the repository follows the application as it is being built, so it can describe
something one release ahead of yours. The manual for exactly the version you installed comes
with it:

- **Installed with Aether.** Releases after 0.2.0-beta.183 install this manual as a PDF beside
  the program. Open it from the **Help** tab (**About**, **Manual**) or from the desktop
  application's **Help** menu (**Operator's manual**). It needs no Internet, and **Ctrl+F**
  searches it.
- **On the release page.** Releases after 0.2.0-beta.159 carry the same PDF, named
  `Aether-Manual-<release>.pdf`, beside the installers.

To see which version you have, open the **Help** tab: **About** shows it.

### Printing the manual

- **Print the PDF** installed with Aether (**Help**, **Operator's manual**), or download it from
  the release page ([Installing Aether](#4-installing-aether)). It is Letter size, with a cover,
  the contents and page numbers, and prints on A4 too.
- **Make it yourself** from a copy of the repository: `python tools/manual/build.py pdf`. It
  needs Python 3.12 or later and Google Chrome, Chromium or Microsoft Edge. Without one of them,
  `python tools/manual/build.py html` writes a web page you can open in any browser and print
  with **Print**, then **Save as PDF**.

### How the manual is written

- **Bold** is something on the screen you click, tick or read: a button, a box, a tab.
- *Italics* is what Aether says to you.
- `Code` is something you type exactly, or a file name.
- Numbered steps are done in order. Bullet points are not.
- A box like this one is a note you should not skip:

> **Note.** Aether transmits nothing until you have told it which band rules you operate under.
> That is deliberate: it judges every transmission against those rules before it keys the
> radio.

The callsigns in the pictures and examples are made up: `N1CALL` is you, `N2CALL` the station
you work, and `N0CALL` the placeholder a new installation starts with. The names of real radios,
interfaces and programs are real.

## 2. What Aether is

Aether is a data modem for amateur radio. It turns data into sound for your radio to send, and
turns the sound your radio hears back into data, without errors. It does the job VARA HF does,
and it is free and open source.

![Two stations, each with its programs, Aether and a radio; Aether's own signal crosses the air between the radios](fig/overview.svg)

*Figure 1. Two stations, each with Aether between its programs and its radio.*

Three things to know from the start:

- **Aether talks only to Aether.** Your programs see a modem that behaves like VARA HF, but the
  signal on the air is Aether's own. Both stations need Aether, and both need versions that
  speak the same *link protocol*. The window warns you when they differ.
- **Both stations of a contact use the same bandwidth.** Aether has two: **2300 Hz** for Winlink
  and the most data, and **500 Hz** for contacts between two stations and for VarAC. A 2300 Hz
  station answers a 500 Hz call at 500 Hz by itself, and goes back afterwards.
- **Aether HF is stable. Aether FM is in beta** from 0.3.0-beta.1, in the same application.
  [Part 5](#part-5-aether-fm) says what it does and what is still to come.

### Slow and sure, or fast

A session starts slow and robust, then climbs. The slowest steps send single tones that get
through even when the signal is well under the noise. The faster steps send many tones at once
(OFDM) and carry far more data on a good path. Each step is called a **rung**. Each station
chooses the rung for its own data. It counts how much data each rung really delivered for the
time it spent on the air, from what the other station acknowledges, and now and then tries the
next rung up with one frame. So the link settles on the rung that moves the most data on this
path. A short message that would fill only part of its frames goes at the slowest rung of the
same kind that still carries it in as many frames: it takes the same time on the air and gets
through more surely, so the header's rung can read lower while short replies go. [Speeds: the
rungs](#16-speeds-the-rungs) shows them all.

### The window and the modem

Aether has two parts. The **modem** (its program is called `aetherd`) does the work: the sound,
the keying, the rules. The **window**, also called the panel, is what you see and set. On a
desktop computer the application starts both for you. A gateway can run the modem alone with no
window ([the gateway kit](../user/gateway-kit.md)).

## 3. What you need

![A computer running Aether and your programs, joined by USB to a sound card interface, which carries audio both ways and the keying to the radio](fig/station.svg)

*Figure 2. Your station: what connects to what.*

- **An amateur radio licence.** Aether asks for your licence class, because it decides which
  frequencies are yours.
- **An HF radio** that can send and receive upper sideband, with its antenna.
- **An audio interface** between the radio and the computer. It carries the sound both ways and
  keys the radio. Any of these works:

| Interface | Audio | How it keys the radio |
|---|---|---|
| The radio's own USB (IC-7300, IC-705, FTDX10, FT-710 and many more) | The radio's built-in sound card | The radio's CAT command, on the same USB cable |
| DigiRig and similar | A USB sound card | A serial line (RTS), or the radio's CAT |
| SignaLink USB | A USB sound card | By itself, when it hears sound (VOX) |
| DRA or URI boards (CM108) | A USB sound card | The sound card's own pin |

- **A computer** with Windows, macOS (Apple Silicon) or Linux.
- **Aether**, from the releases page ([next chapter](#4-installing-aether)).

### Settings on the radio

- **Mode**: upper sideband for data. Many radios have a DATA-U (or USB-D) mode that takes audio
  from the rear or USB input: use it. With CAT, rigctld or FLRig, Aether reads the mode and sets a
  radio left in LSB, CW, AM or FM back (Setup step 2, **Radio mode**).
- **Filter**: as wide as the signal, or wider. At 2300 Hz that is 2.4 kHz or more. At 500 Hz a
  500 or 600 Hz filter centred on 1500 Hz is enough ([Bandwidth](#17-bandwidth-2300-or-500-hz)).
- **Speech processor, equaliser and noise reduction**: off for data.
- **AGC**: any setting works. In a DATA mode, AUTO usually picks a faster AGC than in USB, which
  suits data better.
- **Power**: what the path needs. Aether's average power is a fraction of its peak, so a few
  watts on an averaging meter is normal.

## 4. Installing Aether

1. Open the project's [releases page](https://github.com/KK4ODA/aether-hf/releases). The newest
   release is at the top.
2. Under **Assets**, download the installer for your computer:
   - Windows: the file ending in `x64-setup.exe`.
   - macOS (Apple Silicon): the file ending in `aarch64.dmg`.
   - Linux: the `.deb` file (Debian, Ubuntu) or the `.AppImage` file (any other).
3. Run it. The installers are not code-signed yet, so your computer asks once:
   - Windows: SmartScreen says it protected your PC. Click **More info**, then **Run anyway**.
   - macOS: drag **Aether** to **Applications** and open it there. macOS says Apple could not
     verify it. Close that message, open **System Settings**, **Privacy & Security**, and click
     **Open Anyway** on Aether's line under **Security**. Click **Open Anyway** again when
     macOS asks, and give your Mac's password.
4. Open **Aether**. The first time, it opens on **Setup** ([next chapter](#5-your-first-contact-in-brief)).

On macOS, the first time Aether opens the radio's sound card, macOS asks whether Aether may
use the microphone. Click **Allow**: macOS counts every sound card as a microphone, and without
it Aether hears nothing from the radio. If you clicked **Don't Allow**, turn **Aether** on in
**System Settings**, **Privacy & Security**, **Microphone**, then quit Aether and open it again.

On macOS, Aether HF 0.2.0-beta.193 and earlier, and the nightly builds of 2026-12-06 and earlier,
say instead that the app is damaged and should be moved to the Trash, and **Privacy & Security**
offers no **Open Anyway**. Those builds carried no signature at all. The app is not damaged. In
Terminal (Applications, Utilities), type:

```
xattr -dr com.apple.quarantine "/Applications/Aether HF.app"
```

Then open it as any other app.

**From Aether HF.** The program was called Aether HF until 0.3.0-beta.3. Updating an Aether HF
installation keeps its settings, and on Windows its folder too, since VarAC, RMS Trimode and
Winlink Express start Aether from there. The shortcuts and Windows' list of installed apps say
**Aether** after the update.

[Installing Aether](../user/install.md) has the details: checking a download against
`SHA256SUMS`, where each system keeps its files, updating, going back to an earlier version and
uninstalling.

**Updates.** Aether looks for a newer version when it starts and asks before it installs one.
Which releases it offers is a setting ([Step 5](#step-5-application-settings)).

**Where Aether keeps its files.** On Windows in `%APPDATA%\aether-hf\`; on Linux and macOS in
`~/.config/aether-hf/`. The settings are `station.toml`, the logs are `aetherd.log` and the
`logs` folder, and recordings go in `recordings`. **Help** › **Open the configuration folder**
takes you there.

### Running from a USB stick

Aether runs from a USB stick on a computer where you have no administrator rights, and leaves
nothing on that computer. It needs a file named `portable` beside the program:

1. Copy Aether's whole program folder to the stick. On Windows it is `%LOCALAPPDATA%\Aether\`
   (or `%LOCALAPPDATA%\Aether HF\` for an installation updated from Aether HF). It holds
   `aether-hf.exe`, `aetherd.exe` and the `ui` and `docs` folders.
2. In that folder on the stick, make an empty file named `portable`, with no extension. In
   Notepad, save it with the name in quotes, `"portable"`, so Notepad adds no `.txt`.
3. To take your settings along, make a folder named `data` beside it and copy into it what
   `%APPDATA%\aether-hf\` holds: `station.toml` above all, and the `profiles` folder,
   `radios.json` and the `radios` folder if you have them.
4. Start `aether-hf.exe` from the stick.

Run that way, Aether keeps everything in the `data` folder on the stick: the settings, the
radios added in Setup, the logs, the recordings, and the window's own stored data (the text
sent, the waterfall's controls). It does not check for updates, and **Check for Updates** says
so: refresh the stick from the computer you made it on. It does not remember where its window
was. Without a `data` folder it starts as a new installation does, on **Setup**.

The other computer's sound card and serial port have other names than yours, so check
[Step 2](#step-2-radio-interface) before you transmit.

## 5. Your first contact, in brief

![Six numbered steps: install, Setup, set drive, listen, probe, connect](fig/firststeps.svg)

*Figure 3. Six steps from installing Aether to a first contact.*

On the first start the window opens on **Setup**, because the callsign is still the placeholder
`N0CALL`. A banner across the top says that nothing will be transmitted until the rules are set.

![Aether's window at first start, on the Setup tab, with the banner saying setup is needed](screens/first-start.png)

*Figure 4. The first start: Setup, and the banner that holds every transmission.*

Before anything else, a window asks about **debug mode**. While Aether is in its field trials,
each session a program runs through your station is sent to the Aether project, with its audio,
so problems on real paths can be found. Nothing is sent until you choose **Keep it on** or
**Turn it off**. You can change it later in [Step 5](#step-5-application-settings). The answer goes
to the modem: if the window loses the modem (the header says **Not connected**), it closes, and it
asks again once the modem is back.

![The debug mode window over the Setup tab: what is sent, when, and to whom, with Keep it on and Turn it off](screens/debug-mode.png)

*Figure 5. Debug mode: asked once, before anything is sent.*

1. **Setup**, steps 1 to 6 ([Setup](#7-setup)): your callsign and the rules, the sound card and
   how the radio is keyed, the receive level, the bandwidth. Press **Save** in step 6.
2. **Set the drive** on the Session tab ([Keying and drive level](#keying-and-drive-level)).
3. **Make a contact** ([Making a contact, step by step](#14-making-a-contact-step-by-step)).

---

# Part 2. The window

## 6. The window at a glance

![Aether's window on the Session tab during a session with N2CALL: the header with its display, the session banner, the dial, the call box and the conversation](screens/window.png)

*Figure 6. The window during a session, on the Session tab.*

The window has a **header** across the top, **banners** under it when something needs your
attention, and seven **tabs**: Status, Session, Stations, Diagnostics, Setup, Log and Help.

### The header

![The header's parts, numbered: the state, the dial, the rung, the SNR, the lamps, the rules badge, the Modem lamp, the callsign, the programs, the views and Light](fig/header.svg)

*Figure 7. The header, part by part.*

1. **State**: *Idle*, *Calling*, *Connected* or *Closing*, with the other station's callsign. In
   a narrow window the words shorten; the callsign does not.
2. **Dial**: the radio's frequency, when the radio can report it (over CAT, rigctld or FLRig).
3. **Rung**: the rung the data is moving at and its rate on the air. It shows the other station's
   while you receive (↓), yours while you send (↑), and both when data goes both ways. In a
   session with no data moving, it shows the rung your station would send at. Outside a session
   it is not shown.
4. **SNR**: the signal-to-noise ratio of the last frame heard, in a 3 kHz bandwidth.
5. **Lamps**: **TX** while the radio is keyed, **RX** while a burst is arriving, **Busy** while
   the channel carries a signal.
6. **The rules badge**: what the rules check lets the station send. Click it to see why.
   - *Legal*: your widest signal may go out where the dial is now.
   - *TX limited*, in amber: only the slower rungs may go out here; the badge's tooltip names the
     fastest one.
   - *Scan refused*, outlined in red: the rules refused a scan a program asked for (RadioPost
     Gateway naming a channel outside the automatic segments, say). The radio stays on its dial,
     and Aether still transmits there. *TX refused* is the same for another request, such as a
     tune or a call on another dial. Either shows for ten minutes, or until a scan starts.
   - *TX disabled*, solid red: nothing may go out where the dial is now (the radio in LSB, a
     dial outside your privileges).
   - *Warning* and *No rules* are as before: a caution from the band plan, and rules set to
     none.
7. **Programs**: a chip shows each program using the station, with a green check and a short
   name: *Gateway* for RadioPost Gateway, *RadioPost* for the RadioPost client, *External* for an
   external program such as Winlink Express, or the name a KISS program gives. The tooltip gives
   the whole name and version.
   - A callsign after a name, such as *✓ Gateway KK4ODA-1*, means the program answers calls to
     that callsign. *+* after it means it holds more; the tooltip lists them.
   - A name alone means the program can call out, but calls to its callsign go unanswered until
     it listens. That is normal for a program that only calls, such as the RadioPost client.
   - A program that scans, as RMS Trimode does, keeps its *answers* through its short gaps.
   - A program on more than one connection, such as the RadioPost client open twice, is named
     once. Its tooltip says how many: *(2 connections)*.
   - *KK4ODA-1 unanswered*, in amber, means calls to your own callsign (Setup step 1) go
     unanswered, and its tooltip says why: under automatic control only a program answers calls,
     and while a program holds callsigns your own rests. With no program there, the tooltip says
     so.
   - A second chip shows the **bandwidth** when the station is running one that is not its own
     setting, and why: the program that asked for it (*500 Hz · VarAC*, *2300 Hz · External*), *listening* when
     RadioPost listens in 2300 Hz, or the station that called.
   - In Compact and Mini the header stays on one row and the chips stay whole. Short of room,
     it leaves out the port first, then gives the rules badge its short word (*TX off*,
     *Refused*, *Limited*), then leaves out your callsign, then **Light**.
8. **Modem**: a green light while the window is talking to the modem, a red one when it is not.
   In a narrow window the word *Modem* goes first and the light stays.
9. **Full**, **Compact** and **Mini**: how much of the window to show (below).
10. **Light**: black on white, for a screen in daylight (below).
11. **Your callsign**: the one the station is using now. During a session it is the session's.
    While a program answers for the station, it is the program's
    ([Several programs on one station](#25-several-programs-on-one-station)). Otherwise it is
    Setup's.

Every box in the header is one height, and its words one size. When the window is too narrow
for all of it, the header gives up the least needed things first, one at a time, only as far
as it must: the word *Modem* beside the light, the word *Aether*, the rung, the SNR, the state's
word while the other station's callsign shows, and last the dial. The programs' chip is never
cut short to make room. If that is still not enough, the display moves to a row of its own and
shows all of its readings again.

### Full, Compact and Mini

**Full** shows every tab. **Compact** shrinks the window to the state, the four link readings and
two small plots side by side: the speed over the last ten minutes (or the SNR, if you chose that
in Full) and the channel's activity. **Mini** is the state and the four readings alone, for a
corner of the screen.

![Aether in Compact: the header's display with Tune and the signal window's button beside it, four link readings and two small plots](screens/compact.png)

*Figure 8. Compact: the readings and two plots.*

![Aether in Mini: the header's display with Tune and the signal window's button beside it, and four readings in a small window](screens/mini.png)

*Figure 9. Mini: for a corner of the screen.*

- **Tune**, beside the display in Compact and Mini, is the Session tab's *Tuner tone*: a steady
  tone for ten seconds, for an antenna tuner. While the tone plays it reads **Stop**; press it to
  stop. If the modem refuses the tone (a session, a busy channel, the rules), the display says why
  for a few seconds, in place of the state. In a window under about 470 px wide it takes the
  lamps' place too, so the **Busy** lamp is hidden while it shows.
- The **signal window's button**, the small arrow out of a box after **Tune**, opens the
  waterfall, spectrum and constellation in a window of their own, as **Undock** does on the
  Diagnostics tab ([The signal window](#the-signal-window)). While that window is open, the
  button brings it to the front. If it cannot open, the display says why for a few seconds.
- The plots in Compact take whatever height the window has: make the window taller for taller
  plots. When a banner comes up, the plots get shorter for as long as it shows.
- Compact has no **Axes** button, but the chart keeps its two level sliders and **Auto**. Change
  the time span in Full.
- **Compact and Mini each keep the size you give them**, apart from Full's. Stretch Compact once
  to the width you want, and it opens that wide every time. Until you size one, it fits what it
  shows.
- **Full** brings the window back to its size. Maximizing the window in Compact or Mini switches
  it to Full, and so does a banner's button that opens another tab, such as **Open Setup**.
- The window stays on its screen when it changes view. Compact parked by the screen's right edge
  or the taskbar grows into Full to the left or upwards, and a size the screen cannot hold is cut
  to fit.
- Aether remembers the view, each view's size and where the window is on the screen, for the next
  start ([Arranging the windows](#arranging-the-windows)).

### Light and dark

The window is dark by design. **Light** turns it black on white, for a screen in daylight or
sunlight. The lit lamps are filled with their colour so they show in glare. Press it again for
the dark window. The signal window and the updates window follow, and Aether remembers the
choice. The waterfall keeps its own colours.

![Aether's window in the Light theme, on the Session tab](screens/light.png)

*Figure 10. The Light theme.*

### Banners

A banner across every tab tells you about something that needs attention. Each says what to do,
and most have buttons that do it. A banner with an **×** at its end can be put away: the **×**
hides it until there is something new to say.

![Three banners under the header, each with an × at its end: a station called in the other bandwidth; the external program asked to disconnect and the transfer goes on, with Disconnect and Abort; and the receive audio is clipping](screens/banners.png)

*Figure 11. Banners: a bandwidth mismatch, a disconnect held, and clipped receive audio.*

![The header with the badge Scan refused, outlined in red, and the red banner under it: Scan refused by the rules check: RadioPost Gateway asked to scan 7.1022 MHz, outside the segments; the modem still transmits on the radio's dial, 7.101 MHz](screens/rules-refused.png)

*Figure 12. A scan the rules refused: the badge and the banner. The radio stays on 7.101 MHz and still transmits there.*

| Banner | What it means | What to do |
|---|---|---|
| Session | Calling, connected, disconnecting, a probe, a Test, a beacon waiting, or how the last session ended. A program's call or session says *for* the program | Nothing; it is there so you see it from any tab |
| Setup needed | The rules, the control or the licence class is not set, so nothing transmits | **Open Setup**, step 1 |
| TX disabled | In red, under the header on every tab, in Compact and Mini too. *Modem TX disabled by the rules check*, and the rule, when nothing may go out where the dial is. *Scan refused by the rules check*, when a program's scan was refused: it names the program, the channel and the rule, and says the modem still transmits on the radio's dial | **Why** opens the rules badge's reasoning. Move the dial, set the radio's mode, or take the refused channel out of the program's list (RadioPost Gateway's Setup) |
| Unsaved changes | Setup has changes the modem is not using yet | **Review in Setup** and save, or **Discard changes** |
| Mismatch | A station called or probed in the other bandwidth, under another of your callsigns, or in another protocol version; or your call went unanswered while the operator was heard under another SSID; or a station called a program's callsign while that program is not running, or called this station while the external program that answers for it is not attached | Follow its buttons: **Setup step 4**, **Check for Updates**, **Answer as it too**, **Call it**, or **×** to hide it until the next one. For a program that is not running or not attached, start it, or check the port it uses |
| Disconnect held | The external program asked to disconnect after minutes without writing anything, while its message is still going: Winlink Express does this 5 minutes after it sends a message. The transfer goes on, as it can finish within 40 minutes | Nothing, to let it finish. **Disconnect** closes once what is queued has gone; **Abort** closes now; **×** hides it for this disconnect (the session banner still shows the session) |
| Clipping | More than 0.1 % of the audio heard over the last ten seconds clipped: it reached full scale, or sat flat at a lower peak, as a stereo card's clipped channel does once the sound server mixes it to mono at half | Turn the radio's audio output or the sound card's input down by about the decibels the banner names. The figure assumes noise-like audio; a constant-envelope signal (FM data, a carrier) needs less, so turn down that much at most and look again. **×** hides it until the audio stops clipping and clips again |
| Sound-card volume | Windows' playback or recording volume for the radio's sound card is not what it was after the last good session (one that carried data, was not aborted, and whose receive audio did not clip). Windows sets a USB codec back to its own level after an update or when the card is plugged in again. The banner gives both values and the session they came from | **Put back** sets the volume to what it was. **Keep** takes the new value as the right one. **×** hides it until the volume changes again. Aether never changes the volume unless you press **Put back** or pick a radio in Setup step 2. Windows only |
| Power | The radio's power setting, read over CAT from a Kenwood or a Yaesu, is above **Power** in Setup step 1 | Turn the radio's power down, or correct **Power**. **×** hides it until the radio's setting or Setup's changes |
| Radio moved | During the last call, probe or session the radio's dial changed, read over CAT, rigctld or FLRig. Aether never moves the radio then, so another program moved it (a scanning linbpq or Trimode, a program tuning through FLRig or rigctld) or the knob did. Before each later transmission of the contact Aether puts the radio back on the contact's dial; while the radio will not go there (it refuses, or another program is transmitting on it) Aether sends nothing, and what is held is dropped when the contact ends. The log says each time it puts the radio back | Stop the other program's scan while you call (linbpq: `RADIO <port> SCANSTOP`), or leave the knob alone during a contact. **×** hides it until the radio is moved during another contact; the next contact clears it |
| Scans channels | The external program steps the radio between channels and **Scans channels** is off. Aether sees it when the program asks for the other bandwidth as it turns its answering off and on, three times in ten minutes, as linbpq does over channels of 500 and 2300 Hz. A call heard as the radio steps can then be answered on the next channel, and the program is not told that a call is arriving | **Turn it on** ticks **Scans channels** in Setup step 5 and saves it, in effect at once. **×** hides it until the program connects again. A scan over channels of one bandwidth asks for no bandwidth and is not seen: tick the box yourself |
| VarAC | VarAC is on this computer and not set up for Aether, or a new version of Aether changed what its VarAC profile needs | **Set up** or **Update**, then **Switch to VarAC default** if you want; **×** stops this offer ([VarAC in one step](#varac-in-one-step)) |
| Sound card in another USB port | The radio interface is in another USB port, where Windows names it again with a number, and Aether is using it under that name | **Keep** saves the new name in Setup step 2 (the modem restarts); **×** hides it until the sound card changes. Check the device's settings in Windows ([The computer](#the-computer)) |
| Radio mode | The radio is in a mode that does not send the modem's audio on your sideband (LSB, CW, AM, FM, RTTY), as after a phone contact. Nothing is transmitted until it reads USB or its data mode. A radio in an FM mode on the HF air is told where the FM air is chosen | Nothing, when it says Aether is setting the radio back. Otherwise set the radio to USB or its data mode yourself; **Setup step 2** opens **Radio mode**. To work FM with the radio, choose **FM** under **Air** in Setup step 2 |
| Fault | The modem cannot hear or transmit (no sound card, a port it cannot open), or it had to start from older settings. Or the radio is still transmitting after Aether released it three times: Aether then sends the release every 2 s until the radio receives | Read what it says. Usually Setup step 2. A missing sound card is tried again every few seconds: plug it back in. A radio that stays in transmit: if it does not stop, take it out of transmit at the radio. RF in the CAT cable is the usual cause: turn the power down, and add ferrites to the cables |

Every banner shows in Compact and Mini too, except the VarAC offer, which waits for Full. There
a banner's sentence is cut at two lines; point at it to read the whole of it. Aether tells an
external program nothing of the clipping banner.

### Arranging the windows

Aether's window opens where you left it, in the view you left it in, at that view's size. The
undocked signal window opens where you left it too. RadioPost's client and RadioPost Gateway do
the same, so a station that runs them beside Aether is arranged once. One layout that fits a
single screen:

- RadioPost Gateway on the left, as tall as the screen.
- Aether in **Compact** at the top right. Stretch it to the width you want.
- The RadioPost client under Aether, as wide as Aether.

A window left on a screen that is no longer connected opens where the system puts it. A window
that would open partly off its screen, after a change of screens or of the taskbar, moves back
onto it, and is made smaller only if the screen cannot hold it.

### Tooltips and the chime

Every control, reading and box title has a **tooltip**: hold the mouse over it. A box's title
explains the whole box. A field's tooltip says what the field does, its range and its default.
The window itself shows only names, values and units.

A **chime** plays when a session comes up and when it ends. Untick **Chime** on the Session tab to
silence it.

## 7. Setup

Setup is one numbered flow, from your callsign to **Save**. The index at the top jumps to a step.
A step's number turns green when it is done, and amber when it has changes you have not saved.

![The Setup tab: the profile bar, the step index, and steps 1 and 2](screens/setup.png)

*Figure 13. Setup: the profile bar, the step index and the first steps.*

A change takes effect when you save it. Until then the modem runs on what it had, and the window
says so: the Setup tab carries an amber dot, the step you changed is marked, the bar at the foot
of the tab names what is not saved, and every other tab shows the *Unsaved changes* banner.

### Profiles

The **Profile** bar at the top keeps every Setup setting and the transmit level under a name. Make
one per radio, per place, or per way of working: for example "Home" and "VarAC", which differ in
who keys the radio.

![The profile list open under the Profile field: Home ticked as the profile in use, Field Day and VarAC below it, each name with an × beside it](screens/profiles.png)

*Figure 14. The profile list: a name switches to it, the × deletes it.*

- **Open the list** and pick a profile to switch to it. The one in use has a tick. A `*` after its
  name means the running settings have changed since it was saved; switching asks first.
- The **×** beside a profile deletes it. Aether asks first, with the profile's name: a deleted
  profile cannot be brought back. The profile in use cannot be deleted (switch to another one
  first), and neither can the last one.
- **Save** writes the current settings to the profile. **Save as…** keeps them under a new name.
  Changes on the Setup tab you have not saved yet are saved to the modem first, so the profile
  gets them too.
- **Export…** writes an `.aetherprofile` file, to back up or to carry to another computer.
  **Import…** brings one in. A sound card the other computer does not have shows as *not on this
  computer* until you choose one.
- **More** has New profile, New from a preset, Rename and Duplicate.
- **New from a preset…** starts a profile from a preset that comes with Aether. **New
  profile…** offers the same list under *Start from*, with *The defaults* first.

A profile made from a preset is your station as it is (callsign, sound card, keying port,
levels, rules and dials) with only what one program needs changed: the port it uses, who keys
the radio, the bandwidth and the control. The name starts as the preset's; type another.

| Preset | For | What it sets |
|---|---|---|
| Winlink Express P2P 2300 Hz | Winlink Express | The external programs port on 127.0.0.1:8300, keyed by the program, 2300 Hz, local control |
| Winlink Express P2P 500 Hz | Winlink Express | The same at 500 Hz |
| RMS Trimode gateway | RMS Trimode | The external programs port on 127.0.0.1:8300, **Scans channels** on (clear it for a Trimode on one channel), keyed by the program, 2300 Hz, automatic control |
| VarAC default | VarAC | The external programs port and the KISS port, keyed by VarAC, 2300 Hz, local control |
| RadioPost P2P 500 Hz | RadioPost | Neither external port, keyed by Aether as step 2 says, 500 Hz, local control |
| RadioPost gateway 2300 Hz | RadioPost Gateway | Neither external port, keyed by Aether as step 2 says, 2300 Hz, automatic control, identifying in the data signal |
| RadioPost gateway sharing the radio (rigctld) | RadioPost Gateway beside another modem | Keyed through rigctld on 127.0.0.1:4532, 2300 Hz, automatic control, identifying in the data signal |

A RadioPost preset over a station that keys nothing yet, or leaves the key to an external
program, says so after it is made: choose how Aether keys the radio in step 2 and save. A
preset does not change the program: to point Winlink Express, Trimode or VarAC at Aether too,
use step 5's *Winlink programs* or *VarAC* rows.

What belongs to this computer stays out of a profile: the update channel, debug mode, the KISS
port's address, the window's port, the log file, the recordings folder and the waterfall's
settings.

### Step 1. Callsign and rules

- **Aether callsign**: yours, with an SSID (`N1CALL-1`) or a suffix (`N1CALL/P`) if you use one, up
  to nine characters. It is the callsign for Aether standalone use, as the note after the box
  says: what you start from this window (a call, a probe, a Test, a beacon) goes out under it,
  and calls to it are answered when no program is running. A program sets its own callsign:
  RadioPost the callsign it was enrolled with, an external program ([Step 5](#step-5-application-settings))
  its `MYCALL`. While one does, only the program's callsigns are answered: the box is greyed,
  still editable, and the note says which callsign is in use and whose, such as *In use:
  N1CALL-5 · external program* or *In use: N1CALL-10 · RadioPost Gateway*. Yours comes back when
  the program stops. Set a program's callsign in the program, not here.

![Setup steps 1 and 4 with an external program attached: the Aether callsign N1CALL greyed, with In use: N1CALL-5 · external program beside it, and the bandwidth 500 Hz greyed, with In use: 2300 Hz · external program beside it](screens/setup-external.png)

*Figure 15. An external program attached: your settings greyed, what is in use beside them.*

- **Rules**: your country's rules file, *United States — FCC Part 97* or *United Kingdom — Ofcom
  amateur licence*; *No rules file for
  my country (safe mode)*; or *None — I check every transmission myself*. A file that no local
  ham has checked yet says *(draft, not yet checked)* after its name; Aether uses all of it, and
  the box below says it in amber. Safe mode is for a country Aether has no file for: Aether
  checks only that an identifier carries your callsigns, and nothing your station begins by
  itself goes out under automatic control. A file says which ITU region it covers, and Save sets
  the station's region to it (the United Kingdom's file covers Region 1). With
  **Radio control** set to *External program* (step 2), the rules fields read **External program**: the external program
  owns the radio's dial, which Aether cannot read, so you check every transmission yourself. None
  of those settings acts then, **Control** included, whatever was set before.
- **Control**: *Local* (you are at the radio), *Remote* (you are at the radio through a control
  link), or *Automatic* (nobody at the control point: an unattended mailbox or gateway). Aether
  never guesses this. Under *Automatic*, Aether answers calls only for a program that holds the
  callsign called and is listening, such as RMS Trimode or a RadioPost gateway. With the US rules
  it also sends no beacon; with the rules at *None* it does.
- **Licence class**: decides which frequencies are yours. The list holds the classes of the rules
  file chosen, in its own words.
- **What this station may do**: under the file and class chosen, who wrote the file and whether a
  local ham has checked it, whether and where the station may run unattended, whether it may pass
  messages for other people, and, folded under **Band by band** until you click it, a table of
  each band with your privileges, its data segments and where unattended operation is allowed,
  all in kHz. Each line's tooltip names the rule it comes
  from; **Rules file** opens the regulator's own text. Safe mode shows only its own sentences.
- **Sideband**: USB, the convention for data. On LSB the signal lands below the dial, mirrored.
- **Field log**: your grid (six characters lets the log work out distances), rig, power in watts
  and antenna. They go into every recording, so a report about the air needs no follow-up. Each
  may be left empty. Your beacons carry the grid too, so anyone listening sees where you are;
  leave it empty to say nothing. With a Kenwood or a Yaesu keyed over CAT, Aether reads the
  radio's power setting and warns across every tab when it is above **Power**: forgetting to turn
  a 200 W radio down for data is easy, and that much power into a mobile antenna puts RF into
  the CAT cable.

![Setup step 1 under the US file for a General licensee: What this station may do says KK4ODA checked the file on 25 December 2026, that unattended operation is allowed only in the automatic segments, that messages for others may go to 49 countries, and Band by band, closed, holds the table of each band's privileges, data segment and unattended range in kHz](screens/setup-rules.png)

*Figure 16. Setup step 1: what this station may do under the rules file and class chosen.*

What the rules check, and why, is in [The rules](#19-the-rules). Aether keys nothing the rules
refuse, but you remain the control operator.

### Step 2. Radio interface

![Setup step 2: the preset, the sound card and its transmit level, the radio controlled by CAT command on a Yaesu's Enhanced COM port at 38400 baud, the Dial line reading Aether, over CAT, and Radio mode at Data mode with the radio reading DATA-U](screens/setup-radio.png)

*Figure 17. Setup step 2, with a Yaesu keyed and tuned over CAT.*

- **Air**: **HF** for an SSB radio, **FM (beta)** for an FM radio on its data port. A station
  with only an FM radio picks FM here and never sets up an HF one. Saving a change restarts the
  modem on the new air. A profile keeps the air with the sound card and keying, so switching to
  a profile saved on the other air restarts the modem on that air. A profile saved before
  version 0.3.0-beta.35 names no air and leaves the air as it runs; save it once to keep its air. Choosing FM sets the rules in step 1 to **None**: the rules check
  knows how much spectrum the HF signals occupy, and not yet the FM ones. On FM, step 4 has no **Bandwidth** and this step no **Radio
  mode**; put the radio in FM or its data FM mode yourself. On an Icom use FM-D: in plain FM an
  Icom transmits the input its DATA OFF MOD menu names, often the microphone, and the Log says
  so when it finds an Icom in plain FM.
  WC4Y's IC-7100 worked on FM with these menus: DATA MOD **USB**, DATA OFF MOD **MIC,ACC**,
  USB AF output level and USB MOD level at 50 %, CI-V baud rate 19200, address 88h, CI-V
  transceive **ON**, the radio in FM-D at 25 W.
- **Preset**: picking a known interface (an Icom IC-7300, IC-7610, IC-705, IC-7100 or IC-9700 on
  its USB audio, a Yaesu, a Digirig, a SignaLink, a DRA or URI board) fills in the fields below,
  once. Each Icom fills in its own CI-V address. It is not a setting itself: the fields are
  what the modem uses, and you can change any of them afterwards. Changing one by hand shows
  *Manual*.
- **Radio** (FM only): an FM radio Aether was measured with on the air, with the values that
  worked. Pick the sound card under **Modem devices** first. Picking a radio sets the transmit
  level and Windows' volume for that sound card, and lists the radio's own menu settings, which
  you set at the radio. The line under the list says what was set. Only three radios are listed,
  each from recorded sessions: a Kenwood TM-D710 on its data jack through a Digirig (−27 dB,
  Windows playback 30 %, DATA SPEED 1200, squelch closed; 9600 needs more audio than a Digirig
  gives), a Yaesu FTM-6000 on its data jack through a Digirig (−15 dB, Windows recording 30 %),
  and an Icom IC-9700 on its USB audio (−22 dB, Windows playback 30 %, FM-D, FIL1, DATA MOD USB,
  USB SEND on RTS, receive HPF and LPF off). **Other** sets nothing. Off Windows the volume is
  left for you to set.
- **Modem devices**: the sound card's **Capture** (the radio's receive audio) and **Playback**
  (the radio's transmit audio). The transmit level is shown here too; you set it on the Session
  tab.

**Sound cards on Linux.** With a sound server running (PipeWire, or PulseAudio), Aether lists
its devices first by the names the server shows, after **sound server:**, a name set in
WirePlumber included: `sound server: FTDX10`. Pick the radio's output for **Playback** and its
input for **Capture**. The sound server shares the card with every other program that goes
through it, VARA under Wine and Data2G among them. When two devices facing the same way share one
name, two identical codecs nobody has renamed, they are listed by the server's own names for them
(`node.name`); PipeWire numbers the second in the order it finds them, which can change when they
are plugged in again, so give each a name of its own in WirePlumber. Aether has to run as the
user whose desktop runs the sound server.

ALSA's names follow. `pipewire`, `pulse` and `default` go through the sound server too, but to
the desktop's default input and output, whichever card that is. A name that starts with `hw:`,
`plughw:`, `front:`, `sysdefault:`, `dmix:` or `dsnoop:` opens the card without the sound server:
while Aether runs, the server cannot use that card, nor can any program that goes through it. A
name of your own in `~/.asoundrc`, as in [the linbpq guide](../user/linbpq.md#sharing-the-sound-card),
is listed as well. ALSA's `jack` is offered only while a JACK server runs, and `oss` only where
`/dev/dsp` exists: Aether no longer opens them to find out, since opening `jack` with no server
makes JACK try to start one, and both wrote lines into the log at every start. What ALSA says
about the other devices while they are listed stays out of the log too.

- **Radio control**: what keys the radio, and what reads and tunes its dial. There are six ways.

![Six ways to control the radio, each with a small wiring sketch and what it does with the dial: CAT command, serial line, rigctld or FLRig, CM108 interface, external program, VOX](fig/keying.svg)

*Figure 18. The six ways to control the radio, and what each does with the dial.*

1. **CAT command**: the radio's own command on its CAT port. It needs no second port, reads the
   dial, which the rules need, and tunes the radio from the Session tab's dial list. Choose the
   radio's dialect (Yaesu, Kenwood, Icom CI-V) and its rate. An Icom also needs its CI-V address:
   IC-7300 94, IC-705 A4, IC-7100 88, IC-9700 A2. Yaesu radios keyed over CAT transmit from the DATA input.
   Aether tunes a Yaesu in the width its own dial reading has: eight digits on an FT-950, FT-2000,
   FTDX3000 or FTDX5000, nine on later models.
   Aether asks a Kenwood what it is. A TS-480, TS-590S, TS-590SG, TS-890S or TS-990S is keyed
   with DATA SEND and transmits its data input: ACC2, the DATA connector or USB, as its menu
   sets. Any other radio is keyed with plain TX: an Elecraft, a TS-2000 (whose TX1 transmits
   on the sub band) and a radio that has not answered. Plain TX transmits the microphone on most
   Kenwoods. **Radio control** on the Help tab says which radio answered and how it is keyed. To key a Kenwood's microphone instead, put `source = "mic"` under `[ptt]` in
   the configuration file. At 4800 baud a Kenwood gets two stop bits, as its manual asks.
2. **Serial line**: the RTS or DTR line of a serial port keys the radio, through the interface.
   The line is on to transmit. Tick **Inverted** beside it for an interface wired the other way,
   whose line is on in receive and off to transmit. Such a radio transmits whenever Aether does
   not hold the port: before Aether starts, after it closes, and if it fails. An inverting
   transistor in the interface avoids that, and is the safer fix.
3. **rigctld (Hamlib) or FLRig**: keys the radio, reads its dial and tunes it, and another program
   can tune the radio through it at the same time.
4. **CM108**: a DRA or URI interface keys through its sound card's own pin, pin 3 on those boards.
5. **External program**: VarAC or Winlink Express owns the radio. It keys the radio when Aether says
   PTT ON, as with VARA, and it tunes it: set the program's own frequency control (VarAC's RIG tab,
   *Frequency Control* on CAT). Aether opens no port on the radio and cannot read the dial, so the
   rules in step 1 are set to None and you check every transmission. Keep this way of working in a
   profile of its own.
6. **None**: a VOX interface such as a SignaLink, or listening only. Set **Turnaround** in step 4.

> **Note.** A radio's USB connection often shows two serial ports. On a Yaesu the *Enhanced* port
> carries CAT and the *Standard* port the RTS line. An Icom's single port carries both. Only one
> program can hold a port: close a logger that holds it, or share the radio through rigctld or
> FLRig. With CAT command, Aether keeps the port's RTS and DTR lines off, so an interface that
> keys the radio from one of them on the same port, such as a Digirig, does not key it.

On Windows Aether also listens to what its output device plays. A modem beside it on the same
sound card, such as VARA FM or a packet soundmodem on a Winlink gateway, plays there while it
keys the radio, and the receiver then hears nothing. While another program's audio is there,
and for half a second after, Aether keys nothing: a call, a beacon or an answer waits, and an
answer whose slot has gone is dropped. The Log says *another program is playing on the sound
card* once each time. Keep system sounds off that device, or they hold Aether too. On Linux and
macOS Aether cannot hear the output device, and this check is off.

Keyed over CAT, rigctld or FLRig, Aether asks the radio after every release whether it has left
transmit, and sends the release again if it has not. A Yaesu or a Kenwood answers nothing to its
release, so one lost to RF in the CAT cable used to leave the radio transmitting. A radio still
transmitting after three releases shows in the Fault banner, and Aether sends the release every
2 s until it receives. The Log says each release the radio took only when it was sent again.

- **Dial**: what reads the dial and tunes the radio with the radio control chosen: *Aether, over
  CAT*, *Aether, through rigctld* or *through FLRig*, *External program*, or *Typed by hand*. Typed by
  hand means the radio cannot report its dial: tell Aether where it is with **Dial is at** on the
  Session tab before you transmit, and again after every change of frequency.
- **Radio mode** (CAT, rigctld and FLRig only): what Aether does when it finds the radio in a mode
  that does not send its audio on your sideband, such as LSB after a phone contact, or CW, AM or FM.
  Aether reads the radio's mode every five seconds while it is idle, and shows it beside the box
  (*Radio: DATA-U*). It never keys the radio in such a mode, and the [Radio mode banner](#banners)
  says why.
  - **Data mode** (the default) sets the radio to its data mode on your sideband: DATA-U on a
    Yaesu, USB-D on an Icom, PKTUSB through rigctld. A radio with no data mode, and a Kenwood, is
    set to USB.
  - **USB** sets plain USB.
  - **Check only** changes nothing: set the radio yourself. Choose it if you work phone on the same
    radio while Aether runs and want the radio left where you put it.
  - On Aether FM's air (beta) the radio must be in FM: FM, its data FM mode (FM-D, DATA-FM)
    or narrow FM. Aether checks it the same way but never changes the mode, whatever this says.
  - On the HF air a radio found in an FM mode is not changed either: it is more often a radio
    whose **Air** was left at HF than one back from an FM contact. Aether says so: to work FM,
    choose **FM** under **Air**; for HF, set the radio to USB or its data mode.

  A radio already in USB or its data mode is left alone, whatever this says. The Log says what
  Aether found and what it set. A radio that refuses the change is asked again every half minute,
  and the banner asks you to set it.

### Step 3. Receive level

![Two panels: the receive level meter with its zones (very quiet, good, almost clipping), and the radio's power out against the transmit level, flat once the ALC acts](fig/levels.svg)

*Figure 19. The two levels: what Aether hears, and what it sends.*

With the radio on a quiet frequency, turn the radio's audio output (or the sound card's input in
the computer's sound settings) until the meter says **Good**. Clipping is never acceptable. Too
quiet leaves the signal inside the sound card's own noise.

### Step 4. Modem settings

![Setup scrolled to step 4: bandwidth, answer only, fastest mode, compress, call tries, busy channel, turnaround, answer gap, longest key, identify by and band edges](screens/setup-modem.png)

*Figure 20. Setup step 4: the modem's settings.*

- **Bandwidth**: *2300 Hz* for Winlink, Pat and the most data; *500 Hz* for contacts between two
  stations and VarAC. Both stations of a session use the same. A change takes effect once the
  station is idle, with no restart. An external program can move the station to another
  bandwidth while it is connected (its `BW500` or `BW2300`): the header then says *2300 Hz ·
  External*, the box is greyed, the note beside it says *In use: 2300 Hz · external program*, and
  your setting comes back when the program leaves. A call in the other bandwidth moves the station
  the same way for its session (*In use: 500 Hz · answering N2CALL*, or *· calling N2CALL*). While RadioPost listens it runs the station
  at 2300 Hz, because a 2300 Hz station answers 500 Hz calls too: with this set to 500 the header
  says *2300 Hz · listening*, and your setting comes back when RadioPost stops listening or
  closes. An external program's own bandwidth outranks RadioPost's listening. A scan whose
  program gives each channel a bandwidth runs the channel the radio is on at it: the header says
  *500 Hz · scan* on a 500 Hz channel, and your setting comes back when the scan ends.
- **Answer only**: take calls and answer probes, but make no call and send no beacon.
- **Fastest mode**: the highest rung the link may climb to. The last entry is the fastest your
  bandwidth has, and it stays the fastest when you change bandwidth. Choose a lower one only to
  cap the link. The rules may hold it lower on some frequencies.
- **Compress**: off by default. It compresses the whole session, so on a weak path one lost frame
  can spoil the rest. Use it only on a solid link.
- **Call tries**: how many tries a call makes before it gives up: 2, 6 (the default), 8, 10 or
  15. Six call for about a minute when nobody answers, 57 to 77 s by the plan ([Call](#call)
  shows them); two give the frequency back in 15 to 27 s. A call to a station you have not heard
  lately makes three quick tries first, which this setting does not count. More tries keep
  calling a weak or busy station longer, and hold the frequency longer: fifteen take about two
  and a half minutes. A station updated from an earlier version that had 2, the old default, now
  has 6; another number stays. A call of six or more that four full tries at 2300 Hz have not had answered goes
  on at 500 Hz. An external program can set its own calls' tries with `RETRIES`, as linbpq does
  from its port's `RETRIES` line: up to 15, a larger count taken as 15. This setting then decides
  only the other calls.
- **Busy channel**: *wait for a clear channel before calling*, and how far above the noise counts
  as busy (6 dB by default). With it on, a call, probe or beacon also waits while Aether hears two
  other stations in a session, through the pauses between their transmissions, at least 4 s after
  the last one it heard. Aether's own answers never wait: they go in their slot.
- **Turnaround**: how long after your radio stops sending it hears again. 0 for a radio keyed by
  CAT, a serial line or an external program. With VOX (a SignaLink), set its delay time plus 100 ms.
  Aether tells the other station, which waits that long before it answers. Up to 1500 ms.
- **Answer gap**: the least time between the end of the other station's transmission and yours.
  Leave it at 0 unless the other station keys by VOX and has not set its own turnaround; then
  500 to 800 ms gives its radio time to get back to receive. Aether also learns a gap for each
  station that keeps calling again after being answered, and takes it back when that station then
  reports hearing yours too weakly: its answer was lost to the path, not to the gap. A learned
  gap comes down a quarter second with each clean session, until one step above the longest gap
  at which that station's answer was ever lost; from there it comes down 25 ms a session.
- **Longest key**: the watchdog's limit on one transmission, 30 s by default. Aether sizes its
  transmissions to fit inside it.
- **Identify by**: how your station sends its callsign at the end of each session, the last thing
  it sends for it. **On** says whether it does.
  - **Data signal**, the default since 0.3.0-beta.34: your callsign in plain ASCII inside
    Aether's own signal, which anyone with the published specification can read. It takes under
    half a second on a good path and about three seconds on a weak one, so each session ends
    about 7 s sooner than with Morse. The Morse speed is hidden. Under US rules this is
    identification "by a RTTY emission using a specified digital code" (§97.119(b)(3)); see
    [Identifying in the data signal](../user/fcc-regulatory-controls.md#identifying-in-the-data-signal).
    When your station decodes the other station's closing identifier, it knows that session is
    over and can answer or make the next call at once, where it would otherwise wait about 10 s.
    Calling back a station whose identifier came in Morse, Aether waits out that station's 10 s,
    as before.
  - **Morse**: your callsign as a tone, at the **Morse speed** below. It takes several seconds.
    To go back to Morse, choose **Morse** here and press **Save**. A station whose settings were
    saved with **Morse** keeps Morse after the update.
  - Never both: the setting is one choice.
  - It sends your callsign without its SSID: `N1CALL-1` goes out as `N1CALL`, and a `-T` or `-R`
    is dropped too. The rules ask for your assigned call sign (§97.119), and the SSID is not part
    of it. A `/` part such as `/P` is kept.
  - A session or call that a program made under a callsign of its own, such as RadioPost calling
    as a club callsign, is identified as that callsign, even when the program has already
    closed.
  - **A US callsign always identifies.** The box is ticked and greyed, and its tooltip says why.
    For any other callsign it is your choice, off by default; an external program's `CWID ON` turns it
    on for the program's sessions. The program cannot choose Morse: it identifies the way you
    chose here.
  - A call that leads to no session (nobody answered, or the call was cancelled) is identified
    on its own 2 s after it ends; a probe that leads to none, 30 s after (up to 15 s more if the
    channel is busy). The banner counts it down, *Identifying as N1CALL in 15 s, after
    a call nobody answered*, and the Log says when it goes. If the program that answers for the
    station stopped answering calls after Aether answered (linbpq does that when another of its
    modems has the radio), the identifier waits until the program answers calls again, nine
    minutes at most: *Identifying as N1CALL once the external program answers calls again (9 min
    at most)*. The identifier goes on the dial the call or probe went on. If another program or
    the knob has moved the radio since, Aether tunes it back there for the identifier (with CAT,
    rigctld or FLRig) and returns it afterwards; the banner names the dial, *Identifying as N1CALL
    on 3.5900 MHz in 15 s*. A call whose tries went on several dials is identified on each.
    Calls, probes, beacons and KISS frames carry no identifier of their own.
  - The US rules cap an automatic Morse identifier at 20 wpm, whatever is set here. The speed is
    marked when the cap applies. A session longer than ten minutes is not identified in between,
    by either method: see [The rules](#19-the-rules).
- **Band edges**: the margin kept between your signal and a segment's edge (50 Hz by default), for
  dial error and the radio's transmit chain. **Band-plan guidance** says when a transmission the
  rules allow is outside the voluntary band plan's digital areas.

### Step 5. Application settings

- **Interface size**: how large the whole window is drawn, text, controls and plots together,
  from 80 % to 200 %. Raise it when the window looks small on a high-DPI screen, such as a 4K
  monitor with the system's scaling at 100 %, or Linux without its own scaling. It takes effect
  at once, with no **Save**, and the window keeps its layout. **Ctrl +** and **Ctrl −** step it
  up and down, and **Ctrl 0** sets it back to 100 % (**Cmd** on a Mac). Each radio's windows keep
  their own size, and the undocked signal and chat windows follow theirs. The row shows only in
  the application: in a web browser, its own zoom does the same.
- **Updates**: which releases to be offered (*stable only*, *betas too*, *nightlies too*), and
  whether to check when Aether starts.
- **Recording**: record every session from connect to disconnect, and on until the closing Morse
  IDs have gone, at most 30 s after the end.
- **Debug mode**: on by default. After each session that Winlink Express, Pat, VarAC or RadioPost
  runs through this station, its recording (with the audio), the logs and your settings (never a
  password) go to the Aether project, so problems on real paths can be found. Sessions you run
  from the window, and Tests, are not sent this way. Nothing is sent until you have answered the
  window that asks about it ([Figure 5](#5-your-first-contact-in-brief)); sessions recorded before
  then wait, and go only if you keep it on. With no internet they wait and go once there is a
  connection, tried every 10 minutes, kept through a restart. A session in which either station
  uses a placeholder callsign (N0CALL, N1CALL, NOCALL or MYCALL) is a bench's and stays on this
  computer. At most 250 MB of audio goes in a day (UTC); past that, sessions go without their
  audio until the next day, and the log says so.
- **Recording notes**: written into every recording that starts by itself.
- **External programs**: lets a program written for VARA HF (Winlink Express, Pat, VarAC, RMS
  Trimode) use this station on the VARA-compatible port. Leave it unchecked for RadioPost, as the
  words after the box say: RadioPost uses the control port and needs nothing here. Tick it when
  such a program runs on the station too, beside RadioPost or not. The command port is 8300 by default and the data port the next number up. While a
  transfer waits for the other station, the program is told how much is left every 50 s, which
  Pat needs.
  - Never give it 8515, or 8514 (whose data port would be 8515). That is Aether's control port,
    which this window and RadioPost use. Setup refuses a port number that another of the
    station's ports uses, and so does Aether at start.
- **Scans channels**: tick it when RMS Trimode scans more than one channel, when linbpq scans,
  or when VarAC's Frequency Scanner is on, as the words after the box say. Aether then keeps the
  program on the channel a call is arriving on, and does not answer a call it heard partly on
  another ([A Winlink gateway](#22-a-winlink-gateway), [VarAC's Frequency Scanner](#varacs-frequency-scanner)).
  Leave it unchecked for a program on one channel. Greyed while **External programs** is off.
  With it clear, a program that steps between channels of two bandwidths is said in the
  **Scans channels** banner, whose **Turn it on** ticks it.
- **Digipeater** (FM radios only): relays the sessions other stations call through this station
  ([A digipeater](#a-digipeater)). The box is the callsign they call through, such as
  `WD5EMA-4`; left empty, it is the station's own. Takes effect at once.
- **KISS programs**: opens a KISS-over-TCP port for APRS and packet programs, and for VarAC's
  broadcasts and relay notifications ([KISS programs](#24-kiss-programs)).
- **AGW programs** (FM radios only): opens an AGW port for packet programs that connect to other
  stations, such as RMS Packet and Winlink Express's *Packet Winlink*
  ([AGW programs](#agw-programs)). **AGW port** below it says whether it listens and how many
  programs and connections it has.
- **VarAC**: VarAC's folder (found by itself at `C:\VarAC`), the VarAC profile to copy, and
  **Set up**, which writes a VarAC profile that runs on Aether and saves the Aether profile
  *VarAC default* ([VarAC in one step](#varac-in-one-step)). Once they are made the button reads
  **Update**. **VarAC profile** says whether they are there and up to date. Shown on Windows only.
- **Winlink programs**: every install of Winlink Express, RMS Trimode and RMS Packet on the
  computer, one row per install (RMS Packet: one per channel). Tick a row to set it up for Aether, untick it to go
  back to VARA ([Finding Winlink's programs](#finding-winlinks-programs)). **Find** looks again;
  **Add folder** adds a folder Find missed. Shown on Windows only.

### Step 6. Save

**Save** writes them to the modem. Most take effect at once. A new sound card, any
radio control setting, External programs, compression, the update channel or the callsign restarts the
modem, which takes a few seconds; the window comes back by itself.

- **Copy as TOML** copies the settings in the shape of the configuration file.
- **Discard changes** puts every field back to what the modem is using.
- The folded **Running configuration** and **Mode table** at the bottom show what the modem runs
  now, and every rung of the current bandwidth with its rate and the SNR it needs. A greyed rung
  is one the modem never asks for: another rung carries as much data from less signal.

### Radios

One Aether runs several radios: an HF radio and an FM radio, or two of either, at the same time.
Each radio has its own modem, its own settings and its own window, titled with its air and name
(*Aether — FM, IC-9700*). The window you set up first is the first radio's, and it may be either
air: step 2's **Air** says which ([Step 2. Radio interface](#step-2-radio-interface)), and its
title follows with step 1's **Rig** (*Aether — HF, FTDX10*; *Aether — HF* when **Rig** is empty). The desktop shortcut starts every radio and opens
every window.

![Setup step 2 with + Add a radio beside its title, an FM radio, the IC-9700, under Other radios, and the Add a radio window filled in for a TM-D710 on FM](screens/radios.png)

*Figure 21. Step 2's + Add a radio, the radios added, and the Add a radio window.*

**+ Add a radio**, beside step 2's title, asks for:

- **Name**: what the window's title calls it.
- **Air**: **HF**, or **FM (beta)**; the window offers the air it does not run itself. Aether FM has been on the air with a TM-D710, an FTM-6000,
  an IC-9700 and an IC-7100. Hand-held radios, radios with a speech compressor and a SignaLink on VOX are
  not tried yet.
- **Callsign**: the callsign this radio answers to. Give it another SSID than the other radios.
- **Input** and **Output**: the radio's sound card. Each radio needs its own.
- **Keying**: a serial port and its **Line** (RTS or DTR), or none for VOX or to set it later.

**Add** writes the radio's settings, starts its modem and opens its window. Everything else
(rules, levels, drive, programs) is set in that window's own Setup, the same way as here. Each
radio's modem has a control port of its own: 8525 for the first one added, then 8535, 8545 and
on, up to eight radios. A program that drives a radio, RadioPost for one, connects to that
radio's port, and its external programs and KISS ports move up by ten the same way (8310 and
8110 for the first radio added).

Each window's top bar shows its radio's control port in a box beside the air, *Aether HF*
**Port 8515** or *Aether FM* **Port 8525**: the port that window's modem listens on, read from its own
connection. Compact shows the box beside the mark, and a full view narrower than about 1180
pixels leaves out the word Aether to give the display the room. Mini leaves the port out. In
RadioPost's **Modem** for that radio it is `ws://127.0.0.1:8525/v1`. A program that says it
cannot reach the modem there is pointed at the wrong radio, or that radio's window is closed:
closing a radio's window stops its modem. The top bar's tooltip says the same, and that external
programs and KISS programs use other ports (step 5).

The radios added are listed under **Other radios** at the foot of step 2:

- **Open** starts a closed radio's modem and brings its window forward.
- **Remove** stops the radio's modem, closes its window and takes it off the list. Press it
  twice. The radio's settings stay in the `radios` folder beside Aether's own settings.

Closing a radio's window stops that radio's modem, and asks first when a session is under way.
Closing the first radio's window closes Aether and every radio. **+ Add a radio** shows only in
the desktop app, not in a browser.

## 8. The Session tab

The Session tab is where you operate ([Figure 6](#6-the-window-at-a-glance)). It has five boxes.

### Radio dial

- **The dial** as the radio reports it, and a chip with what the rules say about transmitting
  there. Over CAT, rigctld or FLRig it is read once a second while the station is idle, so a knob
  turned at the radio shows within a second or so.
- **The dial list**: remembered frequencies, starting from the
  [frequency plan](../user/frequency-plan.md)'s proposals in two kinds, each named for its kind.
  A *gateway, automatic control* dial on every band from 80 m to 6 m is where a gateway, or a
  station left listening with nobody at it, may sit. A *P2P, attended* dial on 80, 40, 20, 15, 10
  and 6 m is for a contact with an operator at each end: it keeps off the gateways, and under
  automatic control the rules refuse it, except on 6 m. 80 m's P2P dial is for 500 Hz only.
  **Picking one tunes the radio there** when it is keyed over CAT, rigctld or FLRig. The list is
  held still during a session, a call, a probe, a Test or a transmission. **Add** keeps a dial
  with a name; **Remove** drops the chosen one. When the radio's own dial matches an entry, the
  list follows it. A dial of the other air never reaches the radio, whoever asks for it: an HF
  radio's station refuses anything above 54 MHz, and an FM radio's anything below 28 MHz, with
  the reason, such as *145.5300 MHz is not an HF dial, and this station runs Aether HF (up to 54
  MHz): an FM channel goes through the Aether FM radio.* A scan given such a dial does not start.
- **Dial is at**: shown when the radio cannot report its dial. Type where it is and press **Set**.
  The rules judge every transmission against it until you change it.
- **Scanning**: shown while a program, such as RadioPost Gateway, has Aether scan its channels.
  It names the dial the radio is on, its place in the program's list, and the program. Up to
  four dials. Aether listens 4 to 5 s on a dial and moves on if it hears nothing. When it hears
  a call under way, even one too weak to read, it stays about 19 s for the caller's next try.
  What it hears but cannot read keeps it there about 40 s at most on each visit: on a busy band,
  other modes' signals can look like a call. The **Busy** lamp does not hold the scan. It
  never moves while a frame is arriving, while a call or a session is up, or while your
  identifier is still to go out there, and it stays after a contact too. A broadcast heard on a
  dial, such as a RadioPost alert, keeps it there about 19 s as well. A broadcast of this
  station's waiting to go out, such as the answer to that alert, holds the dial until it has
  gone, so the answer goes where the alert came from. An answer sent later, once the scan has
  moved on, takes the scan back to that dial next. Broadcasts heard again and again keep it
  longer, up to about 3½ minutes; when it stays past its listen, the Log says how long and what
  kept it there. Answering stays on all the while. With CAT, rigctld or FLRig keying, the scan
  does not move the radio while the radio says it is transmitting for another program, such as
  Mercury or Data2G keyed through the same rigctld on a RadioPost gateway, nor for 10 s after,
  and the radio does not go back to its first dial then either. A dial the radio refuses, or does
  not go to three times in a row, is left out, and with fewer than two dials left the scan ends.
  When the radio answers nothing at all, as when rigctld or FLRig has closed or the radio is off,
  the scan keeps all its dials and waits: the row says **radio not answering** in amber, and the
  scan goes on by itself as soon as the radio answers again. **Stop** ends the scan and leaves the radio where it
  is; so does turning the radio's knob, or tuning from anywhere else. The program is told, and
  does not start the scan again by itself. The dial list is held while a scan runs. A program
  may give each dial a bandwidth of its own, as RadioPost Gateway does from its channels: on a
  500 Hz channel beside 2300 Hz ones, Aether runs 500 Hz while the radio is there, answers and
  identifier included, and moves to 2300 Hz with the radio. The rules check judges each dial at
  its own bandwidth, so a 500 Hz channel may sit nearer a segment's edge, such as 7.0990 MHz on
  40 m. An older RadioPost Gateway gives none, and every dial runs Aether's bandwidth.

![The Radio dial box while RadioPost Gateway scans three dials: the radio on the second](screens/scanning.png)

*Figure 22. The Radio dial box while a program scans: the dial the radio is on, its place in the list, and Stop.*

Every dial in a scan has to suit your antenna without a tuning cycle: a resonant antenna for each
band, or a tuner that remembers each band. A station calling one that scans needs more tries than
the usual two; the program that publishes the scan tells the caller's program how long to keep
calling.

When an external program keys the radio, this box says so and hides the dial list: choose the
frequency in the program.

### Call

![Four rows of tries on a time line from 0 to 100 s. Not heard lately: three short quick tries, then six tries each a short OFDM frame and a long tone frame, ending at 77 s. Heard strong: three quick tries, then five tone tries, ending at 59 s. Heard weak: six tone tries, ending at 57 s. Before, faded: three quick tries, two full tries with a long dashed pause between them, ending at 49 s](fig/calls.svg)

*Figure 23. The tries of a six-try call at 2300 Hz (500 Hz is the same), and the two-try call of earlier versions with its pause. Each gap varies by up to 1.5 s at random, so two stations that start calling together, as when both waited for a busy channel to clear, drift apart.*

Type the other station's callsign, with its SSID if it uses one. Then:

- **Connect**: call it and start a session. A call is six tries by default (**Call tries**, Setup
  step 4), chosen by how well you last heard the station: when you have not heard it lately, three
  quick tries of the fast OFDM frame (about 3 s apart), then the tries of the OFDM frame and the
  robust tone frame together; quick tries first when you heard it strong,
  tone frames when you heard it weak. A 500 Hz call makes quick tries only to a station heard
  running 500 Hz in the last 15 minutes: a 2300 Hz station cannot read them. Each try waits only
  for the slot its answer would take, then the next goes: there is no long silence in a call.
  If nobody answers, the default call ends in 57 to 77 s; press **Connect** again to call again.
  The quick tries reach a gateway that scans its channels within seconds of its visit to yours,
  and the tone tries reach a weak one.
- **Disconnect**: send what is still queued, then close. It waits a minute at most; past that the
  session closes anyway. While it waits, the banner and the line under the buttons say how much is
  left and the seconds left: *Disconnecting from N2CALL: sending the last 1.2 kB (45 s at most).
  Abort closes now.* When what is queued could not go in a minute at the speed the session has
  managed, Aether does not try: it closes at once, and the Log says how much was left and why.
  When the session ends, the banner says what did not get through. While calling, the button reads
  **Stop calling**.
- **Abort**: drop the session at once. Aether sends no more data: it only tells the other station
  it has gone, then sends your Morse ID if you identify. That goodbye can take half a minute,
  since it waits for the end of the time the other station was given to transmit. Until it has
  gone, the banner says *Finishing the last call: disconnect and callsign*, the radio stays on its
  frequency, and a new call waits: the banner then says *Finishing the last call, then calling
  N3CALL*, and the call starts once your callsign has gone out. Pressing **Abort** again during
  the goodbye stops it at once: nothing more is sent, not even your callsign, and the waiting
  call is dropped. An external program that stops its waiting call lets the goodbye finish.
- **Probe**: one frame and one answer, no session. It tells you whether the other station hears
  you and how well, both ways. If the first probe gets no answer, Aether sends a second; the line
  under the buttons says *Probing N2CALL… 1/2*, then *2/2*, and *N2CALL: no answer to 2 probes*
  if neither is answered.
- **Beacon**: puts your callsign on the air once, on the tone floor, addressed to nobody, so
  anyone listening can report hearing you. The list beside it repeats it every 10, 15, 20, 30 or
  60 minutes while you are at the station. A beacon waits for a clear channel and for any session
  to finish, and the repeat stops when the modem restarts. Aether never beacons under automatic
  control. With the radio on CAT, rigctld or FLRig, a beacon, a call or a probe also waits while
  the radio says it is transmitting: you on the microphone. The Log says so. When a beacon goes,
  *Beacon sent · rung 0 · 400 Hz* shows beside the buttons for 15 seconds. Every beacon goes on
  the tone floor's first rung, 400 Hz wide, whatever bandwidth the station runs. The bandwidth
  in the header and in Setup step 4 is the station's, which the beacon states to those who hear
  it, so that their calls go in a bandwidth it answers.
- **Test session**: a measured contact ([The Test session](#the-test-session)). The same button
  stops it.

The line under the buttons reports the last probe, the beacon timer or the Test's progress.

### Keying and drive level

Click the box's heading to open it.

![The Keying and drive box open: Key 1 s, Tuner tone, Set drive, the transmit level slider and the last transmit peak](screens/drive.png)

*Figure 24. Keying and drive, open.*

- **Key 1 s**: keys the radio for one second with no audio, to check the keying. The Log then says
  whether the radio's receive audio changed while it was keyed. A radio that transmits goes quiet
  (or plays back its own signal); if the audio stayed the same as the band, the radio did not key.
  On an FM radio only the receiver's own noise counts, which is heard only with the squelch open: with
  the squelch shut the Log says the test cannot be judged. Open the squelch for the test, or watch
  the radio's transmit light. Between tests, a radio whose squelch is shut is not warned about.
- **Tuner tone**: a steady tone for ten seconds, for an antenna tuner. Do not set drive with it.
  Compact and Mini have it as **Tune** ([Full, Compact and Mini](#full-compact-and-mini)).
- **Set drive**: four six-second bursts of Aether's real signal, five seconds apart.
- **Transmit level**: the slider, in dB below full scale. **Last transmit peak** is the modem's
  own headroom.
- On Aether FM's air (beta) the slider is **Max drive**: the most Aether
  may send at. The two stations set the level under it from a ladder of test tones at the start of
  each contact, then keep it steady. **Running at** shows that level. When the other station would
  hear yours best above Max drive, an amber line says what it asks for. **Use this level** sets the
  slider to the level found, with 1.5 dB of room above it. Nothing moves the slider unless you
  press it. Set Max drive at or a few dB above where your radio sounds right: the stations can
  turn the level down from there, never up past it.

**How to set the drive** ([Figure 19](#step-3-receive-level), right):

1. Press **Set drive** and watch the radio's ALC meter.
2. Raise the transmit level until the ALC just begins to move.
3. Back it off until the ALC barely moves.
4. If the ALC moves even with the level low, turn down the radio's USB (rear) data input gain and
   start again.

Keep the last transmit peak around −6 to −12 dB, never red. For more power, turn up the radio's
power control, not the slider.

> **Note.** A tone is a pure sine wave. Aether's data signal peaks 6 to 7 dB higher, so drive set
> on a tone runs into the ALC on real traffic. Always set drive with **Set drive**.

All three buttons are refused during a session. Tuner tone and Set drive are also refused while
the channel is busy, and the refusal says what the **Busy** lamp shows: the level rose so many dB
over the noise floor, a narrowband signal is in the passband, or a frame decoded. For a few
seconds after Aether hears a session between other stations they are refused too, though the
lamp is out, and the refusal says so and how long. Wait for the lamp to go out and try again.
The rules judge each one first.

### Send and Received

- **Send**: type and press Enter (Shift+Enter for a new line, or untick **Enter sends**). What you
  sent stays in the box with its time and a mark: **…** waiting or on its way, **✓** once the link
  has all of it, **✓✓** once the other station's Aether Chat has it, **✗** if it could not go.
- **Received**: what the other station sent, a message a line. Tick **Sound** for a note when text
  arrives.

Messages go through Aether Chat, which keeps every conversation beside Aether's settings (the
`chat` folder). A message written while no session is up waits there for the next session with
that station; Aether never places a call for it. When both stations run Aether Chat, a message
that was not confirmed goes again in the next session, and a message received twice shows once.
To a station that does not run it (an older Aether), a message goes as plain text, as before, and
a line of text from it shows as a message. A session an external program or RadioPost runs is
the program's: Aether Chat stays out of it.

**Copy** copies the text without the times. **Clear** empties the box and takes nothing back from
the session.

### The chat window

**Undock Aether Chat** in the head of Send opens Aether Chat in a window of its own; the Session tab then
says the chat is in its window, with **Dock** to bring it back, and the button reads **Show
Aether Chat**, which brings the window to the front. Closing or docking the window never ends a
session. The window has three parts:

![The chat window during an exercise: the striped EXERCISE bar naming the incident Ice storm and this station's tactical call SHELTER-2, the conversations on the left, and the conversation with W4ARES (EOC): a priority request answered Understood, a priority reply acknowledged by the operator at W4ARES, an ICS 213 form received by W4ARES's chat, and a message waiting for a session](screens/chat.png)

*Figure 25. The chat window during an exercise.*


- **Stations** on the left: **Find** filters the conversations, a callsign typed in the box with
  **Open** starts a new one, and each conversation shows its last line, **N new** for messages
  not yet read and **N queued** for messages that wait for a session. Below are the stations
  heard; a **chat** mark says the station's beacon offers Aether Chat.
- **The conversation** in the middle: the callsign, whether a session with it is up, how it heard
  this station, **Call** and **Disconnect**, then the messages, each with its time and its state in
  words (*Waiting for a session*, *Going out*, *Delivered*, *Received by* the other station's
  chat, *Acknowledged by the operator at* the other station with the answer, *Not sent* with
  the reason). A waiting message has **Cancel**. Under them the quick messages, the text box,
  the precedence, **Ask for acknowledgement** and **Send**.
- **The status bar** at the foot: the state, the dial, the rate, what is queued, and whether chat
  sends by itself, with **Suspend chat transmissions**.

**Suspend chat transmissions** stops everything Aether Chat sends by itself: the messages waiting at the start of a
session and the receipts that confirm what arrived. A message you send or acknowledge yourself
still goes; what waited from before stays. The switch is kept over a restart; press **Let chat
transmit again** and what waited goes.

The list beside **Ask for acknowledgement** sets a message's precedence: **Routine**,
**Welfare**, **Priority** or **Emergency**. Aether Chat hands the radio link an emergency first,
then priority, welfare and routine, and keeps no more than one transmission's worth waiting in
the link. So an emergency written while a long message queue is going out leaves in the next
transmission or the one after, ahead of everything not yet sent. A priority or emergency message
shows a coloured mark and edge, and ticks **Ask for acknowledgement**, which you may untick.

A message that asks for an acknowledgement shows **Received**, **Understood**, **Will do** and
**Unable**, with a box for a comment; any other message received through Aether Chat has
**Acknowledge…** to open them. The answer goes back as a message of its own, at the precedence
of the message it answers, shown as *acknowledges #N*, and the message says *You answered*. At
the other station the message becomes *Acknowledged by the operator* with your answer and
comment. A receipt says the other station's chat has a message; an acknowledgement says a
person read it. A line of text from a station without Aether Chat cannot be acknowledged.

**Form…** beside **Send** fills in one of RadioPost's published forms: the ICS-213 General
Message first, then FEMA's other ICS forms and RadioPost's own. Choose the form, fill in its
fields (a field marked * must be filled in) and press **Send form**; it goes at the precedence
chosen, with **Ask for acknowledgement** as ticked. The date and time fields are filled in when
the form is sent, and a field that is the form's subject goes as its subject. Both stations hold
the forms, so only the values go on the air: an ICS-213 costs a few dozen bytes more than its
words. The form shows in the conversation as text, laid out as RadioPost lays it out, marked
*form*, and **Print** prints it as its paper form (the ICS-213 as FEMA's ICS 213), or as text
when the form has no paper layout. A station without Aether Chat gets the form's text as a line
of text. A form whose values do not fill it is not sent: the form says which field is wrong.

**Incident…** in the status bar names the incident or exercise this station works, its tactical
call (SHELTER 2, EOC) and whether it is an exercise. From then on every message written or heard
is kept under that incident, and the greeting at the start of each session tells the other
station; its tactical call shows beside its callsign in the list and the conversation's head. A
bar across the top names the incident; during an exercise it is striped and reads **EXERCISE**,
so nobody takes an exercise message for a real one. The tactical call is shown beside the
callsign, never in its place: the callsign still identifies the station. **Export CSV** and
**Export text** write the log, this incident's or everything, to the `exports` folder beside
the configuration, in time order with each message's number, time in UTC, stations, precedence,
words and what became of it. No Internet service is needed; the CSV opens in any spreadsheet.

The list beside the precedence says how a message goes. **In a session** (the default) keeps it
until a session with the station is up, and the other station's chat confirms it there. **On the
air now** sends it at once outside any session, as a datagram, 200 bytes at most; the station
answers with a receipt, and the message says *Received by* it. With no receipt it goes once
more after 30 s, and after a minute it says *No receipt from* the station and goes in the next
session with it instead. A receipt is an automatic transmission: a station whose chat
transmissions are suspended, or that runs under automatic control, sends none.

**All stations** in the list is the conversation with every station. What you write there goes
on the air at once to every station that hears it, as a broadcast; nobody confirms a broadcast,
so it says *On the air* once it has left the transmitter. Broadcasts heard from other stations
show here with their sender's callsign. **Roll call…** in its head names the stations of a net,
in the order they answer; **Call the roll** sends it. Each station named answers by itself with a
check-in in a slot of its own, one after another, about 12 s each at 500 Hz, with its tactical
call as its words. The roll call shows a table: each station, when its check-in was heard, the
SNR and the words, and **Missing** for a station whose slot passed in silence. Other stations
keep their own chat off the air until every slot has passed. A missing station is not called
again by itself. The window keeps the last list of stations for the next roll call.

**File…** beside **Form…** offers the station a file, 1 MiB at most. Choose it; a picture
can go at its own size or smaller (**1024**, **640** or **320** pixels on its longer side, as a
JPEG), and the dialog says how long the file would take at 100 bit/s and at 1000 bit/s. A 3 MB
photograph from a phone is about 60 kB at 640 pixels: minutes on HF rather than hours. **Offer
file** puts the offer in the conversation; nothing of the file goes until the other station's
operator presses **Accept**. Its bytes then go in the sessions with that station, between the
messages, so an emergency message waits at most one piece of the file. A session that drops
leaves the file where it was: the next session goes on from there, not from the start. The
offer shows *Sending: 7.0 kB of 20 kB*, then *Came whole* once the other station's chat has
checked the whole file against the fingerprint (SHA-256) it was offered with; **Cancel** takes it
back.

A file offered to you shows its name, size and type, with **Accept** and **Refuse**. Once it is
whole and checked, **Save** writes it where you choose (it is also kept in the chat folder's
`files` folder under the station's callsign), and a picture has **Show**, which shows it in the
conversation. Nothing received is opened or run: a program sent to you stays a file until you
choose to do something with it. A file that came twice with the wrong fingerprint is not kept,
and says *Its bytes did not match twice: given up*. **Incident…** has **Take files from**: the callsigns whose files are accepted
without asking (an EOC's, for instance), never all stations; a file over 1 MiB is always asked.
While chat transmissions are suspended, only the files you offer, accept or refuse in the session
go.

In **ALL**, **File…** sends a file to every station that hears you, about 10 kB at most at
rung 1. Nobody accepts it first, and no session is needed. The file goes as numbered pieces, one
datagram each (about 11 s apiece at rung 1), with a tenth more pieces than the file needs, then a
*seal* that ends the round. Any set of pieces as many as the file's count makes the file again,
whichever pieces they are, so a station that missed some needs only more pieces, not the ones it
lost. A station short of pieces at the seal asks for the count it needs, once within 30 s, and
stays quiet if another station has asked for as many. You then send that many new pieces and a
quarter more, at most three times. A station that already holds the file may fill a request you
do not answer. The message shows *Sending to every station: round 1, 30 pieces*, then *On the
air to every station; not confirmed*: a file to all is never confirmed station by station. A
listener's message shows *Catching: 18 of 30 pieces* until the file is whole and checked against
its SHA-256, then **Save** as for any file. The requests and fills are chat's own transmissions:
**Suspend** stops them, and they never go under automatic control.

**Net control** above the conversations shows the net as a table, one row a station: its
tactical call, when it was last heard and at what SNR, its last status or check-in, the last task
between you, its acknowledgement of your last bulletin, and its answer to your last roll call.
The table is built from what this station received; nothing in it goes on the air. **Net list…**
names the stations of the net in the order you work them; they are listed first, *Expected* until
they report, and **Call roll** calls the roll of that list. **Bulletin…** opens **ALL** to write
one: what you write there to every station is a bulletin. **Task…** gives one station a task
with a line of words; the station's window shows **Accept**, **Done** and **Unable** under it,
and **Cancel** in your table takes it back. **Export log** writes the log as CSV. Click a
callsign to open its conversation.

**Status…** sets this station's status (**Available**, **Busy**, **On assignment**, **Away**,
**Needs assistance**, **Closing**) with a line of words, and sends it at once to every station
(**ALL**) or to the station you type. A message received in **ALL** has **Acknowledge…**: the
answer goes at once to its sender, who sees it in the Bulletin column.

Quick messages are short lines sent with one click or **Ctrl+1** to **Ctrl+9**; **Edit…** changes
them (they are kept in the window). **Alt+Up** and **Alt+Down** move between conversations,
**Ctrl+Shift+S** turns the suspension on and off, **Enter** sends and **Shift+Enter** starts a new line.

### Aether Chat in a net or an incident

Aether Chat has no separate EmComm mode: the same window carries a chat with a friend and the
traffic of an incident, and what changes is what you set. For a net or an incident:

1. Press **Undock Aether Chat** and keep the window where you can see it.
2. Press **Incident…**, give the incident's name and your tactical call, and tick **Exercise**
   for a drill. Every message from then on is kept under the incident.
3. Write each message at its precedence. **Priority** and **Emergency** ask the other operator
   to acknowledge; an emergency goes ahead of everything not yet sent.
4. Use **Form…** for an ICS-213 or another form, and **Status…** to say what your station is
   doing.
5. Net control opens **All stations** and sends **Roll call…**. **Net control** shows every
   station in a table, and its **Bulletin…** writes to all of them.
6. At the end, **Incident…** has **Export CSV** and **Export text** for the log.

**Suspend chat transmissions** stops everything chat sends by itself, at any moment.

### Recording the radio's audio

**Start recording** saves what the radio hears to a sound file, until you press **Stop and
save**. It works at any time, listening or during a session, and needs no other station. A
`.json` file beside the audio says what the modem made of it: every frame, every change of the
busy indicator, and the modem's readings four times a second. A recording is what a report about
the air should carry ([Reporting a problem](#29-reporting-a-problem)).

- Type **notes** first, in the field beside the button: band, frequency, radio settings, the other
  station.
- **Mark** writes the moment you press it into the recording, numbered 1, 2, 3 and so on. Press
  it each time you change something on purpose, such as swapping VFOs.
- **Open folder** opens the recordings folder.
- With the radio keyed over CAT, rigctld or FLRig, a recording also keeps the radio's S-meter and
  its dial. On a Yaesu over CAT it also keeps the AGC, the mode, the filter width, the RF gain, the
  attenuator and the preamp whenever they change. The radio is asked only while nothing else is
  going on.
- A slow disk never holds up the radio: the recording is written in the background, with up to a
  minute of audio waiting. If the disk falls further behind than that, the audio it missed is
  saved as silence of the same length, the Log says how many seconds were lost, and the `.json`
  file marks where (`recording_lost`).

## 9. The Status tab

![The Status tab during a session: Link and Channel readings, the History chart with the speed, the Channel and activity chart, and the counters](screens/status.png)

*Figure 26. The Status tab during a session.*

- **Link**: the mode, the SNR, the throughput and the session (who, and for how long). **Mode**
  has a row each way: **Sending**, the rung and frame of your data, and **Receiving**, the other
  station's, over the last 30 s. While the other station only answers you (headers and
  acknowledgements, no data of its own), Receiving says **Control** and whether those frames come
  on the tone floor or in OFDM: you are hearing it. Control frames carry no data, so they have no
  rate. A dash means nothing heard from the other station in the last 30 s. In a session with
  nothing moving, Sending shows the rung your station would send at, its name marked *next*.
  Outside a session it shows a dash: the next session's first rung is chosen from what the call
  reads.
- **Channel**: signal above noise, tuning offset, receive level and bytes still queued.
- **History**: two charts.
  - **Speed** is the session's data rate, both ways added together. Two dashed lines show the rate
    on the air of the rung the data went at: **sending at** (your data, in the transmit colour)
    and **receiving at** (the other station's, in the receive colour). Receiving at follows every
    frame of the other station's data heard, decoded or not, so a fade does not blank it; each
    line ends when no data has moved that way for 30 s. While the other station only answers, there
    is no receiving at line: its control frames carry no data.
  - **SNR by frame** is every frame heard, what the other station reports hearing you at, and the
    current rung's threshold.
- **Channel and activity**: the received level, a bar every half second, with the busy periods
  shaded along the top. A bar that reaches the dotted line, the busy threshold, marked the channel
  busy. Your own transmissions are short red ticks along the bottom (the receiver is muted while
  you transmit). The dashed line is the busy detector's noise floor; on Aether FM's air it is the
  floor the squelch reading learns from the receive audio.
  - **Axes**, at the right of the chart's title, sets the time span (30 s to 10 min) and the level
    scale (**Auto**, or **Top** and **Bottom** in dBFS). **Reset** goes back to 2 minutes and
    Auto.
  - **Two sliders** at the right of the chart set the same level scale while you watch: the left
    one is Top, the right one Bottom. Moving one clears Auto. Aether keeps these for the next
    start.
- **Counters**: totals since the modem started. **Reset counters** sets them back to zero.

![The Link card while your station sends and the other only answers: Receiving says Control, tone floor](screens/answering.png)

*Figure 27. The Link card while the other station only answers.*

What each reading means is in [What the readings mean](#27-what-the-readings-mean).

## 10. The Stations tab

![The Stations tab: the stations heard, with their bandwidth, and the sessions with each](screens/stations.png)

*Figure 28. The stations heard, and the sessions.*

- **Stations heard**: every station whose frame carried a callsign (a beacon, a call, a probe, an
  answer, a KISS frame, or the other end of a session), one line per callsign, the 200 most recent.
  Filters: *All*, *Beacons*, *Worked*. Click a heading to sort.
  - **Hz** is the bandwidth the station runs, amber when it is not yours. It is not the width of
    its beacon: every beacon is 400 Hz wide on the tone floor.
  - **Mode** is the rung of the last frame heard; its tooltip names it and gives its width.
  - **Call** puts the callsign on the Session tab. **Sessions** shows your sessions with it.
- **Sessions**: one line per session, newest first, the 500 most recent: when, how long, who
  called, what crossed each way, the fastest rung each way, how each station heard the other, and
  how it ended. **Ask for files** writes a request to the other station for its side
  ([Sending files](#sending-files)).

Both lists survive a restart. **Forget all** and **Forget sessions** empty them; recordings are not
touched.

## 11. The Diagnostics tab

![The Diagnostics tab: the constellation, the spectrum with two red lines at the signal's edges, the waterfall, the receiver's readings and the frames table](screens/diagnostics.png)

*Figure 29. Diagnostics: the signal as the receiver sees it.*

- **Signal analysis**: the constellation, the spectrum and the waterfall.
  - The **constellation** shows the last OFDM frame's points. A tone frame has none.
  - The **red lines** on the spectrum and the waterfall are the edges of your widest
    transmission at the bandwidth you run, by the FCC's 26 dB measure. They sit a little outside
    the bandwidth's own number, because the signal's skirts reach past it. A signal between them
    is on your frequency: wait for it to clear before you call. The band's noise should look
    even between them: noise that fades out inside a red line is the radio's receive filter
    cutting that edge ([The receive audio](#the-receive-audio)).
  - **Span** is the audio shown: **0–3 kHz** (the default), **0–4 kHz**, or **Channel**, a close
    view of your own channel.
  - The waterfall draws the noise dark and a signal bright. **Floor** sets the level drawn black
    (with **auto** it follows the noise). **Gain** is how many decibels above the floor reach
    full white, 3 to 90 dB (20 by default): lower it for more contrast. **Speed** is lines a
    second, **Palette** the colours. These settings belong to this computer.
- **Receiver**: how the other station hears you (which is what your station chooses its speed
  by), how many frames of your last transmission it never heard, mode confidence (below 1.3 is a
  guess), every number behind the busy detector's decision, and which programs and sound cards
  are attached.
- **Frames**: every frame the receiver found, decoded or not, newest first: kind, callsigns,
  rung, redundancy version, SNR, offset, confidence, whether it decoded, and what a control frame
  said.
- **Rules**: what the rules know about this station and what they decided, with where each of
  your signals fits on the current band.

### The signal window

**Undock** opens the signal analysis in a window of its own, to keep in view from any tab. In
Compact and Mini, the small button after **Tune** does the same.

![The undocked signal window: constellation, spectrum and waterfall, with a Busy lamp and a Tune button](screens/signal.png)

*Figure 30. The signal window, undocked.*

- It has its own **Full** (the whole card), **Compact** (the spectrum and the waterfall) and
  **Mini** (the waterfall alone, with a frequency scale, for a corner of the screen while another
  program runs). Each view keeps its own window size.
- **Keep on top** (in Compact and Mini, **On top**) keeps it over other windows.
- Every view has a **Busy** lamp and **Tune**, the same as the Session tab's *Tuner tone*. Press
  it again to stop. If the modem refuses the tone (a session, a busy channel, the rules), the
  reason shows under the title bar for a few seconds.

## 12. The Log tab, and sending files

![The Log tab: one entry a line, with tags and filters](screens/log.png)

*Figure 31. The Log tab.*

The **Log** is everything the modem and the window reported since the window opened, newest last,
one entry a line. Hold the mouse over a line for the whole of it. Filters: *All*, *Problems*,
*Rules*, *Sessions*, *Beacons*. **Clear** empties the window's copy; the modem's own log file is
kept.

These lines are worth knowing:

- An **advice** line says that during a 2300 Hz session something covers part of the wide channel
  and a 500 Hz session should do better, with the numbers: *interference detected at 700–1300 Hz
  while receiving KG9NI; at 500 Hz this path should carry about 103 bit/s, against 0 now*. It comes
  at most once a contact, and Aether changes nothing by itself. To try 500 Hz, call again at
  500 Hz: **Bandwidth** in [Step 4](#step-4-modem-settings), or the bandwidth setting of the program
  that placed the call. Aether reads it from the gaps between transmissions and from the noise
  under the other station's tone frames, where another station's signal on part of the channel
  shows, and from how little the other station's data delivered (ADR-0147).
- An **advice** line also says when the other station hears yours too weakly for your data to
  cross: *KG9NI hears this station at -21 dB, under the -19.5 dB the slowest rung needs: 52 bytes
  have waited 60 s with nothing acknowledged, and may take minutes more or not cross*. It comes at
  most once a session, after a minute with nothing acknowledged. Aether keeps trying; more power,
  a better antenna or another band is what helps.
- A **keying** line says how long your radio takes to key and how long Aether takes to prepare a
  transmission. Aether starts its transmissions that much sooner, so its answers reach the air on
  time. The line comes back only when those times change.
- A keying line that says *on the air about … ms after its slot opened* means one answer went out
  late, and says why: a slow render, a slow radio, or the computer falling behind. One now and then
  is harmless. Many in a session mean the computer is too busy: close other programs, or send
  your files to the project.

### Sending files

**Send files…** is how anything leaves your station. Nothing leaves without your press, and
nothing you typed in Send or Received is included.

![The Send files form, set to send my files to the Aether project: which station, how far back, and whether to include the audio](screens/share.png)

*Figure 32. Send files: one zip of your logs and recordings.*

Choose what to do:

- **Send my files to the Aether project**: one zip of your logs, the diagnostic bundle and the
  sessions you choose (one station or all; how far back; with or without the audio) goes to the
  project, with a progress bar.
- **Email my files to someone**: writes the same zip and opens an email to attach it to.
- **Ask a station to send me its files**: writes an email with a link that opens the other
  station's Aether with this form filled in.
- **Report my last test as a GitHub issue**: opens a ready-made issue. Drag the Test's `.json` file
  into it.

The zip stays in the `shared` folder beside your settings. It also carries the logs of programs
that offer them: RadioPost and RadioPost Gateway do (`radiopost.log`, `gateway.log`), in the zip's
`programs` folder. Aether remembers a program's log for 30 days after the program closed.

## 13. Help and updates

![The Help tab: About with the version and folders, and short guides](screens/help.png)

*Figure 33. The Help tab.*

- **About** shows the version, the modem, the update channel and the latest release, and where
  this station keeps its settings, logs and recordings.
- **Manual** opens this manual, the PDF installed with Aether, in your browser. It needs no
  Internet, and **Ctrl+F** searches it.
- **License** opens Aether's licences: MIT or Apache 2.0, at your choice, with no warranty. You
  agree to nothing to use Aether; the licences say what you may do when you copy or change it.
  **Third-party** lists the open-source parts Aether is built from, each with its own licence.
- **Check for Updates** asks the release channel for a newer version. The updates window shows
  what it finds and installs it when you say. On Windows the installer waits for Aether to close,
  closes it if it must (the modem stops first, ending any session properly), and puts aside a file
  something else still holds.
- **Report a problem…** and **Suggest a feature…** open a report for the Aether project on
  GitHub (below).
- The desktop application's **Help** menu has *Operator's manual* (the installed PDF, in your
  PDF viewer, even with the modem stopped), *Report a problem…*, *Suggest a feature…*, *Check
  for updates…*, *Restore the previous version…*, *Open the configuration folder* and *Releases on GitHub*. Restoring an older version
  puts back the settings file that version can read, and keeps the newer one beside it. Restore
  works on Windows and with the Linux AppImage.
- The other boxes are short guides: getting on the air, Test sessions, beacons and reading the
  window, with links to the guides and this manual.

**Reporting a problem or an idea.** **Report a problem…** opens a window with what the report
will carry: the Aether version, the computer, the radio and its power from Setup step 1, how the
radio is keyed, the sound card, the bandwidth, the programs attached and the callsign. Edit or
delete any line. Tick the box to add the Log tab's last 40 lines; email addresses and your user
folder's name are taken out of them. **Open on GitHub** opens the project's bug report form in your
browser with all of it filled in. Write what happened and what you expected there, then press
**Submit new issue**. Nothing is sent before that. **Suggest a feature…** does the same for an idea,
without the log.

![Report a problem: the station's setup and the Log tab's last lines, before GitHub opens](screens/report.png)

*Figure 34. Report a problem.*

A report on GitHub is public, and sending it needs a free GitHub account. A link cannot carry a
recording or the full logs: send those with **Log › Send files… › Send my files to the Aether
project**, and say in the report that you did.

**Update required.** Two stations connect only when they run the same *link protocol*. Most
releases keep it. When a release changes it, the update offer is titled **Update required**, and
the release notes say so first. Update before your next contact, and ask the stations you work with
to do the same.

**Closing the window stops the modem.** When that would interrupt something (a session, a Test, a
call, a probe, a transmission) Aether asks first and names it. If you close anyway, the modem ends
a session on the air properly before it stops, which can take about 20 seconds after the window
has gone.

---

# Part 3. On the air

## 14. Making a contact, step by step

1. **Agree** a frequency, a time and a bandwidth with the other operator, and check you both run
   versions with the same link protocol. The dial list's *P2P, attended* dials are proposed for
   contacts like this one.
2. **Tune** the radio there: pick it from the dial list, or tune by hand. If the radio cannot
   report its dial, set **Dial is at**.
3. **Check the rules badge** says *Legal*. If it says *TX disabled*, click it to see why.
4. **Listen** for a minute. The **Busy** lamp and the Channel chart show whether the frequency is
   in use.
5. **Probe** the other station, if you like, to see how the path is both ways.
6. Type the callsign in **Call** and press **Connect**. The banner says *Calling*, then
   *Connected*, and the chime plays.
7. **Type** in Send, and watch for the ✓ (✓✓ when the other station runs Aether Chat).
8. **Disconnect** when you are done. The session appears in **Stations** › **Sessions**.

**To be called instead**, leave Aether running: it answers a call to your callsign whenever one
comes (under local or remote control). With **Recording** on in Setup step 5, every session is
kept.

## 15. How a session works

You do not need this to operate, but it explains what you see on the lamps and in the Log.

![Two lanes over time: N1CALL calls on the tone floor, N2CALL accepts; N1CALL sends a header and data, N2CALL answers in its slot; at the end each says goodbye and the Morse IDs come last](fig/session.svg)

*Figure 35. A session, transmission by transmission.*

- **The call** goes on the tone floor, which gets through the weakest paths. If it is not
  answered, Aether calls again. The called station accepts it.
- **The calling station leads.** Each of its transmissions starts with a short header that says
  how many frames follow, and grants the other station a **slot** right after it.
- **The called station speaks only in its slot**: an acknowledgement (which frames arrived, how
  well it hears you), and its own data when it has some. An answer that would start too late for
  its slot is not sent. So the two stations never key over each other.
- **Lost frames are sent again** until they arrive, and copies of a frame are combined, so even a
  frame no single copy carried can be read.
- **Each station picks its own speed** for its own data, from what the other station tells it.
- **The goodbye**: what is queued goes first, then each station says goodbye. The identifiers
  come last, in Morse or in the data signal: the called station's, then the caller's.

## 16. Speeds: the rungs

Each rung is one way of sending: tones or OFDM, and a code rate. The slow rungs need little signal;
the fast ones need a clean path.

![A chart of data rate against the signal each rung needs, for both bandwidths: the tone rungs on the left under the noise, the OFDM rungs climbing to the right](fig/ladder.svg)

*Figure 36. Every rung's data rate against the signal it needs.*

- The **SNR it needs** is where nine frames in ten get through on a steady path, in a 3 kHz noise
  bandwidth. A fading path needs several decibels more.
- **Data rate** is what a frame carries for the time it takes on the air. A session moves less:
  answers, turnarounds and repeated frames take their share.
- A rung marked **Never** is never asked for: another rung carries as much data from less signal.
  The Test session's ladder skips it too.
- Rungs 20 to 25 at 2300 Hz, and 15 and 16 at 500 Hz, are marked *dense*. At 500 Hz those two
  go only on a steady path, in the layout below.
- On a steady path the OFDM rungs below them change their layout: fewer pilot tones, each frame
  carrying 29 to 31 % more data at 2300 Hz and 20 to 24 % more at 500 Hz, in the same time. Each station asks for it when the other
  station's signal moves slowly (a Doppler spread of 3 Hz or less), and goes back when it moves
  faster. The rung numbers stay the same.
- The top four use 256-QAM, which packs eight bits into each tone. They need a clean chain as
  well as a strong signal: no ALC, no clipping, and a receive level that is not too high.

The tables below are made from the modem's own figures every time the manual is built.

**At 2300 Hz:**

<!-- generated: ladder-2300 -->

| Rung | Name | Family | Data rate | Needs about | Asked for |
|---:|---|---|---:|---:|---|
| 0 | `tone-24` | Tones | 31 bit/s | −19 dB | Yes |
| 1 | `tone-36` | Tones | 49 bit/s | −17 dB | Yes |
| 2 | `tone50-51` | Tones | 72 bit/s | −16 dB | Yes |
| 3 | `tone50-75` | Tones | 107 bit/s | −14 dB | Yes |
| 4 | `tone100-105` | Tones | 152 bit/s | −13 dB | Yes |
| 5 | `tone100-153` | Tones | 224 bit/s | −11 dB | Yes |
| 6 | `BPSK-1/5` | OFDM | 175 bit/s | −5 dB | Never |
| 7 | `BPSK-1/3` | OFDM | 326 bit/s | −3 dB | Yes |
| 8 | `BPSK-1/2` | OFDM | 509 bit/s | −2 dB | Yes |
| 9 | `QPSK-1/3` | OFDM | 698 bit/s | 0 dB | Yes |
| 10 | `QPSK-1/2` | OFDM | 1,070 bit/s | +1 dB | Yes |
| 11 | `QPSK-2/3` | OFDM | 1,442 bit/s | +3 dB | Yes |
| 12 | `PSK8-1/2` | OFDM | 1,624 bit/s | +5 dB | Yes |
| 13 | `PSK8-2/3` | OFDM | 2,186 bit/s | +7 dB | Never |
| 14 | `QAM16-1/2` | OFDM | 2,186 bit/s | +6 dB | Yes |
| 15 | `QAM16-2/3` | OFDM | 2,930 bit/s | +9 dB | Yes |
| 16 | `QAM16-3/4` | OFDM | 3,302 bit/s | +10 dB | Yes |
| 17 | `QAM64-2/3` | OFDM | 4,417 bit/s | +14 dB | Never |
| 18 | `QAM64-3/4` | OFDM | 4,972 bit/s | +16 dB | Never |
| 19 | `QAM64-5/6` | OFDM | 5,533 bit/s | +17 dB | Never |
| 20 | `QAM64-2/3 dense` | OFDM | 5,655 bit/s | +14 dB | Yes |
| 21 | `QAM64-3/4 dense` | OFDM | 6,368 bit/s | +15 dB | Yes |
| 22 | `QAM256-2/3 dense` | OFDM | 7,560 bit/s | +18 dB | Yes |
| 23 | `QAM256-3/4 dense` | OFDM | 8,478 bit/s | +20 dB | Yes |
| 24 | `QAM256-5/6 dense` | OFDM | 9,435 bit/s | +22 dB | Yes |
| 25 | `QAM256-7/8 dense` | OFDM | 9,905 bit/s | +23 dB | Yes |

<!-- /generated -->

**At 500 Hz:**

<!-- generated: ladder-500 -->

| Rung | Name | Family | Data rate | Needs about | Asked for |
|---:|---|---|---:|---:|---|
| 0 | `tone-24` | Tones | 31 bit/s | −19 dB | Yes |
| 1 | `tone-36` | Tones | 49 bit/s | −17 dB | Yes |
| 2 | `tone4x100-51` | Tones | 72 bit/s | −14 dB | Yes |
| 3 | `tone4x100-75` | Tones | 107 bit/s | −13 dB | Yes |
| 4 | `tone4x100-93` | Tones | 134 bit/s | −11 dB | Yes |
| 5 | `QPSK-1/2` | OFDM | 167 bit/s | −5 dB | Yes |
| 6 | `QPSK-2/3` | OFDM | 235 bit/s | −4 dB | Yes |
| 7 | `PSK8-1/2` | OFDM | 273 bit/s | −2 dB | Yes |
| 8 | `PSK8-2/3` | OFDM | 380 bit/s | 0 dB | Never |
| 9 | `QAM16-1/2` | OFDM | 380 bit/s | 0 dB | Yes |
| 10 | `QAM16-2/3` | OFDM | 516 bit/s | +2 dB | Yes |
| 11 | `QAM16-3/4` | OFDM | 592 bit/s | +4 dB | Yes |
| 12 | `QAM64-2/3` | OFDM | 805 bit/s | +7 dB | Yes |
| 13 | `QAM64-3/4` | OFDM | 911 bit/s | +9 dB | Yes |
| 14 | `QAM64-5/6` | OFDM | 1,017 bit/s | +10 dB | Yes |
| 15 | `QAM256-3/4 dense` | OFDM | 1,488 bit/s | +15 dB | Yes |
| 16 | `QAM256-7/8 dense` | OFDM | 1,746 bit/s | +18 dB | Yes |

<!-- /generated -->

## 17. Bandwidth: 2300 or 500 Hz

![Two strips over the radio's audio from 0 to 3500 Hz: the 2300 Hz signal fills most of a 2.4 kHz SSB filter, the 500 Hz signal sits in its middle](fig/bandwidth.svg)

*Figure 37. Where Aether's two signals sit in the radio's audio.*

- **2300 Hz** carries the most data: use it for Winlink and Pat, and whenever both stations can.
  It needs a receive filter 2.4 kHz or wider, centred.
- **500 Hz** is for contacts between two stations, VarAC, and crowded bands. It is slower but
  fits between other signals, and works through a narrow filter.
- **Both stations use the same bandwidth.** A 2300 Hz station answers a 500 Hz call at 500 Hz by
  itself, and goes back after 20 s of quiet. A 2300 Hz station calling a station it knows runs
  500 Hz moves there first. A call of six or more tries (**Call tries**, Setup step 4) that four
  full tries at 2300 Hz have not had answered goes on at 500 Hz, to a station not known to run
  2300 Hz (the three quick tries do not count).
  With the default six tries a call to a station that may run 500 Hz goes on at 500 Hz for its
  last two tries; a call of two tries stays at 2300 Hz, and a station running 500 Hz hears it and
  tells its operator. A probe tells you the bandwidth a station runs.
- **The Stations tab's Hz column** shows what your station remembers of each station. A probe's
  answer says the bandwidth a station really runs.
- **An external program's bandwidth wins.** With External programs on, the program's `BW` command sets the
  bandwidth for its sessions.

## 18. Probes, beacons and the Test session

**A probe** is one frame and one answer. It tells you, without a session, whether the other station
hears you and how well, both ways. Probe before a long session on an unknown path.

**A beacon** says your callsign to anyone listening, on the tone floor. Other stations list you in
their Stations tab, with how well they heard you. Use the repeat while you are at the station; under
automatic control with the US rules Aether sends none.

A beacon also says two things a listener choosing whom to call wants to know:

- **Whether calls to the callsign are answered now.** Yours says yes when Aether would answer a
  call to it; while a program such as RadioPost speaks for the station, it says what the program
  does.
- **Where the station is.** The panel's beacon carries your grid from Setup step 1, four or six
  characters as you typed it, or nothing when it is empty. A program such as RadioPost sends the
  position its operator chose: none, a grid square, or the exact position. Everyone listening
  hears it.

A program's beacon goes as the program's own callsign, waits no longer than the program said, and
goes on the dial it named. The Log says when one did not go, and why.

### The Test session

A Test turns a contact into a measurement the project can use. With the other callsign in **Call**,
press **Test session**. The other station only has to be listening.

![Six steps in a row: probe, call, message, file, ladder, disconnect, over a time bar of about five minutes](fig/test.svg)

*Figure 38. The six steps of a Test session.*

1. **Probe.** If you probed the same station on the same dial in the last minute and were answered,
   that probe counts and no new one goes.
2. **Call.** If the probe found the other station at 500 Hz and you run 2300 Hz, the whole Test
   goes at 500 Hz, and your station goes back after.
3. **Message**, sized to how well the probe says you are heard.
4. **File**, sized to about two minutes at the message's rate.
5. **Ladder**: a short measurement at each rung the link uses, starting one rung under the fastest
   the message and file were acknowledged at, until three rungs in a row fail. Each rung sends a
   few frames of test filler once; the other station says which arrived.
6. **Disconnect.**

![The Session tab during a Test session: the progress bar, the step, and the rung under test](screens/session-test.png)

*Figure 39. A Test session in progress.*

The message and file go first, so the speeds the Test reports are the speeds you would get. It
takes about five minutes and stops itself at ten. If you wait for a clear channel, the probe and the
call wait too, and the wait counts against the ten minutes. The two stations may run different
bandwidths: the Test then runs at 500 Hz. The result is saved as two files ending in `_test`: a
`.json` report and the `.wav` audio. See [Field testing](../user/field-test.md) and the
[tester's guide](../user/tester-guide.md).

## 19. The rules

![A transmission goes to the rules check (licence class, band segment, both edges of the signal, control, its width); legal, the radio is keyed; not allowed, nothing goes out and the badge says why](fig/rules.svg)

*Figure 40. Every transmission is judged against the rules before the radio is keyed.*

With *United States — FCC Part 97* chosen in Setup step 1, Aether judges every transmission before
it keys the radio: your licence class, the band segment at the dial, both edges of the signal, the
control (local, remote or automatic) and the signal's width by the FCC's 26 dB measure. A
transmission the rules refuse never goes out, and the header's badge says why.

- **Control.** At your own station you are at the controls (local control). A station left
  answering with nobody at the radio, such as a gateway, is under **automatic control**: Aether
  then transmits only in the segments where automatic control of data is allowed.
- **Identification.** Aether sends each station's identifier at the end of each session, in Morse
  or in the data signal (Setup step 4), and nothing during it. The rules ask for your callsign at
  least every ten minutes, so keep each session under ten minutes.
- **No encryption.** Aether never encrypts. Anyone who hears it can read what it carries.
- **You remain the control operator.** Aether's check helps; it does not replace you.

The rules come from a rules file, one for each country's regulator, written from the
regulator's own published text with the rule each line rests on. A file is a draft until a local
ham or the national society checks it line by line; a checked file names who checked it and
when. Aether uses a draft in full, as it uses a checked file, and Setup says it is a draft. Where
Aether has no file for your country, choose safe mode: you check every transmission, as with
*None*, and Aether refuses any transmission your station would begin by itself under automatic
control, because it cannot tell whether your licence allows unattended operation, or where.

Aether has two files. *United States — FCC Part 97* is written from the e-CFR. *United Kingdom —
Ofcom amateur licence* is written from Ofcom's licence conditions booklet (OFW611, published
21 February 2024): the bands and classes of its Schedule 1, the 5 MHz ranges, and the conditions
for unattended operation of Condition 6. The United States file is checked: KK4ODA read it
against Part 97 on 25 December 2026. The United Kingdom file is a draft until a UK ham checks it. The licence's limits on power (a data
station's 5 W ERP, for one) are conditions Aether cannot measure: the box *What this station may
do* lists them in the tooltip of its *Automatic control* line.

[FCC regulatory controls](../user/fcc-regulatory-controls.md) has every rule Aether checks, with the
rule text it rests on, and [the frequency plan](../user/frequency-plan.md) suggests where to operate.

---

# Part 4. Aether with other programs

## 20. The programs and their ports

Programs reach Aether through ports on the same computer. Each kind has its own.

![Aether's window and RadioPost on the control port 8515; Winlink Express, Pat, VarAC and RMS Trimode on the external programs port 8300 and 8301; packet programs on the KISS port 8100; all into the modem, then the radio](fig/programs.svg)

*Figure 41. The programs that use Aether and the ports they connect to.*

| Port | What it is | Who uses it |
|---|---|---|
| 8515 | Aether's control port | Aether's own window, RadioPost, RadioPost Gateway |
| 8300 and 8301 | The external programs port, VARA-compatible (Setup step 5, *External programs*) | Winlink Express, Pat, VarAC, RMS Trimode |
| 8600 | Aether's RPMI port, RadioPost's own language, on this computer only. Each added radio's is its control port plus 85 (8610, 8620, …) | RadioPost and RadioPost Gateway, which find it by themselves |
| 8100 | The KISS port, off until you turn it on (Setup step 5, *KISS programs*) | APRS and packet programs, VarAC's broadcasts and relay notifications |
| 8000 | The AGW port, FM radios only, off until you turn it on (Setup step 5, *AGW programs*); an added radio's is 8010, 8020, … | RMS Packet, Winlink Express's *Packet Winlink*, Pat, packet and APRS programs set up for AGWPE or Dire Wolf |
| 8525, 8535, … | The control port of each radio added with **+ Add a radio**; its external programs and KISS ports are 8310 and 8110 for the first, and up by ten for each after ([Radios](#radios)) | RadioPost or RadioPost Gateway on that radio, such as an FM radio beside the HF one |

RadioPost still asks for the control port's address (`ws://127.0.0.1:8515/v1`, or the added
radio's). When the Aether there has an RPMI port, RadioPost talks to it there directly; an older
Aether, or one on another computer, it reaches through the control port as before. Aether's log
says `rpmi: listening on 127.0.0.1:8600` at the start, and a line each time a RadioPost program
connects or leaves. If another program already holds 8600, the log says so and RadioPost uses the
control port.

RadioPost Gateway also asks Aether's rules about each channel to scan when its operator registers,
on either port: whether an unattended station may answer there at the channel's bandwidth, and
where on that band it may. Aether answers from the same rules that judge every transmission
([The rules](#19-the-rules)), and transmits nothing to answer. Aether 0.3.0-beta.50 and
later answer it on the RPMI port.

Leave the numbers as they are unless another program needs one. Never give the external programs port
8515 or 8514: Aether then refuses to start.

Aether's window uses port 8515 unless its settings name another. ARDOP (ardopcf and ardop2)
uses 8515 by default, and so may a program you run beside Aether, such as a BPQ node. If another
program holds the port when Aether starts, Aether says *Port 8515 on this computer is in use by
another program* and offers a free port in its place, such as 8595, with the button **Use port
8595**. Aether writes it into its settings (`[control] bind` in `station.toml`), starts the
modem there and keeps it from then on; the window's **Port** box shows the new number. Its RPMI
port moves with it, 85 above (8680). Programs that reach Aether by its port need the new number:
in RadioPost and RadioPost Gateway, set **Modem** to `ws://127.0.0.1:8595/v1` (Getting started
looks only on 8515 to 8585). **Not now** starts no modem. You can also choose the port yourself:
with Aether closed, set `bind = "127.0.0.1:<port>"` under `[control]` in `station.toml`, which
**Help > Open the configuration folder** shows. Keep clear of 8525 to 8585, which radios added
with **+ Add a radio** take. Or move the other program (`ardopcf 8615`, with the same number in
BPQ's ARDOP port). On Linux, `ss -ltnp` names the program on each port.

## 21. Winlink Express, Pat and VarAC

Turn on **External programs** in Setup step 5, then point the program's VARA HF settings at
`127.0.0.1` and port 8300. There are two ways to run the radio:

- **Aether keys the radio** (CAT, rigctld, FLRig, serial, CM108 or VOX). This is the usual way for
  Winlink Express and Pat.
- **The program keys and tunes the radio** (Setup step 2, *Radio control*: *External program*). This
  is VarAC's way, with its RIG tab's PTT and frequency control on CAT, as with VARA. Keep it in a profile of its own.

While an external program is connected it sets the callsign, and its `BW` command may move the
bandwidth; your own come back when the program leaves. Setup always shows your own.

- The program's `MYCALL` names the callsigns it answers for. While it is attached, Aether answers no
  other callsign of its own.
- A program's `CWID ON` turns the identifier on for its sessions, sent the way Setup step 4 says.
- VarAC turns its PTT off after 25 seconds keyed, whatever the modem still sends. When VarAC keys
  the radio, Aether holds every transmission of its sessions under 24 seconds: four tone frames
  at most, not five. A session on the slow rungs takes about 4 to 8 % longer for it. With Aether
  keying the radio, or with Winlink Express keying it, nothing changes.
- VarAC's **TUNE** button plays Aether's **Tuner tone**: ten seconds at most, and VarAC can stop it
  sooner. It plays at Aether's transmit level: the level VarAC sends with it, and VarAC's drive
  level, change nothing here. Set the drive with **Set drive**.
- VarAC's **Call CQ** and beacons go out as Aether's beacon. With VarAC keying the radio, none of
  Aether's rules settings acts, and they go. With Aether keying it under the US rules, a station
  under *Automatic* control sends no beacon: set **Control** back to *Local* (or *Remote*) in Setup
  step 1, in the profile you run VarAC under. A CQ Aether turns down is answered `WRONG`, and the
  Log says why (a *host* line, also in the tooltip of the program's name in the header).

### On an FM radio

On a radio whose **Air** is FM, the same port speaks VARA FM's commands. Point the program's *Vara
FM* settings at `127.0.0.1` and that radio's external programs port ([The programs and their
ports](#20-the-programs-and-their-ports)), and set its channel width to **Narrow**: Aether FM runs
in the voice band, and the program's choice is not sent to the modem. `CONNECTED` says `NARROW`, a
`BW` command is refused, and `VERSION` answers *Aether FM*.
- The first transmission after a program attaches is checked on its own: if the receive audio does
  not change while the radio is keyed, the Log says the radio may not be transmitting. A program set
  to key a port nothing is wired to is found at once. A radio that sends its own signal back on its
  audio while it transmits (the Lab599 TX-500 does) is recognised by that signal, and no warning
  comes. Nor does a radio that sends the sound card silence whenever it is keyed: the stretches
  when another program keys it no longer count as what it hears while receiving (K5DAT's FTDX10
  through PipeWire).
- Winlink Express gives up on a peer-to-peer message five minutes after it sends it, whatever the
  modem says: it asks to disconnect while the message is still going, and its window says
  *Disconnecting*. When the message can arrive within 40 minutes at the session's speed, Aether
  answers and carries on, and a banner says so, with **Disconnect** and **Abort**. When it could
  not, Aether ends the session at once and Winlink Express hears it. Press **Disconnect** in
  Winlink Express a second time within a minute, or **Abort**, to end the session yourself.
- On a weak path (the SNR under about +3 dB) choose 500 Hz in Winlink Express's session window:
  there 500 Hz carries more than 2300. A large file still takes hours on such a path.
- When a program answers what it was just sent (Winlink Express's `FF` and `FQ`), Aether waits up
  to a third of a second for the answer, so it goes in the next transmission instead of one
  exchange later.
- The program sees only its own sessions. A session you start from the window is not reported to
  it, though its BUSY reads ON while it runs.
- A call through a digipeater (a path with *Via* in Winlink Express or Pat) goes through one
  digipeater on an FM radio ([A digipeater](#a-digipeater)), and `CONNECTED` names it. Two
  digipeaters, or any on HF, are refused: call the station directly, or through one.
- One program at a time uses the external programs port. A program that connects again replaces the old
  connection, and the Log says so (*host:* lines).
- Winlink Express closes the modem it started: turn off its automatic launch and start Aether
  yourself.

### VarAC in one step

On a computer where VarAC is installed, Aether sets VarAC up for you. Your own VarAC settings
stay as they are, and VARA HF stays one click away.

![Setup with the offer under the header, VarAC is on this computer, with Set up and ×; step 5 ends with the VarAC row (its folder, the profile to copy and Set up) and the VarAC profile row, not set up](screens/varac.png)

*Figure 42. The offer to set VarAC up, and Setup step 5's VarAC rows.*

1. Install Aether and do Setup steps 1 to 3 as usual: callsign, sound card, receive level.
2. A banner says VarAC is on this computer. Press **Set up** (or use Setup step 5, **VarAC**).
   Aether does two things:
   - It writes **VarAC_Aether.ini** in VarAC's folder. This is a copy of your VarAC profile
     (`VarAC.ini`, or the one you pick in step 5), so your rig, callsign and other VarAC settings
     carry over. Only the modem settings change: VarAC starts Aether instead of VARA, on Aether's
     ports, with the KISS port on and no VARA monitor.
   - It saves the Aether profile **VarAC default**: your settings with **External programs** and
     **KISS programs** on. If your VarAC profile keys the radio itself (CAT, OmniRig, FLRig,
     Hamlib or DTR/RTS), the profile also sets **Radio control** to **External program** and the rules
     to *None*, as Setup does for an external program. If VarAC uses VOX, Aether keeps its own radio
     control. **Control** is *Local* in it if yours was *Automatic*, as for a gateway: VarAC has an
     operator at the radio.
3. Press **Switch to VarAC default**, or pick it on the Profile bar.
4. In VarAC, choose **Switch profile**, then **VarAC_Aether**. VarAC restarts and starts Aether.
   To go back to VARA, switch VarAC back to **VarAC** and Aether back to your usual profile.

Close VARA HF before switching: while it runs it holds ports 8300 and 8100 and the sound card,
and VarAC would still reach VARA.

**After an update.** If a new version of Aether moves, changes a port, or changes what VarAC
needs, the banner says **VarAC_Aether.ini needs updating** (or that *VarAC default* has new
settings). **Update** changes only those settings. A copy of the old file is kept as
`VarAC_Aether.ini.bak`, and anything you changed in VarAC yourself is kept. Your sound card and
levels in *VarAC default* are kept too.

- VarAC writes a small `VARA.ini` beside Aether's program when it starts it. That file is
  VarAC's, and Aether ignores it.
- If VarAC is not in `C:\VarAC`, type its folder in step 5. A folder under Program Files needs an
  administrator to write in, and Aether says so.
- The **×** at the end of the offer stops it. A later version's change is offered again.

### VarAC's Frequency Scanner

VarAC's Frequency Scanner moves the radio between the frequencies of its plan without telling
Aether. A call can start on one frequency and be answered after VarAC has moved to the next, so
Aether transmits where nobody called. If you use the scanner, tick **Scans channels** in Setup
step 5. Aether then tells VarAC a call may be coming as soon as one starts to arrive, and VarAC
stays on that frequency until the call is answered or turns out not to be for you. Each time,
VarAC adds a row to its chat pane and writes *INCOMING CONNECTION REQUEST* in its traffic log, then
*NO LUCK* when it was not a call for you.

In the scenario harness, with the box ticked, 84 of 90 calls to a scanning VarAC were answered, all
on the caller's frequency. With it clear, 79 of 90 were, and one answer went out on the other band.
Other Aether stations busy on one of the scanner's frequencies cost the box calls: each of their
frames holds VarAC there for a few seconds, about 57 times in 13 minutes, and 11 of 30 calls on the
other frequency were answered (17 of 30 with the box clear, and one answer on the wrong band). Signals
of other modes do not hold the scanner.

### Finding Winlink's programs

On Windows, Aether finds Winlink Express, RMS Trimode and RMS Packet. Tick a program's row and it
is set up for Aether in one step: Aether changes the program's own settings so it reaches Aether,
makes an Aether profile from the program's radio and TNC settings, and switches to it. A window
says what will change before anything does. Untick the row to go back to VARA.

![Setup step 5's Winlink programs: Find, Add folder, and a table of four installs. Winlink Express in C:\RMS Express, set up for N1CALL and N2CALL, is ticked: set up for Aether, keyed by Winlink Express. A test copy of Winlink Express in D:\Radio\WLE test pointing at port 8310, and the RMS Trimode gateway N1CALL-1 are not ticked, each with a Keying list naming the program. RMS Packet's VARA FM channel and packet port for N1CALL-10 cannot be ticked](screens/hostapps.png)

*Figure 43. Winlink's programs found. Winlink Express in C:\RMS Express is set up for Aether.*

![The window for the test copy of Winlink Express in D:\Radio\WLE test: an amber warning that Winlink Express's settings in that folder will change and the file is kept as RMS Express.ini.aether.bak; In Winlink Express, Auto Launch Vara True to False; the Aether profile Winlink Express WLE test with its callsign N1CALL, External programs on, bandwidth 2300 Hz, external programs port 8310, keyed by Winlink Express, sideband USB, and two notes; Switch to it now and set the dial to 7.082 MHz, ticked; the buttons Set up, Make a copy first and Cancel; and a line saying a copy goes to D:\Radio\WLE test Aether](screens/hostapps-setup.png)

*Figure 44. What setting up the test copy will change.*

1. Setup step 5, **Winlink programs**. The list fills by itself when the window opens: one row per
   install, with the program, its callsigns (the one in use first), the version, whether it is
   running, the TNC port it points at (**Aether** when it is this station's) and the folder.
   Winlink Express keeps several callsigns in one install. They share its radio and TNC settings,
   so they share one row. RMS Packet has a row for each channel. An install with nothing to set up
   (Winlink Express with no callsign yet) has a greyed row; its tooltip says why. **Find** looks
   again. If a copy is missing, type its folder in **Add folder** and press **Add**: it is looked
   in every time after.
2. Choose who keys the radio in **Keying**, before you tick:
   - **The program's name** (the default when it keys the radio itself): the program keeps its
     radio setup, keys on Aether's `PTT ON` and tunes the radio, as it did with VARA. Nothing in
     its radio setup changes.
   - **Aether**: Aether keys the radio the way the program did. The program's PTT is turned off
     (Winlink Express's PTT port *External*), and when Aether keys on the radio's control port,
     its radio is set to *Manual* too, because only one program can hold a port. The program then
     no longer tunes the radio, and a Trimode gateway no longer scans.
   - **as it is**: the program keys by VOX or controls no radio, and Aether's keying is left alone.
3. Tick the row. A window shows what will happen ([Figure 44](#finding-winlinks-programs)):
   - **In** *the program*: each of its settings Aether will change, as it is and as it will be.
     *Nothing to change* means it reaches Aether as it is.
   - **Aether profile** *name*: what the profile holds. It is named for the program and the
     install's folder: *Winlink Express* for `C:\RMS Express`, *Winlink Express TS480* for
     `C:\RMS Express_TS480`. So each copy of Winlink Express gets its own profile, even when they
     all run under one callsign. The profile starts with the callsign in use. Once the program is
     attached, Aether answers to the callsign the program names. Its sound card and levels are
     this station's, or the profile's own when it was made before.
   - **Still to do in** *the program*, in amber, only when there is something Aether cannot change
     for you. Do it in the program yourself.
   - **Switch to it now**: ticked, the station switches to the profile. When the program keys the
     radio, Aether cannot read the dial, so it says **and set the dial to** *the program's channel
     less 1.5 kHz*: the rules check uses that dial. The dial is set only by this switch. If you
     switch to the profile later from the Profile bar, or move the program to another channel, set
     **Dial is at** on the Session tab. A gateway that scans several channels has its rules set to
     *None*: Aether cannot tell which channel it is on.
4. Press **Set up**. Close the program first: it writes its settings back when it closes, so a
   change made while it runs would be lost. If it is still running, the window says so and stays
   open: close it and press **Set up** again. The settings file as it was is kept beside it
   (`RMS Express.ini.aether.bak`). Only the settings shown change. Nothing that publishes a
   gateway's channels to Winlink is ever changed.
5. **Make a copy first** (Winlink Express only) copies the whole folder, mail included, to a new
   folder beside it (*C:\RMS Express Aether*), and sets up the copy instead. The copy you started
   from stays as it is for VARA. Start Winlink Express from the new folder to use Aether. From
   then on each copy has its own mail: a message downloaded in one is not in the other.

**Going back to VARA.** Untick the row and press **Go back to VARA**. Aether puts back each
setting it changed, as it was before, unless you changed it since: those are listed and left as
you have them. The file as it was is kept as `RMS Express.ini.aether-undo.bak`. The Aether
profile stays. To change who keys the radio, go back to VARA and set the row up again.

If the program points at another port on this computer, the profile makes Aether listen there, so
the program needs no change. A gateway's profile (RMS Trimode) also sets **Control** to
*Automatic*, so only the program answers calls, and **Wait for clear** on. A setup above 30 MHz, or
one whose only TNC is VARA FM or AGW, waits for Aether FM: its box cannot be ticked.

[VarAC, Winlink Express and Pat with Aether](../user/host-programs.md) has each program's settings,
screen by screen.

## 22. A Winlink gateway

![Two rows. Winlink: your station with Winlink Express and Aether, by radio to a gateway with RMS Trimode and Aether, then the Internet to Winlink's servers. RadioPost: your station with RadioPost and Aether, by radio to RadioPost Gateway and Aether, then the Internet to your post office](fig/mail.svg)

*Figure 45. Mail by radio, through a gateway: Winlink above, RadioPost below.*

An Aether gateway runs RMS Trimode beside Aether; a station in the field runs Winlink Express with
Aether. Set the gateway's Aether to *Automatic* control (Setup step 1) when nobody is at its radio.
Under automatic control Aether answers calls only for a program that holds the callsign called and
is listening, and transmits only where automatic control of data is allowed: the dial list's
*gateway, automatic control* dials.

RMS Trimode scans: every few seconds it stops listening for half a second, as it does with VARA.
Aether tells it of a call only while it listens. A call answered in that half second is told once
Trimode has been listening again for a moment: Trimode ignores a call it is told of the instant it
starts listening. If Trimode stops listening just as it is told of a call, Aether takes the news
back and tells it again a second or two later, once it listens.

A Trimode that scans several channels moves the radio in that half second, and a call takes longer
than Trimode stays on a channel. Tick **Scans channels** in Setup step 5 for such a Trimode. Aether
then tells Trimode a call may be coming as soon as one starts to arrive, and Trimode stays on that
channel until the call is answered or turns out not to be for the gateway. Aether does not answer a
call it heard partly while Trimode was not listening, nor one it hears just as Trimode is about to
move on: the radio may move, and the answer would go out on the other band. The caller's next try
comes. Leave the box clear for a Trimode on one channel: the radio stays put, and a call heard
across one of its half seconds is answered.

RMS Trimode starts its modem itself, and closes what it started to restart it. When Trimode starts
Aether, Aether runs a small helper with no window for Trimode to watch, so a restart no longer closes
Aether's window.

[Winlink through an Aether gateway](../user/winlink-gateway.md) sets up both ends step by step, and
[the gateway kit](../user/gateway-kit.md) runs the modem as a service with no window.

### Finding an Aether gateway

Winlink's channel list files every gateway under a **service code**. `PUBLIC` is the list every
Winlink program shows. Aether gateways are under **`AETHER`** instead, and never under `PUBLIC`:
Winlink lists them as VARA HF, and a VARA station could not connect to one.

- **Winlink Express**: in *Settings › Winlink Express Setup*, set **Service Codes** to `AETHER`.
  Then, in a *Vara HF Winlink* session, choose *Channel Selection › Update Table Via Internet*.
  `PUBLIC AETHER` lists the VARA gateways as well, which Aether cannot reach.
- **Pat**: add `"service_codes": ["AETHER"]` to its configuration, then run `pat rmslist`.
- **Running a gateway**: set RMS Trimode's service code (*Site Setup*) to `AETHER` alone.

### RMS Packet

RMS Packet is Winlink's gateway for VHF and UHF. Its *Vara FM* setting connects to Aether's external
programs port, and its *KISS ACKMODE* packet channel to the KISS port; both carry a Winlink session
on the bench. On an FM radio Aether speaks VARA FM's commands ([On an FM radio](#on-an-fm-radio)).
Keep its *Vara FM* channel off the air all the same: it reports the channel to Winlink as VARA FM,
and VARA FM users who call it would get no answer they can read.
[RMS Packet with Aether](../user/rms-packet.md) has the setup, what was tried and what waits.

## 23. RadioPost

RadioPost sends and receives ordinary email by radio, through Aether. RadioPost is the mail program;
Aether is the modem. Each is set up in its own window, and each has its own manual:

| To do this | Use | Where |
|---|---|---|
| Your account, your mail, whom to call | RadioPost | [RadioPost's manual](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#35-radiopost-and-aether-hf) |
| Sound card, keying, drive level | Aether | [Step 2](#step-2-radio-interface) and [Keying and drive level](#keying-and-drive-level) |
| Your licence class, control and the band rules | Aether | [Step 1](#step-1-callsign-and-rules) |
| Bandwidth (500 or 2300 Hz on HF; none to set on FM) | Aether | [Step 4](#step-4-modem-settings) |
| The frequency | Aether | [Radio dial](#radio-dial) |
| Recording a session's audio | Aether | [Recording the radio's audio](#recording-the-radios-audio) |
| Sending your logs to the project | Aether | [Sending files](#sending-files) |

> **Note.** RadioPost needs Aether to key the radio **itself**. In Setup step 2 choose CAT, serial,
> rigctld, FLRig, CM108 or VOX, not *External program*. Keyed by an external program, Aether transmits only for that
> program, and RadioPost's calls never reach the air.

- **RadioPost is not an external program.** Leave **External programs** unchecked for it in Setup
  step 5: it connects to the control port, 8515, not to the external programs port. Leave both
  numbers as they are.
- **Callsigns.** RadioPost calls and answers as the callsign it was enrolled with. Do not copy it into
  Aether. While a RadioPost program holds a callsign, Setup step 1 shows it greyed, such as
  *N1CALL-10 · RadioPost Gateway*, and your own comes back when it stops.
- **The header** shows *✓ RadioPost* between calls, and *✓ RadioPost N1CALL* while it listens.
  RadioPost Gateway shows there too, as *✓ Gateway N1CALL-10* while it answers.
- **A gateway** runs RadioPost Gateway beside Aether, set to *Automatic* control. It can share the
  radio with RMS Trimode ([Several programs on one station](#25-several-programs-on-one-station)).
- **RadioPost's logs** travel in the zips Aether sends ([Sending files](#sending-files)).
- **A second radio.** RadioPost reaches a radio added with **+ Add a radio** on that radio's own
  control port: `ws://127.0.0.1:8525/v1` for the first one added ([Radios](#radios)). A
  RadioPost Gateway with an HF and an FM radio keeps the HF one in its **Modem** and puts the FM
  one in **More modems**, with an Aether FM channel of 12.5 kHz. RadioPost's own **Getting
  started** finds Aether on 8515 and on the radios' ports by itself.

**RadioPost on another computer.** Aether runs on the computer wired to the radio. RadioPost can
run on another computer on your own network, such as one in the house while the radio, its
interface and a Raspberry Pi are in a barn. Aether then asks RadioPost for a token, a password
you choose, at every connection.

1. Close Aether on the radio's computer (`sudo systemctl stop aetherd` for the modem running on
   its own). Open its `station.toml` ([where Aether keeps its files](#4-installing-aether);
   `/etc/aetherd/station.toml` for the modem running on its own) and set:

   ```toml
   [control]
   bind = "0.0.0.0:8515"
   token = "a long random string"
   ```

   Aether does not start with an address other than `127.0.0.1` and no token.
2. Start Aether again. Its own window, and any program on the same computer, need no token.
3. In RadioPost on the other computer, type the radio computer's name or address in **Modem**,
   such as `ws://barn-pi:8515/v1`. A **Token** box opens under it: type the same token there.
   RadioPost 0.1.0-beta.51 and later have the box. RadioPost Gateway has it in its Setup.

- The token crosses your network in plain text. It keeps other people on that network from
  keying your radio. It is no protection across the Internet: do not open port 8515 on your
  router.
- A browser cannot send the token, so Aether's own window opens from another computer only
  through SSH: run `ssh -N -L 8516:127.0.0.1:8515 barn-pi` and open `http://127.0.0.1:8516/`.
  Port 8516 keeps clear of an Aether on the house computer itself.

### On a Raspberry Pi, worked from a phone

An **Aether box** is a Raspberry Pi beside the radio that runs Aether and the RadioPost client,
worked from a phone's web browser (Safari on an iPhone too). One install command on Raspberry Pi
OS Lite (64-bit) sets it up and, run again, updates it. Open `http://aether-box.local/` on the
phone and sign in with the passcode chosen at install: the box's page links **Aether** (this
window) and **Mail (RadioPost)**. With no known Wi-Fi network in range the box makes its own,
`Aether-<callsign>`, at `http://10.42.0.1/`.

A session in progress always finishes without the phone. When no phone has been heard from for
10 minutes, the box stops answering calls and beaconing, and the box's page reads **Paused**; a
phone back on puts it all back. If Aether stops, even in a crash, the box takes the radio out of
transmit. [The Aether box](../user/box.md) has the steps and the details. Not yet tried: power
use, a Pi Zero 2 W's load while receiving, and keying on the air from a box.

RadioPost's manual covers the rest:
[what you need](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#3-what-you-need),
[calling a gateway](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#8-calling-a-gateway),
[station to station](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#10-station-to-station),
and [setting up a gateway](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#18-setting-up-the-gateway).
RadioPost keeps mail moving when the Internet is down at your station, at a gateway or at a post
office: its manual shows
[ten such cases, with pictures](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md#14-when-the-internet-is-down),
and says which have run on the air and which only in automated tests.

## 24. KISS programs

For APRS and packet programs, and for VarAC's broadcasts and relay notifications, turn on **KISS
programs** in Setup step 5. A relay notification needs it at both stations: the one holding the
VMail sends it on this port, and the one it is for hears it here.
The default address, `127.0.0.1` port 8100, is VARA HF's own, so a program set up for VARA needs no
change.

- Each KISS frame goes on the air on its own, outside any session, with no acknowledgement.
- KISS frames go at the second rung by default, which stations of either bandwidth hear.
- A new rung or *Wait for a clear channel* takes effect at once, and the programs connected stay
  connected. A new address closes the port and opens it there: restart a program that does not
  connect again by itself (RMS Packet).
- Keep the address at `127.0.0.1` unless the program runs on another computer of yours on a network
  you trust: anyone who can reach the port can make your station transmit.
- On Aether FM's air (beta), a frame from a KISS program goes as 1200 Bd
  packet, and **Packet format** appears under the rung. **FX.25** (the default) wraps each frame in
  error-correcting blocks that a TNC without FX.25 still reads as plain AX.25. **HDLC** is plain
  AX.25. **IL2P** is heard only by a TNC that knows IL2P. A change takes effect with the next frame.
  On HF the row is hidden.
- On Aether FM's air the KISS port works as a packet TNC. Frames a program writes together go in
  one transmission, one after another, up to 25 seconds, as a hardware TNC sends a window. The
  program's TXDELAY sets how long the radio is keyed before the first frame. A program on the
  external programs port that has not said *CHAT ON* does not hold the KISS port's frames back
  there, so RMS Packet's *Vara FM* and packet channels both work at once. An Aether FM session
  still holds them until it ends.
- On Aether FM's air, a frame that waits for a clear channel also waits 4 seconds past anything it
  heard of another station's Aether FM session. Such a session goes quiet while one station waits
  for the other's answer, and a frame sent into that quiet landed on the answer.
- On Aether FM's air, *Wait for a clear channel* reads the receive audio. A radio whose squelch is
  open gives its noise all the time, and Aether tells that noise from a station by its hiss above
  10 kHz: noise is never read as busy. Before this build, the noise coming back after another
  station's transmission read as busy for 7 to 20 seconds and held the program's answers. A radio
  whose audio is cut above the voice band cannot be read this way: keep its squelch closed.

[KISS programs](../user/kiss.md) has the details for each program.

### AGW programs

On an FM radio, Setup step 5 also has **AGW programs**. It opens the port AGWPE and Dire Wolf
serve, `127.0.0.1` port 8000, so a packet program set up for either needs no change. An added
radio's AGW port is 8010 for the first, 8020 for the second, and so on: type it into the program.

On this port the program asks for a connection to another station, and Aether runs the AX.25
connection for it: the call, the acknowledgements, the frames sent again, and the end. The
program only sends and receives its text. This suits a packet gateway or a Winlink client
better than the KISS port, because Aether sizes the connection's timers for the radio.

- A program registers its callsign, and Aether answers calls to it for that program. A callsign
  one program registered is refused to another until the first lets it go or closes.
- One callsign may have several connections at once, one for each station that calls it.
- A connection's frames go in one transmission, up to four at a time, 128 bytes each.
- *Monitor* in a program shows every frame heard; a program can also send and hear single
  frames outside a connection, as APRS programs do.
- An Aether FM session holds the port's frames until it ends, as it holds the KISS port's.
- Keep the address at `127.0.0.1` unless the program runs on another computer of yours, on a
  network you trust: anyone who can reach the port can make your station transmit.

The port runs at 1200 Bd, in the format **Packet format** sets. 9600 Bd is not built yet.

## 25. Several programs on one station

**A program speaks for the station.** This holds for an external program (Trimode, Winlink Express,
VarAC) and a RadioPost program alike.

- While a program holds a callsign, only the programs' callsigns are answered. Your own callsign
  (Setup step 1) rests meanwhile, and comes back when the last program leaves.
- If they differ (Setup says `N1CALL`, the gateway `N1CALL-10`), a call to `N1CALL` is not answered
  while the gateway runs, even under local control. If they are the same, nothing changes.
- When a program has left, a station calling its callsign brings up the mismatch banner, which names
  the program to start again.

**Two programs on one radio.** An external program and a RadioPost program (RMS Trimode and RadioPost
Gateway, for example) can share one radio. Give them different callsigns, such as `N1CALL-1` for
Trimode and `N1CALL-10` for RadioPost.

- A call is answered only while the program holding its callsign listens, and the session is that
  program's alone. The other program sees the channel busy until it ends.
- The station runs one session at a time.
- Two programs cannot hold the same callsign: the first to claim it keeps it, and the Log says which
  program was refused it (*claims:* lines).
- RadioPost needs Aether to key the radio itself, so the station runs with Aether keying, not *External program*.

**A program that leaves takes its session with it.** When the program that owns a session or a call
disconnects from Aether (it closed, crashed or lost its connection), Aether ends that session as
**Disconnect** does, and a call it placed stops. The Log says so (*claims:* lines), and says how when
the connection broke.

**A station that is calling takes no other call.** While Aether calls one station, a call from any
other station is not answered, whatever callsign it is for: the Log says *not answered: this station
is calling …*. Before this, a call to a gateway's callsign heard while the RadioPost client was
calling out took the station, dropped the client's call and brought up a session no program owned.

**A session no program owns can still be ended.** If a called session has no owner (a program
that held the callsign has left), any program, and the panel, can disconnect or abort it.

**Under automatic control only a program answers calls.** With nobody at the station, Aether answers
a call only for a program that holds the callsign called and is listening. While no program holds
your callsign, calls to it go unanswered, and the header's chip says so. Probes are still answered:
an answer to a probe opens no session.

---

# Part 5. Aether FM

## 26. Aether FM in beta

> **Note.** Aether FM is in beta from 0.3.0-beta.1. It has been on the air with four radios only:
> a Kenwood TM-D710, a Yaesu FTM-6000, and an Icom IC-9700 and IC-7100. Other radios, handhelds, and
> interfaces keyed by VOX have not been tried. Tell the project how yours does
> ([Reporting a problem](#29-reporting-a-problem)).

Aether FM brings the same modem to VHF and UHF FM radios, inside the same application. Its first job
is to carry RadioPost's email over FM, simplex and through repeaters.

To run it, set step 2's **Air** to **FM**, or add the FM radio beside an HF one with **+ Add a
radio** ([Radios](#radios)). Both stations of a contact need Aether 0.3.0-beta.1 or later: earlier
test builds of the FM air do not connect to it.

On the air, 2026-12-15, 145.530 MHz simplex over about 11 km, an IC-9700 at 5 W to an FTM-6000:
a 50 kB file that does not compress crossed in two RadioPost sessions at 3.68 and 3.77 kbit/s,
the two stations setting their own levels. This is one path on one evening, not a promise.

![Aether FM as planned: simplex between two FM radios through the voice path or a 9600 data port; the far station measuring your level and telling you; through a repeater, off by default; and packet radio](fig/fm.svg)

*Figure 46. Aether FM as planned.*

What has been decided:

- **One application.** Aether HF and Aether FM install together. Each radio gets its own modem.
- **Two ways in.** Through the radio's microphone and speaker audio (the voice path), or through
  a 9600 data port where the radio has one. The voice path comes first on the air.
- **The far station sets your level.** On FM you cannot see your own deviation. The other station
  measures how your signal arrives and tells your station, both at the call and during the session.
  A wrong level costs speed, not the contact.
- **The same link as HF.** Granted slots, so the two stations never key at once, and the same way of
  choosing a speed.
- **The callsign in the digital signal.** FM stations identify inside the data, with no Morse.
- **Repeaters off by default.** A repeater profile will be there for the stations that need it,
  with the repeater owner's leave. It is not built yet: the beta is for simplex.
- **Packet radio too.** 1200 baud AFSK, 9600 baud G3RUH, FX.25, IL2P and AX.25 connected mode, for
  APRS, BBSs, nodes and Winlink's packet gateways. On the air so far: 1200 baud HDLC and FX.25
  from a KISS program to an RMS Packet gateway.
- **The same programs.** RadioPost on the control port, programs written for VARA FM on the external
  port, and KISS.

### A digipeater

An FM station can relay other stations' sessions, as VARA FM's digipeater does: two stations that
cannot hear each other both hear a station on a hill, and talk through it. Tick **Digipeater** in
Setup step 5 and give the callsign to call through (an SSID of its own, such as `WD5EMA-4`, is
the custom). Then a program calls `CONNECT W4ODA KK4XYZ VIA WD5EMA-4`, or Winlink Express and Pat
call with *Via*, and the session runs through it.

The two stations hold one session between them, end to end. The digipeater sends each of their
transmissions again, unchanged, in a time the two stations leave for it after each one. It sends
only the frames it read, and it never transmits outside that time, so nothing it sends falls on
either station. A frame it did not read is sent again by the station that sent it, as on a direct
path. When the session says *delivered*, the far station has the data, not only the digipeater.

What it costs: each exchange takes about twice as long, since everything crosses the air twice.
A 20 kB transfer ran at 0.50 to 0.55 of its direct speed, and a chat line took about 4 s where it
took 2 s direct. These figures come from automated tests on a simulated FM channel; the
digipeater has not yet been run on the air or with Winlink Express on a real PC. The
digipeater relays one session at a time, and a call goes through one digipeater, not two. The
two stations set their levels as usual only on a direct path; through a digipeater each runs
at the level its slider gives. Both stations and the digipeater need Aether 0.3.0-beta.6 or
later.

More figures go in this manual as they are measured. The plan, step by step, is Phase 10 of the project's [roadmap](../ROADMAP.md).

---

# Part 6. Help

## 27. What the readings mean

| Reading | Where | What it is |
|---|---|---|
| **SNR** | Header, Link | What this receiver measured on the last frame it found, in a 3 kHz bandwidth. Negative numbers are normal on HF: the tone rungs work well under 0 dB. On a tone frame it is a lower bound. On a fast flutter (a polar path, a signal that warbles) it reads a few decibels under the path however strong it is |
| **They hear you at** | Diagnostics, SNR chart | What the other station measured on your last transmission. Compare it with your SNR: a big difference is a lopsided path |
| **Rung** | Header, Link | The step the data is moving at, with its name and rate on the air. The other station's while you receive, yours while you send, both when data goes both ways |
| **Throughput** | Link, Speed chart | Data both ways over the last 30 seconds, with the session total. One way it stays under the rung's rate: answers, turnarounds and repeated frames take their share |
| **Tuning** | Channel | The last frame's offset from your dial. Positive means the other station is above your dial. A few hertz is nothing; a hundred is a dial to check. In a session the receiver follows a station that drifts |
| **Signal above noise** | Channel | The level in Aether's channel over the learned noise floor. Noise alone reads a few decibels either side of 0 dB. Frames the modem finds never count as noise |
| **Receive level** | Channel, Setup step 3 | The sound card's whole input over the last 3 seconds: the radio's whole passband. Aim for *Good* |
| **Queued** | Channel | Bytes still waiting to be sent or acknowledged, counted as you or your program gave them |
| **Clipping** | Receive level, banner | The share of the audio over the last ten seconds at full scale, or flat at a lower peak. Over 0.1 % the audio clips |
| **Mode confidence** | Diagnostics | How clearly the last frame's rung was read. Below 1.3 is a guess |
| **Busy lamp** | Header | The channel carries a signal: a level over the threshold, a narrow signal's shape, or a frame that decoded |

## 28. Troubleshooting

### Transmitting

**Nothing transmits, and the rules badge says *TX disabled*.** Click the badge. The usual causes:
step 1 is not filled in; the dial is outside your class's data segment, or the signal would cross a
segment edge; the radio cannot report its dial and **Dial is at** is not set; or the station is under
automatic control outside the automatic segments.

**The radio does not key.** Press **Key 1 s** on the Session tab. If the radio's transmit light stays
off, check Setup step 2's **Radio control**: the port, the line (RTS, DTR or CAT), and for CAT the dialect, the rate and
an Icom's CI-V address. On a Yaesu, CAT is on the *Enhanced* port and RTS on the *Standard* port.

**The radio keys but no signal goes out.** Check the playback device in step 2. A Yaesu keyed over CAT
transmits from the DATA input: check the radio's data-input settings.

**Nothing transmits after a phone contact.** The radio is probably still in LSB, and the Radio mode
banner says so. With **Radio mode** at *Data mode* or *USB* (Setup step 2), Aether sets the radio
back within a few seconds. With *Check only*, or a radio keyed by a serial line, VOX or an external
program, Aether cannot change it: set the radio to USB or its data mode yourself. Aether cannot read
the mode of a radio it reaches only by a serial line or VOX, so check it before you leave a station
unattended.

**The Log says the radio's receive audio did not change while it was keyed.** Aether keyed the radio,
but the audio it heard stayed the same as the band, so the radio probably did not transmit. Check the
radio control in step 2, and the radio's own setting for it (on many radios RTS or DTR keying works only on one
of its two USB ports, or after a menu setting). Then press **Key 1 s** and watch the radio and the Log.

**The radio keys by itself just after a call, or half a minute after a probe.** That is your
identifier. A call that led to no session is identified on its own 2 s after it ends, and a probe
that led to none 30 s later; either waits up to 15 s more if the channel is busy. The banner counts it down, and the Log's *identifier* line names it when it goes. A
US callsign always identifies. While the program that answers for the station has stopped answering
calls since, the identifier waits for it, nine minutes at most.

**The ALC moves even at a low transmit level.** Turn down the radio's USB (rear) data input gain and
run **Set drive** again.

### Connecting

**The other station does not answer my call.**

- Check you both run the same bandwidth. If not, the mismatch banner says so on the other side.
- Check you both run versions with the same link protocol. A newer one shows **Update required**.
- Check the callsign, SSID included. If the operator was heard under another SSID more recently
  than the callsign you called, the banner offers to call that one.
- Probe first: it tells you whether either of you hears the other at all.
- A station under automatic control answers only while a program there holds the callsign you
  call and listens.

**Two 2300 Hz stations keep meeting at 500 Hz.** One of them remembers the other as a 500 Hz station.
The Stations tab's *Hz* column shows what each remembers. Probe the other station once: the answer says
the bandwidth it really runs, and the next call goes at 2300 Hz.

**The other station keys by VOX (a SignaLink) and keeps calling after I answer.** Set the **answer gap**
in step 4 to 500 to 800 ms. Aether learns a gap for such a station by itself, but setting it helps the
first contact. Better still, the other station sets its **Turnaround**.

**Disconnect does not close the session at once.** It sends what is still queued first, a minute at
most. The banner counts the seconds down. To close now, press **Abort**.

**Sessions connect but run slowly.** Look at the SNR both ways (SNR and *They hear you at*). A lopsided
path, where the other station hears you much worse than you hear it, slows every exchange: more power,
a better antenna or another band helps more than any setting. If the Frames table shows many failed
frames at a good SNR, check the receive level, the drive and the receive filter.

### The receive audio

![Three panels: the radio's filter passing all of Aether's signal; a filter moved down that cuts the top; a filter moved up that cuts the bottom, with the knob to turn for each](fig/filter.svg)

*Figure 47. When the radio's receive filter cuts the signal.*

**Checking the radio's receive filter.** Open the Diagnostics tab and look at the waterfall. The red lines
are the edges of Aether's signal, and the band's noise should look even between them. Aether does not
check this for you: the other stations on a busy band look too much like a filter.

**The noise fades out inside the top red line.** The radio's passband ends below the top of Aether's
signal. Usually the IF shift (or passband tuning) has moved the passband down: centre it. Otherwise the
high cut is set low, or the filter is too narrow: open it.

**The noise fades out inside the bottom red line.** The IF shift has moved the passband up, or the low
cut is set high: centre the shift, or set the low cut to 300 Hz or below.

**The noise fades out inside both red lines.** The filter is narrower than the signal, such as a CW or
narrow data filter under the 2300 Hz signal. Widen it to 2.4 to 3 kHz, or run at 500 Hz.

**The clipping banner shows.** The radio sends the sound card more than it can take. Turn the radio's USB
or data audio output down, or the sound card's input, until **Receive level** reads *Good*. Clipped audio
spreads strong signals across the band and costs every frame. Through PipeWire or PulseAudio a
stereo card whose one channel clips reaches Aether mixed to mono, flat at half scale: the banner
shows for that too, though **Receive level** may not read high.

### The Busy lamp

**The Busy lamp stays on with nothing on the air.** The Diagnostics tab's busy line says which test marked
the channel busy. A steady carrier or a spur in your own receiver can do it. Try with the antenna
disconnected: if it is still busy, the signal is in your station.

**The Busy lamp stayed on for about a minute after you changed something at the radio.** Turning the RF
gain up, switching the attenuator off or a preamp on, or raising the radio's USB audio level makes all the
noise louder at once. Aether reads the louder noise as a signal until its noise floor learns the new
level, about a minute. Make such changes before you start listening. A move of the dial that Aether knows
of (from the dial list, or read over CAT, rigctld or FLRig) costs nothing.

### The computer

**The radio interface was unplugged, or is in another USB port.** Aether keeps running, transmits
nothing, and shows *Sound card unavailable*. It tries the card again every few seconds, so plugging
it back in is enough: no restart. In another USB port Windows names it again with a number, such as
*Speakers (2- USB Audio CODEC)*. Aether uses it when exactly one device has that name, and shows a
banner with **Keep** to save the new name. With two interfaces of the same model plugged in it does
not guess: choose the right one in Setup step 2.

Windows gives a device in a new port its own settings. In *Settings › System › Sound*, open the
device's input and output and set the format to *48000 Hz*, set the input level as you had it, and
turn off *Audio enhancements* and *Allow applications to take exclusive control*. If the banner says
the device *runs at 44100 Hz*, that format is the cause; Aether opens it within a few seconds of the
change. Plugging the interface into the same port every time avoids all of this.

**The Log says the sound card's capture skipped some milliseconds.** Your computer or its USB audio lost a
moment of what the radio sent. Aether puts silence in its place, so everything after the gap stays in
time; a frame across the gap may not decode and is sent again. Once in a session is nothing. If it happens
often, close other programs, plug the radio into a USB port on the computer itself rather than a hub, and
turn off USB power saving.

**The Log says the playback skipped inside a transmission.** The computer stalled while Aether was
sending. The cures are the ones above.

**An external program says nothing is connected, or VARA is missing.** Check **External programs** is on in step 5
and the program points at `127.0.0.1` and the right port. With *External program* radio control, the program must be attached
before the window can transmit.

**RadioPost on another computer says *Aether asks for the token*, or *Aether refused the
token*.** Aether on the radio's computer has a token in its `station.toml`, and RadioPost sent
none, or another. Type the token from `station.toml` in RadioPost's **Token** box
([RadioPost](#23-radiopost)).

**RadioPost on another computer says Aether cannot be reached, *is it running?*** Check that
Aether runs on the radio's computer, that `[control] bind` is `0.0.0.0:8515` and not
`127.0.0.1:8515`, and that a firewall on that computer lets port 8515 in from your network.

**The Modem lamp is red.** The modem has stopped or is restarting. Wait a few seconds after a save. If it
stays red, restart Aether and look at its log (**Help** › **Open the configuration folder**, then the
`logs` folder).

## 29. Reporting a problem

1. If it happened on the air, **record** the next time it happens: **Start recording** on the Session
   tab, with notes, and **Mark** when it happens.
2. **Log** tab › **Send files…** › *Send my files to the Aether project*. Choose the sessions with that
   station, how far back, and tick the audio.
3. Say what happened in an issue on
   [GitHub](https://github.com/KK4ODA/aether-hf/issues), or by email.
4. If the other station saw something too, **Ask a station to send me its files**: both sides of one
   session together settle most questions.

Nothing leaves your station unless you press the button, except debug mode's uploads of sessions run by
a program. Those start only after you answer the window that asks about them, and you can turn
them off in Setup step 5.

## 30. Glossary

| Word | What it means |
|---|---|
| **Acknowledgement** | Which frames arrived, how well the other station hears you, and how many frames of your last transmission it never heard |
| **Answer gap** | The least time Aether waits after the other station's transmission before its own, for a station that keys by VOX |
| **Bandwidth** | 2300 Hz or 500 Hz. Both stations of a session use the same |
| **Beacon** | Your callsign on the air once, addressed to nobody |
| **Control** | Local, remote or automatic, under §97.109. It decides which rules apply |
| **Datagram** | One KISS frame sent on the air on its own, outside any session |
| **External program** | A program written for VARA HF (Winlink Express, Pat, VarAC, RMS Trimode, RMS Packet), using Aether through its VARA-compatible port. RadioPost is not one: it uses the control port |
| **Floor, tone floor** | The slowest, most robust rungs: single tones that get through under the noise. Calls, probes and beacons go there |
| **Ladder** | All the rungs of a bandwidth, slowest first. Also the Test session's step that tries each rung |
| **Link protocol** | The version of the rules both stations follow on the air. Different versions cannot connect |
| **Modem (aetherd)** | The part of Aether that does the work; the window talks to it |
| **OFDM** | Many tones sent at once, each carrying part of the data: fast on a good path |
| **Probe** | One frame and one answer that measure the path both ways without a session |
| **Profile** | A saved set of Setup settings under a name |
| **Rung** | One step of the ladder: a way of sending with its own speed and the signal it needs |
| **Session** | A connection between two stations that carries data without errors |
| **Sidecar** | The `.json` file beside a recording, saying what the modem made of every frame |
| **Slot** | The time the calling station gives the called one to send in, after each of its own transmissions |
| **SNR** | Signal-to-noise ratio, here always in a 3 kHz bandwidth |
| **Test session** | A measured contact: probe, call, message, file, ladder, recorded |
| **Turnaround** | How long after a radio stops sending it hears again. Each station tells the other its own |

## 31. Quick reference

| What | Where, or what it is |
|---|---|
| First start | Setup, steps 1 to 6, then **Save** |
| Callsign, rules, control, licence class | Setup step 1 |
| Sound card and radio control | Setup step 2 |
| Receive level | Setup step 3: aim for *Good* |
| Bandwidth, identify by, turnaround | Setup step 4 |
| External programs, KISS, updates, debug mode | Setup step 5 |
| Drive | Session tab › Keying and drive › **Set drive**: ALC just moving, then back off |
| Call, disconnect, probe, beacon, Test | Session tab › Call |
| The dial | Session tab › Radio dial, or **Dial is at** |
| Signal, spectrum, waterfall | Diagnostics, or **Undock** (in Compact and Mini, the button after **Tune**) |
| Sending logs and recordings | Log tab › **Send files…** |
| Control port | 8515 (this window, RadioPost); 8525, 8535, … for each radio added |
| External programs port | 8300 and 8301 (Winlink Express, Pat, VarAC, RMS Trimode) |
| KISS port | 8100, when on (APRS, packet, VarAC's broadcasts) |
| Settings and logs | `%APPDATA%\aether-hf\` on Windows, `~/.config/aether-hf/` on Linux and macOS |
| Recordings | The `recordings` folder there; Session tab › **Open folder** |
| Releases | [github.com/KK4ODA/aether-hf/releases](https://github.com/KK4ODA/aether-hf/releases) |

---

# Appendix

## Where to read more

| Subject | Document |
|---|---|
| Installing, checking downloads, updating, uninstalling | [Installing Aether](../user/install.md) |
| VarAC, on one printed page | [Aether HF with VarAC](../user/one-page-varac.md) ([PDF](../user/one-page-varac.pdf)) |
| Winlink Express, on one printed page | [Aether HF with Winlink Express](../user/one-page-winlink-express.md) ([PDF](../user/one-page-winlink-express.pdf)) |
| On-air testing, for testers | [The tester's guide](../user/tester-guide.md) |
| Winlink Express, Pat and VarAC, program by program | [VarAC, Winlink Express and Pat with Aether](../user/host-programs.md) |
| RMS Packet, today and with Aether FM | [RMS Packet with Aether](../user/rms-packet.md) |
| KISS programs | [KISS programs](../user/kiss.md) |
| The rules Aether checks | [FCC regulatory controls](../user/fcc-regulatory-controls.md) |
| Where to operate | [The frequency plan](../user/frequency-plan.md) |
| Running a gateway with no window | [The gateway kit](../user/gateway-kit.md) |
| A Winlink gateway with RMS Trimode, and its client | [Winlink through an Aether gateway](../user/winlink-gateway.md) |
| Field testing and the bench | [Field testing](../user/field-test.md) |
| RadioPost, the email program | [RadioPost's manual](https://github.com/KK4ODA/RadioPost/blob/main/docs/manual/manual.md) |
| The signal on the air | [The air interface](../spec/air-interface.md) |
| The host interface | [Host interfaces](../spec/host-interfaces.md) |
| The control API | [The control API](../spec/control-api.md) |
| What is planned | [The roadmap](../ROADMAP.md) |
| Releases | [github.com/KK4ODA/aether-hf/releases](https://github.com/KK4ODA/aether-hf/releases) |
| Bugs and ideas | [github.com/KK4ODA/aether-hf/issues](https://github.com/KK4ODA/aether-hf/issues) |

## Keeping this manual current

This manual is part of the application. A change to anything an operator sees or sets (a tab, a box,
a button, a setting or its default, a banner, a reading, what an external program is told) updates the
manual in the same commit. So does a change in RadioPost that alters how it uses Aether. The rule is
in `CONTRIBUTING.md` and `docs/MAINTAINING.md`.

- **Versions.** The manual's **Version** goes up with each change: the last number for a
  correction, the middle one for something added or changed, the first one for a reorganisation.
  Each change adds a row to the change log below, and the header's **Version** and **Updated** match
  its last row. **Describes** is the release version: `tools/release.py bump` moves it with every
  other version in the repository, and `tools/release.py check` (CI) holds it.
- **The contents and the rung tables** are made by `python -m uv run python tools/manual/build.py
  update`. CI (`model/tests/test_manual.py`) fails when they are stale, when a figure number is out of
  order, when a picture is missing or unused, or when a link leads to no file or no heading.
- **The schematics** are drawn by `tools/manual/figures.py`, with the drawing kit RadioPost's manual
  uses. Edit the script and run it; CI checks the SVGs match it. The rung chart and the passband
  picture read their numbers from the modem's model.
- **The screenshots** are taken of the real window with made-up data by
  `node tools/manual/screens.mjs`. Run it after changing what the window shows, look at each picture,
  and commit them with the manual.
- **The links to RadioPost's manual** are checked by `python tools/manual/build.py xref`, both ways.
  Run it when either manual moves.
- **The PDF** is built by `python tools/manual/build.py pdf`. At a release, `tools/stage_docs.py`
  puts it in the panel's folder with the licence texts, so every installer and gateway tarball
  carries it, and the same PDF is attached to the release.

## Change log

| Version | Date | Changes |
|---|---|---|
| 1.0.0 | 2026-11-15 | First edition: the illustrated manual in place of `docs/user/manual.md`, with Parts, schematics and screenshots, the rung tables from the model, a chapter on RadioPost, and Aether FM as planned. |
| 1.1.0 | 2026-11-16 | Link protocol 13's call (ADR-0126): **Connect** and **Bandwidth** say how a call goes, and Setup step 4 has **Call tries**. |
| 1.2.0 | 2026-11-16 | The identifier in the data signal (ADR-0127): Setup step 4's **Identify by** (Morse or Data signal) in place of **Morse ID**, the Morse speed on its own row, and the goodbye, the rules and the host programs' `CWID ON` in those words. |
| 1.3.0 | 2026-11-17 | Scanning (ADR-0129): the **Radio dial** box's **Scanning** row with **Stop**, while a program such as RadioPost Gateway scans the station's dials; what holds the radio on a dial, and what ends a scan. |
| 1.4.0 | 2026-11-17 | Scanning: up to four dials; 4 to 5 s on a quiet dial, and about 19 s where a call is heard under way (ADR-0129 §11). |
| 1.5.0 | 2026-11-17 | A short message goes at the slowest rung of its kind that carries it in as many frames (ADR-0130): **Slow and sure, or fast** says so, and why the header's rung can read lower while short replies go. |
| 1.6.0 | 2026-11-17 | The Log tab's **filter** line: the receive filter's reading each time it changes. |
| 1.7.0 | 2026-11-18 | The receive filter is no longer read (ADR-0132): the **Receive filter** banner and line and the Log's **filter** line are gone. Check the filter on the waterfall instead: [The receive audio](#the-receive-audio). The clipping banner stays. |
| 1.7.1 | 2026-11-18 | VarAC's relay notifications travel on the KISS port: **KISS programs** on at both stations. |
| 1.8.0 | 2026-11-18 | [VarAC in one step](#varac-in-one-step): the **VarAC** banner and Setup step 5's **VarAC** row write a VarAC profile that runs on Aether and the Aether profile *VarAC default*, and bring them up to date after an update. |
| 1.9.0 | 2026-11-18 | [Profiles](#profiles): the **×** beside each profile in the list deletes it, once you confirm; **More** no longer has Delete. |
| 1.9.1 | 2026-11-18 | **Identify by**: a session or call a program made under a callsign of its own is identified as that callsign, also after the program has closed (report 19 §6). |
| 1.9.2 | 2026-11-18 | **Debug mode**: with no internet, the sessions wait and go once there is a connection, tried every 10 minutes and kept through a restart. |
| 1.10.0 | 2026-11-18 | Setup step 2's **Interface** is **Preset** and its **Keying** is **Radio control**, with *Host program* in place of *Host*, and a new **Dial** line says what reads the dial and tunes the radio: a host program that keys the radio tunes it too. |
| 1.10.1 | 2026-11-19 | [Finding an Aether gateway](#finding-an-aether-gateway): Aether gateways are listed under Winlink's service code `AETHER`; how to see them in Winlink Express and Pat, and how a gateway publishes under it. |
| 1.11.0 | 2026-11-19 | [Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac): VarAC's **TUNE** button plays Aether's tuner tone, at Aether's transmit level. |
| 1.11.1 | 2026-11-19 | [Full, Compact and Mini](#full-compact-and-mini) and [Arranging the windows](#arranging-the-windows): the window stays on its screen. Going from Compact or Mini to Full, it grows to the left or upwards where the screen's edge or the taskbar is in the way, and at start a window that would run off its screen moves back onto it. |
| 1.12.0 | 2026-11-19 | **Tune** in Compact and Mini, beside the display: the Session tab's *Tuner tone*, stopped by a second press; a refusal shows in the display for a few seconds ([Full, Compact and Mini](#full-compact-and-mini)). |
| 1.12.1 | 2026-11-19 | VarAC's **Call CQ** and beacons ([Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac)): with the rules at *None*, or with a host program keying the radio, no beacon is refused for *Automatic* control, and none of the rules settings acts under **Host**; under the US rules it is, and a CQ Aether turns down is answered `WRONG`, with the reason in the Log's *host* line and the program's tooltip in the header. **VarAC default** is made under *Local* control ([VarAC in one step](#varac-in-one-step)). |
| 1.13.0 | 2026-11-19 | **Winlink programs** in Setup step 5 (ADR-0133): every install of Winlink Express, RMS Trimode and RMS Packet found, one row per callsign, and **Import**, which makes an Aether profile of each row ticked from the program's own radio and TNC settings, showing first what it will set and what the program must say ([Finding Winlink's programs](#finding-winlinks-programs)). |
| 1.13.1 | 2026-11-19 | [Finding Winlink's programs](#finding-winlinks-programs): a gateway's profile sets **Control** *Automatic* and **Wait for clear**. |
| 1.13.2 | 2026-11-19 | [KISS programs](#24-kiss-programs): a new rung, *Wait for a clear channel* or client limit no longer closes the KISS port; the programs connected stay connected. |
| 1.14.0 | 2026-11-19 | [RMS Packet](#rms-packet): Winlink's VHF/UHF gateway works with Aether on the bench, through its *Vara FM* setting or its *KISS ACKMODE* packet channel, and waits for Aether FM for the air. |
| 1.14.1 | 2026-11-19 | [Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac): a call through a digipeater is refused; Aether had called the station directly. |
| 1.14.2 | 2026-11-19 | [A Winlink gateway](#22-a-winlink-gateway): a call answered while RMS Trimode is between scan steps is told to Trimode once it has been listening again for a moment, never the instant it starts listening, which it ignored. |
| 1.14.3 | 2026-11-19 | [A Winlink gateway](#22-a-winlink-gateway): if RMS Trimode stops listening just as it is told of a call, Aether takes the news back and tells it again once it listens; Trimode had ignored the call. |
| 1.15.0 | 2026-11-19 | [Finding Winlink's programs](#finding-winlinks-programs): **Set it in** the program writes what Winlink Express or RMS Trimode must change to reach Aether into its own settings, with the program closed and the file kept as it was; a profile keyed by the program keeps the rules check, with the program's channel as the dial. |
| 1.15.1 | 2026-11-21 | [Radio dial](#radio-dial): a scan stays about 19 s on a dial where it hears a broadcast, such as a RadioPost alert, and a broadcast of the station's own waiting to go out holds the dial, so an answer goes where the alert came from; an answer sent later takes the scan back to that dial (ADR-0129 §14, §15). |
| 1.15.2 | 2026-11-21 | [Step 2. Radio interface](#step-2-radio-interface): a Kenwood keyed by CAT command is asked what it is, and a TS-480, TS-590S, TS-590SG, TS-890S or TS-990S transmits its data input (DATA SEND); before, plain TX keyed its microphone and the tuner tone put nothing out. **Radio control** on the Help tab names the radio and the command. CAT keeps RTS and DTR off. |
| 1.15.3 | 2026-11-21 | [Radio dial](#radio-dial): a scan kept on a dial past its listen says in the Log how long it stayed and what kept it there; things heard again and again keep it up to about 3½ minutes (ADR-0129 §16). |
| 1.15.4 | 2026-11-21 | [Keying and drive level](#keying-and-drive-level): a **Tuner tone** or **Set drive** refused for a busy channel says why, in the **Busy** lamp's words, or says that a session between other stations heard moments before holds the channel, which the lamp does not show; in a narrow Compact or Mini window the refusal hides the lamps while it shows. |
| 1.15.5 | 2026-11-21 | [Radio dial](#radio-dial): signals a scan hears but cannot read keep it on a dial about 40 s at most a visit, where they had kept it up to 3½ minutes on a busy band, and the Log says when that ended a visit; the **Busy** lamp does not hold the scan (ADR-0129 §17). |
| 1.16.0 | 2026-11-22 | [Finding Winlink's programs](#finding-winlinks-programs): ticking a program's row sets it up for Aether in one step, after a window that says what will change: its settings changed to reach Aether (with Aether keying, its PTT port and, on a shared port, its radio control too), its Aether profile made, and the station switched to it with the program's dial; **Make a copy first** sets up a copy of Winlink Express and leaves the one you have for VARA; unticking goes back to VARA. **Import**, **Import and switch** and **Set it in** are gone; **Keying** names the program. |
| 1.16.1 | 2026-11-23 | [Finding Winlink's programs](#finding-winlinks-programs): with **Aether** keying, Winlink Express's PTT port is set to *External* and its radio to *Manual*, the words Winlink Express writes itself, and its control port is left as it is; RMS Trimode's PTT is turned off, and its radio *Manual* is yours to set. |
| 1.16.2 | 2026-11-23 | [Finding Winlink's programs](#finding-winlinks-programs): with **Aether** keying, RMS Trimode's radio is set to *Manual* too, in the words Trimode writes itself; a Trimode set to *Manual* by hand is read as controlling no radio. |
| 1.17.0 | 2026-11-23 | [Your first contact, in brief](#5-your-first-contact-in-brief) and [Step 5](#step-5-application-settings): **debug mode** is asked in a window when Aether first opens (and once on a station that had only the old banner), saying what is sent, when and to whom; nothing goes to the project until **Keep it on** or **Turn it off** is pressed. The one-line banner is gone. |
| 1.18.0 | 2026-11-23 | [Full, Compact and Mini](#full-compact-and-mini) and [The signal window](#the-signal-window): Compact and Mini have a small button after **Tune** that opens the signal window, the waterfall, spectrum and constellation, as **Undock** does; while the window is open it brings it to the front. |
| 1.18.1 | 2026-11-23 | [Finding Winlink's programs](#finding-winlinks-programs): one row per install, listing all its callsigns, the one in use first. A Winlink Express with several callsigns had a row for each, which looked like the same install twice, and ticking one changed them all. The profile is named for the install's folder (*Winlink Express TS480*), not the callsign, so copies of Winlink Express for different radios no longer share one profile when they run under one callsign. An install with nothing to set up has a greyed row saying why. |
| 1.19.0 | 2026-11-23 | [Step 4](#step-4-modem-settings) and [Troubleshooting](#28-troubleshooting): the identifier sent on its own after a call or probe that led to no session is counted down on the banner in 5 s steps (*Identifying as N1CALL in 15 s, after a call nobody answered*) and named in the Log when it goes. A TX-500 keying half a minute after an unanswered call was taken for a fault. |
| 1.20.0 | 2026-11-23 | *Host programs* are now **External programs** (Setup step 5, the ports, the programs chapter and the glossary), and the box says *leave unchecked for RadioPost* after the tick: RadioPost is not one, and an operator kept taking it for one. [Step 1](#step-1-callsign-and-rules)'s box is the **Aether callsign**, *for Aether standalone use*, and like step 4's **Bandwidth** it always shows your own setting: greyed, the bandwidth had hidden a 500 Hz setting the station ran, and a 2300 Hz call to it went unanswered. The note after the callsign says which callsigns a program uses now. |
| 1.21.0 | 2026-11-24 | While RadioPost listens, the station runs 2300 Hz, which answers 500 Hz calls too, and your **Bandwidth** comes back when it stops ([Setup step 4](#step-4-modem-settings)); the header's bandwidth chip names the program that moved the station, or says *listening*. A 500 Hz call makes its quick tries only to a station heard running 500 Hz lately ([Call](#call)). After an unanswered call, another SSID is suggested only when it was heard more recently than the callsign called. From the portable's sessions of 2026-11-23: a 2300 Hz call to a station a profile had set to 500 Hz went unanswered, a 500 Hz call's quick tries were lost on a 2300 Hz listener, and the advice said to call the gateway's callsign a minute after the station called had answered. |
| 1.22.0 | 2026-11-24 | From three Winlink Express P2P sessions the same day: a disconnect whose queue could not go in a minute closes at once ([Call](#call)); Winlink Express's five-minute timeout no longer cuts off a long message, a program's quick answer goes in the next transmission, and a radio that sends its own signal back while keyed is not warned about ([Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac)). |
| 1.23.0 | 2026-11-25 | From the 80 m sessions of 2026-11-24: while an external program or a call sets the callsign or the bandwidth, Setup greys your own and says what is in use beside it ([Step 1](#step-1-callsign-and-rules), [Step 4](#step-4-modem-settings)); the header's bandwidth chip says *external*. The Status tab's **Mode** has a row each way, **Sending** and **Receiving**, and *Receiving at* follows frames that did not decode ([The Status tab](#9-the-status-tab)). Winlink Express's five-minute timeout is held only while its message can arrive within 15 minutes, with a banner saying so; a call while the external program is not attached says that ([Banners](#banners), [Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac)). |
| 1.23.1 | 2026-11-25 | [The Status tab](#9-the-status-tab): **Mode**'s next rung is a plain number with *next* in its name, and outside a session Sending shows a dash. *next: 0* after a session read as a warning, and 0 was only the rung a station starts from before a call has read the path. |
| 1.24.0 | 2026-11-25 | Banners: the ones that can be put away end in an **×** (it was **Dismiss** or **Not now**), the held disconnect's included, which hides it for that disconnect; every banner but the VarAC offer shows in Compact and Mini, its sentence cut at two lines. |
| 1.25.0 | 2026-11-25 | The Status tab's **Mode** says **Control** on its Receiving row, with the frames' family, while the other station only answers with control frames; a dash now means nothing heard ([The Status tab](#9-the-status-tab)). |
| 1.26.0 | 2026-11-25 | A sound card that is unplugged, missing at start or at the wrong rate is opened again by itself when it comes back, with nothing transmitted meanwhile; the same interface in another USB port, renamed by Windows with a number, is found and used, with a banner and **Keep** ([Banners](#banners), [The computer](#the-computer)). |
| 1.26.1 | 2026-11-25 | [The header](#the-header): the **Rung** is not shown outside a session, as the Status tab's **Mode** shows a dash there. It read *Rung 0* after every session, the rung a station starts from before a call has read the path. |
| 1.27.0 | 2026-11-25 | [Where to read more](#where-to-read-more): two one-page guides to print, Aether with VarAC and Aether with Winlink Express, each as Markdown and as a PDF (`tools/manual/onepage.py`). Setup's last button is **Save**, as the window says; the manual had called it *Save these settings*. |
| 1.28.0 | 2026-11-25 | [A Winlink gateway](#22-a-winlink-gateway): a Trimode that scans several channels is told a call may be coming as soon as one starts to arrive, and stays on its channel; a call heard partly while Trimode was not listening is not answered (ADR-0138). |
| 1.29.0 | 2026-11-26 | Setup step 5's **Scans channels**: tick it for an external program that moves the radio between channels as it scans, such as RMS Trimode with more than one channel. Only then does Aether hold the program for a call arriving and refuse a call heard across one of its steps ([A Winlink gateway](#22-a-winlink-gateway)); a Trimode on one channel answers as before 1.28.0. Leave it clear for VarAC's Frequency Scanner. |
| 1.29.1 | 2026-11-26 | Setup step 5's **Scans channels** says on screen what it is for: *On (RMS Trimode with more than one channel; leave unchecked for VarAC)*. VarAC's scanner was tried on the bench, and the box does nothing for it. |
| 1.30.0 | 2026-11-26 | Setup step 5's **Scans channels** is for VarAC's Frequency Scanner too: *On (RMS Trimode with more than one channel, or VarAC's scanner)*. Ticked, Aether tells VarAC a call may be coming as soon as one starts to arrive, and VarAC's scanner stays on that frequency ([VarAC's Frequency Scanner](#varacs-frequency-scanner)). |
| 1.31.0 | 2026-11-27 | The header's programs chip ([The header](#the-header)): a program on more than one connection is said once in the tooltip, with how many, such as *(2 connections)*. KK4ODA-1's tooltip had said the RadioPost client's sentence twice. |
| 1.32.0 | 2026-11-28 | Beacons ([Probes, beacons and the Test session](#18-probes-beacons-and-the-test-session)): a beacon says whether calls to its callsign are answered now and where the station is (your grid from Setup step 1, or a program's choice); a program's beacon goes as its own callsign, within its window, on its dial. **Field log** (Setup step 1): the grid goes into your beacons. **Beacon** (Session tab): with the radio on CAT, rigctld or FLRig, a beacon, a call or a probe waits while the radio is transmitting. |
| 1.33.0 | 2026-11-28 | The manual is installed with Aether as a PDF, searchable and readable with no Internet ([Which version this is](#which-version-this-is)): the Help tab's **About** has **Manual** and **License** (Aether's licences and the third-party ones), and the desktop application's **Help** menu has **Operator's manual** ([Help and updates](#13-help-and-updates)). |
| 1.34.0 | 2026-11-28 | **Beacon** (Session tab): *Beacon sent · rung 0 · 400 Hz* beside the buttons for 15 seconds when a beacon goes, and the line under them says the same. Every beacon is 400 Hz wide on the tone floor; the bandwidth the station runs, which the beacon states, is another number ([Probes, beacons and the Test session](#18-probes-beacons-and-the-test-session)). The Stations list's **Mode** tooltip gives the width of the last frame heard. |
| 1.35.0 | 2026-11-29 | Releases checked (ADR-0143, [Step 2. Radio interface](#step-2-radio-interface)): keyed over CAT, rigctld or FLRig, Aether asks the radio after every release whether it left transmit and sends the release again if not; a radio still transmitting after three shows in the Fault banner and gets the release every 2 s. The power setting ([Step 1](#step-1-callsign-and-rules), [Banners](#banners)): with a Kenwood or a Yaesu on CAT, the **Power** banner says when the radio is set above **Power** in Setup step 1. |
| 1.36.0 | 2026-11-29 | Presets ([Profiles](#profiles)): the Profile bar's **More** has **New from a preset…**, and **New profile…** has **Start from**. Seven presets for Winlink Express, RMS Trimode, VarAC and RadioPost make a profile of your station with only that program's settings changed. |
| 1.37.0 | 2026-11-29 | The dial list's proposals in two kinds ([Radio dial](#radio-dial)): a *gateway, automatic control* dial on every band, where a gateway may sit, and a *P2P, attended* dial on 80 m (500 Hz), 40, 20, 15, 10 and 6 m, outside the automatic-control segments. A list from an earlier version gains the P2P dials once, and its proposals still under their old name *Aether calling* take the new one. |
| 1.38.0 | 2026-12-02 | [Step 4](#step-4-modem-settings) and [Troubleshooting](#28-troubleshooting): the identifier owed after a call or probe that led to no session waits while the program that answers for the station has stopped answering calls since (ADR-0055 §5), nine minutes at most, and the banner says so. linbpq stops a modem answering while another of its modems has the radio, and on a shared SignaLink the identifier would have keyed over that modem's session. |
| 1.39.0 | 2026-12-02 | Setup step 2's **Radio mode** ([Step 2. Radio interface](#step-2-radio-interface)): with CAT, rigctld or FLRig, Aether reads the radio's mode, transmits nothing while it is in LSB, CW, AM, FM or RTTY, and sets it back to the data mode (the default) or USB, or only says so (*Check only*). A **Radio mode** banner says so on every tab ([Banners](#banners)). A home station left in LSB after a phone contact had failed a session with nothing to say why. |
| 1.40.0 | 2026-12-03 | [Step 4](#step-4-modem-settings): an external program's `RETRIES` sets how many tries its own calls make, up to 15 (ADR-0126 §12); **Call tries** decides the other calls. linbpq sends its port's `RETRIES` line to the modem. |
| 1.41.0 | 2026-12-05 | [Radio dial](#radio-dial): with CAT, rigctld or FLRig keying, a scan does not move the radio while the radio says it is transmitting for another program, such as Mercury or Data2G on a RadioPost gateway, nor for 10 s after, and the radio waits the same way before going back to its first dial (ADR-0129 §18). |
| 1.42.0 | 2026-12-05 | The **Radio moved** banner ([Banners](#banners)): with CAT, rigctld or FLRig keying, a dial that changes during a call, a probe or a session is said once, in the log and across every tab, with where it went. KG9NI's linbpq moved the radio to three other channels during a call, and the call's tries went out there with no word of it (2026-12-05). |
| 1.43.0 | 2026-12-05 | [Step 4](#step-4-modem-settings): the identifier of a call or probe that led to no session goes on the dial the call or probe went on, Aether tuning the radio back there and returning it after; the banner names the dial when the radio is elsewhere. Three of KG9NI's seven such identifiers went out on another band (2026-12-05). |
| 1.44.0 | 2026-12-05 | [RadioPost](#23-radiopost): RadioPost on another computer of the station's network, with `[control] bind` and a `token` in `station.toml` and the same token in RadioPost's **Token** box (RadioPost 0.1.0-beta.51); Aether's own window from there through SSH. [Troubleshooting](#28-troubleshooting): what RadioPost says when the token is missing or wrong, and when it cannot reach Aether. |
| 1.45.0 | 2026-12-06 | [Radio dial](#radio-dial): a scan whose radio answers nothing at all, as when rigctld has closed, keeps its dials and waits, its row saying **radio not answering**, and goes on by itself when the radio answers again; it had dropped its dials one by one and ended (ADR-0129 §19). |
| 1.46.0 | 2026-12-06 | [Installing Aether](#4-installing-aether): on macOS, the app is opened the first time from **System Settings**, **Privacy & Security**, **Open Anyway**; the macOS app now carries an ad-hoc signature. Aether HF 0.2.0-beta.193 and earlier, and the nightly builds of 2026-12-06 and earlier, carried none, and macOS calls them damaged; the chapter gives the Terminal command that opens them. The `xattr` command had been the only advice for every build. macOS now asks once whether Aether HF may use the microphone, since it counts the radio's sound card as one: **Allow**, or **Privacy & Security**, **Microphone** later. The app had given macOS no reason for the request, and macOS refuses audio input to an app that gives none. |
| 1.46.1 | 2026-12-07 | [Your first contact](#5-your-first-contact-in-brief): the debug mode window closes when the window loses the modem, and asks again once the modem is back. It had stayed over every tab, its buttons answering only *not connected to the modem*, at a first start on a Mac whose modem answered once and went. |
| 1.47.0 | 2026-12-07 | [The Log tab](#12-the-log-tab-and-sending-files): an **advice** line when, during a 2300 Hz session, another station's signal covers part of the wide channel and a 500 Hz session should carry more (ADR-0147). KG9NI's sessions on 20 m that day lost minutes to such a signal at 700–1300 Hz audio. |
| 1.48.0 | 2026-12-07 | [The Log tab](#12-the-log-tab-and-sending-files): the **advice** line also reads the noise under the other station's tone frames, where another signal on part of the channel shows while the other station transmits; it had read only the gaps between transmissions, and a busy session leaves few (ADR-0147 §8). |
| 1.49.0 | 2026-12-08 | [Step 2](#step-2-radio-interface): sound cards on Linux. Aether lists ALSA's names only: `hw:`, `plughw:`, `front:`, `sysdefault:`, `dmix:` and `dsnoop:` keep the card from PipeWire, `pipewire`, `pulse` and `default` reach the desktop's default device, and PipeWire's own device names, WirePlumber's included, are not listed. A block in `~/.asoundrc` names one radio's card through PipeWire. An operator with two radios on identical codecs could not choose which one Aether used through PipeWire (issue #26). |
| 1.50.0 | 2026-12-08 | [Step 2](#step-2-radio-interface): on Linux the sound server's devices are listed by the names the server shows, a name set in WirePlumber included, as **sound server:** and the name (ADR-0148); the `~/.asoundrc` block of 1.49.0 is no longer needed for Aether. A device that runs at a span of rates, such as `pipewire` or `default`, is no longer said not to run at 48 kHz. |
| 1.51.0 | 2026-12-09 | From K5DAT's sessions of 2026-12-08. The **Scans channels** banner: an external program that steps the radio between channels of two bandwidths while Setup step 5's **Scans channels** is off is said, with **Turn it on**; the box's words name linbpq. The clipping banner also counts audio flat at a peak below full scale, which is how a clipped stereo channel reaches Aether through PipeWire. The keyed-audio warning no longer comes for a radio that sends silence whenever it is keyed, by Aether or by another program. On Linux ALSA's `jack` and `oss` are opened to be listed only when a JACK server runs and `/dev/dsp` exists, and ALSA's messages while devices are listed stay out of the log: 56 lines a listing on a machine with ALSA's plugins and no JACK server, none now. |
| 1.51.1 | 2026-12-10 | The Help tab's picture retaken: **About** thanks KG9NI and K5DAT for their on-air testing too. |
| 1.52.0 | 2026-12-11 | From the sessions of 2026-12-10 and 12-11. [The Log tab](#12-the-log-tab-and-sending-files): an **advice** line when the other station hears yours under what the slowest rung needs and your data has waited a minute unacknowledged; KG9NI's 52-byte reply took 6 min on 80 m with nothing to say why. [Step 4](#step-4-modem-settings)'s **Answer gap**: a gap learned from a station calling again is taken back when that station reports hearing yours too weakly; KK4ODA-1's gap for KG9NI had climbed to 2 s that way. A scan's move of the radio is no longer logged as a slow pass: a change of band through rigctld held the loop 0.7 s at each move to 80 m. |
| 1.53.0 | 2026-12-12 | [Step 2. Radio interface](#step-2-radio-interface): on Windows, Aether keys nothing while another program plays on its output device and for half a second after, and the Log says so once (ADR-0150). |
| 1.54.0 | 2026-12-12 | [KISS programs](#24-kiss-programs): on Aether FM's air, **Packet format** chooses FX.25, HDLC or IL2P for the packet a KISS program's frames go as (configuration schema 18, `kiss.packet_format`). |
| 1.55.0 | 2026-12-13 | [Keying and drive level](#keying-and-drive-level): on Aether FM's air the slider is **Max drive**, with **Running at**, an amber line when the other station asks for more, and **Use this level**. The stations set the level under the slider; only the operator moves it (Phase E, 2026-12-13). |
| 1.56.0 | 2026-12-13 | [Step 2](#step-2-radio-interface)'s **Radio mode** on Aether FM's air: an FM mode is the right one, and Aether never changes it; CAT, rigctld and FLRig keying refused every FM transmission before (Phase E, 2026-12-13). |
| 1.57.0 | 2026-12-13 | [KISS programs](#24-kiss-programs): on Aether FM's air an open squelch's noise is not read as a busy channel; the noise coming back after a burst had held KISS answers 7 to 20 s (Phase E, 2026-12-13). |
| 1.58.0 | 2026-12-16 | [Radios](#radios): one Aether runs several radios, HF and FM at once, each with its own modem, settings and window; Setup's **Radios** box adds, opens and removes them, and the shortcut opens every radio's window (ADR-0112 §2.5). |
| 1.59.0 | 2026-12-16 | [Radios](#radios): **+ Add a radio** sits beside step 2's title, and the radios added are listed under **Other radios** at the foot of step 2, in place of a Radios box of their own. |
| 1.60.0 | 2026-12-16 | [Step 2. Radio interface](#step-2-radio-interface): **Air** makes the first radio HF or FM, so a station with only an FM radio sets that up directly; choosing FM sets the rules to None and hides **Bandwidth** and **Radio mode**. The main window's title names its air ([Radios](#radios)). |
| 1.61.0 | 2026-12-16 | The program is now called **Aether**: [Installing Aether](#4-installing-aether) says what an update from Aether HF keeps (its settings, and on Windows its folder) and what changes (the shortcuts' names). The first radio's window is titled *Aether — HF* or *Aether — FM* ([Radios](#radios)). [Aether FM in beta](#26-aether-fm-in-beta): chapter 26 says the FM air is in beta from 0.3.0-beta.1, with the three radios tried and the measured simplex speed; it had said Aether FM was in no release. |
| 1.62.0 | 2026-12-16 | [The programs and their ports](#20-the-programs-and-their-ports) lists the control ports of the radios added (8525, 8535, …). [RadioPost](#23-radiopost): a radio added is reached on its own port, and a gateway with an HF and an FM radio puts the FM one in **More modems** with a 12.5 kHz channel. |
| 1.63.0 | 2026-12-16 | The **Radio moved** banner ([Banners](#banners)): a contact keeps its dial. Before each transmission of a call, a probe or a session, Aether puts a radio another program or the knob moved back on the contact's dial, and sends nothing while it will not go; it had only said the move and transmitted on the new dial. KG9NI's linbpq moved the radio between 40, 30 and 20 m for ten minutes of a session on 30 m, and Aether transmitted on 40 m (2026-12-15). |
| 1.64.0 | 2026-12-16 | [On an FM radio](#on-an-fm-radio): on the FM air the external programs port speaks VARA FM's commands (`CONNECTED` says `NARROW`, `BW` is refused, `VERSION` says *Aether FM*); set the program's channel width to Narrow. [RMS Packet](#rms-packet) says why its *Vara FM* channel still stays off the air. |
| 1.65.0 | 2026-12-16 | [The ports](#20-the-programs-and-their-ports): Aether's RPMI port, 8600 and the control port plus 85 for each added radio, where RadioPost's programs talk to the modem in their own language (ADR-0153). |
| 1.66.0 | 2026-12-16 | [A digipeater](#a-digipeater): an FM station relays sessions called through it (Setup step 5's **Digipeater**), and an external program's call with *Via* goes through one digipeater on an FM radio; it had been refused. |
| 1.67.0 | 2026-12-16 | The window shown while Aether starts says **Aether** and *Open HF and FM communications*; it had said Aether HF and *Open HF communications*. |
| 1.68.0 | 2026-12-17 | [The Status tab](#9-the-status-tab)'s **Channel and activity** chart draws on Aether FM's air, against the floor the squelch reading learns; an FM radio's chart had said *no audio measured yet* all the time. |
| 1.69.0 | 2026-12-17 | [Radios](#radios): the first radio's window names its radio from step 1's **Rig** (*Aether — HF, FTDX10*), as an added radio's window does; it had said only *Aether — HF*. |
| 1.70.0 | 2026-12-18 | [Running from a USB stick](#running-from-a-usb-stick): a file named `portable` beside the program keeps everything in a `data` folder beside it, with no updates and no window places. |
| 1.71.0 | 2026-12-18 | [Step 2](#step-2-radio-interface): a radio in an FM mode on the HF air is left in it, and the **Radio mode** banner says to choose **FM** under **Air** to work FM (WC4Y's IC-7100 in FM-D had been told to set it to USB); the IC-7100's CI-V address, 88. |
| 1.72.0 | 2026-12-18 | [Step 2](#step-2-radio-interface): **Preset** lists each Icom with USB audio (IC-7300, IC-7610, IC-705, IC-7100, IC-9700) and fills in its CI-V address; on the FM air an Icom is read as FM or FM-D, and the Log says to use FM-D. WC4Y's IC-7100 joins the FM radios tried. |
| 1.73.0 | 2026-12-18 | [Send and Received](#send-and-received): messages go through Aether Chat; a message written with no session waits for the next one with that station, **✓✓** marks one the other station's chat has, and a message not confirmed goes again. |
| 1.74.0 | 2026-12-18 | [The chat window](#the-chat-window): **Undock** opens Aether Chat in its own window (stations, the conversation, quick messages, keys, the status bar), and **Suspend chat transmissions** stops what chat sends by itself. |
| 1.75.0 | 2026-12-18 | [The chat window](#the-chat-window): a message's precedence (emergency goes first, one transmission's worth waits in the link) and a person's acknowledgement (**Received**, **Understood**, **Will do**, **Unable**, with a comment). |
| 1.76.0 | 2026-12-18 | [The chat window](#the-chat-window): **Form…** sends one of RadioPost's forms (the ICS-213 first), shown as text and printed as its paper form. |
| 1.77.0 | 2026-12-18 | [The chat window](#the-chat-window): **Incident…** names the incident, the tactical call and an exercise (a striped bar reading EXERCISE), and exports the log as CSV or text. |
| 1.78.0 | 2026-12-18 | [The chat window](#the-chat-window): **On the air now** sends a message outside a session, confirmed by a receipt or carried to the next session; **All stations** holds broadcasts; **Roll call…** calls the roll and shows each station answered or **Missing**. |
| 1.79.0 | 2026-12-18 | [The chat window](#the-chat-window): **File…** offers a file (a picture made smaller first if wished); **Accept**, **Refuse**, **Save**, **Show**; a dropped session goes on where it stopped; **Take files from** in **Incident…**. |
| 1.80.0 | 2026-12-18 | [Step 2](#step-2-radio-interface): the IC-7100's menus for FM, as WC4Y set them (DATA MOD USB, DATA OFF MOD MIC,ACC, USB levels 50 %, CI-V 19200 at 88h with transceive on, FM-D at 25 W). |
| 1.81.0 | 2026-12-18 | [The header](#the-header): the programs' chip says which callsign each program *answers*, and *KK4ODA-1 not answered* in amber whenever your own callsign is not answered. [Several programs on one station](#25-several-programs-on-one-station): a calling station takes no other call; a session nobody owns can be ended by any program or the panel. |
| 1.82.0 | 2026-12-18 | [Step 2](#step-2-radio-interface): a Yaesu that reads its dial in eight digits (FT-950, FT-2000, FTDX3000, FTDX5000) is tuned in eight; Aether had sent nine, which such a radio refuses, so the dial list and a program's band changes did not move it (K4NWX's FTDX3000). |
| 1.83.0 | 2026-12-18 | [The chat window](#the-chat-window): **File…** in **ALL** sends a file to every station as coded pieces, repaired by request; *Catching* on a listener's message. |
| 1.84.0 | 2026-12-18 | [The chat window](#the-chat-window): **Net control**, the table of the net; **Net list…**, **Call roll**, **Bulletin…**, **Task…**; **Status…**; **Acknowledge…** on a message to every station. |
| 1.85.0 | 2026-12-19 | [The chat window](#the-chat-window): the button in the head of Send reads **Undock Aether Chat**, and **Show Aether Chat** while the window is open; it is a filled button, no longer a faint one. |
| 1.86.0 | 2026-12-19 | [The chat window](#the-chat-window): a picture of the window during an exercise. [Aether Chat in a net or an incident](#aether-chat-in-a-net-or-an-incident): the steps, since there is no separate EmComm mode. |
| 1.87.0 | 2026-12-19 | [Keying and drive level](#keying-and-drive-level): on an FM radio the keying check needs the squelch open, and a shut squelch no longer brings a warning that the radio may not be transmitting. |
| 1.87.1 | 2026-12-20 | [Step 5](#step-5-application-settings): **debug mode** does not send a session in which either station uses a placeholder callsign (N0CALL, N1CALL, NOCALL, MYCALL). |
| 1.88.0 | 2026-12-21 | [Help and updates](#13-help-and-updates): **Report a problem…** and **Suggest a feature…**, on the Help tab and in the Help menu, open a GitHub issue filled in with the station's version and setup. |
| 1.89.0 | 2026-12-21 | [Step 4](#step-4-modem-settings) and [Troubleshooting](#28-troubleshooting): a call that leads to no session (no answer, or cancelled) is identified 2 s after it ends, not 30 s after its last try. An external program told the call is over had taken the channel to be free (K3JSJ's bench). |
| 1.90.0 | 2026-12-21 | [Step 5](#step-5-application-settings): **Debug mode** sends at most 250 MB of audio a day (UTC); past that, sessions go without their audio until the next day. |
| 1.91.0 | 2026-12-22 | [Speeds: the rungs](#16-speeds-the-rungs): six faster rungs at 2300 Hz, 20 to 25, up to 9,905 bit/s, between two stations that both have them (ADR-0164, ADR-0165). |
| 1.92.0 | 2026-12-23 | Winlink Express's five-minute timeout is held while its message can arrive within 40 minutes, not 15, so a 32 kB message at 0 dB is no longer cut ([Banners](#banners), [Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac)). |
| 1.93.0 | 2026-12-25 | When VarAC keys the radio, every transmission of its sessions stays under 24 seconds, inside VarAC's 25-second PTT limit ([Winlink Express, Pat and VarAC](#21-winlink-express-pat-and-varac); ADR-0166). |
| 1.94.0 | 2026-12-25 | [RadioPost](#23-radiopost): the Aether box, Aether and the RadioPost client on a Raspberry Pi worked from a phone's browser behind one passcode ([The Aether box](../user/box.md)). |
| 1.95.0 | 2026-12-25 | The **Sound-card volume** banner: Aether remembers Windows' volume for the radio's sound card after a good session and says when it changes, with **Put back** and **Keep** ([Banners](#banners)). The clipping banner and **Receive level** say about how many decibels to turn down. Setup step 2's **Radio** list on the FM air sets the level and Windows' volume for the TM-D710, FTM-6000 and IC-9700 ([Step 2. Radio interface](#step-2-radio-interface)). |
| 1.96.0 | 2026-12-25 | Rules files for any country: Setup step 1's **Rules** offers safe mode where Aether has no file for your country, marks a file no local ham has checked as a draft, takes the licence classes from the file, and shows *What this station may do* under the file and class chosen ([Step 1](#step-1-callsign-and-rules); [The rules](#19-the-rules); ADR-0167). |
| 1.97.0 | 2026-12-25 | A second rules file, *United Kingdom — Ofcom amateur licence*, a draft written from Ofcom's licence conditions; Save sets the ITU region to the file's; the United States file gains 2 m, 1.25 m and 70 cm (data on 70 cm from 430 MHz, §97.303(m)(1)), which RadioPost's forwarding windows read; the *Automatic control* line's tooltip lists the conditions Aether cannot check ([Step 1](#step-1-callsign-and-rules); [The rules](#19-the-rules)). |
| 1.98.0 | 2026-12-25 | The United States rules file is checked: Setup says *Checked by KK4ODA on 2026-12-25* and the Rules list no longer marks it a draft; the United Kingdom file stays a draft ([Step 1](#step-1-callsign-and-rules); [The rules](#19-the-rules)). |
| 1.99.0 | 2026-12-25 | On Aether FM's air the KISS port is a packet TNC: a program's frames go as one transmission, its TXDELAY is kept, and a program on the external programs port no longer holds them back ([KISS programs](#24-kiss-programs); ADR-0125 §7). |
| 1.100.0 | 2026-12-25 | [AGW programs](#agw-programs): on an FM radio Setup step 5 opens an AGW port (8000), where Aether runs AX.25 connections for packet programs such as RMS Packet and Winlink Express's *Packet Winlink* (configuration schema 22, `[agw]`; ADR-0125 §8). |
| 1.101.0 | 2026-12-25 | [A digipeater](#a-digipeater): the cost measured in automated tests on a simulated FM channel (a 20 kB transfer at half its direct speed, a chat line 4 s against 2 s), and not yet run on the air. [On a Raspberry Pi](#on-a-raspberry-pi-worked-from-a-phone): what the Aether box has not yet been tried with. [RadioPost](#23-radiopost): a link to RadioPost's ten cases of mail with the Internet down. |
| 1.102.0 | 2026-12-25 | [KISS programs](#24-kiss-programs): on Aether FM's air a frame that waits for a clear channel also waits out another station's session heard in the last 4 seconds. |
| 1.103.0 | 2026-12-26 | Setup step 2: **Inverted** beside a serial keying line, for an interface whose line is on in receive and off to transmit (`invert` under `[ptt]`). |
| 1.104.0 | 2026-12-27 | [Recording the radio's audio](#recording-the-radios-audio): a recording is written in the background, so a slow disk no longer holds up the radio; audio the disk falls more than a minute behind on is saved as silence, and the Log and the recording say so (ADR-0168). |
| 1.105.0 | 2026-12-27 | [Step 5](#step-5-application-settings): **Interface size**, 80 % to 200 %, and **Ctrl +**, **Ctrl −** and **Ctrl 0**, for a window that looks small on a high-DPI screen (issue #73). |
| 1.106.0 | 2026-12-28 | [Radios](#radios): each window's top bar shows its radio's control port beside the air (*Aether FM · 8525*), the number a program such as RadioPost needs for that radio. |
| 1.107.0 | 2026-12-28 | [Step 1](#step-1-callsign-and-rules): the table of bands under *What this station may do* is folded under **Band by band**, closed until clicked, so the field log stays in view. |
| 1.108.0 | 2026-12-28 | [Step 4](#step-4-modem-settings): **Identify by** is **Data signal** by default for a new station, and says how to go back to Morse; a decoded closing identifier ends the wait before the next call (ADR-0127 §12). |
| 1.109.0 | 2026-12-29 | [Step 2. Radio interface](#step-2-radio-interface): a profile keeps the **Air**, and switching to a profile of the other air restarts the modem on it; a profile saved before names none and leaves the air as it runs. |
| 1.110.0 | 2026-12-30 | [The programs and their ports](#20-the-programs-and-their-ports): when another program, such as ARDOP, holds port 8515, Aether says so and starts no modem; Aether's window had loaded a blank page saying *Could not parse HTTP response*. |
| 1.111.0 | 2026-12-30 | [Radios](#radios): the control port shows in a box, **Port 8515**, in the full view and in Compact. |
| 1.112.0 | 2026-12-30 | [The programs and their ports](#20-the-programs-and-their-ports): when another program holds port 8515, Aether offers a free port and keeps it; the window follows `[control] bind` in the settings. |
| 1.113.0 | 2026-12-31 | [Step 4](#step-4-modem-settings)'s **Answer gap**: a learned gap comes down a quarter second a clean session, until one step above the longest gap the station's answer was lost at. KK4ODA-1 had kept 1950 ms for a station that needed none for three weeks. |
| 1.114.0 | 2026-12-31 | [The header](#the-header): every box one height and its words one size; the Modem light is green while connected; the programs' chip uses short names (*✓ Gateway KK4ODA-1*, *✓ RadioPost*, *External*) and is never cut short; the header gives up its least needed words first, measured, as the window narrows. |
| 1.115.0 | 2027-01-01 | [Call](#call)'s **Connect** and [Step 4](#step-4-modem-settings)'s **Call tries**: a call to a station not heard lately makes three quick tries first (ADR-0169), which reach a gateway that scans its channels in about 6 s where the full tries took 11. **Call tries** counts the full tries. |
| 1.116.0 | 2027-01-01 | [The rungs](#16-speeds-the-rungs) for link protocol 14 (ADR-0170): two rungs at the top of the 500 Hz ladder, the layout with fewer pilots on a steady path, and rungs 17 to 19 at 2300 Hz never asked for, since every station that connects has the dense rungs. |
| 1.117.0 | 2027-01-01 | [The header](#the-header) and [Banners](#banners): the rules badge says *TX disabled* in solid red when nothing may go out, *Scan refused* or *TX refused* outlined in red when a request was refused and the dial still transmits, and *TX limited* in amber; a red banner says it on every tab, in Compact and Mini too. The small views keep the header on one row and the chips whole, leaving out the port, the callsign and **Light** in turn. |
| 1.118.0 | 2027-01-01 | [Radio dial](#radio-dial) and Setup's **Bandwidth**: a scan runs each channel at the bandwidth its program gives it, and the rules judge each dial at it (ADR-0129 §22); the header's *500 Hz · scan*. |
| 1.119.0 | 2027-01-01 | [Call](#call)'s **Connect**, with a figure of a call's tries, and [Step 4](#step-4-modem-settings)'s **Call tries**: a call no longer pauses 15 to 21 s before its last try, each try goes as soon as its answer's slot is over, with a small random part, and **Call tries** is 6 by default (ADR-0171). A station that had 2 now has 6. |
| 1.120.0 | 2027-01-02 | [Radio dial](#radio-dial): a dial of the other air is refused before it reaches the radio (above 54 MHz on HF, below 28 MHz on FM), for a tune and for a scan; a program had sent 145.530 MHz to an HF station, whose FTDX10 refused it. |
| 1.121.0 | 2027-01-02 | [The ports](#20-the-programs-and-their-ports): RadioPost Gateway asks Aether's rules about each channel to scan when it registers (RP-4 1.15.0 §4.5 `check`), on the RPMI port as on the control port. |
| 1.122.0 | 2027-01-02 | [Call](#call)'s **Abort**: after an abort, a new call waits for the disconnect and the callsign to go out, the radio keeps its frequency until then, and the banner says *Finishing the last call*; a second **Abort** stops the goodbye and sends nothing more (K2MO, 2027-01-01). |
