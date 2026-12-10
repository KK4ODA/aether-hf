//! The recordings folder: WAV files as they are written, the JSON beside each, and which of
//! them have been sent to the project.
//!
//! Everything lives under one folder the operator can find (`Documents\Aether FM Bench`): a
//! test run at the mountain is driven over Remote Desktop, and a file the operator cannot
//! find is a file nobody sends.

use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;

/// A 16-bit mono PCM WAV written as samples arrive; the sizes are patched in at the end, and
/// a file whose writer died before that still reads (`aetherd::record::read_wav` takes a
/// short header as "to the end of the file").
pub struct WavWriter {
    out: BufWriter<File>,
    frames: u32,
    peak: f32,
    sum_squares: f64,
}

impl WavWriter {
    /// Create the file and write its header.
    ///
    /// # Errors
    /// The file cannot be created.
    pub fn create(path: &Path, rate: u32) -> std::io::Result<Self> {
        let mut out = BufWriter::new(File::create(path)?);
        let header = header(rate, 0);
        out.write_all(&header)?;
        Ok(Self {
            out,
            frames: 0,
            peak: 0.0,
            sum_squares: 0.0,
        })
    }

    /// Append samples, ±1.0 full scale, clipped there.
    ///
    /// # Errors
    /// The disk refuses them.
    pub fn write(&mut self, samples: &[f32]) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for &x in samples {
            self.peak = self.peak.max(x.abs());
            self.sum_squares += f64::from(x) * f64::from(x);
            let v = (x.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        self.frames = self.frames.saturating_add(samples.len() as u32);
        self.out.write_all(&bytes)
    }

    /// Seconds written so far.
    #[must_use]
    pub fn seconds(&self, rate: u32) -> f64 {
        f64::from(self.frames) / f64::from(rate)
    }

    /// The loudest sample and the RMS, in dBFS (a full-scale sine is −3 dBFS RMS).
    #[must_use]
    pub fn levels_dbfs(&self) -> (f64, f64) {
        let peak = 20.0 * f64::from(self.peak.max(1e-9)).log10();
        let mean = self.sum_squares / f64::from(self.frames.max(1));
        (peak, 10.0 * mean.max(1e-18).log10())
    }

    /// Patch the sizes into the header and close the file.
    ///
    /// # Errors
    /// The disk refuses the last write.
    pub fn finish(mut self, rate: u32) -> std::io::Result<()> {
        self.out.flush()?;
        let mut file = self
            .out
            .into_inner()
            .map_err(std::io::IntoInnerError::into_error)?;
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header(rate, self.frames))?;
        file.flush()
    }
}

fn header(rate: u32, frames: u32) -> [u8; 44] {
    let data = frames.saturating_mul(2);
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&data.saturating_add(36).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// The time now as `YYYYMMDD-HHMMSS`, UTC: what every file name starts with.
#[must_use]
pub fn stamp_now() -> String {
    aetherd::share::stamp(now_ms())
}

/// Milliseconds since 1970, UTC.
#[must_use]
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The time now in RFC 3339, UTC.
#[must_use]
pub fn rfc3339_now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// A callsign made safe for a file name.
#[must_use]
pub fn safe(callsign: &str) -> String {
    let s: String = callsign
        .trim()
        .to_ascii_uppercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "NOCALL".into() } else { s }
}

/// Write `value` as pretty JSON.
///
/// # Errors
/// The file cannot be written.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    std::fs::write(path, text + "\n")
}

/// A file in the recordings folder, as the window lists it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Listed {
    /// Its name.
    pub name: String,
    /// Bytes.
    pub bytes: u64,
    /// Whether it has gone to the project.
    pub sent: bool,
}

/// The name of the file that lists what has been sent.
const SENT: &str = "sent.json";

/// What has been sent, by name.
#[must_use]
pub fn sent(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(SENT))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Mark `names` as sent.
///
/// # Errors
/// The list cannot be written.
pub fn mark_sent(dir: &Path, names: &[String]) -> std::io::Result<()> {
    let mut all = sent(dir);
    for n in names {
        if !all.contains(n) {
            all.push(n.clone());
        }
    }
    write_json(&dir.join(SENT), &all)
}

/// The recordings and their notes, newest first.
#[must_use]
pub fn list(dir: &Path) -> Vec<Listed> {
    let sent = sent(dir);
    let mut out: Vec<Listed> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| e.path().is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let ext = Path::new(&name)
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase());
                    let keep = matches!(ext.as_deref(), Some("wav" | "json")) && name != SENT;
                    keep.then(|| Listed {
                        bytes: e.metadata().map_or(0, |m| m.len()),
                        sent: sent.contains(&name),
                        name,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}

/// The files not yet sent, oldest first, up to `limit` bytes (at least one file).
#[must_use]
pub fn unsent(dir: &Path, limit: u64) -> Vec<PathBuf> {
    let mut files = list(dir);
    files.reverse();
    let mut total = 0u64;
    let mut out = Vec::new();
    for f in files.into_iter().filter(|f| !f.sent) {
        if !out.is_empty() && total + f.bytes > limit {
            break;
        }
        total += f.bytes;
        out.push(dir.join(f.name));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fm-bench-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_wav_written_here_reads_back_as_the_daemon_reads_one() {
        let dir = scratch("wav");
        let path = dir.join("a.wav");
        let mut w = WavWriter::create(&path, 48_000).unwrap();
        let x: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        w.write(&x[..1000]).unwrap();
        w.write(&x[1000..]).unwrap();
        let (peak, _) = w.levels_dbfs();
        assert!((peak - 20.0 * 0.5f64.log10()).abs() < 0.01);
        w.finish(48_000).unwrap();
        let back = aetherd::record::read_wav(&path).unwrap();
        assert_eq!(back.sample_rate, 48_000);
        assert_eq!(back.samples.len(), 4800);
        assert!((back.samples[123] - x[123]).abs() < 1e-4);
    }

    #[test]
    fn what_was_sent_is_remembered_and_left_out_next_time() {
        let dir = scratch("sent");
        for name in [
            "20261210-100000Z_A_listen.wav",
            "20261210-100000Z_A_listen.json",
        ] {
            std::fs::write(dir.join(name), b"0123456789").unwrap();
        }
        std::fs::write(dir.join("20261210-110000Z_A_listen.wav"), b"01234").unwrap();
        assert_eq!(unsent(&dir, 1_000).len(), 3);
        assert_eq!(unsent(&dir, 20).len(), 2, "the oldest first, to the limit");
        assert_eq!(unsent(&dir, 1).len(), 1, "at least one");
        mark_sent(&dir, &["20261210-100000Z_A_listen.wav".into()]).unwrap();
        let left = unsent(&dir, 1_000);
        assert_eq!(left.len(), 2);
        assert!(list(&dir).iter().any(|f| f.sent));
        assert!(!list(&dir).iter().any(|f| f.name == SENT));
    }

    #[test]
    fn a_callsign_becomes_a_safe_file_name() {
        assert_eq!(safe(" kk4oda-1 "), "KK4ODA-1");
        assert_eq!(safe("W4/G4ABC"), "W4_G4ABC");
        assert_eq!(safe(""), "NOCALL");
    }
}
