# ADR-0168: Recordings written by a thread of their own

**Status:** accepted 2026-12-27 (the author's go on the daily review of 2026-12-26).

## 1. Context

A recording was written from the run loop: every captured block went through a `BufWriter`, and
every 5 s the WAV header was patched and the whole sidecar serialised and written. When the disk
holds a write, the loop holds with it.

On 2026-12-26 at 22:41:49Z KK4ODA-1 (HAM-MiniPC, beta.28) logged a pass of 11 830 ms that
"waited on writing the recording 11 829 ms", and one of 1 969 ms 13 s later. The station fell up to
11.8 s behind the air, dropped 13.3 s of captured audio, dropped three answers as past their slots,
and K2MO's call needed four tries (45 s) where its first had been heard. Earlier cases of the same
wait: K4NWX 5.9 s (2026-12-18), K2MO 275 ms with 0.6 s of audio dropped and K4NWX 566 ms
(2026-12-25). Each is a Windows station; the cause on the disk (an antivirus scan, a busy drive)
was not found, and need not be.

The transmission captures of `[record] tx_audio` were written on the loop too, at each release.

## 2. Pass line

Set before the build:

* With the disk not answering for 15 s, no captured block waits for it more than 50 ms (the test
  holds the disk and measures every 20 ms block; the stall was 11.8 s), no audio is lost, and once
  the disk answers the WAV holds every sample and the sidecar is whole.
* With the disk further behind than the queue holds, the loop still does not wait: the audio that
  does not fit is lost to the recording, never to the radio. The recording keeps its time (silence
  of the lost length in its place) and says what it lost.
* Starting and stopping a recording touch no disk on the loop.

## 3. Decision

`record_writer.rs`: each recording has a thread that makes the folder, creates the WAV, writes the
audio, patches the header and writes the sidecar. The loop queues bytes and the sidecar's document;
a newer sidecar replaces one not yet written. The queue holds at most `BUFFER_S` (60 s) of audio,
5.76 MB at 48 kHz.

* `Recording::captured` asks `Writer::fits`; when the queue is full the block is counted lost. The
  next block that fits first queues the lost length as silence (it costs the queue nothing) and
  records an event `recording_lost` at the time the loss began. The sidecar's `audio.lost_samples`
  is the total, and the Log says the seconds lost when the recording stops.
* A disk that refuses (a full disk, a folder that cannot be made) is a fault the thread reports;
  the next `captured` returns it, and the station stops the recording as before.
* `Recording::close` returns the summary at once and a `Closing` the station polls each pass; a
  failure is logged when it comes. `status.recordings_writing` counts recordings and transmission
  captures whose files are still being written. Debug mode waits for it to be 0 before it zips
  (ADR-0050), and so does `two_daemons.rs` before it reads a sidecar. `Recording::finish` waits, for
  tools and tests.
* A dropped recording (a fault, the daemon stopping) still has its queued audio written, its header
  left as the last patch made it: what a crash left before.
* `TxCapture::finish_in_background` writes a transmission's audio on a thread of its own.

## 4. What it removes and what it leaves

Removed: the loop's disk writes for recordings and transmission captures, and the synchronous
`patch_header`/`write_sidecar` in `record.rs`.

Left: the daemon's log file is still written from the loop (a line at a time, never yet seen in a
slow pass). KK4ODA-1's capture skips are the sound card's own (jumps of its callback timestamps,
ADR-0089) and are not this; a loop stall shows instead as audio dropped behind the air, which this
removes for recordings. The serialisation of the sidecar's document into a `Value` stays on the loop
every 5 s (the formatting and the write moved).
