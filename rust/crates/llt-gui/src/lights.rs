//! Keeps the keyboard showing the selected preset. Used by the worker and by the sample data.

use llt_core::{
    effects::{Effect, Kind},
    lighting::{self, Lighting},
    player::{Player, Program, View},
    rgb::Color,
    Result,
};

pub struct Lights {
    pub lighting: Lighting,
    /// Color of the current power mode, once known.
    power: Option<Color>,
    temperature: Option<i32>,
    player: Option<Player>,
    view: View,
    /// Off for sample data.
    hardware: bool,
}

impl Lights {
    pub fn new(lighting: Lighting, view: View, hardware: bool) -> Self {
        Self {
            lighting,
            power: None,
            temperature: None,
            player: None,
            view,
            hardware,
        }
    }

    /// Saves and shows a change.
    pub fn choose(&mut self, lighting: Lighting) -> Result<()> {
        // Renaming a preset, for example, must not disturb the keyboard.
        let looks_same = self.lighting.current().map(|p| &p.effect)
            == lighting.current().map(|p| &p.effect)
            && self.lighting.match_power_mode == lighting.match_power_mode;
        self.lighting = lighting;
        if self.hardware {
            self.lighting.save()?;
        }
        if looks_same {
            Ok(())
        } else {
            self.show()
        }
    }

    /// The selected effect, if this app has to play it.
    fn software_effect(&self) -> Option<&Effect> {
        let effect = &self.lighting.current()?.effect;
        (!effect.kind.is_built_in()).then_some(effect)
    }

    /// Whether the keyboard only stays right while this app keeps running.
    pub fn is_playing(&self) -> bool {
        self.software_effect().is_some()
    }

    pub fn show(&mut self) -> Result<()> {
        let Some(effect) = self.software_effect().cloned() else {
            // Waits for the effect to end, so its last frame cannot overwrite the preset.
            self.player = None;
            return if self.hardware {
                self.lighting.show(self.power)
            } else {
                Ok(())
            };
        };
        let program = Program {
            effect,
            color: self.lighting.power_color(self.power),
            temperature: self.temperature,
        };
        match &self.player {
            Some(player) => player.set(program),
            None => self.player = Some(Player::start(program, self.view.clone(), self.hardware)?),
        }
        Ok(())
    }

    /// Call when the power mode may have changed. An unknown mode keeps the last color.
    pub fn set_power(&mut self, power: Option<Color>) -> Result<()> {
        if power.is_none() || power == self.power {
            return Ok(());
        }
        self.power = power;
        if self.lighting.match_power_mode {
            self.show()
        } else {
            Ok(())
        }
    }

    pub fn set_temperature(&mut self, temperature: Option<i32>) -> Result<()> {
        self.temperature = temperature;
        if self.player.is_some() {
            self.show()
        } else {
            Ok(())
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.player.as_ref()?.take_error()
    }

    /// Stops the effect and leaves the keyboard alone, for when another program takes over.
    pub fn pause(&mut self) {
        self.player = None;
    }

    /// Effects need this app. Closing it leaves the colors of the preset on, so the keyboard does
    /// not stay dark because the effect happened to be; other effects stop where they are.
    pub fn close(&mut self) {
        let was_playing = self.player.take().is_some();
        let Some(effect) = self.software_effect().filter(|e| e.kind.has_colors()) else {
            return;
        };
        if was_playing && self.hardware {
            let still = Effect {
                kind: Kind::Static,
                ..effect.clone()
            };
            let color = self.lighting.power_color(self.power);
            let _ = lighting::send(still.on_keyboard(color).as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use llt_core::lighting::{power_mode_color, Preset};

    use super::*;

    #[test]
    fn effects_follow_the_power_mode_and_stop() {
        let view = View::default();
        let mut lights = Lights::new(Lighting::default(), view.clone(), false);
        let shown = || {
            std::thread::sleep(Duration::from_millis(300));
            *view.lock().unwrap()
        };
        let effect = Effect {
            kind: Kind::Fade,
            speed: 1,
            ..Default::default()
        };
        let mut lighting = Lighting {
            match_power_mode: true,
            ..Default::default()
        };
        lighting.add([Preset {
            name: "Typing".into(),
            effect: effect.clone(),
        }]);
        lights.choose(lighting.clone()).unwrap();
        assert_eq!(shown(), Some(effect.colors));
        for mode in ["Quiet", "Performance"] {
            let color = power_mode_color(mode);
            lights.set_power(color).unwrap();
            assert_eq!(shown(), color.map(|c| [c; 4]), "{mode}");
        }
        lights.set_power(None).unwrap();
        assert_eq!(shown(), power_mode_color("Performance").map(|c| [c; 4]));
        lighting.selected = None;
        lights.choose(lighting).unwrap();
        assert_eq!(shown(), None);
    }
}
