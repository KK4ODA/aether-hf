//! Presets: the starting points for a profile that ship with every install.
//!
//! A preset is not a profile. A profile is a whole station, and loading one resets every
//! portable setting it does not name to its default ([`crate::profile::Profile::apply`]), so
//! a profile shipped from somebody's station would carry their callsign, sound card, keying
//! port and levels, or blank the operator's. A preset is only the handful of settings that
//! fit a station to one use (which program drives it and how, the bandwidth, the control),
//! as dotted keys, the way `config.set` and Setup's program setups change a station. A
//! profile made from one is the running station with those settings over it: the callsign,
//! the operator's details, the devices, the levels, the rules and the dials stay as they are.
//!
//! The presets are `data/presets.json`, compiled in, so every build has the same ones; the
//! tests here hold each to a setting this version has, that a profile carries, and that
//! merges into a station the configuration file would take.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Config, ConfigError, PttConfig};

/// What the `format` field of the presets file says.
pub const FORMAT: &str = "aether-hf-presets";
/// The shape of the presets file this version reads.
pub const SCHEMA: u32 = 1;

const FILE: &str = include_str!("../data/presets.json");

/// One preset, as the file and the control API hold it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// A stable name for it, for the API: never shown, never changed once shipped.
    pub id: String,
    /// What the panel shows, and the name a profile made from it starts with.
    pub name: String,
    /// The program it is for.
    pub program: String,
    /// What it is for and what the program needs, in a sentence or three.
    pub description: String,
    /// Whether Aether keys the radio itself, by the keying Setup step 2 gives: such a preset
    /// names no keying, since the port behind it is the operator's.
    #[serde(default)]
    pub aether_keys: bool,
    /// The settings it sets, as dotted keys.
    pub changes: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    schema: u32,
    presets: Vec<Preset>,
}

fn parse(text: &str) -> Result<Vec<Preset>, String> {
    let file: File =
        serde_json::from_str(text).map_err(|e| format!("presets.json is malformed: {e}"))?;
    if file.format != FORMAT {
        return Err(format!("presets.json says it is {:?}", file.format));
    }
    if file.schema != SCHEMA {
        return Err(format!("presets.json is schema {}", file.schema));
    }
    Ok(file.presets)
}

/// Every preset, in the order the panel lists them. Empty only if the file compiled in is
/// broken, which the tests refuse.
#[must_use]
pub fn all() -> &'static [Preset] {
    static PRESETS: OnceLock<Vec<Preset>> = OnceLock::new();
    PRESETS.get_or_init(|| parse(FILE).unwrap_or_default())
}

/// The preset with this id.
#[must_use]
pub fn find(id: &str) -> Option<&'static Preset> {
    all().iter().find(|p| p.id == id)
}

impl Preset {
    /// A station with this preset over it: `base` with the preset's settings merged in, and
    /// the keys that changed.
    ///
    /// # Errors
    /// If the merged settings would not work together.
    pub fn over(&self, base: &Config) -> Result<(Config, Vec<String>), ConfigError> {
        let mut config = base.clone();
        let changed = config.merge(&self.changes)?;
        Ok((config, changed))
    }

    /// What the operator still has to do for a station made from this preset to transmit,
    /// when there is something: a preset that has Aether key the radio, over a station that
    /// keys nothing or leaves the key to an external program.
    #[must_use]
    pub fn keying_note(&self, config: &Config) -> Option<String> {
        if !self.aether_keys {
            return None;
        }
        let how = match config.ptt {
            PttConfig::None => "keys nothing yet",
            PttConfig::Host { .. } => "leaves the key to an external program",
            _ => return None,
        };
        Some(format!(
            "{} has Aether key the radio, and this station {how}: choose how Aether keys it \
             in Setup step 2 and save.",
            self.name
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station() -> Config {
        let mut config = Config::parse(crate::config::EXAMPLE).expect("example");
        config
            .merge(&serde_json::json!({
                "callsign": "N0CALL",
                "operator.grid": "FN42",
                "audio.input": "USB Audio CODEC",
                "audio.output": "USB Audio CODEC",
                "audio.tx_level": 0.2,
                "ptt.kind": "cat",
                "ptt.port": "COM3",
                "ptt.protocol": "yaesu",
                "regulatory.profile": "us-fcc-part97",
            }))
            .expect("merge");
        config
    }

    #[test]
    fn the_file_compiled_in_reads() {
        let presets = parse(FILE).expect("presets.json");
        assert_ne!(presets.len(), 0, "presets.json holds no presets");
        assert_eq!(all().len(), presets.len());
    }

    #[test]
    fn ids_and_names_are_unique_and_names_fit_a_profile() {
        let mut ids: Vec<&str> = all().iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all().len(), "two presets share an id");
        let mut names: Vec<String> = all().iter().map(|p| p.name.to_lowercase()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all().len(), "two presets share a name");
        for preset in all() {
            assert!(
                !preset.name.trim().is_empty()
                    && preset.name.chars().count() <= crate::profile::NAME_CHARS,
                "{}'s name does not fit a profile",
                preset.id
            );
            assert!(!preset.description.is_empty(), "{} says nothing", preset.id);
        }
    }

    #[test]
    fn every_setting_a_preset_names_is_one_a_profile_carries() {
        let schema = crate::settings::schema();
        for preset in all() {
            let changes = preset.changes.as_object().expect("changes are an object");
            assert!(!changes.is_empty(), "{} changes nothing", preset.id);
            for (key, value) in changes {
                let setting = schema
                    .iter()
                    .find(|s| &s.key == key)
                    .unwrap_or_else(|| panic!("{}: {key} is not a setting", preset.id));
                assert!(
                    setting.scope.is_portable(),
                    "{}: {key} is this computer's, not a profile's",
                    preset.id
                );
                assert!(
                    crate::settings::fits(key, value, setting.type_),
                    "{}: {key} = {value} is the wrong type",
                    preset.id
                );
                assert_eq!(
                    crate::settings::violation(key, value),
                    None,
                    "{}: {key} = {value}",
                    preset.id
                );
            }
        }
    }

    #[test]
    fn a_preset_carries_nobodys_station() {
        for preset in all() {
            for key in preset.changes.as_object().expect("object").keys() {
                assert!(
                    !(key == "callsign"
                        || key.starts_with("operator.")
                        || key.starts_with("audio.")
                        || key == "ptt.port"
                        || key == "ptt.device"
                        || key.starts_with("regulatory.") && key != "regulatory.control"),
                    "{}: {key} is the operator's to choose",
                    preset.id
                );
            }
            assert_eq!(
                preset.aether_keys,
                !preset
                    .changes
                    .as_object()
                    .expect("object")
                    .contains_key("ptt.kind"),
                "{}: a preset either names its keying or has Aether key by the station's",
                preset.id
            );
        }
    }

    #[test]
    fn every_preset_merges_into_a_station_and_keeps_who_it_is() {
        let base = station();
        for preset in all() {
            let (config, changed) = preset
                .over(&base)
                .unwrap_or_else(|e| panic!("{}: {e}", preset.id));
            config.validate().expect("valid");
            assert_eq!(config.callsign, base.callsign, "{}", preset.id);
            assert_eq!(config.operator, base.operator, "{}", preset.id);
            assert_eq!(config.audio, base.audio, "{}", preset.id);
            assert_eq!(
                config.regulatory.profile, base.regulatory.profile,
                "{}",
                preset.id
            );
            if preset.aether_keys {
                assert_eq!(config.ptt, base.ptt, "{}: the station's keying", preset.id);
            }
            assert!(
                changed.iter().all(|k| preset.changes.get(k).is_some()),
                "{}: changed {changed:?}, more than it names",
                preset.id
            );
            // the profile it makes loads back as the same station
            let profile = crate::profile::Profile::capture(
                &preset.name,
                &config,
                &crate::memories::defaults(),
                None,
                "2026-11-29T00:00:00.000Z",
            );
            let applied = profile.apply(&base, None).expect("loads");
            assert_eq!(applied.config, config, "{}", preset.id);
            assert!(
                applied.invalid.is_empty(),
                "{}: {:?}",
                preset.id,
                applied.invalid
            );
        }
    }

    #[test]
    fn a_preset_that_has_aether_key_says_so_over_a_station_that_keys_nothing() {
        let aether = all().iter().find(|p| p.aether_keys).expect("one");
        assert_eq!(
            aether.keying_note(&station()),
            None,
            "the station keys by CAT"
        );
        let mut silent = station();
        silent
            .merge(&serde_json::json!({ "ptt.kind": "none" }))
            .expect("merge");
        assert!(aether.keying_note(&silent).is_some());
        let program = all().iter().find(|p| !p.aether_keys).expect("one");
        assert_eq!(program.keying_note(&silent), None);
    }

    #[test]
    fn the_varac_preset_is_the_profile_varac_setup_keeps() {
        let varac = find("varac").expect("varac");
        assert_eq!(varac.name, crate::varac::AETHER_PROFILE);
        let changes = crate::varac::aether_changes(crate::varac::Keying::Program, false, false);
        for (key, value) in changes.as_object().expect("object") {
            if key == "regulatory.profile" {
                // the rules are the operator's here; Setup step 5 turns them off when VarAC keys
                continue;
            }
            assert_eq!(varac.changes.get(key), Some(value), "{key}");
        }
    }
}
