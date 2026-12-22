//! Plays a software effect on the keyboard from its own thread.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime},
};

use legion_input::{EventKind, Input, Key, Subscription};

use crate::{
    effects::{Animator, Effect, Kind, Senses},
    rgb::{self, Color, Description, Device},
    screen::Screen,
    Error, Result,
};

mod zones {
    // Which keys belong to which zone, straight from upstream so updates carry over.
    include!("../../../L5P-Keyboard-RGB/app/src/manager/effects/zones.rs");
}

const FRAME: Duration = Duration::from_millis(33);
const SCREEN_INTERVAL: Duration = Duration::from_millis(60);
/// Unchanged colors are sent again this often, because the keyboard forgets them during sleep.
/// Also how long to wait before trying a failed keyboard again.
const RESEND: Duration = Duration::from_secs(2);

/// The colors being shown, before brightness is applied.
pub type View = Arc<Mutex<Option<[Color; 4]>>>;

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub effect: Effect,
    /// Replaces the colors of the effect.
    pub color: Option<Color>,
    pub temperature: Option<i32>,
}

struct Shared {
    program: Mutex<Program>,
    error: Mutex<Option<String>>,
    stop: AtomicBool,
}

/// Stops when dropped, leaving the last colors on the keyboard.
pub struct Player {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// With `hardware` off, only `view` is updated.
    pub fn start(program: Program, view: View, hardware: bool) -> Result<Self> {
        if hardware {
            rgb::take_control()?;
        }
        let shared = Arc::new(Shared {
            program: Mutex::new(program),
            error: Mutex::default(),
            stop: AtomicBool::new(false),
        });
        let thread = std::thread::Builder::new().name("effects".into()).spawn({
            let shared = shared.clone();
            move || play(&shared, &view, hardware)
        })?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    pub fn set(&self, program: Program) {
        *lock(&self.shared.program) = program;
    }

    /// A problem since the last call. Playing continues when the problem goes away.
    pub fn take_error(&self) -> Option<String> {
        lock(&self.shared.error).take()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The values stay usable even if another thread panicked while holding them.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn play(shared: &Shared, view: &View, hardware: bool) {
    let report = |e: String| *lock(&shared.error) = Some(e);
    let mut playing: Option<(Effect, Animator)> = None;
    let mut keys: Option<Keys> = None;
    let mut screen: Option<Screen> = None;
    let mut screen_read = Instant::now();
    let mut senses = Senses::default();
    let mut output = hardware.then(Output::default);
    let mut last = Instant::now();

    while !shared.stop.load(Ordering::Relaxed) {
        let program = lock(&shared.program).clone();
        let percent = program.effect.percent;
        let mut effect = program.effect;
        // Brightness is not part of the animation, so changing it must not restart it.
        effect.percent = 0;
        if let Some(color) = program.color {
            effect.colors = [color; 4];
        }
        if playing.as_ref().is_none_or(|(e, _)| *e != effect) {
            // Keys and the screen are only read by the effects that need them.
            if !effect.kind.needs_keys() {
                keys = None;
            } else if keys.is_none() {
                match Input::new() {
                    Ok(input) => keys = Some(Keys::new(input)),
                    Err(e) => report(format!("cannot see key presses: {e}")),
                }
            }
            if effect.kind != Kind::AmbientLight {
                screen = None;
            } else if screen.is_none() {
                match Screen::new() {
                    Ok(s) => screen = Some(s),
                    Err(e) => report(format!("cannot read the screen: {e}")),
                }
            }
            senses = Senses::default();
            playing = Some((effect.clone(), Animator::new(&effect, seed())));
        }

        senses.temperature = program.temperature;
        if let Some(keys) = &mut keys {
            (senses.zones, senses.any_key) = keys.read();
        }
        if let Some(screen) = &screen {
            if senses.screen.is_none() || screen_read.elapsed() >= SCREEN_INTERVAL {
                screen_read = Instant::now();
                senses.screen = screen.zones().or(senses.screen);
            }
        }

        let now = Instant::now();
        let elapsed = (now - last).as_secs_f32();
        last = now;
        if let Some((_, animator)) = &mut playing {
            let frame = animator.frame(elapsed, &senses);
            *lock(view) = Some(frame);
            if let Some(output) = &mut output {
                if let Err(e) = output.show(&Description::steady(frame).dimmed(percent)) {
                    report(format!("cannot reach the keyboard: {e}"));
                }
            }
        }
        std::thread::sleep(FRAME.saturating_sub(now.elapsed()));
    }
    *lock(view) = None;
}

fn seed() -> u64 {
    SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(1, |d| d.as_nanos() as u64)
}

#[derive(Default)]
struct Output {
    device: Option<Device>,
    shown: Option<Description>,
    sent: Option<Instant>,
    failing: bool,
}

impl Output {
    /// Reports a failure once, then keeps trying quietly.
    fn show(&mut self, lighting: &Description) -> Result<()> {
        let recent = self.sent.is_some_and(|t| t.elapsed() < RESEND);
        if recent && (self.failing || self.shown.as_ref() == Some(lighting)) {
            return Ok(());
        }
        self.sent = Some(Instant::now());
        let result = self.send(lighting);
        let first_failure = result.is_err() && !self.failing;
        self.failing = result.is_err();
        if self.failing {
            self.device = None;
        } else {
            self.shown = Some(lighting.clone());
        }
        if first_failure {
            result
        } else {
            Ok(())
        }
    }

    fn send(&mut self, lighting: &Description) -> Result<()> {
        let device = match self.device.take() {
            Some(device) => device,
            None => Device::open()?,
        };
        self.device.insert(device).show(Some(lighting))
    }
}

/// Watches for Windows key + right Alt until dropped.
pub struct Shortcut {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Shortcut {
    pub fn start(pressed: impl Fn() + Send + 'static) -> Result<Self> {
        let input =
            Input::new().map_err(|e| Error::Other(format!("cannot see key presses: {e}")))?;
        let events = input.subscribe();
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new().name("shortcut".into()).spawn({
            let stop = stop.clone();
            move || {
                let mut was_down = false;
                while !stop.load(Ordering::Relaxed) {
                    if events.recv_timeout(Duration::from_millis(100)).is_ok() {
                        let down = input.chord_pressed([Key::MetaLeft, Key::AltRight]);
                        if down && !was_down {
                            pressed();
                        }
                        was_down = down;
                    }
                }
            }
        })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Keys {
    input: Input,
    events: Subscription,
}

impl Keys {
    fn new(input: Input) -> Self {
        let events = input.subscribe();
        Self { input, events }
    }

    /// Keys held now or pressed since the last call, so quick presses are not missed.
    fn read(&mut self) -> ([bool; 4], bool) {
        let mut keys = self.input.pressed_keys();
        while let Ok(event) = self.events.try_recv() {
            if let EventKind::KeyDown(key) = event.kind {
                keys.insert(key);
            }
        }
        (key_zones(&keys), !keys.is_empty())
    }
}

fn key_zones<'a>(keys: impl IntoIterator<Item = &'a Key> + Copy) -> [bool; 4] {
    zones::KEY_ZONES.map(|zone| keys.into_iter().any(|key| zone.contains(key)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_to_zones() {
        assert_eq!(key_zones(&[Key::Escape]), [true, false, false, false]);
        assert_eq!(
            key_zones(&[Key::Space, Key::Numpad5]),
            [false, true, false, true]
        );
        assert_eq!(key_zones(&[]), [false; 4]);
    }

    #[test]
    fn plays_without_hardware_and_stops() {
        let view = View::default();
        let mut program = Program {
            effect: Effect {
                kind: Kind::ColorCycle,
                ..Default::default()
            },
            color: None,
            temperature: None,
        };
        let player = Player::start(program.clone(), view.clone(), false).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        assert!(lock(&view).is_some());
        program.effect.kind = Kind::Fade;
        program.color = Some(Color { r: 1, g: 2, b: 3 });
        player.set(program);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(*lock(&view), Some([Color { r: 1, g: 2, b: 3 }; 4]));
        assert_eq!(player.take_error(), None);
        drop(player);
        assert!(lock(&view).is_none());
    }
}
