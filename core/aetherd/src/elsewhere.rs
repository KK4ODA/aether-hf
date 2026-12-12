//! Another program playing on this station's output device (ADR-0150).
//!
//! A radio shared by several programs (Aether beside VARA FM and a packet modem on a Winlink
//! gateway, Aether beside `VarAC` or linbpq's other modems) has one sound card. Each program keys
//! the radio its own way, and Windows mixes whatever each plays. While another program
//! transmits, the radio's receive audio goes quiet, so a busy detector that listens reads the
//! channel as clear. What that program plays still passes through the card's output, and
//! Windows lets a program capture that output (WASAPI loopback). Audio there that this station
//! did not play is another program transmitting: this station keys nothing until it has
//! stopped.
//!
//! Sans clock: times are seconds on any one clock the caller keeps.

/// The peak a loopback block must reach to be someone's audio: -60 dBFS. Windows' mixer
/// delivers exact zeros when nothing plays, and a modem plays at -30 to -6 dBFS.
pub const LOUD: f32 = 1e-3;

/// How long after this station's own audio has left the device a loud loopback block is still
/// taken as its own: the mixer and the loopback capture run a period or two behind the
/// playback callback that wrote it.
pub const OWN_MARGIN_S: f64 = 0.4;

/// How long after another program's audio was last heard this station still keys nothing:
/// that program's key tail, which outlasts its audio.
pub const HOLD_S: f64 = 0.5;

/// What the output device carried, and whose it was.
#[derive(Debug, Default, Clone, Copy)]
pub struct Elsewhere {
    /// When this station's own audio, written so far, will have left the device.
    own_until: Option<f64>,
    /// When another program's audio was last heard in the device's output.
    heard_at: Option<f64>,
}

impl Elsewhere {
    /// This station wrote audio that is not silence; it leaves the device by `until`.
    pub fn own(&mut self, until: f64) {
        self.own_until = Some(self.own_until.map_or(until, |was| was.max(until)));
    }

    /// A block of the device's output, captured at `at`.
    pub fn mix(&mut self, at: f64, samples: &[f32]) {
        let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
        if peak <= LOUD {
            return;
        }
        if self
            .own_until
            .is_some_and(|until| at <= until + OWN_MARGIN_S)
        {
            return;
        }
        self.heard_at = Some(at);
    }

    /// When another program's audio was last heard.
    #[must_use]
    pub const fn heard_at(&self) -> Option<f64> {
        self.heard_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_a_whisper_are_nobodys() {
        let mut seen = Elsewhere::default();
        seen.mix(1.0, &[0.0; 480]);
        seen.mix(1.01, &[LOUD / 2.0; 480]);
        assert_eq!(seen.heard_at(), None);
    }

    #[test]
    fn audio_this_station_did_not_play_is_another_programs() {
        let mut seen = Elsewhere::default();
        seen.mix(2.0, &[0.0, 0.2, -0.3]);
        assert_eq!(seen.heard_at(), Some(2.0));
        seen.mix(2.5, &[0.0; 3]);
        assert_eq!(seen.heard_at(), Some(2.0), "silence after it moves nothing");
    }

    #[test]
    fn this_stations_own_audio_and_its_margin_are_its_own() {
        let mut seen = Elsewhere::default();
        seen.own(10.0);
        seen.own(9.0);
        seen.mix(10.0, &[0.5; 4]);
        seen.mix(10.0 + OWN_MARGIN_S, &[0.5; 4]);
        assert_eq!(seen.heard_at(), None);
        seen.mix(10.0 + OWN_MARGIN_S + 0.01, &[0.5; 4]);
        assert_eq!(seen.heard_at(), Some(10.0 + OWN_MARGIN_S + 0.01));
    }
}
