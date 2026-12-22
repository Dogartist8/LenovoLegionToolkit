//! The 4-zone keyboard's presets: any number of them, each with its own effect.
//!
//! The C# app only knows four presets and only the keyboard's own effects, so the list has its own
//! file, `keyboard_presets.json`. It starts with a copy of the C# app's presets.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    data_dir,
    effects::{Effect, Kind},
    feature,
    rgb::{self, Color, Description, Device},
    Error, Result,
};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Preset {
    pub name: String,
    pub effect: Effect,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Lighting {
    pub presets: Vec<Preset>,
    /// Position in `presets`; `None` turns the light off.
    pub selected: Option<usize>,
    /// Replace the zone colors with the color of the power button.
    pub match_power_mode: bool,
    /// Windows key + right Alt goes to the next preset, like in L5P-Keyboard-RGB.
    pub shortcut: bool,
}

impl Lighting {
    pub fn load() -> Result<Self> {
        let mut lighting = match rgb::read_json(&path()?)? {
            Some(lighting) => lighting,
            None => Self::from_csharp(&rgb::load()?),
        };
        lighting.selected = lighting.selected.filter(|i| *i < lighting.presets.len());
        Ok(lighting)
    }

    pub fn save(&self) -> Result<()> {
        rgb::write_json(&path()?, self)
    }

    /// The C# app's four presets.
    pub fn from_csharp(state: &rgb::State) -> Self {
        let slots = &rgb::Preset::ALL[1..];
        let presets = slots.iter().map(|slot| Preset {
            name: format!("Preset {}", slot.number()),
            effect: Effect::from(&state.presets.get(slot).cloned().unwrap_or_default()),
        });
        Self {
            presets: presets.collect(),
            selected: state.selected_preset.number().checked_sub(1),
            ..Default::default()
        }
    }

    pub fn current(&self) -> Option<&Preset> {
        self.presets.get(self.selected?)
    }

    pub fn current_mut(&mut self) -> Option<&mut Preset> {
        self.presets.get_mut(self.selected?)
    }

    /// Adds presets after the others and selects the first one added.
    pub fn add(&mut self, presets: impl IntoIterator<Item = Preset>) {
        let first = self.presets.len();
        for mut preset in presets {
            preset.name = self.free_name(&preset.name);
            self.presets.push(preset);
        }
        if self.presets.len() > first {
            self.selected = Some(first);
        }
    }

    /// `name`, with a number if it is taken.
    fn free_name(&self, name: &str) -> String {
        let name = match name.trim() {
            "" => "Preset",
            name => name,
        };
        let is_free = |name: &String| self.presets.iter().all(|p| p.name != *name);
        std::iter::once(name.to_owned())
            .chain((2..).map(|n| format!("{name} {n}")))
            .find(is_free)
            .unwrap_or_default()
    }

    /// The preset that took its place is selected next.
    pub fn remove_current(&mut self) {
        if let Some(i) = self.selected.filter(|i| *i < self.presets.len()) {
            self.presets.remove(i);
            self.selected = self.presets.len().checked_sub(1).map(|last| i.min(last));
        }
    }

    /// Swaps the current preset with the one before or after it.
    pub fn move_current(&mut self, later: bool) {
        let Some(from) = self.selected else { return };
        let to = if later {
            from + 1
        } else {
            from.wrapping_sub(1)
        };
        if from.max(to) < self.presets.len() {
            self.presets.swap(from, to);
            self.selected = Some(to);
        }
    }

    pub fn select_next(&mut self) {
        if !self.presets.is_empty() {
            self.selected = Some(self.selected.map_or(0, |i| (i + 1) % self.presets.len()));
        }
    }

    pub fn power_color(&self, power: Option<Color>) -> Option<Color> {
        power.filter(|_| self.match_power_mode)
    }

    /// Sends a preset that the keyboard can play by itself, or turns the light off.
    pub fn show(&self, power: Option<Color>) -> Result<()> {
        let lighting = match self.current() {
            None => None,
            Some(preset) => Some(
                preset
                    .effect
                    .on_keyboard(self.power_color(power))
                    .ok_or_else(|| {
                        Error::Other(format!(
                            "\"{}\" is an effect that only plays while the app is open",
                            preset.name
                        ))
                    })?,
            ),
        };
        send(lighting.as_ref())
    }
}

pub fn send(lighting: Option<&Description>) -> Result<()> {
    rgb::take_control()?;
    Device::open()?.show(lighting)
}

/// Shows a preset and makes it the current choice, for the command line. 0 is off.
pub fn select(number: usize) -> Result<()> {
    let mut lighting = Lighting::load()?;
    let count = lighting.presets.len();
    if number > count {
        return Err(Error::Other(format!("there are only {count} presets")));
    }
    lighting.selected = number.checked_sub(1);
    let power = if lighting.match_power_mode {
        let mode = feature::find("power-mode").and_then(|f| f.get());
        mode.ok().and_then(|state| power_mode_color(state.name))
    } else {
        None
    };
    lighting.show(power)?;
    lighting.save()
}

impl From<&Description> for Effect {
    fn from(d: &Description) -> Self {
        Self {
            kind: match d.effect {
                rgb::Effect::Static => Kind::Static,
                rgb::Effect::Breath => Kind::Breath,
                rgb::Effect::Smooth => Kind::Smooth,
                rgb::Effect::WaveRTL | rgb::Effect::WaveLTR => Kind::Wave,
            },
            colors: [d.zone1, d.zone2, d.zone3, d.zone4],
            percent: d.brightness.percent(),
            speed: d.speed as u8 + 1,
            to_left: d.effect == rgb::Effect::WaveRTL,
            ..Default::default()
        }
    }
}

impl Effect {
    /// What to send for effects that the keyboard plays by itself; `None` for the others.
    pub fn on_keyboard(&self, color: Option<Color>) -> Option<Description> {
        let mut d = Description::steady(color.map_or(self.colors, |c| [c; 4]));
        d.effect = match self.kind {
            Kind::Static => rgb::Effect::Static,
            Kind::Breath => rgb::Effect::Breath,
            Kind::Smooth => rgb::Effect::Smooth,
            Kind::Wave if self.to_left => rgb::Effect::WaveRTL,
            Kind::Wave => rgb::Effect::WaveLTR,
            _ => return None,
        };
        d.speed = rgb::Speed::ALL[usize::from(self.speed.clamp(1, 4)) - 1];
        Some(d.dimmed(self.percent))
    }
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

fn path() -> Result<PathBuf> {
    Ok(data_dir()?.join("keyboard_presets.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(l: &Lighting) -> Vec<&str> {
        l.presets.iter().map(|p| p.name.as_str()).collect()
    }

    fn preset(name: &str) -> Preset {
        Preset {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn copies_the_csharp_presets() {
        let mut state = rgb::State::default();
        let l = Lighting::from_csharp(&state);
        assert_eq!(names(&l), ["Preset 1", "Preset 2", "Preset 3", "Preset 4"]);
        assert_eq!((l.selected, l.presets[2].effect.kind), (None, Kind::Breath));
        // Nothing may be lost on the way to the keyboard.
        state.selected_preset = rgb::Preset::Four;
        let l = Lighting::from_csharp(&state);
        assert_eq!(l.selected, Some(3));
        for (preset, d) in l.presets.iter().zip(state.presets.values()) {
            assert_eq!(preset.effect.on_keyboard(None).as_ref(), Some(d));
        }
    }

    #[test]
    fn list_edits_keep_a_valid_selection() {
        let mut l = Lighting::default();
        l.remove_current();
        l.select_next();
        assert_eq!(l.selected, None);
        l.add(["A", "A", " "].map(preset));
        assert_eq!(
            (names(&l), l.selected),
            (vec!["A", "A 2", "Preset"], Some(0))
        );
        l.move_current(false);
        assert_eq!(l.selected, Some(0));
        l.move_current(true);
        assert_eq!(
            (names(&l), l.selected),
            (vec!["A 2", "A", "Preset"], Some(1))
        );
        l.select_next();
        l.move_current(true);
        assert_eq!(l.selected, Some(2));
        l.remove_current();
        assert_eq!(l.selected, Some(1));
        l.select_next();
        assert_eq!(l.selected, Some(0));
        l.add([]);
        assert_eq!(l.selected, Some(0));
        l.remove_current();
        l.remove_current();
        assert_eq!((l.selected, l.presets.len()), (None, 0));
    }

    #[test]
    fn power_color_replaces_zones_only_when_matching() {
        let red = power_mode_color("Performance");
        let mut l = Lighting::default();
        assert_eq!(l.power_color(red), None);
        l.match_power_mode = true;
        let effect = Effect {
            kind: Kind::Static,
            ..Default::default()
        };
        let d = effect.on_keyboard(l.power_color(red)).unwrap();
        assert_eq!((Some(d.zone1), Some(d.zone4)), (red, red));
    }

    #[test]
    fn every_power_mode_has_a_color() {
        for state in feature::find("power-mode").unwrap().all_states() {
            assert!(power_mode_color(state.name).is_some(), "{}", state.name);
        }
    }

    #[test]
    fn settings_round_trip() {
        let mut l = Lighting::from_csharp(&rgb::State::default());
        l.add([preset("Mine")]);
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Lighting>(&text).unwrap(), l);
        assert_eq!(
            serde_json::from_str::<Lighting>("{}").unwrap(),
            Lighting::default()
        );
    }
}
