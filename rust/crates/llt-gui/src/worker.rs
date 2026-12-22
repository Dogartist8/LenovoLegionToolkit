//! Hardware calls run on this thread, so a slow driver never freezes the window.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use llt_core::{
    battery::{self, Battery},
    feature::{self, Feature, State},
    lighting::{power_mode_color, Lighting},
    machine::Machine,
    player::{Shortcut, View},
    rgb,
    sensors::{Reading, Sensors},
    software, Error, Result,
};

use crate::lights::Lights;

pub enum Request {
    SetFeature(&'static Feature, &'static str),
    SetLighting(Lighting),
    NextPreset,
    Close,
}

pub struct FeatureRow {
    pub feature: &'static Feature,
    pub states: Vec<&'static State>,
    pub current: Option<&'static State>,
}

pub enum Event {
    Machine(Machine),
    /// `None` when there is no 4-zone keyboard.
    Lighting(Option<Lighting>),
    Features(Vec<FeatureRow>),
    Sensors(Reading),
    Battery(Option<Battery>),
    KeyboardAppRunning(bool),
    NeedsAdmin,
    Error(String),
    /// A request finished, successfully or not.
    Done,
}

const REFRESH: Duration = Duration::from_secs(2);
/// How often to look for a new power mode when the keyboard follows it.
const FOLLOW: Duration = Duration::from_millis(500);

/// The color for a power mode, from the list of features.
pub fn power_color(features: &[FeatureRow]) -> Option<rgb::Color> {
    let row = features.iter().find(|r| r.feature.name == "power-mode")?;
    power_mode_color(row.current?.name)
}

pub fn run(
    requests: &Receiver<Request>,
    own_requests: &Sender<Request>,
    events: &Sender<Event>,
    view: View,
    repaint: impl Fn(),
) {
    let send = |event| {
        let _ = events.send(event);
        repaint();
    };
    let report = |result: Result<()>| match result {
        Ok(()) => {}
        Err(Error::AccessDenied) => send(Event::NeedsAdmin),
        Err(e) => send(Event::Error(e.to_string())),
    };

    report(Machine::identity().map(|m| send(Event::Machine(m))));
    let mut lights = match load_lighting() {
        Ok(lighting) => {
            send(Event::Lighting(lighting.clone()));
            lighting.map(|l| Lights::new(l, view, true))
        }
        Err(e) => {
            report(Err(e));
            None
        }
    };
    if let Some(l) = lights
        .as_mut()
        .filter(|l| l.is_playing())
        .filter(|_| !software::is_keyboard_app_running().unwrap_or(false))
    {
        report(l.show());
    }

    // Support does not change while running, so it is only checked once.
    let supported = match feature::supported() {
        Ok((features, needs_admin)) => {
            if needs_admin {
                send(Event::NeedsAdmin);
            }
            features
        }
        Err(e) => {
            report(Err(e));
            Vec::new()
        }
    };
    // Without firmware access the feature list has already reported why.
    let sensors = Sensors::detect().ok();

    let power_mode = supported.iter().find(|f| f.name == "power-mode");

    let mut shortcut: Option<Shortcut> = None;
    let mut refreshed: Option<Instant> = None;
    let mut app_was_running = software::is_keyboard_app_running().unwrap_or(false);
    loop {
        if refreshed.is_none_or(|t| t.elapsed() >= REFRESH) {
            let features = read_features(&supported);
            let reading = sensors.as_ref().map(Sensors::read);
            let app_running = software::is_keyboard_app_running().unwrap_or(false);
            if let Some(l) = &mut lights {
                // Leave the keyboard to the effects app while it is open.
                match (app_was_running, app_running) {
                    (false, true) => l.pause(),
                    (true, false) => report(l.show()),
                    _ => {}
                }
                app_was_running = app_running;
                if !app_running {
                    report(l.set_power(power_color(&features)));
                }
                report(l.set_temperature(reading.as_ref().and_then(|r| r.cpu_temperature)));
            }
            if !supported.is_empty() {
                send(Event::Features(features));
            }
            if let Some(reading) = reading {
                send(Event::Sensors(reading));
            }
            send(Event::Battery(battery::read().ok()));
            send(Event::KeyboardAppRunning(app_running));
            refreshed = Some(Instant::now());
        } else if let (Some(l), Some(mode)) = (&mut lights, power_mode) {
            if l.lighting.match_power_mode && !software::is_keyboard_app_running().unwrap_or(false)
            {
                let color = mode.get().ok().and_then(|s| power_mode_color(s.name));
                report(l.set_power(color));
            }
        }
        if let Some(error) = lights.as_ref().and_then(Lights::take_error) {
            send(Event::Error(error));
        }

        let wanted = lights.as_ref().is_some_and(|l| l.lighting.shortcut);
        if !wanted {
            shortcut = None;
        } else if shortcut.is_none() {
            let requests = own_requests.clone();
            match Shortcut::start(move || {
                let _ = requests.send(Request::NextPreset);
            }) {
                Ok(s) => shortcut = Some(s),
                Err(e) => {
                    report(Err(e));
                    // Switched off rather than failing twice a second.
                    if let Some(l) = &mut lights {
                        l.lighting.shortcut = false;
                        send(Event::Lighting(Some(l.lighting.clone())));
                    }
                }
            }
        }

        let first = match requests.recv_timeout(FOLLOW) {
            Ok(request) => request,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut waiting = std::iter::once(first).chain(requests.try_iter()).peekable();
        while let Some(request) = waiting.next() {
            if matches!(request, Request::Close) {
                if let Some(l) = &mut lights {
                    l.close();
                }
                return;
            }
            // Dragging a slider sends many of these; only the last one matters.
            let outdated = matches!(request, Request::SetLighting(_))
                && matches!(waiting.peek(), Some(Request::SetLighting(_)));
            if !outdated {
                if matches!(request, Request::SetFeature(..)) {
                    refreshed = None;
                }
                let next = matches!(request, Request::NextPreset);
                report(handle(request, lights.as_mut()));
                if let Some(l) = lights.as_ref().filter(|_| next) {
                    send(Event::Lighting(Some(l.lighting.clone())));
                }
            }
            send(Event::Done);
        }
    }
}

fn handle(request: Request, lights: Option<&mut Lights>) -> Result<()> {
    match request {
        Request::SetFeature(feature, state) => feature.set(state),
        Request::SetLighting(lighting) => lights.map_or(Ok(()), |l| l.choose(lighting)),
        Request::NextPreset => lights.map_or(Ok(()), |l| {
            let mut lighting = l.lighting.clone();
            lighting.select_next();
            l.choose(lighting)
        }),
        // Handled by the loop.
        Request::Close => Ok(()),
    }
}

fn load_lighting() -> Result<Option<Lighting>> {
    rgb::is_supported().then(Lighting::load).transpose()
}

fn read_features(features: &[&'static Feature]) -> Vec<FeatureRow> {
    features
        .iter()
        .map(|f| FeatureRow {
            feature: f,
            states: f.states().unwrap_or_default(),
            current: f.get().ok(),
        })
        .collect()
}
