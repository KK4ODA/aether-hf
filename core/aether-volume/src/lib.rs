//! The operating system's own volume of a sound card (the roadmap's P10-7).
//!
//! Windows keeps a volume for every sound card, apart from the level a program plays at, and
//! resets a USB codec's to its default after an update or a replug: a station whose drive was
//! right yesterday then transmits 10 dB hot or cold, and nothing in the audio says why. Aether
//! reads that volume to remember it and to notice when it moves, and sets it back only when the
//! operator says so.
//!
//! On Windows the volume is the endpoint's `IAudioEndpointVolume`, reached through COM. Every
//! COM call is `unsafe` in Rust, which the workspace forbids elsewhere; this crate is the one
//! place it is allowed, and every `unsafe` block below is a COM call whose interface was just
//! obtained from the system in the same function. Elsewhere every call answers
//! [`Error::Unsupported`].
//!
//! A device is named as cpal names it on Windows: the endpoint's friendly name, such as
//! `Speakers (USB Audio CODEC)`.

use std::fmt;

/// Which side of a sound card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// What the computer plays: the radio's transmit audio.
    Playback,
    /// What the computer records: the radio's receive audio.
    Recording,
}

/// A sound card's volume as the operating system holds it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// The slider as Windows' Sound settings show it, 0 to 1 (0.30 is "30").
    pub scalar: f32,
    /// The same volume in decibels, as the driver states it.
    pub db: f32,
    /// Whether the device is muted.
    pub muted: bool,
    /// The driver's least volume, dB.
    pub min_db: f32,
    /// The driver's greatest volume, dB.
    pub max_db: f32,
}

/// Why a volume could not be read or set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// This operating system's volume is not read here.
    Unsupported,
    /// No active device of that name and direction.
    NotFound(String),
    /// The system refused, with its own words.
    System(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "this system's sound-card volume is not read by Aether"),
            Self::NotFound(name) => write!(f, "no sound card named {name}"),
            Self::System(text) => write!(f, "the system refused: {text}"),
        }
    }
}

impl std::error::Error for Error {}

/// Whether this build reads volumes at all.
#[must_use]
pub const fn supported() -> bool {
    cfg!(windows)
}

/// Read a device's volume.
///
/// # Errors
///
/// [`Error::Unsupported`] off Windows; [`Error::NotFound`] when no active device has that name;
/// [`Error::System`] when Windows refuses.
pub fn read(name: &str, direction: Direction) -> Result<Volume, Error> {
    imp::run(name, direction, imp::Change::None)
}

/// Set a device's slider (0 to 1, as Windows shows it) and unmute it; answers the volume after.
///
/// # Errors
///
/// As [`read`].
pub fn set_scalar(name: &str, direction: Direction, scalar: f32) -> Result<Volume, Error> {
    imp::run(name, direction, imp::Change::Scalar(scalar.clamp(0.0, 1.0)))
}

/// Set a device's volume in decibels, held inside the driver's range, and unmute it; answers
/// the volume after.
///
/// # Errors
///
/// As [`read`].
pub fn set_db(name: &str, direction: Direction, db: f32) -> Result<Volume, Error> {
    imp::run(name, direction, imp::Change::Db(db))
}

#[cfg(not(windows))]
mod imp {
    use super::{Direction, Error, Volume};

    // the values are what Windows would be told; nothing here reads them
    #[allow(dead_code)]
    pub enum Change {
        None,
        Scalar(f32),
        Db(f32),
    }

    #[allow(clippy::needless_pass_by_value)]
    pub fn run(_name: &str, _direction: Direction, _change: Change) -> Result<Volume, Error> {
        Err(Error::Unsupported)
    }
}

#[cfg(windows)]
mod imp {
    use super::{Direction, Error, Volume};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        STGM_READ,
    };

    pub enum Change {
        None,
        Scalar(f32),
        Db(f32),
    }

    fn refused(error: &windows::core::Error) -> Error {
        Error::System(error.message())
    }

    /// Run on a thread of its own, so the COM apartment is this call's and nobody else's: the
    /// station's threads (cpal's among them) keep whatever they initialised.
    pub fn run(name: &str, direction: Direction, change: Change) -> Result<Volume, Error> {
        let name = name.to_owned();
        std::thread::spawn(move || {
            // SAFETY: COM is initialised for this thread alone and released before it ends.
            let initialised = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let result = on_this_thread(&name, direction, &change);
            if initialised {
                // SAFETY: pairs the successful CoInitializeEx above; every interface is dropped.
                unsafe { CoUninitialize() };
            }
            result
        })
        .join()
        .unwrap_or_else(|_| Err(Error::System("the volume thread failed".into())))
    }

    fn on_this_thread(name: &str, direction: Direction, change: &Change) -> Result<Volume, Error> {
        let endpoint = endpoint(name, direction)?;
        match *change {
            Change::None => {}
            Change::Scalar(scalar) => {
                // SAFETY: a COM call on an interface the system just handed over.
                unsafe { endpoint.SetMasterVolumeLevelScalar(scalar, std::ptr::null()) }
                    .map_err(|e| refused(&e))?;
                unmute(&endpoint)?;
            }
            Change::Db(db) => {
                let (min, max) = range(&endpoint)?;
                // SAFETY: as above.
                unsafe { endpoint.SetMasterVolumeLevel(db.clamp(min, max), std::ptr::null()) }
                    .map_err(|e| refused(&e))?;
                unmute(&endpoint)?;
            }
        }
        volume(&endpoint)
    }

    fn unmute(endpoint: &IAudioEndpointVolume) -> Result<(), Error> {
        // SAFETY: as above.
        unsafe { endpoint.SetMute(false, std::ptr::null()) }.map_err(|e| refused(&e))
    }

    fn range(endpoint: &IAudioEndpointVolume) -> Result<(f32, f32), Error> {
        let (mut min, mut max, mut step) = (0.0f32, 0.0f32, 0.0f32);
        // SAFETY: the three pointers are to locals that outlive the call.
        unsafe { endpoint.GetVolumeRange(&raw mut min, &raw mut max, &raw mut step) }
            .map_err(|e| refused(&e))?;
        Ok((min, max))
    }

    fn volume(endpoint: &IAudioEndpointVolume) -> Result<Volume, Error> {
        let (min_db, max_db) = range(endpoint)?;
        // SAFETY: COM calls on an interface the system just handed over.
        let (scalar, db, muted) = unsafe {
            (
                endpoint
                    .GetMasterVolumeLevelScalar()
                    .map_err(|e| refused(&e))?,
                endpoint.GetMasterVolumeLevel().map_err(|e| refused(&e))?,
                endpoint.GetMute().map_err(|e| refused(&e))?.as_bool(),
            )
        };
        Ok(Volume {
            scalar,
            db,
            muted,
            min_db,
            max_db,
        })
    }

    fn endpoint(name: &str, direction: Direction) -> Result<IAudioEndpointVolume, Error> {
        let flow = match direction {
            Direction::Playback => eRender,
            Direction::Recording => eCapture,
        };
        // SAFETY: COM calls on interfaces the system hands over in this function; the
        // enumerator and every device are released when dropped.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| refused(&e))?;
            let devices = enumerator
                .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
                .map_err(|e| refused(&e))?;
            let count = devices.GetCount().map_err(|e| refused(&e))?;
            for index in 0..count {
                let device: IMMDevice = devices.Item(index).map_err(|e| refused(&e))?;
                if friendly_name(&device).as_deref() == Some(name) {
                    return device
                        .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                        .map_err(|e| refused(&e));
                }
            }
        }
        Err(Error::NotFound(name.to_owned()))
    }

    fn friendly_name(device: &IMMDevice) -> Option<String> {
        // SAFETY: COM calls on a device the enumerator just handed over.
        unsafe {
            let store = device.OpenPropertyStore(STGM_READ).ok()?;
            let value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
            Some(value.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_off_windows_is_unsupported() {
        if !supported() {
            assert_eq!(
                read("Speakers", Direction::Playback),
                Err(Error::Unsupported)
            );
            assert_eq!(
                set_scalar("Speakers", Direction::Recording, 0.3),
                Err(Error::Unsupported)
            );
        }
    }
}
