//! The bench's settings: who this station is, its radio, and how the app reaches it.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// How the radio is keyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Keying {
    /// The interface keys on the audio; the app keys nothing.
    Vox,
    /// The serial port's RTS line (a Digirig, most interfaces).
    #[default]
    Rts,
    /// The serial port's DTR line.
    Dtr,
}

/// What the operator set, kept in `settings.json` in the app's configuration folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The station's callsign, sent in Morse at the start and end of every run.
    pub callsign: String,
    /// Where it is: "Home", "Stone Mountain".
    pub station: String,
    /// The radio: "TM-D710", "FTM-6000".
    pub radio: String,
    /// How the radio's audio is reached: "DATA jack, 1200 setting".
    pub port_note: String,
    /// Capture device, or the system's default.
    pub input: Option<String>,
    /// Playback device, or the system's default.
    pub output: Option<String>,
    /// How the radio is keyed.
    pub keying: Keying,
    /// The serial port that keys it.
    pub com_port: String,
    /// The sequence: `voice` (through the radio's microphone path) or `flat` (a 9600 port).
    pub profile: String,
    /// Gain on the sequence, dB.
    pub level_db: f64,
    /// The identifier's speed, words per minute.
    pub id_wpm: f64,
    /// Its tone, hertz.
    pub id_tone_hz: f64,
    /// Its level, dBFS RMS.
    pub id_dbfs: f64,
    /// How long Listen records, minutes.
    pub listen_minutes: f64,
    /// Anything the operator wants said in every recording's notes.
    pub notes: String,
    /// The level test's starting level, dBFS RMS.
    pub level_start_dbfs: f64,
    /// An error added to it on purpose, dB: does the test find its way back?
    pub level_error_db: f64,
    /// Each step's length in the level test, milliseconds.
    pub level_step_ms: u32,
    /// Ladders before the probes.
    pub level_ladders: usize,
    /// Probes.
    pub level_probes: usize,
    /// The level this station's own messages go at (the level test's headers are at the level
    /// under test; its reports at this), dBFS RMS.
    pub reply_dbfs: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            callsign: String::new(),
            station: String::new(),
            radio: String::new(),
            port_note: String::new(),
            input: None,
            output: None,
            keying: Keying::Rts,
            com_port: String::new(),
            profile: "voice".into(),
            level_db: 0.0,
            id_wpm: 20.0,
            id_tone_hz: 1200.0,
            id_dbfs: -20.0,
            listen_minutes: 5.0,
            notes: String::new(),
            level_start_dbfs: -25.0,
            level_error_db: 0.0,
            level_step_ms: 250,
            level_ladders: 2,
            level_probes: 10,
            reply_dbfs: -20.0,
        }
    }
}

impl Settings {
    /// Read them, or the defaults when there are none yet or the file does not parse.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Write them.
    ///
    /// # Errors
    /// The folder or the file cannot be written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::files::write_json(path, self)
    }

    /// Whether they are complete enough to transmit, and if not, why.
    ///
    /// # Errors
    /// The sentence that says what is missing.
    pub fn ready_to_transmit(&self) -> Result<(), String> {
        if aetherd::cwid::sent_as(&self.callsign).len() < 3 {
            return Err("Set this station's callsign first: every run identifies with it.".into());
        }
        if self.keying != Keying::Vox && self.com_port.trim().is_empty() {
            return Err("Choose the serial port that keys the radio, or VOX.".into());
        }
        if !(5.0..=25.0).contains(&self.id_wpm) {
            return Err("The ID speed must be 5 to 25 words per minute.".into());
        }
        if !(300.0..=2500.0).contains(&self.id_tone_hz) {
            return Err("The ID tone must be 300 to 2500 Hz.".into());
        }
        if !(-40.0..=-6.0).contains(&self.id_dbfs) {
            return Err("The ID level must be −40 to −6 dBFS.".into());
        }
        if !(-30.0..=12.0).contains(&self.level_db) {
            return Err("The sequence gain must be −30 to +12 dB.".into());
        }
        if !(-50.0..=-6.0).contains(&self.level_start_dbfs)
            || !(-20.0..=20.0).contains(&self.level_error_db)
            || !(-40.0..=-10.0).contains(&self.reply_dbfs)
        {
            return Err(
                "The level test's start must be −50 to −6 dBFS, its error ±20 dB, and the \
                 reply level −40 to −10 dBFS."
                    .into(),
            );
        }
        if !matches!(self.level_step_ms, 120 | 250 | 500)
            || !(1..=4).contains(&self.level_ladders)
            || self.level_probes > 40
        {
            return Err(
                "The level test's steps are 120, 250 or 500 ms, with 1 to 4 ladders \
                        and at most 40 probes."
                    .into(),
            );
        }
        Ok(())
    }

    /// The identification these settings make.
    #[must_use]
    pub fn identity(&self) -> crate::plan::Identity {
        crate::plan::Identity {
            callsign: self.callsign.trim().to_owned(),
            wpm: self.id_wpm,
            tone_hz: self.id_tone_hz,
            // the settings say RMS; the identifier wants a sine's amplitude
            level: 10f64.powf(self.id_dbfs / 20.0) * std::f64::consts::SQRT_2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_transmits_without_a_callsign_and_a_way_to_key() {
        let mut s = Settings::default();
        assert!(s.ready_to_transmit().unwrap_err().contains("callsign"));
        s.callsign = "KK4ODA".into();
        assert!(s.ready_to_transmit().unwrap_err().contains("serial port"));
        s.keying = Keying::Vox;
        assert!(s.ready_to_transmit().is_ok());
        s.id_wpm = 40.0;
        assert!(s.ready_to_transmit().is_err());
    }

    #[test]
    fn an_old_file_missing_a_setting_reads_with_its_default() {
        let s: Settings = serde_json::from_str(r#"{"callsign":"KK4ODA","keying":"dtr"}"#).unwrap();
        assert_eq!(s.keying, Keying::Dtr);
        assert!((s.id_wpm - 20.0).abs() < 1e-9);
        assert_eq!(s.profile, "voice");
    }
}
