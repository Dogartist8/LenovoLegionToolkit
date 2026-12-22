//! Reads and writes the files of L5P-Keyboard-RGB by 4JX: single profiles, custom effects, and its
//! `settings.json` with all of them.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    data_dir,
    effects::{Effect, Kind, Step, MAX_SPEED},
    lighting::Preset,
    rgb::{self, rgb, Color},
    Error, Result,
};

#[derive(Serialize, Deserialize)]
struct Zone {
    rgb: [u8; 3],
    enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum Mode {
    Change,
    Fill,
}

#[derive(Serialize, Deserialize)]
enum Effects {
    Static,
    Breath,
    Smooth,
    Wave,
    Lightning,
    AmbientLight { fps: u8, saturation_boost: f32 },
    SmoothWave { mode: Mode, clean_with_black: bool },
    Swipe { mode: Mode, clean_with_black: bool },
    Disco,
    Christmas,
    Fade,
    Temperature,
    Ripple,
}

#[derive(Serialize, Deserialize, PartialEq)]
enum Direction {
    Left,
    Right,
}

#[derive(Serialize, Deserialize)]
struct Profile {
    name: Option<String>,
    rgb_zones: [Zone; 4],
    effect: Effects,
    direction: Direction,
    speed: u8,
    brightness: rgb::Brightness,
}

#[derive(Serialize, Deserialize, PartialEq)]
enum StepType {
    Set,
    Transition,
}

#[derive(Serialize, Deserialize)]
struct EffectStep {
    rgb_array: [u8; 12],
    step_type: StepType,
    /// 1 is low, 2 is high.
    brightness: u8,
    steps: u8,
    delay_between_steps: u64,
    sleep: u64,
}

#[derive(Serialize, Deserialize)]
struct CustomEffect {
    #[serde(default)]
    name: Option<String>,
    effect_steps: Vec<EffectStep>,
    should_loop: bool,
}

#[derive(Deserialize)]
struct Settings {
    profiles: Vec<Profile>,
    effects: Vec<CustomEffect>,
}

/// Any of the files. The order matters only for error-free reading: their fields do not overlap.
#[derive(Deserialize)]
#[serde(untagged)]
enum File {
    Settings(Settings),
    Profile(Profile),
    Custom(CustomEffect),
}

/// Settings of the L5P app, if it was opened from the toolkit before.
pub fn settings_file() -> Option<PathBuf> {
    let path = data_dir().ok()?.join("keyboard-rgb/settings.json");
    path.is_file().then_some(path)
}

pub fn import(path: &Path) -> Result<Vec<Preset>> {
    let text = std::fs::read_to_string(path)?;
    let file_name = path.file_stem().unwrap_or_default().to_string_lossy();
    let presets = parse(&text, &file_name)?;
    if presets.is_empty() {
        return Err(Error::Other(
            "this file has no saved profiles or custom effects".into(),
        ));
    }
    Ok(presets)
}

fn parse(text: &str, file_name: &str) -> Result<Vec<Preset>> {
    let file = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| {
        Error::Other("this is not a profile or custom effect from L5P-Keyboard-RGB".into())
    })?;
    let named = |name: Option<String>, effect| Preset {
        name: name.unwrap_or_else(|| file_name.to_owned()),
        effect,
    };
    let profile = |mut p: Profile| named(p.name.take(), p.into());
    let custom = |mut c: CustomEffect| named(c.name.take(), c.into());
    Ok(match file {
        File::Settings(s) => {
            let profiles = s.profiles.into_iter().map(profile);
            profiles.chain(s.effects.into_iter().map(custom)).collect()
        }
        File::Profile(p) => vec![profile(p)],
        File::Custom(c) => vec![custom(c)],
    })
}

pub fn export(preset: &Preset, path: &Path) -> Result<()> {
    rgb::write_text(path, &to_json(preset)?)
}

fn to_json(preset: &Preset) -> Result<String> {
    let name = Some(preset.name.clone());
    let e = &preset.effect;
    if e.kind == Kind::Custom {
        return Ok(serde_json::to_string_pretty(&custom_effect(name, e))?);
    }
    Ok(serde_json::to_string_pretty(&profile(name, e))?)
}

impl From<Profile> for Effect {
    fn from(p: Profile) -> Self {
        let mut e = Self {
            colors: p.rgb_zones.map(|z| match (z.enabled, z.rgb) {
                (true, [r, g, b]) => rgb(r, g, b),
                (false, _) => rgb(0, 0, 0),
            }),
            percent: p.brightness.percent(),
            speed: p.speed.clamp(1, MAX_SPEED),
            ..Default::default()
        };
        let left = p.direction == Direction::Left;
        // Upstream's moving effects go to the right when set to "Left"; its wave does not.
        e.to_left = !left;
        e.kind = match p.effect {
            Effects::Static => Kind::Static,
            Effects::Breath => Kind::Breath,
            Effects::Smooth => Kind::Smooth,
            Effects::Wave => {
                e.to_left = left;
                Kind::Wave
            }
            Effects::Lightning => Kind::Lightning,
            Effects::AmbientLight {
                saturation_boost, ..
            } => {
                e.vividness = (saturation_boost.clamp(0.0, 1.0) * 100.0).round() as u8;
                Kind::AmbientLight
            }
            Effects::SmoothWave {
                mode,
                clean_with_black,
            } => {
                (e.fill, e.gaps) = (mode == Mode::Fill, clean_with_black);
                Kind::SmoothWave
            }
            Effects::Swipe {
                mode,
                clean_with_black,
            } => {
                (e.fill, e.gaps) = (mode == Mode::Fill, clean_with_black);
                Kind::Swipe
            }
            Effects::Disco => Kind::Disco,
            Effects::Christmas => Kind::Christmas,
            Effects::Fade => Kind::Fade,
            Effects::Temperature => Kind::Temperature,
            Effects::Ripple => Kind::Ripple,
        };
        e.speed = e.speed.min(e.kind.max_speed());
        e
    }
}

fn profile(name: Option<String>, e: &Effect) -> Profile {
    // Upstream has no percentage, so the darkening goes into the colors.
    let (brightness, scale) = rgb::Brightness::for_percent(e.percent);
    let mode = if e.fill { Mode::Fill } else { Mode::Change };
    let clean_with_black = e.gaps;
    let effect = match e.kind {
        Kind::Static | Kind::Custom => Effects::Static,
        Kind::Breath => Effects::Breath,
        Kind::Smooth | Kind::ColorCycle => Effects::Smooth,
        Kind::Wave => Effects::Wave,
        Kind::Lightning => Effects::Lightning,
        Kind::AmbientLight => Effects::AmbientLight {
            fps: 30,
            saturation_boost: f32::from(e.vividness) / 100.0,
        },
        Kind::SmoothWave => Effects::SmoothWave {
            mode,
            clean_with_black,
        },
        Kind::Swipe => Effects::Swipe {
            mode,
            clean_with_black,
        },
        Kind::Disco => Effects::Disco,
        Kind::Christmas => Effects::Christmas,
        Kind::Fade => Effects::Fade,
        Kind::Temperature => Effects::Temperature,
        Kind::Ripple => Effects::Ripple,
    };
    let left = (e.kind == Kind::Wave) == e.to_left;
    Profile {
        name,
        rgb_zones: e.colors.map(|c| {
            let c = c.scaled(scale);
            Zone {
                rgb: [c.r, c.g, c.b],
                enabled: true,
            }
        }),
        effect,
        direction: if left {
            Direction::Left
        } else {
            Direction::Right
        },
        speed: e.speed,
        brightness,
    }
}

impl From<CustomEffect> for Effect {
    fn from(c: CustomEffect) -> Self {
        let step = |s: EffectStep| {
            let level = if s.brightness <= 1 {
                rgb::Brightness::Low
            } else {
                rgb::Brightness::High
            };
            let scale = f32::from(level.percent()) / 100.0;
            let color = |z: usize| {
                let [r, g, b] = [0, 1, 2].map(|i| s.rgb_array[z * 3 + i]);
                rgb(r, g, b).scaled(scale)
            };
            let fade = match s.step_type {
                StepType::Set => 0,
                StepType::Transition => u64::from(s.steps).saturating_mul(s.delay_between_steps),
            };
            Step {
                colors: std::array::from_fn(color),
                fade_ms: fade.min(u64::from(Step::MAX_MS)) as u32,
                hold_ms: s.sleep.min(u64::from(Step::MAX_MS)) as u32,
            }
        };
        Self {
            kind: Kind::Custom,
            steps: c.effect_steps.into_iter().map(step).collect(),
            repeat: c.should_loop,
            ..Default::default()
        }
    }
}

fn custom_effect(name: Option<String>, e: &Effect) -> CustomEffect {
    let (level, scale) = rgb::Brightness::for_percent(e.percent);
    let step = |s: &Step| {
        // About 50 changes a second, as far as the format allows.
        let steps = (s.fade_ms / 20).clamp(1, 255);
        CustomEffectStep {
            colors: s.colors.map(|c| c.scaled(scale)),
            steps: steps as u8,
            delay: u64::from(s.fade_ms / steps),
        }
        .into_step(s, level)
    };
    CustomEffect {
        name,
        effect_steps: e.steps.iter().map(step).collect(),
        should_loop: e.repeat,
    }
}

struct CustomEffectStep {
    colors: [Color; 4],
    steps: u8,
    delay: u64,
}

impl CustomEffectStep {
    fn into_step(self, s: &Step, level: rgb::Brightness) -> EffectStep {
        let mut rgb_array = [0; 12];
        for (bytes, c) in rgb_array.chunks_mut(3).zip(self.colors) {
            bytes.copy_from_slice(&[c.r, c.g, c.b]);
        }
        EffectStep {
            rgb_array,
            step_type: if s.fade_ms == 0 {
                StepType::Set
            } else {
                StepType::Transition
            },
            brightness: level as u8 + 1,
            steps: self.steps,
            delay_between_steps: self.delay,
            sleep: u64::from(s.hold_ms),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example from upstream's README.
    const CUSTOM: &str = r#"{
      "effect_steps": [
        {"rgb_array": [0,0,0,0,100,0,0,0,0,0,0,0], "step_type": "Set", "brightness": 1, "steps": 100, "delay_between_steps": 100, "sleep": 100},
        {"rgb_array": [0,100,0,0,0,200,0,0,200,200,0,0], "step_type": "Transition", "brightness": 2, "steps": 100, "delay_between_steps": 100, "sleep": 100}
      ],
      "should_loop": true
    }"#;
    const PROFILE: &str = r#"{"name":"Mine","rgb_zones":[{"rgb":[1,2,3],"enabled":true},{"rgb":[9,9,9],"enabled":false},{"rgb":[0,0,0],"enabled":true},{"rgb":[0,0,0],"enabled":true}],
      "effect":{"Swipe":{"mode":"Fill","clean_with_black":true}},"direction":"Right","speed":7,"brightness":"Low"}"#;

    #[test]
    fn reads_a_custom_effect() {
        let p = &parse(CUSTOM, "sparkle").unwrap()[0];
        assert_eq!((p.name.as_str(), p.effect.kind), ("sparkle", Kind::Custom));
        let [set, fade] = &p.effect.steps[..] else {
            panic!("two steps");
        };
        assert_eq!((set.fade_ms, set.hold_ms), (0, 100));
        assert_eq!(set.colors[1], rgb(0, 50, 0));
        assert_eq!((fade.fade_ms, fade.colors[3]), (10_000, rgb(200, 0, 0)));
        assert!(p.effect.repeat);
    }

    #[test]
    fn reads_a_profile() {
        let p = &parse(PROFILE, "x").unwrap()[0];
        let e = &p.effect;
        assert_eq!((p.name.as_str(), e.kind, e.speed), ("Mine", Kind::Swipe, 7));
        assert_eq!(
            (e.percent, e.fill, e.gaps, e.to_left),
            (50, true, true, true)
        );
        assert_eq!(e.colors[..2], [rgb(1, 2, 3), rgb(0, 0, 0)]);
    }

    #[test]
    fn reads_all_settings_and_rejects_other_files() {
        let text = format!(
            r#"{{"profiles":[{PROFILE}],"effects":[{CUSTOM}],"current_profile":{PROFILE}}}"#
        );
        assert_eq!(parse(&text, "x").unwrap().len(), 2);
        assert!(parse("{}", "x").is_err());
        assert!(parse("[1]", "x").is_err());
    }

    #[test]
    fn exported_files_read_back() {
        for (kind, ..) in Kind::ALL {
            let mut preset = Preset {
                name: "Same".into(),
                effect: Effect {
                    kind,
                    to_left: true,
                    fill: kind.has_style(),
                    speed: 3,
                    vividness: if kind == Kind::AmbientLight { 40 } else { 50 },
                    ..Default::default()
                },
            };
            if kind == Kind::Custom {
                preset.effect = parse(CUSTOM, "").unwrap()[0].effect.clone();
            }
            let mut back = parse(&to_json(&preset).unwrap(), "").unwrap().remove(0);
            for (step, original) in back.effect.steps.iter_mut().zip(&preset.effect.steps) {
                // The format splits a fade into at most 255 equal parts of whole milliseconds.
                assert!(step.fade_ms.abs_diff(original.fade_ms) < 255);
                step.fade_ms = original.fade_ms;
            }
            if kind == Kind::ColorCycle {
                // Upstream's closest effect.
                assert_eq!(back.effect.kind, Kind::Smooth);
            } else {
                assert_eq!(back, preset);
            }
        }
    }
}
