# The upload script: stations' files straight into the project's Google Drive

Any Aether HF station can send its logs and sessions to the project with one button: **Log**
tab → **Send files…** → *Send my files to the Aether project* → **Send**. No email, no
attachment, no code. In **debug mode** (Setup step 5, on by default during the field trials,
ADR-0050) the station does it by itself a minute after each session Winlink Express, Pat or
VarAC runs through it. A recording is uncompressed audio, about 5.8 MB a minute, so a Test
session's zip is past what an email carries anyway. The files land in a folder in the project
owner's Google Drive, and the owner gets an email with a link to each one.

What does it is this small script, running in the owner's Google account. Its address is built
into the panel (`PROJECT_UPLOAD_URL` in `app/ui/app.js`) and is public; nothing secret is in the
Aether program. What keeps a public address harmless is what the script allows: one folder, files
it cannot read back, at most `DAILY_UPLOADS` (80) uploads and `DAILY_BYTES` (8 GB) a day, 400 MB
a file, and an email to the owner for every one.

## Setting it up (once, about ten minutes)

1. Open <https://script.google.com>, signed in to the account whose Drive should receive the
   files, and choose **New project**. Name it *Aether HF uploads*.
2. Replace everything in `Code.gs` with this folder's [`Code.gs`](Code.gs). At the top, check
   `OWNER_CALL` (your callsign) and the daily limits.
3. **Project Settings** (the gear) → tick *Show "appsscript.json" manifest file in editor*. Back
   in the editor, replace `appsscript.json` with this folder's
   [`appsscript.json`](appsscript.json).
4. Pick **setup** in the function list beside *Run*, and press **Run**. Google asks you to
   authorise the script: *Review permissions* → your account → *Advanced* → *Go to Aether HF
   uploads (unsafe)* → *Allow*. Google shows that warning for any script nobody has submitted
   for review; this one is yours. The log shows the new folder, *Aether HF uploads*.
5. **Deploy → New deployment** → the gear beside *Select type* → **Web app**. Set *Execute as*
   to **Me** and *Who has access* to **Anyone**. Press **Deploy** and copy the *Web app URL*.
   It ends in `/exec`, and it goes into `PROJECT_UPLOAD_URL`.
6. Check it from a terminal in the Aether HF folder:

   ```
   python tools/drive_upload/try_upload.py https://script.google.com/macros/s/…/exec
   ```

   It sends a 1 MB test file the way a station does and prints its link. You get an email.
   Delete the test file from the folder if you like.

## Changing the script without changing its address

The address belongs to the *deployment*, not to the code, and every station's panel has it
built in. So after editing `Code.gs`: **Deploy → Manage deployments** → the pencil on the
existing deployment → *Version*: **New version** → **Deploy**. The address stays the same.
(*New deployment* would make a new address, which only a new release of the app could carry.)

## Asking a station for its files

On the panel's **Log** tab: **Send files…** → *Ask a station to send me its files*. Fill in the
station's callsign, how far back, and tick *audio* if you want the recordings. *Write request*
opens an email with a link; you add their address and send it. When they open the link with
Aether HF running, their panel opens the form ready: they press **Send**.

* Sent from the project owner's station (`PROJECT_CALL`), the link asks for the files to the
  project's folder.
* Sent from any other station, the link asks for them by email to the address you give, and
  their panel opens on *Email my files to someone* with it filled in.

A request link from beta.85–87 that names its own upload script and code still works.

## Reading the files back without sharing them

The uploads stay private in your Drive. A Claude session analysing them downloads them through
this same script with a **read key**, so you never change a file's sharing. Once:

1. Paste the current `Code.gs` and deploy a **New version** (above).
2. In the editor pick **makeReadKey**, then Run. Copy the key from the log.
3. Put the key in the Claude environment's settings (the cloud environment menu in the
   session's title bar → *Edit*): under *Network secrets* if offered, otherwise as an
   environment variable, named `AETHER_UPLOAD_READ_KEY`. Never paste it into a chat.

A new session then lists and fetches uploads itself:

```
python tools/fetch_uploads.py list
python tools/fetch_uploads.py get KQ4SAX --extract      # into field/inbox/ (not in git)
```

Without the key the script refuses both requests; with it, it reaches only the files in the
uploads folder. **revokeReadKey** turns reading back off; **makeReadKey** again replaces the key
(the old one stops working at once).

## Moving reviewed uploads to Dropbox

Uploads run about 350 MB a day, so the folder would fill a Drive. The daily session review reads
each day's uploads the next morning, then renames the marker file in the folder,
`reviewed-through <yyyyMMdd-HHmmss>Z.txt`, to the UTC time it has covered.
[`Archive-AetherUploads.ps1`](Archive-AetherUploads.ps1), run on the owner's PC, does the rest:

1. It copies every upload stamped before the marker's time into
   `<drive>:\Users\Facundo\Dropbox (Personal)\Ham Radio\Software\Aether\Recordings\<yyyy-MM>\`,
   whatever the drive letter, and checks each copy by SHA-256.
2. With `-Delete`, it deletes each checked original from Drive. Drive only moves it to the trash,
   which still counts against the storage for 30 days.
3. It asks this script which uploads are in the trash, keeps those with a copy in Dropbox, and
   shows a **Yes**/**No** window before deleting them for good (`purge`).

It needs Google Drive for desktop (My Drive on a drive letter), Dropbox and, for step 3, the
purge key: run **makePurgeKey** in the editor, deploy a new version, and put the key from the log
in `purge-key.txt` beside the script. A file the script does not recognise (no stamp, not a zip,
the subfolders) is left alone. Every run appends to `archive-log.txt` in the Recordings folder.

The first time, run it without `-Delete` and look at the copies:

```
powershell -ExecutionPolicy Bypass -File Archive-AetherUploads.ps1
```

Then make it daily, after the 7:17 review, from a PowerShell window in the script's folder:

```
$run = New-ScheduledTaskAction -Execute powershell.exe -Argument "-ExecutionPolicy Bypass -File `"$PWD\Archive-AetherUploads.ps1`" -Delete"
Register-ScheduledTask -TaskName 'Aether uploads to Dropbox' -Action $run -Trigger (New-ScheduledTaskTrigger -Daily -At 9am)
```

The task runs only while you are signed in, which Drive for desktop and the **Yes**/**No** window
need. A session that needs an archived upload again reads it from Dropbox.

## Watching and stopping it

* **today** (pick it, then Run) logs the day's uploads and bytes against the limits.
* To refuse everything for a while, lower `DAILY_UPLOADS` to 0 and deploy a new version as
  above. To stop it for good, *Deploy → Manage deployments → Archive*; the panel's
  *Send* then fails and says to use email.
* Codes (`makeCodes`, `listCodes`, `revokeCode`) are optional now: an upload that carries one
  must name a known code with uploads left and is counted against it. No release of the panel
  sends one any more.

## What it allows

* Up to `DAILY_UPLOADS` uploads and `DAILY_BYTES` a day (UTC), and 400 MB a file (`MAX_BYTES`).
  Debug mode (ADR-0050) sends every session a host program runs, audio included — about 6 MB
  a minute — so watch the Drive's free space; a free Google account has 15 GB in all.
* Each upload goes into the folder under a name with the time, the sending station and the
  zip's name, and its description says who sent it.
* The emails come from your own account to your own account (Apps Script's daily quota is
  100 for a personal account; past it the files still arrive, without their email).
* The script runs as you, so it can reach your Drive: anybody with the address can put a file
  into that one folder, within the limits, and nothing more. It cannot read, list or delete
  anything.

How it works: `begin` checks the day's limits, asks Google Drive for a *resumable upload*
session for one file in the folder, using your account's authority, and hands the session's
address to the station. The station sends the zip there in 8 MB pieces, picking up where a
dropped connection left off. Then `finish` checks the file is in the folder and emails you.
The station's side is `core/aetherd/src/upload.rs` (`share.upload` in the control API).
