//! Keeps the keyboard showing what the user chose. Used by the worker and by the sample data.

use llt_core::{
    lighting::Lighting,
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

    /// Shows and saves a choice made in the window.
    pub fn choose(&mut self, lighting: Lighting) -> Result<()> {
        self.lighting = lighting;
        self.show()?;
        if self.hardware {
            self.lighting.save()?;
        }
        Ok(())
    }

    pub fn show(&mut self) -> Result<()> {
        if !self.lighting.settings.effect_on {
            // Waits for the effect to end, so its last frame cannot overwrite the preset.
            self.player = None;
            return if self.hardware {
                self.lighting.show_preset(self.power)
            } else {
                Ok(())
            };
        }
        let program = Program {
            effect: self.lighting.settings.effect.clone(),
            color: self.lighting.power_color(self.power),
            temperature: self.temperature,
        };
        match &self.player {
            Some(player) => player.set(program),
            None => self.player = Some(Player::start(program, self.view.clone(), self.hardware)?),
        }
        Ok(())
    }

    pub fn matches_power_mode(&self) -> bool {
        self.lighting.settings.match_power_mode
    }

    /// Call when the power mode may have changed. An unknown mode keeps the last color.
    pub fn set_power(&mut self, power: Option<Color>) -> Result<()> {
        if power.is_none() || power == self.power {
            return Ok(());
        }
        self.power = power;
        if self.matches_power_mode() {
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

    /// Effects need this app, so closing it brings the preset back.
    pub fn close(&mut self) {
        if self.player.take().is_some() && self.hardware {
            let _ = self.lighting.show_preset(self.power);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use llt_core::{effects::Kind, lighting::power_mode_color};

    use super::*;

    #[test]
    fn effects_follow_the_power_mode_and_stop() {
        let view = View::default();
        let mut lights = Lights::new(Lighting::default(), view.clone(), false);
        let shown = || {
            std::thread::sleep(Duration::from_millis(300));
            *view.lock().unwrap()
        };
        let mut lighting = Lighting::default();
        lighting.settings.effect_on = true;
        lighting.settings.match_power_mode = true;
        lighting.settings.effect.kind = Kind::Fade;
        lighting.settings.effect.speed = 1;
        lights.choose(lighting.clone()).unwrap();
        assert_eq!(shown(), Some(lighting.settings.effect.colors));
        for mode in ["Quiet", "Performance"] {
            let color = power_mode_color(mode);
            lights.set_power(color).unwrap();
            assert_eq!(shown(), color.map(|c| [c; 4]), "{mode}");
        }
        lights.set_power(None).unwrap();
        assert_eq!(shown(), power_mode_color("Performance").map(|c| [c; 4]));
        lighting.settings.effect_on = false;
        lights.choose(lighting).unwrap();
        assert_eq!(shown(), None);
    }
}
