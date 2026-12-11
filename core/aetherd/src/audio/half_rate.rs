//! The device boundary only: 24 kHz audio and the modem's unchanged 48 kHz clock.

use aether_phy::fir::{firwin_lowpass, kaiser_beta};

const TAPS: usize = 129;

/// Full FIR support, rather than just group delay, keeps the key down through the tail.
pub(super) const TAIL_S: f64 = (TAPS - 1) as f64 / 48_000.0;
pub(super) const DELAY_S: f64 = ((TAPS - 1) / 2) as f64 / 48_000.0;

/// A causal, streaming FIR. Storage and taps are allocated before starting the callbacks.
/// The 10.5 kHz cutoff leaves a transition band below the device's 12 kHz Nyquist limit;
/// the modem's audio passband is below 3 kHz. No waveform parameters change.
#[derive(Debug)]
pub(super) struct HalfRate {
    taps: Vec<f64>,
    history: [f32; TAPS],
    next: usize,
}

impl HalfRate {
    pub(super) fn new() -> Self {
        Self {
            taps: firwin_lowpass(TAPS, 10_500.0, 48_000.0, kaiser_beta(80.0)),
            history: [0.0; TAPS],
            next: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.history.fill(0.0);
        self.next = 0;
    }

    fn push(&mut self, sample: f32) {
        self.history[self.next] = sample;
        self.next = (self.next + 1) % TAPS;
    }

    fn output(&self) -> f32 {
        let mut index = self.next;
        let mut sum = 0.0;
        for &tap in &self.taps {
            index = if index == 0 { TAPS - 1 } else { index - 1 };
            sum += tap * f64::from(self.history[index]);
        }
        sum as f32
    }

    /// Zero insertion followed by reconstruction, with unity passband gain.
    pub(super) fn up(&mut self, sample: f32) -> [f32; 2] {
        self.push(sample);
        let first = 2.0 * self.output();
        self.push(0.0);
        [first, 2.0 * self.output()]
    }

    /// Filter before decimating. Pairs are taken from the modem queue, never callback
    /// chunks, so odd-sized modem writes preserve the phase across device callbacks.
    pub(super) fn down(&mut self, pair: [f32; 2]) -> f32 {
        self.push(pair[0]);
        self.push(pair[1]);
        self.output()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, frequency: f64, count: usize) -> Vec<f32> {
        (0..count)
            .map(|i| (std::f64::consts::TAU * frequency * i as f64 / rate).sin() as f32)
            .collect()
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    #[test]
    fn dax_round_trip_preserves_modem_audio_and_filter_delay() {
        for frequency in [125.0, 1500.0, 2875.0] {
            let source = tone(48_000.0, frequency, 48_000);
            let mut tx = HalfRate::new();
            let mut rx = HalfRate::new();
            let back: Vec<_> = source
                .chunks_exact(2)
                .flat_map(|p| rx.up(tx.down([p[0], p[1]])))
                .collect();
            // TX decimates the odd phase; the two 64-sample group delays total 127
            // samples in the reconstructed stream with that phase convention.
            let error: Vec<_> = back[512..]
                .iter()
                .zip(&source[512 - 127..])
                .map(|(&actual, &expected)| actual - expected)
                .collect();
            assert!(rms(&error) < 0.0001, "{frequency} Hz: {}", rms(&error));
        }
    }

    #[test]
    fn decimation_rejects_audio_above_the_device_nyquist_limit() {
        for frequency in [12_000.0, 15_000.0, 20_000.0] {
            let mut filter = HalfRate::new();
            let out: Vec<_> = tone(48_000.0, frequency, 24_000)
                .chunks_exact(2)
                .map(|p| filter.down([p[0], p[1]]))
                .collect();
            assert!(rms(&out[256..]) < 0.0001, "alias at {frequency} Hz");
        }
    }

    #[test]
    fn interpolation_has_unity_gain_and_suppresses_the_image() {
        let mut filter = HalfRate::new();
        let out: Vec<_> = tone(24_000.0, 1500.0, 12_000)
            .iter()
            .flat_map(|&sample| filter.up(sample))
            .collect();
        let amplitude = |frequency: f64| {
            let samples = &out[512..];
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &sample) in samples.iter().enumerate() {
                let angle = std::f64::consts::TAU * frequency * i as f64 / 48_000.0;
                re += f64::from(sample) * angle.cos();
                im += f64::from(sample) * angle.sin();
            }
            2.0 * re.hypot(im) / samples.len() as f64
        };
        assert!((amplitude(1500.0) - 1.0).abs() < 0.001);
        assert!(amplitude(22_500.0) < 0.0001);
        filter.reset();
        assert_eq!(filter.up(0.0).map(f32::to_bits), [0.0_f32.to_bits(); 2]);
    }
}
