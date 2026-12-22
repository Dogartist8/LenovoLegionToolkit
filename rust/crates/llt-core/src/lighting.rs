//! What the 4-zone keyboard shows: a preset or a software effect, how bright, and whether its
//! colors follow the power mode.
//!
//! Presets stay in the C# app's file. Everything the C# app does not know goes in
//! `keyboard_effects.json`.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    data_dir,
    effects::Effect,
    feature,
    rgb::{self, Color, Description, Device, Preset},
    Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lighting {
    pub presets: rgb::State,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    /// Play `effect` instead of the selected preset.
    pub effect_on: bool,
    pub effect: Effect,
    /// Replace the zone colors with the color of the power button.
    pub match_power_mode: bool,
    /// Presets only store low or high.
    brightness: BTreeMap<Preset, u8>,
}

impl Lighting {
    pub fn load() -> Result<Self> {
        Ok(Self {
            presets: rgb::load()?,
            settings: rgb::read_json(&settings_path()?)?.unwrap_or_default(),
        })
    }

    pub fn save(&self) -> Result<()> {
        rgb::save(&self.presets)?;
        rgb::write_json(&settings_path()?, &self.settings)
    }

    /// Brightness of the selected preset.
    pub fn percent(&self) -> u8 {
        let preset = self.presets.selected_preset;
        let level = self
            .presets
            .presets
            .get(&preset)
            .map_or(rgb::Brightness::High, |d| d.brightness);
        // If the levels differ, the C# app has changed the preset since.
        let stored = self.settings.brightness.get(&preset).copied();
        stored
            .filter(|p| (1..=100).contains(p) && rgb::Brightness::for_percent(*p).0 == level)
            .unwrap_or(level.percent())
    }

    pub fn set_percent(&mut self, percent: u8) {
        let preset = self.presets.selected_preset;
        self.settings.brightness.insert(preset, percent);
        let d = self.presets.presets.entry(preset).or_default();
        d.brightness = rgb::Brightness::for_percent(percent).0;
    }

    /// The selected preset as it is sent to the keyboard; `None` is off.
    pub fn preset(&self, power: Option<Color>) -> Option<Description> {
        let selected = self.presets.selected_preset;
        if selected == Preset::Off {
            return None;
        }
        let presets = &self.presets.presets;
        let mut d = presets.get(&selected).cloned().unwrap_or_default();
        if let Some(color) = self.power_color(power) {
            for zone in d.zones_mut() {
                *zone = color;
            }
        }
        Some(d.dimmed(self.percent()))
    }

    pub fn power_color(&self, power: Option<Color>) -> Option<Color> {
        power.filter(|_| self.settings.match_power_mode)
    }

    /// Sends the selected preset to the keyboard.
    pub fn show_preset(&self, power: Option<Color>) -> Result<()> {
        rgb::take_control()?;
        Device::open()?.show(self.preset(power).as_ref())
    }
}

/// Shows a preset and makes it the current choice, for the command line.
pub fn select_preset(presets: rgb::State) -> Result<()> {
    let mut lighting = Lighting::load()?;
    lighting.presets = presets;
    lighting.settings.effect_on = false;
    let power = if lighting.settings.match_power_mode {
        let mode = feature::find("power-mode").and_then(|f| f.get());
        mode.ok().and_then(|state| power_mode_color(state.name))
    } else {
        None
    };
    lighting.show_preset(power)?;
    lighting.save()
}

/// The color of the power button in each mode (C#: `PowerModeStateExtensions.cs`), without the
/// paleness that suits a screen but not a light.
pub fn power_mode_color(mode: &str) -> Option<Color> {
    Some(match mode {
        "Quiet" => rgb::rgb(0, 60, 255),
        "Balance" => rgb::rgb(255, 255, 255),
        "Performance" => rgb::rgb(255, 0, 0),
        "Extreme" | "GodMode" => rgb::rgb(130, 0, 255),
        _ => return None,
    })
}

fn settings_path() -> Result<PathBuf> {
    Ok(data_dir()?.join("keyboard_effects.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feature;

    fn preset_one() -> Lighting {
        let mut l = Lighting::default();
        l.presets.selected_preset = Preset::One;
        l
    }

    #[test]
    fn percentage_yields_to_changes_from_the_csharp_app() {
        let mut l = preset_one();
        assert_eq!(l.percent(), 50);
        l.set_percent(20);
        assert_eq!(l.percent(), 20);
        l.presets.presets.get_mut(&Preset::One).unwrap().brightness = rgb::Brightness::High;
        assert_eq!(l.percent(), 100);
    }

    #[test]
    fn power_color_replaces_zones_only_when_matching() {
        let red = power_mode_color("Performance");
        let mut l = preset_one();
        l.set_percent(100);
        assert_eq!(l.preset(red), l.preset(None));
        l.settings.match_power_mode = true;
        let d = l.preset(red).unwrap();
        assert_eq!((Some(d.zone1), Some(d.zone4)), (red, red));
        l.presets.selected_preset = Preset::Off;
        assert_eq!(l.preset(red), None);
    }

    #[test]
    fn every_power_mode_has_a_color() {
        for state in feature::find("power-mode").unwrap().all_states() {
            assert!(power_mode_color(state.name).is_some(), "{}", state.name);
        }
    }

    #[test]
    fn settings_keep_and_default() {
        let mut l = preset_one();
        l.set_percent(7);
        let text = serde_json::to_string(&l.settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), l.settings);
        let empty: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Settings::default());
    }
}
