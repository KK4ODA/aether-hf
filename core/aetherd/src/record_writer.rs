//! The thread that writes a recording to disk (ADR-0168).
//!
//! A recording used to be written from the run loop. On 2026-12-26 KK4ODA-1's disk held one
//! write for 11.8 s: the station fell 11.8 s behind the air, threw away 13.3 s of captured audio,
//! dropped three answers past their slots, and K2MO's call took four tries. K2MO (275 ms) and
//! K4NWX (566 ms, 5.9 s) had shown the same on 12-18 and 12-25.
//!
//! The loop now only hands bytes to a queue, which this thread writes: the WAV, its header
//! patched every few seconds, and the sidecar, serialised here. The queue holds at most a set
//! amount of audio ([`BUFFER_S`] seconds). When the disk is slower than that, the radio side
//! wins: the loop drops the audio that does not fit and the recording gets as much silence in
//! its place, so it keeps time, and says what it lost ([`crate::record::Recording`]).

use std::{
    collections::VecDeque,
    fs::File,
    io::{BufWriter, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use serde_json::Value;

/// Seconds of audio the queue holds while the disk does not write: 60 s at 48 kHz is 5.76 MB.
/// A disk held 15 s, the pass line, loses nothing; KK4ODA-1's 11.8 s would have lost nothing.
pub const BUFFER_S: f64 = 60.0;

/// One piece of work for the thread, in order.
enum Job {
    /// 16-bit samples, little-endian.
    Audio(Vec<u8>),
    /// This many samples of silence, in place of audio the queue had no room for.
    Silence(u64),
    /// Patch the WAV header to the samples written so far.
    Header,
}

/// How the recording ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// Still running.
    Running,
    /// Dropped without a finish: write what is queued and flush, as a crash would leave it.
    Abandon,
    /// Finished: write what is queued, patch the header, write the last sidecar.
    Finish,
}

struct Queue {
    jobs: VecDeque<Job>,
    /// Bytes of audio in `jobs`.
    audio_bytes: usize,
    /// The newest sidecar not yet written: an older one is replaced, never queued behind it.
    sidecar: Option<Value>,
    end: End,
    /// What went wrong; nothing is written after it.
    fault: Option<String>,
    /// The thread has written everything it will.
    done: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The loop's end of a recording's writer.
pub struct Writer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// Most bytes of audio the queue holds.
    limit: usize,
}

impl std::fmt::Debug for Writer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Writer")
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

/// A finished recording whose files may still be being written.
pub struct Closing {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    wav: PathBuf,
}

impl std::fmt::Debug for Closing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Closing")
            .field("wav", &self.wav)
            .finish_non_exhaustive()
    }
}

impl Writer {
    /// Start the thread: it makes `dir`, creates the WAV with an empty header and writes jobs
    /// as they come. `limit` is the most bytes of audio the queue holds. `pause`, for tests,
    /// is held around every write to stand in for a disk that does not answer.
    ///
    /// # Errors
    /// If the thread cannot be started.
    pub fn start(
        dir: &Path,
        wav: &Path,
        sidecar: &Path,
        sample_rate: u32,
        limit: usize,
        pause: Option<Arc<Mutex<()>>>,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                jobs: VecDeque::new(),
                audio_bytes: 0,
                sidecar: None,
                end: End::Running,
                fault: None,
                done: false,
            }),
            changed: Condvar::new(),
        });
        let work = Work {
            shared: Arc::clone(&shared),
            dir: dir.to_path_buf(),
            wav: wav.to_path_buf(),
            sidecar: sidecar.to_path_buf(),
            sample_rate,
            pause,
        };
        let thread = std::thread::Builder::new()
            .name("recording".into())
            .spawn(move || work.run())?;
        Ok(Self {
            shared,
            thread: Some(thread),
            limit,
        })
    }

    /// What went wrong on the disk, if anything: the recording is lost from there on.
    #[must_use]
    pub fn fault(&self) -> Option<String> {
        self.shared.lock().fault.clone()
    }

    /// Whether `bytes` of audio fit in the queue now.
    #[must_use]
    pub fn fits(&self, bytes: usize) -> bool {
        self.shared.lock().audio_bytes + bytes <= self.limit
    }

    /// Queue audio. A queue past its limit takes it anyway; the caller asks [`Writer::fits`]
    /// first.
    pub fn audio(&self, bytes: Vec<u8>) {
        let mut queue = self.shared.lock();
        if queue.fault.is_some() {
            // written nowhere; the loop learns of the fault from `fault`
            return;
        }
        queue.audio_bytes += bytes.len();
        queue.jobs.push_back(Job::Audio(bytes));
        drop(queue);
        self.shared.changed.notify_one();
    }

    /// Queue silence: it costs the queue nothing, the thread writes the zeros.
    pub fn silence(&self, samples: u64) {
        self.push(Job::Silence(samples));
    }

    /// Patch the header to what is written so far, and write `sidecar` after it.
    pub fn checkpoint(&self, sidecar: Value) {
        let mut queue = self.shared.lock();
        queue.jobs.push_back(Job::Header);
        queue.sidecar = Some(sidecar);
        drop(queue);
        self.shared.changed.notify_one();
    }

    /// Write `sidecar` when the queue reaches it.
    pub fn sidecar(&self, sidecar: Value) {
        self.shared.lock().sidecar = Some(sidecar);
        self.shared.changed.notify_one();
    }

    /// End the recording with `sidecar` as its last word. Nothing waits for the disk.
    #[must_use]
    pub fn close(mut self, sidecar: Value, wav: &Path) -> Closing {
        let mut queue = self.shared.lock();
        queue.sidecar = Some(sidecar);
        queue.end = End::Finish;
        drop(queue);
        self.shared.changed.notify_one();
        Closing {
            shared: Arc::clone(&self.shared),
            thread: self.thread.take(),
            wav: wav.to_path_buf(),
        }
    }

    /// Drop the recording and wait for the thread to write what it holds, as a crash after the
    /// last patch would leave the files.
    #[cfg(test)]
    pub fn abandon_and_wait(mut self) {
        self.end(End::Abandon);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    fn push(&self, job: Job) {
        self.shared.lock().jobs.push_back(job);
        self.shared.changed.notify_one();
    }

    fn end(&self, end: End) {
        self.shared.lock().end = end;
        self.shared.changed.notify_one();
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // a recording dropped unfinished (a fault, the daemon stopping): the thread writes what
        // is queued and ends; nobody waits for it
        if self.thread.is_some() {
            self.end(End::Abandon);
        }
    }
}

impl Closing {
    /// The WAV being finished.
    #[must_use]
    pub fn wav(&self) -> &Path {
        &self.wav
    }

    /// `None` while the thread still writes; then how it went, once.
    pub fn poll(&mut self) -> Option<std::io::Result<()>> {
        let queue = self.shared.lock();
        if !queue.done {
            return None;
        }
        let fault = queue.fault.clone();
        drop(queue);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        Some(fault.map_or(Ok(()), |f| Err(std::io::Error::other(f))))
    }

    /// Wait up to `limit` for the files; `None` if they are still being written.
    pub fn wait_for(&mut self, limit: Duration) -> Option<std::io::Result<()>> {
        let until = Instant::now() + limit;
        let mut queue = self.shared.lock();
        while !queue.done {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            queue = self
                .shared
                .changed
                .wait_timeout(queue, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        drop(queue);
        self.poll()
    }
}

/// The thread's side.
struct Work {
    shared: Arc<Shared>,
    dir: PathBuf,
    wav: PathBuf,
    sidecar: PathBuf,
    sample_rate: u32,
    pause: Option<Arc<Mutex<()>>>,
}

/// What the thread takes from the queue next.
enum Next {
    Job(Job),
    Sidecar(Value),
    End(End),
}

impl Work {
    fn run(self) {
        let result = self.write();
        let mut queue = self.shared.lock();
        if let Err(error) = result {
            queue.fault = Some(error.to_string());
            queue.jobs.clear();
            queue.audio_bytes = 0;
        }
        queue.done = true;
        drop(queue);
        self.shared.changed.notify_all();
    }

    fn hold(&self) {
        if let Some(pause) = &self.pause {
            drop(
                pause
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
        }
    }

    fn write(&self) -> std::io::Result<()> {
        self.hold();
        std::fs::create_dir_all(&self.dir)?;
        let mut file = BufWriter::new(File::create(&self.wav)?);
        file.write_all(&crate::record::wav_header(self.sample_rate, 0))?;
        let mut samples: u64 = 0;
        loop {
            let next = {
                let mut queue = self.shared.lock();
                loop {
                    if let Some(job) = queue.jobs.pop_front() {
                        if let Job::Audio(bytes) = &job {
                            queue.audio_bytes -= bytes.len();
                        }
                        break Next::Job(job);
                    }
                    if let Some(sidecar) = queue.sidecar.take() {
                        if queue.end == End::Finish {
                            // the last word goes after the header's last patch
                            queue.sidecar = Some(sidecar);
                            break Next::End(End::Finish);
                        }
                        break Next::Sidecar(sidecar);
                    }
                    if queue.end != End::Running {
                        break Next::End(queue.end);
                    }
                    queue = self
                        .shared
                        .changed
                        .wait(queue)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            };
            self.hold();
            match next {
                Next::Job(Job::Audio(bytes)) => {
                    file.write_all(&bytes)?;
                    samples += bytes.len() as u64 / 2;
                }
                Next::Job(Job::Silence(n)) => {
                    let zeros = [0u8; 4096];
                    let mut left = n * 2;
                    while left > 0 {
                        let take = left.min(zeros.len() as u64) as usize;
                        file.write_all(&zeros[..take])?;
                        left -= take as u64;
                    }
                    samples += n;
                }
                Next::Job(Job::Header) => patch(&mut file, self.sample_rate, samples)?,
                Next::Sidecar(document) => write_sidecar(&self.sidecar, &document)?,
                Next::End(End::Finish) => {
                    patch(&mut file, self.sample_rate, samples)?;
                    file.flush()?;
                    let last = self.shared.lock().sidecar.take();
                    if let Some(document) = last {
                        write_sidecar(&self.sidecar, &document)?;
                    }
                    return Ok(());
                }
                Next::End(_) => {
                    file.flush()?;
                    return Ok(());
                }
            }
        }
    }
}

fn patch(file: &mut BufWriter<File>, sample_rate: u32, samples: u64) -> std::io::Result<()> {
    file.flush()?;
    let inner = file.get_mut();
    inner.seek(SeekFrom::Start(0))?;
    inner.write_all(&crate::record::wav_header(sample_rate, samples))?;
    inner.seek(SeekFrom::End(0))?;
    Ok(())
}

/// Written beside and renamed over, so a reader never sees half a document.
fn write_sidecar(path: &Path, document: &Value) -> std::io::Result<()> {
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, serde_json::to_string_pretty(document)?)?;
    std::fs::rename(&temporary, path)
}
