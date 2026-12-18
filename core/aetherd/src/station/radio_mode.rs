//! The radio's operating mode, kept on the sideband the modem's audio goes out on.
//!
//! A radio left in LSB after a phone contact puts the modem's audio below the dial, mirrored,
//! and hears a station on USB not at all; one left in CW sends a carrier when keyed. On
//! 2026-12-02 the author's home station sat in LSB, and a session from the mobile failed with
//! nothing to say why. Where the keying interface can ask the radio (CAT, rigctld, `FLRig`) the
//! station reads its mode every five seconds while idle, in the background as it reads the dial:
//!
//! - nothing is keyed while the radio reads a mode that does not send the audio on the declared
//!   sideband (`[regulatory] sideband`, USB unless said otherwise): the gate refuses it;
//! - with `[radio] rig_mode` `data` (the default) or `plain`, the station sets the radio back,
//!   to the sideband's data mode (DATA-U, USB-D, PKTUSB) or to USB, and says so; with `check` it
//!   only says so.
//!
//! A radio already on the sideband, data or plain, is left as it is: the station changes the
//! radio only when what it would send reaches nobody.

use super::Station;
use crate::config::RigModeSetting;
use crate::ptt::{ModeWant, Ptt, Readings, RigMode};
use crate::regulatory::Sideband;

/// How often the mode is read while the station is idle, seconds.
pub const MODE_EVERY_S: f64 = 5.0;
/// How long a change asked of the radio may go unanswered before it is asked again: a question
/// asked while another reading is out is not put.
pub const SET_WAIT_S: f64 = 10.0;
/// How long after the radio refused a change it is asked again.
pub const SET_AGAIN_S: f64 = 30.0;

/// The radio's mode as last read, and the changes asked of it.
#[derive(Debug, Default)]
pub(super) struct ModeWatch {
    next_read: f64,
    /// The radio's last word on its mode, and when it was said, on the station's clock.
    last: Option<(f64, RigMode)>,
    /// When a change was asked for whose answer has not come.
    asked_at: Option<f64>,
    /// When the radio last refused a change, and why.
    refused: Option<(f64, String)>,
    /// What the log was last told, so that each state is said once.
    said: Option<String>,
}

impl<P: Ptt> Station<P> {
    /// The sideband the station sends on: the declared one, the upper unless said otherwise.
    pub(super) fn sideband(&self) -> Sideband {
        self.config.regulatory.sideband.unwrap_or(Sideband::Usb)
    }

    /// Whether the air the station runs is FM's: its audio goes out in the radio's FM mode,
    /// not on a sideband.
    fn fm_air(&self) -> bool {
        self.air.link_protocol().is_some()
    }

    /// Whether `mode` sends the air's audio: the declared sideband on HF, an FM mode on FM.
    fn mode_carries(&self, mode: &RigMode) -> bool {
        if self.fm_air() {
            mode.is_fm()
        } else {
            mode.carries(self.sideband())
        }
    }

    /// What the air needs of the radio, for the log: `USB`, `LSB`, or `FM`.
    fn air_mode_name(&self) -> String {
        if self.fm_air() {
            "FM".to_owned()
        } else {
            self.sideband().name().to_uppercase()
        }
    }

    /// The mode the station sets the radio to when it finds it off the sideband; `None` when
    /// it changes nothing (`check`), on the FM air, whose mode the operator sets, and while the
    /// HF air's radio reads an FM mode: an FM radio on the HF air is more likely a radio whose
    /// Air was left at HF than one back from an FM phone contact, and setting it to USB-D on
    /// 2 m would hide that (WC4Y's IC-7100 in FM-D, 2026-12-17).
    fn mode_wanted(&self) -> Option<ModeWant> {
        if self.fm_air() || self.rig_mode.last.as_ref().is_some_and(|(_, m)| m.is_fm()) {
            return None;
        }
        let sideband = self.sideband();
        match self.config.rig_mode {
            RigModeSetting::Data => Some(ModeWant {
                sideband,
                data: true,
            }),
            RigModeSetting::Plain => Some(ModeWant {
                sideband,
                data: false,
            }),
            RigModeSetting::Check => None,
        }
    }

    /// The radio's last reading, while the keying interface can still ask: one put in place of
    /// an interface that could leaves no reading to hold the station to.
    fn last_mode(&self) -> Option<&(f64, RigMode)> {
        self.rig_mode
            .last
            .as_ref()
            .filter(|_| self.ptt.inner().reads_mode())
    }

    /// The radio's mode when its last reading does not send the audio on the sideband.
    pub(super) fn off_sideband(&self) -> Option<&RigMode> {
        self.last_mode()
            .map(|(_, mode)| mode)
            .filter(|mode| !self.mode_carries(mode))
    }

    /// The sideband the gate names in a refusal; `None` on the FM air.
    pub(super) fn refusal_sideband(&self) -> Option<Sideband> {
        (!self.fm_air()).then(|| self.sideband())
    }

    /// Whether the station is setting the radio back: it changes the mode, and the radio has
    /// not refused the last change.
    pub(super) fn fixing_mode(&self) -> bool {
        self.mode_wanted().is_some() && self.rig_mode.refused.is_none()
    }

    /// What of the mode to ask the radio in this pass, the station idle: whether to read it,
    /// and a change. The change is due when the radio reads off the sideband, no change is
    /// waiting for its answer, and the radio has not just refused one.
    pub(super) fn mode_questions(&mut self, now: f64) -> (bool, Option<ModeWant>) {
        if !self.ptt.inner().reads_mode() {
            return (false, None);
        }
        let watch = &self.rig_mode;
        let set = self.mode_wanted().filter(|_| {
            self.off_sideband().is_some()
                && watch.asked_at.is_none_or(|at| now - at >= SET_WAIT_S)
                && watch
                    .refused
                    .as_ref()
                    .is_none_or(|(at, _)| now - at >= SET_AGAIN_S)
        });
        // a change reads the mode back, so it is a reading too
        let read = set.is_none() && now >= watch.next_read;
        let watch = &mut self.rig_mode;
        if read {
            watch.next_read = super::radio_reads::next_due(watch.next_read, now, MODE_EVERY_S);
        }
        if set.is_some() {
            watch.next_read = now + MODE_EVERY_S;
            watch.asked_at = Some(now);
        }
        (read, set)
    }

    /// The mode in a background reading, taken at `at`: kept, put in the recording, and said
    /// when it changes what the station does.
    pub(super) fn keep_mode(&mut self, at: f64, readings: &Readings) {
        let fm = self.fm_air();
        let sideband = self.sideband();
        let carries = move |mode: &RigMode| {
            if fm {
                mode.is_fm()
            } else {
                mode.carries(sideband)
            }
        };
        if let Some(result) = &readings.mode_set {
            let watch = &mut self.rig_mode;
            watch.asked_at = None;
            watch.refused = match (result, &readings.mode) {
                (Err(why), _) => Some((at, why.clone())),
                // a radio that took the command and stayed where it was refused it too
                (Ok(()), Some(mode)) if !carries(mode) => {
                    Some((at, format!("it still reads {}", mode.name)))
                }
                (Ok(()), _) => None,
            };
        }
        let Some(mode) = readings.mode.clone() else {
            return;
        };
        // a reading asked before the last one kept says less than it
        if self.rig_mode.last.as_ref().is_some_and(|(t, _)| at < *t) {
            return;
        }
        if let Some(recording) = &mut self.recording {
            recording.setting(at, "mode", &mode.name);
        }
        let was = self
            .rig_mode
            .last
            .replace((at, mode.clone()))
            .map(|(_, m)| m);
        let side = self.air_mode_name();
        let (key, line) = if carries(&mode) {
            let line = match was.as_ref() {
                Some(was) if !carries(was) && readings.mode_set.is_some() => format!(
                    "the radio was in {}; Aether set it to {}, where its signal goes out",
                    was.name, mode.name
                ),
                Some(was) if !carries(was) => {
                    format!("the radio is in {} again: Aether transmits", mode.name)
                }
                _ => format!("the radio is in {}", mode.name),
            };
            Self::carrying(fm, &mode, line)
        } else {
            let off = format!(
                "the radio is in {}, which does not send the modem's audio on {side}",
                mode.name
            );
            match (self.config.rig_mode, &self.rig_mode.refused) {
                _ if fm => (
                    format!("off {} fm", mode.name),
                    format!("{off}: Aether FM will not transmit until it is set to FM"),
                ),
                _ if mode.is_fm() => (
                    format!("off {} fm on hf", mode.name),
                    format!(
                        "{off}: Aether will not transmit until it is set to {side} or its data \
                         mode. To work FM with this radio, choose FM under Air in Setup step 2"
                    ),
                ),
                (RigModeSetting::Check, _) => (
                    format!("off {} check", mode.name),
                    format!(
                        "{off}: Aether will not transmit until it is set to {side} or its data \
                         mode (Radio mode: Check only)"
                    ),
                ),
                (_, Some((_, why))) => (
                    format!("off {} refused", mode.name),
                    format!(
                        "{off}, and it did not take the change ({why}): Aether will not \
                         transmit until it reads {side}"
                    ),
                ),
                (setting, None) => (
                    format!("off {}", mode.name),
                    format!(
                        "{off}: Aether is setting it to {}",
                        if setting == RigModeSetting::Data {
                            format!("{side}'s data mode")
                        } else {
                            side.clone()
                        }
                    ),
                ),
            }
        };
        if self.rig_mode.said.as_deref() != Some(key.as_str()) {
            self.rig_mode.said = Some(key);
            self.note("radio", &line);
        }
    }

    /// The log's key and line for a mode that carries the air's audio. An Icom in plain FM on
    /// the FM air carries, but may send its microphone: the line says to use FM-D.
    fn carrying(fm: bool, mode: &RigMode, line: String) -> (String, String) {
        if fm && mode.data == Some(false) {
            (
                format!("on {} plain", mode.name),
                format!(
                    "{line}, not its data mode: an Icom in plain FM sends the input its DATA OFF \
                     MOD menu names, often the microphone; put it in FM-D so it sends Aether's \
                     audio"
                ),
            )
        } else {
            (format!("on {}", mode.name), line)
        }
    }

    /// The radio's mode for the panel: its name, whether it sends the audio on the sideband,
    /// the setting, and whether the station is setting it back or the radio refused. `null`
    /// for a keying interface that cannot ask, or before the first answer.
    #[must_use]
    pub fn rig_mode_status(&self) -> serde_json::Value {
        let Some((at, mode)) = self.last_mode() else {
            return serde_json::Value::Null;
        };
        let carries = self.mode_carries(mode);
        serde_json::json!({
            "mode": mode.name,
            "data": mode.data,
            // an FM mode on the HF air: the radio's air may be the one set wrong (WC4Y's IC-7100
            // in FM-D, 2026-12-17)
            "fm": mode.is_fm(),
            "carries": carries,
            // what the air needs: the declared sideband on HF, `fm` on the FM air
            "sideband": if self.fm_air() { "fm".to_owned() } else { self.sideband().name().to_owned() },
            "setting": self.config.rig_mode.name(),
            "fixing": !carries && self.fixing_mode(),
            "refused": self.rig_mode.refused.as_ref().map(|(_, why)| why),
            "read_s_ago": (self.now() - at).max(0.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ptt::{Asked, PttError, mode_from_name};
    use crate::station::StationConfig;

    /// A radio that keeps a mode, read and set in the background as a keying thread does
    /// between keying commands; `takes` says whether it takes a change.
    #[derive(Debug)]
    struct ModeRadio {
        mode: &'static str,
        takes: bool,
        asked: Vec<Asked>,
        answers: Vec<Readings>,
        keyed: bool,
        /// What an Icom's `1A 06` says, put over the mode's own data flag.
        data: Option<bool>,
    }

    impl ModeRadio {
        fn in_mode(mode: &'static str, takes: bool) -> Self {
            Self {
                mode,
                takes,
                asked: Vec::new(),
                answers: Vec::new(),
                keyed: false,
                data: None,
            }
        }
    }

    impl Ptt for ModeRadio {
        fn key(&mut self) -> Result<(), PttError> {
            self.keyed = true;
            Ok(())
        }

        fn unkey(&mut self) -> Result<(), PttError> {
            self.keyed = false;
            Ok(())
        }

        fn describe(&self) -> String {
            "a radio with a mode".to_owned()
        }

        fn reads_mode(&self) -> bool {
            true
        }

        fn request_readings(&mut self, asked: Asked) {
            self.asked.push(asked);
            let mut readings = Readings::none();
            readings.asked = asked;
            if let Some(want) = asked.set_mode {
                readings.mode_set = Some(if self.takes {
                    self.mode = if want.data { "DATA-U" } else { "USB" };
                    Ok(())
                } else {
                    Err("keying: COM6: the radio refused the mode".to_owned())
                });
            }
            if asked.mode || asked.set_mode.is_some() {
                readings.mode = mode_from_name(self.mode).map(|mut mode| {
                    if self.data.is_some() {
                        mode.data = self.data;
                    }
                    mode
                });
            }
            self.answers.push(readings);
        }

        fn take_readings(&mut self) -> Vec<Readings> {
            std::mem::take(&mut self.answers)
        }
    }

    fn station_with(radio: ModeRadio, rig_mode: RigModeSetting) -> Station<ModeRadio> {
        Station::new(
            StationConfig {
                callsign: "W4ODA".to_owned(),
                wait_for_clear: false,
                rig_mode,
                ..StationConfig::default()
            },
            radio,
            1,
        )
    }

    /// Feed `seconds` of silence a tenth of a second at a time, and play what is queued.
    fn listen(station: &mut Station<ModeRadio>, seconds: f64) {
        let tenth = vec![0.0f32; station.config.params.audio_rate / 10];
        let mut out = tenth.clone();
        for _ in 0..(seconds * 10.0).round() as usize {
            station.capture(&tenth).expect("capture");
            station.playback(&mut out).expect("playback");
        }
    }

    fn changes_asked(station: &Station<ModeRadio>) -> usize {
        station
            .ptt
            .inner()
            .asked
            .iter()
            .filter(|a| a.set_mode.is_some())
            .count()
    }

    /// The FM air on a radio keyed by CAT (Phase E, 2026-12-13): the IC-9700 in FM-D sent the
    /// HF check's refusal for every transmission, and `data` would have set it to USB-D. On FM
    /// an FM mode carries, and the station never changes the mode.
    #[test]
    fn on_the_fm_air_an_fm_mode_carries_and_nothing_is_changed() {
        let fm_station = |mode| {
            Station::with_air(
                StationConfig {
                    callsign: "W4ODA".to_owned(),
                    wait_for_clear: false,
                    rig_mode: RigModeSetting::Data,
                    ..StationConfig::default()
                },
                ModeRadio::in_mode(mode, true),
                1,
                Box::new(crate::air::fm::FmAir::new("W4ODA")),
            )
        };
        for mode in ["FM", "FM-D", "DATA-FM", "PKTFM", "FM-N"] {
            let mut station = fm_station(mode);
            listen(&mut station, 6.0);
            assert!(station.off_sideband().is_none(), "{mode}");
            assert_eq!(changes_asked(&station), 0, "{mode}");
            let status = station.rig_mode_status();
            assert_eq!(status["carries"], true, "{mode}");
            assert_eq!(status["sideband"], "fm");
        }
        // a radio left in USB: refused, said, and left for the operator to set
        let mut station = fm_station("USB");
        listen(&mut station, 6.0);
        assert!(station.off_sideband().is_some());
        assert_eq!(changes_asked(&station), 0);
        assert_eq!(station.rig_mode_status()["fixing"], false);
        let events = station.take_events();
        assert!(
            events.iter().any(|e| e
                == "radio:the radio is in USB, which does not send the modem's audio on FM: \
                    Aether FM will not transmit until it is set to FM"),
            "{events:?}"
        );
    }

    /// WC4Y's IC-7100 in FM-D on a radio whose Air was HF (2026-12-17): told to set it to USB,
    /// where he meant to work FM. An FM mode on the HF air is left alone, and the station says
    /// where the FM air is chosen.
    #[test]
    fn an_fm_radio_on_the_hf_air_is_not_changed_and_is_told_where_fm_is() {
        let mut station = station_with(ModeRadio::in_mode("FM-D", true), RigModeSetting::Data);
        listen(&mut station, 6.0);
        assert_eq!(station.ptt.inner().mode, "FM-D");
        assert_eq!(changes_asked(&station), 0);
        assert!(station.off_sideband().is_some());
        let status = station.rig_mode_status();
        assert_eq!(status["fm"], true);
        assert_eq!(status["fixing"], false);
        let events = station.take_events();
        assert!(
            events.iter().any(|e| e.starts_with("radio:")
                && e.ends_with("To work FM with this radio, choose FM under Air in Setup step 2")),
            "{events:?}"
        );
    }

    /// An Icom in plain FM on the FM air carries, so nothing is refused, but it may send its
    /// microphone: said once, so that the operator puts it in FM-D (WC4Y's IC-7100).
    #[test]
    fn an_icom_in_plain_fm_on_the_fm_air_is_told_to_use_fm_d() {
        let fm_station = |mode, data| {
            let mut radio = ModeRadio::in_mode(mode, true);
            radio.data = Some(data);
            Station::with_air(
                StationConfig {
                    callsign: "WC4Y".to_owned(),
                    wait_for_clear: false,
                    ..StationConfig::default()
                },
                radio,
                1,
                Box::new(crate::air::fm::FmAir::new("WC4Y")),
            )
        };
        let mut plain = fm_station("FM", false);
        listen(&mut plain, 12.0);
        assert!(plain.off_sideband().is_none());
        assert_eq!(plain.rig_mode_status()["data"], false);
        let events = plain.take_events();
        let said: Vec<_> = events
            .iter()
            .filter(|e| e.contains("put it in FM-D"))
            .collect();
        assert_eq!(said.len(), 1, "{events:?}");
        let mut data = fm_station("FM-D", true);
        listen(&mut data, 6.0);
        let events = data.take_events();
        assert!(!events.iter().any(|e| e.contains("FM-D so")), "{events:?}");
    }

    #[test]
    fn a_radio_left_in_lsb_is_set_to_the_data_mode_and_said_so() {
        // the author's home station, 2026-12-02: left in LSB after a phone contact, it heard
        // nothing of the mobile's call
        let mut station = station_with(ModeRadio::in_mode("LSB", true), RigModeSetting::Data);
        listen(&mut station, 1.0);
        assert_eq!(station.ptt.inner().mode, "DATA-U");
        assert_eq!(changes_asked(&station), 1, "one change, once");
        let events = station.take_events();
        let said = |line: &str| events.iter().any(|e| e == &format!("radio:{line}"));
        assert!(
            said(
                "the radio is in LSB, which does not send the modem's audio on USB: Aether is \
                 setting it to USB's data mode"
            ),
            "{events:?}"
        );
        assert!(
            said("the radio was in LSB; Aether set it to DATA-U, where its signal goes out"),
            "{events:?}"
        );
        assert!(station.off_sideband().is_none());
        let status = station.rig_mode_status();
        assert_eq!(status["mode"], "DATA-U");
        assert_eq!(status["carries"], true);
        // read every five seconds after, and left alone
        listen(&mut station, 11.0);
        assert_eq!(changes_asked(&station), 1);
        let reads = station.ptt.inner().asked.iter().filter(|a| a.mode).count();
        assert!((3..=4).contains(&reads), "{reads} readings in 12 s");
    }

    #[test]
    fn plain_sets_usb_and_a_radio_already_on_the_sideband_is_left_alone() {
        let mut station = station_with(ModeRadio::in_mode("CW-U", true), RigModeSetting::Plain);
        listen(&mut station, 1.0);
        assert_eq!(station.ptt.inner().mode, "USB");
        // a radio in plain USB is not moved to DATA-U, nor one in DATA-U to USB
        for (mode, setting) in [
            ("USB", RigModeSetting::Data),
            ("DATA-U", RigModeSetting::Plain),
        ] {
            let mut station = station_with(ModeRadio::in_mode(mode, true), setting);
            listen(&mut station, 6.0);
            assert_eq!(station.ptt.inner().mode, mode);
            assert_eq!(changes_asked(&station), 0);
            let events = station.take_events();
            assert!(
                events.contains(&format!("radio:the radio is in {mode}")),
                "{events:?}"
            );
        }
    }

    #[test]
    fn check_only_changes_nothing_and_nothing_is_keyed_in_lsb() {
        let mut station = station_with(ModeRadio::in_mode("LSB", true), RigModeSetting::Check);
        listen(&mut station, 1.0);
        assert_eq!(station.ptt.inner().mode, "LSB");
        assert_eq!(changes_asked(&station), 0);
        let events = station.take_events();
        assert!(
            events.contains(
                &"radio:the radio is in LSB, which does not send the modem's audio on USB: \
                  Aether will not transmit until it is set to USB or its data mode (Radio mode: \
                  Check only)"
                    .to_owned()
            ),
            "{events:?}"
        );
        station.beacon(None).expect("queued");
        listen(&mut station, 1.0);
        assert!(!station.ptt.inner().keyed, "nothing keyed in LSB");
        let refused = station.take_regulatory_reports();
        assert!(
            refused.iter().any(|d| d.code == "radio_mode"
                && d.summary == "TX BLOCKED: the radio is in LSB, not USB"),
            "{refused:?}"
        );
        assert_eq!(station.rig_mode_status()["carries"], false);
        assert_eq!(station.rig_mode_status()["fixing"], false);

        // put right by hand, it transmits again
        station.ptt.inner_mut().mode = "USB";
        listen(&mut station, 5.5);
        let events = station.take_events();
        assert!(
            events.contains(&"radio:the radio is in USB again: Aether transmits".to_owned()),
            "{events:?}"
        );
        assert!(station.off_sideband().is_none());
    }

    #[test]
    fn a_change_the_radio_refuses_is_said_and_asked_again_after_half_a_minute() {
        let mut station = station_with(ModeRadio::in_mode("AM", false), RigModeSetting::Data);
        listen(&mut station, 1.0);
        assert_eq!(changes_asked(&station), 1);
        let events = station.take_events();
        assert!(
            events.contains(
                &"radio:the radio is in AM, which does not send the modem's audio on USB, and it \
                  did not take the change (keying: COM6: the radio refused the mode): Aether \
                  will not transmit until it reads USB"
                    .to_owned()
            ),
            "{events:?}"
        );
        assert!(station.rig_mode_status()["refused"].is_string());
        listen(&mut station, 20.0);
        assert_eq!(changes_asked(&station), 1, "not before half a minute");
        listen(&mut station, 12.0);
        assert_eq!(changes_asked(&station), 2);
        // said once
        let again = station.take_events();
        assert!(!again.iter().any(|e| e.starts_with("radio:")), "{again:?}");
    }

    #[test]
    fn a_keying_interface_that_cannot_ask_is_not_judged() {
        let mut station = Station::new(
            StationConfig {
                callsign: "W4ODA".to_owned(),
                ..StationConfig::default()
            },
            crate::ptt::NullPtt::default(),
            1,
        );
        let tenth = vec![0.0f32; station.config.params.audio_rate / 10];
        for _ in 0..10 {
            station.capture(&tenth).expect("capture");
        }
        assert!(station.rig_mode_status().is_null());
        assert!(station.off_sideband().is_none());
    }
}
