//! The level test's messages on the air, in Aether HF's own frames.
//!
//! Aether FM's waveform is not chosen yet (ADR-0116), so the headers and reports go as one
//! Aether HF data frame each: the 2300 Hz air's rung 8 (BPSK ½, 70 bytes, 1.05 s), which
//! decodes at −1.8 dB on an AWGN channel and passes an FM radio's audio band. The frames are
//! the daemon's, bit for bit, through `aether-phy`.

use aether_phy::{
    AudioToBaseband, BasebandToAudio, Modem, StreamingReceiver, WaveformParams, modes::AirInterface,
};

/// The rung the messages go at.
pub const RUNG: usize = 8;

/// Makes the audio of one message frame.
pub struct Framer {
    params: WaveformParams,
    modem: Modem,
}

impl Default for Framer {
    fn default() -> Self {
        let params = WaveformParams::default();
        Self {
            modem: Modem::new(params, false),
            params,
        }
    }
}

impl Framer {
    /// The bytes one frame carries.
    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.modem.rung_payload_bytes(RUNG)
    }

    /// The frame's audio at 48 kHz, at `level_dbfs` RMS.
    ///
    /// # Errors
    /// The payload is the wrong length.
    pub fn render(&mut self, payload: &[u8], level_dbfs: f64) -> Result<Vec<f32>, String> {
        let baseband = self
            .modem
            .rung_burst(payload, RUNG, 0)
            .map_err(|e| format!("{e:?}"))?;
        let mut audio = BasebandToAudio::new(self.params);
        let mut out = audio.process(&baseband);
        out.extend(audio.flush());
        let rms = (out.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>()
            / out.len().max(1) as f64)
            .sqrt();
        let gain = 10f64.powf(level_dbfs / 20.0) / rms.max(1e-12);
        Ok(out.iter().map(|v| (f64::from(*v) * gain) as f32).collect())
    }
}

/// A frame heard, with roughly where it ended in the audio that was fed.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// Its payload.
    pub payload: Vec<u8>,
    /// About where it ended, in samples of the audio fed since the listener started. The
    /// level test searches around it for what follows.
    pub end: usize,
}

/// Hears message frames in a station's captured audio.
pub struct Listener {
    to_baseband: AudioToBaseband,
    receiver: StreamingReceiver,
    air: AirInterface,
    factor: usize,
    delay: usize,
}

impl Default for Listener {
    fn default() -> Self {
        let params = WaveformParams::default();
        let to_baseband = AudioToBaseband::new(params);
        let delay = to_baseband.rx_delay_samples();
        Self {
            to_baseband,
            receiver: StreamingReceiver::new(params, 6.0, false),
            air: aether_phy::modes::air_interface(params),
            factor: params.resample_factor(),
            delay,
        }
    }
}

impl Listener {
    /// Feed captured audio; the frames that decoded in it.
    pub fn feed(&mut self, audio: &[f32]) -> Vec<Heard> {
        let baseband = self.to_baseband.process(audio);
        self.receiver
            .feed(&baseband)
            .into_iter()
            .filter_map(|frame| {
                let payload = frame.payload?;
                let end = (frame.frame.start() + frame.frame.samples(&self.air)) * self.factor
                    + self.delay;
                Some(Heard { payload, end })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_rendered_here_is_heard_here_where_it_ends() {
        let mut framer = Framer::default();
        assert!(framer.payload_bytes() >= 60, "{}", framer.payload_bytes());
        let payload: Vec<u8> = (0..framer.payload_bytes()).map(|i| i as u8).collect();
        let frame = framer.render(&payload, -20.0).unwrap();
        let rms =
            (frame.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / frame.len() as f64).sqrt();
        assert!((20.0 * rms.log10() + 20.0).abs() < 0.01);
        let lead = 30_000;
        let mut audio = vec![0.0f32; lead];
        audio.extend(&frame);
        audio.extend(vec![0.0f32; 48_000]);
        let mut listener = Listener::default();
        let mut heard = Vec::new();
        for block in audio.chunks(960) {
            heard.extend(listener.feed(block));
        }
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].payload, payload);
        let true_end = lead + frame.len();
        assert!(
            heard[0].end.abs_diff(true_end) < 2_400,
            "{} against {true_end}",
            heard[0].end
        );
    }
}
