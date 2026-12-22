//! Sample data for working on the interface: set `LLT_DEMO` to `dark` or `light` in a debug build.
//! Never touches the hardware.

use std::sync::mpsc::{Receiver, Sender};

use eframe::egui;
use llt_core::{
    battery::Battery,
    effects::{Effect, Kind, Step},
    feature::{self, State},
    lighting::{Lighting, Preset},
    player::View,
    rgb,
    sensors::{Fan, Reading},
};

use crate::{
    lights::Lights,
    worker::{power_color, Event, FeatureRow, Request},
};

pub fn is_enabled() -> bool {
    std::env::var_os("LLT_DEMO").is_some()
}

/// `LLT_DEMO=light` or `dark` overrides the Windows setting.
pub fn apply_theme(ctx: &egui::Context) {
    match std::env::var("LLT_DEMO").as_deref() {
        Ok("light") => ctx.set_theme(egui::Theme::Light),
        Ok("dark") => ctx.set_theme(egui::Theme::Dark),
        _ => {}
    }
}

pub fn run(requests: &Receiver<Request>, events: &Sender<Event>, view: View, repaint: impl Fn()) {
    let send = |event| {
        let _ = events.send(event);
        repaint();
    };
    if let Ok(machine) = llt_core::machine::Machine::identity() {
        send(Event::Machine(machine));
    }
    let mut lighting = Lighting::from_csharp(&rgb::State::default());
    for (name, kind) in [
        ("Typing ripple", Kind::Ripple),
        ("Night drive with a very long name", Kind::Swipe),
        ("Police", Kind::Custom),
    ] {
        lighting.add([Preset {
            name: name.into(),
            effect: Effect {
                kind,
                steps: [[255, 0, 0], [0, 0, 255]]
                    .map(|[r, g, b]| Step {
                        colors: [rgb::Color { r, g, b }; 4],
                        fade_ms: 200,
                        hold_ms: 350,
                    })
                    .to_vec(),
                ..Default::default()
            },
        }]);
    }
    lighting.selected = Some(0);
    send(Event::Lighting(Some(lighting.clone())));
    let mut lights = Lights::new(lighting, view, false);
    let fan = |name: &str, rpm, max_rpm| Fan {
        name: name.into(),
        rpm: Some(rpm),
        max_rpm,
    };
    send(Event::Sensors(Reading {
        cpu_temperature: Some(64),
        gpu_temperature: Some(83),
        motherboard_temperature: Some(41),
        fans: vec![fan("CPU fan", 2600, Some(5400)), fan("GPU fan", 2300, None)],
    }));
    send(Event::Battery(Some(Battery {
        on_ac: true,
        percent: 72,
        rate_mw: Some(38_400),
        charge_mwh: 50_500,
        full_charge_mwh: 70_200,
        design_mwh: 80_000,
        cycles: 208,
        temperature_c: Some(31.4),
        manufactured: Some((2024, 8, 19)),
    })));

    let mut current: Vec<&'static State> =
        feature::ALL.iter().map(|f| &f.all_states()[1]).collect();
    let rows = |current: &[&'static State]| {
        let row = |(f, c): (&'static feature::Feature, &&'static State)| FeatureRow {
            feature: f,
            states: f
                .all_states()
                .iter()
                .filter(|s| s.name != "GodMode")
                .collect(),
            current: Some(*c),
        };
        feature::ALL
            .iter()
            .zip(current)
            .map(row)
            .collect::<Vec<_>>()
    };
    let _ = lights.set_temperature(Some(64));
    let _ = lights.set_power(power_color(&rows(&current)));
    send(Event::Features(rows(&current)));
    while let Ok(request) = requests.recv() {
        match request {
            Request::SetFeature(feature, name) => {
                let index = feature::ALL.iter().position(|f| f.name == feature.name);
                let state = feature.all_states().iter().find(|s| s.name == name);
                if let (Some(i), Some(state)) = (index, state) {
                    current[i] = state;
                }
                let _ = lights.set_power(power_color(&rows(&current)));
                send(Event::Features(rows(&current)));
            }
            Request::SetLighting(lighting) => {
                let _ = lights.choose(lighting);
            }
            Request::NextPreset => {}
            Request::Close => return,
        }
        send(Event::Done);
    }
}
