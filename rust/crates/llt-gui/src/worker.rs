//! Hardware calls run on this thread, so a slow driver never freezes the window.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

use llt_core::{
    battery::{self, Battery},
    feature::{self, Feature, State},
    keyboard_app,
    machine::Machine,
    rgb,
    sensors::{Reading, Sensors},
    software, Error, Result,
};

pub enum Request {
    SetFeature(&'static Feature, &'static str),
    ApplyRgb(rgb::State),
    LaunchKeyboardApp,
}

pub struct FeatureRow {
    pub feature: &'static Feature,
    pub states: Vec<&'static State>,
    pub current: Option<&'static State>,
}

pub enum Event {
    Machine(Machine),
    /// `None` when there is no 4-zone keyboard.
    Rgb(Option<rgb::State>),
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

pub fn run(requests: &Receiver<Request>, events: &Sender<Event>, repaint: impl Fn()) {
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
    report(load_rgb().map(|s| send(Event::Rgb(s))));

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

    loop {
        if !supported.is_empty() {
            send(Event::Features(read_features(&supported)));
        }
        if let Some(s) = &sensors {
            send(Event::Sensors(s.read()));
        }
        send(Event::Battery(battery::read().ok()));
        send(Event::KeyboardAppRunning(
            software::is_keyboard_app_running().unwrap_or(false),
        ));

        match requests.recv_timeout(REFRESH) {
            Ok(request) => {
                report(handle(request));
                send(Event::Done);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn handle(request: Request) -> Result<()> {
    match request {
        Request::SetFeature(feature, state) => feature.set(state),
        Request::ApplyRgb(state) => rgb::apply(&state),
        Request::LaunchKeyboardApp => keyboard_app::launch(),
    }
}

fn load_rgb() -> Result<Option<rgb::State>> {
    rgb::is_supported().then(rgb::load).transpose()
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
