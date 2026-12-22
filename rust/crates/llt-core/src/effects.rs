//! Software effects, after L5P-Keyboard-RGB by 4JX (`app/src/manager/effects`).
//!
//! Upstream blocks a thread per effect. Here each effect is a function of time and input, so it
//! can be tested without a keyboard. This module only computes colors; `player` sends them.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::rgb::{rgb, Color};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Static,
    Breath,
    Smooth,
    Wave,
    ColorCycle,
    SmoothWave,
    Swipe,
    Ripple,
    Fade,
    Lightning,
    Disco,
    Christmas,
    AmbientLight,
    Temperature,
    Custom,
}

impl Kind {
    /// The first four are played by the keyboard itself.
    pub const ALL: [(Self, &'static str, &'static str); 15] = [
        (Self::Static, "Static", "Your colors, without movement."),
        (Self::Breath, "Breath", "Your colors fade in and out."),
        (
            Self::Smooth,
            "Smooth",
            "The whole keyboard moves through every color.",
        ),
        (Self::Wave, "Wave", "A rainbow moves across the keyboard."),
        (
            Self::ColorCycle,
            "Color cycle",
            "The whole keyboard moves through every color.",
        ),
        (
            Self::SmoothWave,
            "Smooth wave",
            "Red, green, blue and pink move across the keyboard.",
        ),
        (
            Self::Swipe,
            "Swipe",
            "Your colors move across the keyboard.",
        ),
        (
            Self::Ripple,
            "Ripple",
            "Light spreads from the keys you press.",
        ),
        (
            Self::Fade,
            "Fade",
            "Goes dark when you stop typing and lights up when you start.",
        ),
        (
            Self::Lightning,
            "Lightning",
            "Random flashes that fade away.",
        ),
        (Self::Disco, "Disco", "Zones jump to random colors."),
        (
            Self::Christmas,
            "Christmas",
            "Blinking and running holiday lights.",
        ),
        (
            Self::AmbientLight,
            "Ambient light",
            "Follows the colors on your main screen.",
        ),
        (
            Self::Temperature,
            "Temperature",
            "Green when the CPU is cool, red when it is hot.",
        ),
        (
            Self::Custom,
            "Custom",
            "Your own steps, played one after another.",
        ),
    ];

    pub fn has_colors(self) -> bool {
        matches!(
            self,
            Self::Static | Self::Breath | Self::Swipe | Self::Ripple | Self::Fade | Self::Lightning
        )
    }

    /// Whether the keyboard plays it by itself, also when the app is closed.
    pub fn is_built_in(self) -> bool {
        matches!(
            self,
            Self::Static | Self::Breath | Self::Smooth | Self::Wave
        )
    }

    pub fn max_speed(self) -> u8 {
        if self.is_built_in() {
            4
        } else {
            MAX_SPEED
        }
    }

    pub fn has_speed(self) -> bool {
        !matches!(
            self,
            Self::Static | Self::Christmas | Self::AmbientLight | Self::Temperature | Self::Custom
        )
    }

    pub fn has_direction(self) -> bool {
        matches!(self, Self::Wave | Self::SmoothWave | Self::Swipe)
    }

    /// Can fill the keyboard instead of moving.
    pub fn has_style(self) -> bool {
        matches!(self, Self::SmoothWave | Self::Swipe)
    }

    pub fn needs_keys(self) -> bool {
        matches!(self, Self::Ripple | Self::Fade)
    }
}

pub const MAX_SPEED: u8 = 10;

/// Part of a custom effect: moves to the colors over `fade_ms`, then stays for `hold_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Step {
    pub colors: [Color; 4],
    pub fade_ms: u32,
    pub hold_ms: u32,
}

impl Step {
    pub const MAX_MS: u32 = 600_000;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Effect {
    pub kind: Kind,
    pub colors: [Color; 4],
    pub percent: u8,
    /// 1 to `Kind::max_speed`.
    pub speed: u8,
    pub to_left: bool,
    /// Moving effects: fill the keyboard with one color at a time instead of moving all four.
    pub fill: bool,
    /// With `fill`: go dark between colors.
    pub gaps: bool,
    /// Ambient light: how much stronger to make the colors, in percent.
    pub vividness: u8,
    /// Custom effect.
    pub steps: Vec<Step>,
    pub repeat: bool,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            kind: Kind::Static,
            colors: [
                rgb(142, 255, 0),
                rgb(0, 212, 255),
                rgb(101, 0, 255),
                rgb(186, 0, 255),
            ],
            percent: 100,
            speed: 3,
            to_left: false,
            fill: false,
            gaps: false,
            vividness: 50,
            steps: Vec::new(),
            repeat: true,
        }
    }
}

/// What the effects react to.
#[derive(Debug, Clone, Default)]
pub struct Senses {
    /// Zones with a key held.
    pub zones: [bool; 4],
    pub any_key: bool,
    pub temperature: Option<i32>,
    pub screen: Option<[Color; 4]>,
}

type Light = [f32; 3];
type Frame = [Light; 4];
const DARK: Frame = [[0.0; 3]; 4];

fn light(c: Color) -> Light {
    [c.r, c.g, c.b].map(f32::from)
}

fn mix(from: Frame, to: Frame, t: f32) -> Frame {
    std::array::from_fn(|z| std::array::from_fn(|c| from[z][c] + (to[z][c] - from[z][c]) * t))
}

/// Moves to a frame over `fade` seconds, then stays there for `hold`.
struct Move {
    to: Frame,
    fade: f32,
    hold: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Ripple {
    Off,
    Center,
    Left,
    Right,
}

pub struct Animator {
    effect: Effect,
    colors: Frame,
    current: Frame,
    /// Frame at the start of the current step, and seconds into it.
    from: Frame,
    into_step: f32,
    moves: VecDeque<Move>,
    random: u64,
    /// Seconds since the last key press (fade), or since the ripple last moved.
    idle: f32,
    ripple: [Ripple; 4],
    hue: f32,
    last_scene: usize,
}

impl Animator {
    pub fn new(effect: &Effect, seed: u64) -> Self {
        let mut effect = effect.clone();
        effect.speed = effect.speed.clamp(1, MAX_SPEED);
        let colors = if effect.kind == Kind::SmoothWave {
            [[255u8, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 255]].map(|c| c.map(f32::from))
        } else {
            effect.colors.map(light)
        };
        Self {
            colors,
            current: DARK,
            from: DARK,
            into_step: 0.0,
            moves: VecDeque::new(),
            random: seed | 1,
            idle: 0.0,
            ripple: [Ripple::Off; 4],
            hue: 0.0,
            last_scene: usize::MAX,
            effect,
        }
    }

    /// The colors `dt` seconds after the previous call, at full brightness.
    pub fn frame(&mut self, dt: f32, senses: &Senses) -> [Color; 4] {
        let speed = f32::from(self.effect.speed);
        match self.effect.kind {
            Kind::ColorCycle => {
                self.hue = (self.hue + dt * speed / 30.0).fract();
                self.current = [hue(self.hue); 4];
            }
            Kind::Fade => self.fade(dt, senses, 20.0 / speed),
            Kind::Ripple => self.ripple(dt, senses, 0.2 / speed),
            Kind::Temperature => {
                // Fully red at 82 °C, like upstream.
                if let Some(t) = senses.temperature {
                    let heat = ((t as f32 - 20.0) / 100.0 * 1.6).clamp(0.0, 1.0);
                    let target = [[255.0 * heat, 255.0 * (1.0 - heat), 0.0]; 4];
                    self.approach(target, dt, 0.5);
                }
            }
            Kind::AmbientLight => {
                if let Some(screen) = senses.screen {
                    let boost = f32::from(self.effect.vividness) / 50.0;
                    self.approach(screen.map(|c| vivid(light(c), boost)), dt, 0.12);
                }
            }
            _ => self.play_steps(dt),
        }
        self.current.map(|[r, g, b]| {
            let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
            rgb(byte(r), byte(g), byte(b))
        })
    }

    /// Moves smoothly towards `target`, covering most of the way in `time` seconds.
    fn approach(&mut self, target: Frame, dt: f32, time: f32) {
        self.current = mix(self.current, target, 1.0 - (-dt / time).exp());
    }

    fn fade(&mut self, dt: f32, senses: &Senses, wait: f32) {
        if senses.any_key {
            self.idle = 0.0;
        } else {
            self.idle += dt;
        }
        let level = 1.0 - ((self.idle - wait) / 1.5).clamp(0.0, 1.0);
        self.current = mix(DARK, self.colors, level);
    }

    fn ripple(&mut self, dt: f32, senses: &Senses, interval: f32) {
        self.idle += dt;
        if self.idle >= interval {
            self.idle = 0.0;
            self.ripple = spread(self.ripple);
        }
        for (state, held) in self.ripple.iter_mut().zip(senses.zones) {
            if held {
                *state = Ripple::Center;
            }
        }
        let target = std::array::from_fn(|z| match self.ripple[z] {
            Ripple::Off => [0.0; 3],
            _ => self.colors[z],
        });
        self.approach(target, dt, 0.04);
    }

    fn play_steps(&mut self, mut dt: f32) {
        loop {
            if self.moves.is_empty() {
                self.plan();
            }
            let step = &self.moves[0];
            self.into_step += dt;
            if self.into_step < step.fade + step.hold {
                let t = if step.fade > 0.0 {
                    (self.into_step / step.fade).min(1.0)
                } else {
                    1.0
                };
                self.current = mix(self.from, step.to, t);
                return;
            }
            dt = self.into_step - step.fade - step.hold;
            self.into_step = 0.0;
            self.from = step.to;
            self.moves.pop_front();
        }
    }

    fn push(&mut self, to: Frame, fade: f32, hold: f32) {
        self.moves.push_back(Move { to, fade, hold });
    }

    /// Adds the next round of steps. Every round takes some time, so playing always ends.
    fn plan(&mut self) {
        let speed = f32::from(self.effect.speed);
        match self.effect.kind {
            Kind::Lightning => {
                let zone = self.below(4);
                let mut flash = DARK;
                flash[zone] = self.colors[zone];
                let fade = self.between(0.25, 1.0) / speed.sqrt();
                let wait = self.between(0.1, 2.0);
                self.push(flash, 0.0, 0.05);
                self.push(DARK, fade, wait);
            }
            Kind::Disco => {
                const COLORS: [Light; 6] = [
                    [255.0, 0.0, 0.0],
                    [255.0, 255.0, 0.0],
                    [0.0, 255.0, 0.0],
                    [0.0, 255.0, 255.0],
                    [0.0, 0.0, 255.0],
                    [255.0, 0.0, 255.0],
                ];
                let mut next = self.from;
                next[self.below(4)] = COLORS[self.below(6)];
                self.push(next, 0.0, 0.5 / speed);
            }
            Kind::Christmas => self.plan_christmas(),
            Kind::Custom => self.plan_custom(),
            _ if self.effect.fill => {
                let order = order(self.effect.to_left);
                let mut next = self.from;
                for color in order {
                    for zone in order {
                        next[zone] = self.colors[color];
                        self.push(next, 0.9 / speed, 0.0);
                    }
                    if self.effect.gaps {
                        for zone in order {
                            next[zone] = [0.0; 3];
                            self.push(next, 0.9 / speed, 0.0);
                        }
                    }
                }
            }
            _ => {
                let mut colors = self.colors;
                for _ in 0..4 {
                    if self.effect.to_left {
                        colors.rotate_left(1);
                    } else {
                        colors.rotate_right(1);
                    }
                    self.push(colors, 1.5 / speed, 0.02);
                }
            }
        }
    }

    fn plan_custom(&mut self) {
        let seconds = |ms: u32| ms as f32 / 1000.0;
        let steps = std::mem::take(&mut self.effect.steps);
        for step in &steps {
            let to = step.colors.map(light);
            self.push(to, seconds(step.fade_ms), seconds(step.hold_ms));
        }
        let total: u64 = steps
            .iter()
            .map(|s| u64::from(s.fade_ms) + u64::from(s.hold_ms))
            .sum();
        let last = steps.last().map_or(self.from, |s| s.colors.map(light));
        if self.effect.repeat && total >= 20 {
            self.effect.steps = steps;
        } else {
            // Nothing left to play, or too short to repeat.
            self.effect.repeat = false;
            self.push(last, 0.0, 3600.0);
        }
    }

    fn plan_christmas(&mut self) {
        const COLORS: [Light; 4] = [
            [255.0, 10.0, 10.0],
            [255.0, 255.0, 20.0],
            [30.0, 255.0, 30.0],
            [70.0, 70.0, 255.0],
        ];
        let mut scene = self.below(4);
        if scene == self.last_scene {
            scene = (scene + 1) % 4;
        }
        self.last_scene = scene;
        match scene {
            0 => {
                for color in COLORS.iter().cycle().take(12) {
                    self.push([*color; 4], 0.0, 0.5);
                }
            }
            1 => {
                let first = self.below(4);
                let second = (first + 1 + self.below(3)) % 4;
                for i in 0..8 {
                    let color = COLORS[if i % 2 == 0 { first } else { second }];
                    self.push([color; 4], 0.0, 0.4);
                }
            }
            2 => {
                let order = order(self.below(2) == 0);
                self.push(DARK, 0.2, 0.0);
                let mut next = DARK;
                for color in COLORS {
                    for value in [color, [0.0; 3]] {
                        for zone in order {
                            next[zone] = value;
                            self.push(next, 0.2, 0.0);
                        }
                    }
                }
            }
            _ => {
                let (on, off) = ([255.0; 3], [0.0; 3]);
                for _ in 0..4 {
                    self.push([on, off, on, off], 0.06, 0.4);
                    self.push([off, on, off, on], 0.06, 0.4);
                }
            }
        }
    }

    /// xorshift64; the effects only need to look random.
    fn below(&mut self, n: u64) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        ((self.random >> 16) % n) as usize
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.below(1001) as f32 / 1000.0
    }
}

fn order(to_left: bool) -> [usize; 4] {
    if to_left {
        [3, 2, 1, 0]
    } else {
        [0, 1, 2, 3]
    }
}

fn spread(zones: [Ripple; 4]) -> [Ripple; 4] {
    std::array::from_fn(|z| {
        let left = z.checked_sub(1).map(|i| zones[i]);
        let right = zones.get(z + 1).copied();
        if matches!(left, Some(Ripple::Center | Ripple::Right)) {
            Ripple::Right
        } else if matches!(right, Some(Ripple::Center | Ripple::Left)) {
            Ripple::Left
        } else {
            Ripple::Off
        }
    })
}

/// `h` from 0 to 1.
fn hue(h: f32) -> Light {
    [0.0, 4.0, 2.0].map(|offset| {
        let distance = ((h * 6.0 + offset).rem_euclid(6.0) - 3.0).abs();
        (distance - 1.0).clamp(0.0, 1.0) * 255.0
    })
}

/// Moves a color away from gray without making it brighter. Gray itself stays gray.
fn vivid(c: Light, boost: f32) -> Light {
    let max = c.iter().copied().fold(0.0, f32::max);
    let min = c.iter().copied().fold(255.0, f32::min);
    if max == min {
        return c;
    }
    let factor = (1.0 + boost).min(max / (max - min));
    c.map(|v| max - (max - v) * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = rgb(255, 0, 0);
    const BLACK: Color = rgb(0, 0, 0);

    fn animator(kind: Kind, change: impl FnOnce(&mut Effect)) -> Animator {
        let mut effect = Effect {
            kind,
            colors: [RED, rgb(0, 255, 0), rgb(0, 0, 255), rgb(9, 9, 9)],
            speed: 1,
            ..Default::default()
        };
        change(&mut effect);
        Animator::new(&effect, 42)
    }

    #[test]
    fn every_effect_runs_and_lights_up() {
        let senses = Senses {
            zones: [true; 4],
            any_key: true,
            temperature: Some(60),
            screen: Some([RED; 4]),
        };
        for (kind, name, _) in Kind::ALL.into_iter().filter(|(k, ..)| !k.is_built_in()) {
            for speed in [0, 1, 10, 255] {
                for fill in [false, true] {
                    let mut a = animator(kind, |e| {
                        (e.speed, e.fill, e.gaps) = (speed, fill, fill);
                        e.steps = vec![step(RED, 100, 100)];
                    });
                    let lit = (0..3000).any(|_| a.frame(0.033, &senses) != [BLACK; 4]);
                    assert!(lit, "{name}");
                    // Waking from sleep can skip a long time.
                    a.frame(600.0, &senses);
                }
            }
        }
    }

    fn step(color: Color, fade_ms: u32, hold_ms: u32) -> Step {
        Step {
            colors: [color; 4],
            fade_ms,
            hold_ms,
        }
    }

    #[test]
    fn custom_steps_play_in_order() {
        let play = |repeat, steps: Vec<Step>, times: &[f32]| {
            let mut a = animator(Kind::Custom, |e| (e.repeat, e.steps) = (repeat, steps));
            let frame = |t: &f32| a.frame(*t, &Senses::default())[0].r;
            times.iter().map(frame).collect::<Vec<_>>()
        };
        let steps = vec![step(RED, 1000, 1000), step(BLACK, 0, 1000)];
        let times = [0.5, 1.0, 1.0, 1.0];
        assert_eq!(play(true, steps.clone(), &times), [128, 255, 0, 128]);
        assert_eq!(play(false, steps, &times), [128, 255, 0, 0]);
        // Without any duration it must still end.
        assert_eq!(play(true, vec![step(RED, 0, 0)], &[0.1, 9e4]), [255, 255]);
        assert_eq!(play(true, vec![], &[0.1]), [0]);
    }

    #[test]
    fn swipe_moves_the_way_it_says() {
        let none = Senses::default();
        let mut right = animator(Kind::Swipe, |_| {});
        assert_eq!(right.frame(1.51, &none)[1], RED);
        let mut left = animator(Kind::Swipe, |e| e.to_left = true);
        assert_eq!(left.frame(1.51, &none)[3], RED);
    }

    #[test]
    fn ripple_spreads_and_ends() {
        let mut a = animator(Kind::Ripple, |e| e.colors = [RED; 4]);
        let press = Senses {
            zones: [true, false, false, false],
            any_key: true,
            ..Default::default()
        };
        let first = a.frame(0.1, &press);
        assert!(first[0].r > 200 && first[1] == BLACK);
        assert!(a.frame(0.2, &Senses::default())[1].r > 200);
        for _ in 0..40 {
            a.frame(0.1, &Senses::default());
        }
        assert_eq!(a.frame(0.1, &Senses::default()), [BLACK; 4]);
    }

    #[test]
    fn fade_goes_dark_and_wakes() {
        let mut a = animator(Kind::Fade, |e| e.speed = 10);
        assert_eq!(a.frame(1.0, &Senses::default())[0], RED);
        assert_eq!(a.frame(5.0, &Senses::default()), [BLACK; 4]);
        let press = Senses {
            any_key: true,
            ..Default::default()
        };
        assert_eq!(a.frame(0.03, &press)[0], RED);
    }

    #[test]
    fn temperature_goes_from_green_to_red() {
        let at = |t| {
            let senses = Senses {
                temperature: Some(t),
                ..Default::default()
            };
            animator(Kind::Temperature, |_| {}).frame(60.0, &senses)[0]
        };
        assert_eq!(at(10), rgb(0, 255, 0));
        assert_eq!(at(95), RED);
    }

    #[test]
    fn colors_are_computed_correctly() {
        assert_eq!(hue(0.0), [255.0, 0.0, 0.0]);
        assert_eq!(hue(1.0 / 3.0).map(f32::round), [0.0, 255.0, 0.0]);
        assert_eq!(hue(2.0 / 3.0).map(f32::round), [0.0, 0.0, 255.0]);
        assert_eq!(vivid([80.0; 3], 2.0), [80.0; 3]);
        assert_eq!(vivid([200.0, 100.0, 150.0], 1.0), [200.0, 0.0, 100.0]);
        assert_eq!(vivid([200.0, 100.0, 150.0], 0.0), [200.0, 100.0, 150.0]);
    }
}
