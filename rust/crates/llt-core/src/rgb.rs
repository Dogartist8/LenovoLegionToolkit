//! 4-zone RGB keyboard presets (C#: `Controllers/RGBKeyboardBacklightController.cs`).
//!
//! Presets live in the C# app's `rgb_keyboard.json`, so both apps share them.

use std::{collections::BTreeMap, path::Path};

use hidapi::{HidApi, HidDevice};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{data_dir, machine::set_game_zone, software, Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Preset {
    Off,
    One,
    Two,
    Three,
    Four,
}

impl Preset {
    pub const ALL: [Self; 5] = [Self::Off, Self::One, Self::Two, Self::Three, Self::Four];

    /// Command line number: 0 is off.
    pub fn number(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breath,
    Smooth,
    WaveRTL,
    WaveLTR,
}

impl Effect {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Static, "Static"),
        (Self::Breath, "Breath"),
        (Self::Smooth, "Smooth"),
        (Self::WaveRTL, "Wave, right to left"),
        (Self::WaveLTR, "Wave, left to right"),
    ];

    pub fn has_colors(self) -> bool {
        matches!(self, Self::Static | Self::Breath)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speed {
    Slowest,
    Slow,
    Fast,
    Fastest,
}

impl Speed {
    pub const ALL: [Self; 4] = [Self::Slowest, Self::Slow, Self::Fast, Self::Fastest];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Brightness {
    Low,
    High,
}

impl Brightness {
    /// The low level counts as half; Lenovo does not publish its real brightness.
    pub fn percent(self) -> u8 {
        match self {
            Self::Low => 50,
            Self::High => 100,
        }
    }

    /// The level to use for a percentage, and how much of each color to keep at that level.
    pub fn for_percent(percent: u8) -> (Self, f32) {
        let level = if percent <= Self::Low.percent() {
            Self::Low
        } else {
            Self::High
        };
        let scale = f32::from(percent.min(100)) / f32::from(level.percent());
        (level, scale)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    fn scaled(self, scale: f32) -> Self {
        let f = |v: u8| (f32::from(v) * scale).round() as u8;
        rgb(f(self.r), f(self.g), f(self.b))
    }
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b }
}
const WHITE: Color = rgb(255, 255, 255);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Description {
    pub effect: Effect,
    pub speed: Speed,
    pub brightness: Brightness,
    pub zone1: Color,
    pub zone2: Color,
    pub zone3: Color,
    pub zone4: Color,
}

impl Description {
    fn new(effect: Effect, brightness: Brightness, zones: [Color; 4]) -> Self {
        let [zone1, zone2, zone3, zone4] = zones;
        Self {
            effect,
            speed: Speed::Slowest,
            brightness,
            zone1,
            zone2,
            zone3,
            zone4,
        }
    }

    /// A steady light, as the software effects use for each frame.
    pub(crate) fn steady(zones: [Color; 4]) -> Self {
        Self::new(Effect::Static, Brightness::High, zones)
    }

    /// The keyboard itself only has two levels, so anything between them darkens the colors.
    /// Effects without colors of their own are limited to the two levels.
    pub fn dimmed(&self, percent: u8) -> Self {
        let (brightness, scale) = Brightness::for_percent(percent);
        let mut d = self.clone();
        d.brightness = brightness;
        for zone in d.zones_mut() {
            *zone = zone.scaled(scale);
        }
        d
    }

    pub fn zones_mut(&mut self) -> [&mut Color; 4] {
        [
            &mut self.zone1,
            &mut self.zone2,
            &mut self.zone3,
            &mut self.zone4,
        ]
    }
}

impl Default for Description {
    fn default() -> Self {
        Self::new(Effect::Static, Brightness::High, [WHITE; 4])
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct State {
    pub selected_preset: Preset,
    pub presets: BTreeMap<Preset, Description>,
}

impl Default for State {
    fn default() -> Self {
        use Brightness::Low;
        let (green, teal) = (rgb(142, 255, 0), rgb(0, 212, 255));
        let (purple, pink) = (rgb(101, 0, 255), rgb(186, 0, 255));
        Self {
            selected_preset: Preset::Off,
            presets: BTreeMap::from([
                (
                    Preset::One,
                    Description::new(Effect::Static, Low, [green, teal, purple, pink]),
                ),
                (
                    Preset::Two,
                    Description::new(Effect::Static, Low, [rgb(255, 0, 0); 4]),
                ),
                (
                    Preset::Three,
                    Description::new(Effect::Breath, Low, [WHITE; 4]),
                ),
                (
                    Preset::Four,
                    Description::new(Effect::Smooth, Low, [WHITE; 4]),
                ),
            ]),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Store {
    state: State,
}

pub fn load() -> Result<State> {
    load_from(&data_dir()?.join("rgb_keyboard.json"))
}

pub fn save(state: &State) -> Result<()> {
    save_to(&data_dir()?.join("rgb_keyboard.json"), state)
}

fn load_from(path: &Path) -> Result<State> {
    Ok(read_json(path)?.map_or_else(State::default, |store: Store| store.state))
}

/// `None` when there is no file. A damaged file is an error rather than a silent reset, so
/// settings are never overwritten.
pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(serde_json::from_str(text.trim_start_matches('\u{feff}'))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn save_to(path: &Path, state: &State) -> Result<()> {
    write_json(
        path,
        &Store {
            state: state.clone(),
        },
    )
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(value)?;
    // Replace in one step so a crash cannot leave a half-written file.
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)?;
    Ok(())
}

pub fn is_supported() -> bool {
    open().is_ok()
}

/// Fails if Vantage would fight over the keyboard; otherwise takes the lighting over from the
/// firmware.
pub(crate) fn take_control() -> Result<()> {
    if software::is_vantage_running()? {
        return Err(Error::Other(
            "Lenovo Vantage is running and controls the keyboard; disable it first".into(),
        ));
    }
    // Best effort: it needs administrator rights, and has no effect when ownership was already
    // taken since boot.
    let _ = set_game_zone("SetLightControlOwner", 1);
    Ok(())
}

pub(crate) struct Device(HidDevice);

impl Device {
    pub fn open() -> Result<Self> {
        open().map(Self)
    }

    /// `None` turns the light off.
    pub fn show(&self, lighting: Option<&Description>) -> Result<()> {
        Ok(self.0.send_feature_report(&payload(lighting))?)
    }
}

fn open() -> Result<HidDevice> {
    let api = HidApi::new()?;
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == 0x048D
                && d.product_id() & 0xFF00 == 0xC900
                && d.usage_page() == 0xFF89
                && d.usage() == 0x00CC
        })
        .ok_or_else(|| Error::Unsupported("4-zone RGB keyboard".into()))?;
    Ok(info.open_device(&api)?)
}

/// Layout of `LENOVO_RGB_KEYBOARD_STATE`.
fn payload(lighting: Option<&Description>) -> [u8; 33] {
    let mut p = [0u8; 33];
    p[0] = 0xCC;
    p[1] = 0x16;
    let Some(d) = lighting else {
        return p;
    };
    p[2] = match d.effect {
        Effect::Static => 1,
        Effect::Breath => 3,
        Effect::WaveRTL | Effect::WaveLTR => 4,
        Effect::Smooth => 6,
    };
    if d.effect != Effect::Static {
        p[3] = d.speed as u8 + 1;
    }
    p[4] = d.brightness as u8 + 1;
    if d.effect.has_colors() {
        for (i, c) in [d.zone1, d.zone2, d.zone3, d.zone4].iter().enumerate() {
            p[5 + i * 3..8 + i * 3].copy_from_slice(&[c.r, c.g, c.b]);
        }
    } else {
        p[5..17].fill(0xFF);
    }
    p[18] = (d.effect == Effect::WaveLTR).into();
    p[19] = (d.effect == Effect::WaveRTL).into();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(effect: Effect) -> [u8; 33] {
        let mut d = Description::new(effect, Brightness::High, [rgb(1, 2, 3); 4]);
        d.speed = Speed::Fastest;
        payload(Some(&d))
    }

    #[test]
    fn payload_matches_csharp_struct() {
        let p = with(Effect::Static);
        assert_eq!(p[..8], [0xCC, 0x16, 1, 0, 2, 1, 2, 3]);
        assert_eq!(p[14..20], [1, 2, 3, 0, 0, 0]);
        assert_eq!(with(Effect::Breath)[2..5], [3, 4, 2]);
        assert_eq!(with(Effect::Smooth)[16..20], [0xFF, 0, 0, 0]);
        assert_eq!(with(Effect::WaveLTR)[18..20], [1, 0]);
        assert_eq!(with(Effect::WaveRTL)[18..20], [0, 1]);
        assert_eq!(payload(None)[1..], [&[0x16][..], &[0; 31]].concat());
    }

    #[test]
    fn percentages_use_both_levels() {
        let bytes = |percent| {
            let d = Description::steady([rgb(200, 100, 0); 4]).dimmed(percent);
            <[u8; 4]>::try_from(&payload(Some(&d))[4..8]).unwrap()
        };
        assert_eq!(bytes(100), [2, 200, 100, 0]);
        assert_eq!(bytes(60), [2, 120, 60, 0]);
        assert_eq!(bytes(50), [1, 200, 100, 0]);
        assert_eq!(bytes(10), [1, 40, 20, 0]);
        assert_eq!(bytes(1), [1, 4, 2, 0]);
    }

    #[test]
    fn settings_round_trip() {
        let path = std::env::temp_dir().join(format!("llt-rgb-{}.json", std::process::id()));
        assert_eq!(load_from(&path).unwrap(), State::default());
        save_to(&path, &State::default()).unwrap();
        assert_eq!(load_from(&path).unwrap(), State::default());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"SelectedPreset\": \"Off\"") && text.contains("\"R\": 142"));
        std::fs::write(&path, "{").unwrap();
        assert!(load_from(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    /// Reads the real settings when the C# app has been used on this machine.
    #[test]
    fn reads_existing_settings() {
        load().unwrap();
    }
}
