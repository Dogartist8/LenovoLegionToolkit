//! Temperatures and fan speeds (C#: `Controllers/Sensors/SensorsController.cs`).
//! Clock speeds and GPU load are not ported yet.

use std::collections::HashSet;

use crate::{
    machine::{capability as cap, feature_value},
    wmi::{self, Object, ROOT_WMI},
    Error, Result,
};

/// Fan table entry: sensor ID, fan ID.
type Endpoint = (i32, i32);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Source {
    None,
    Capability,
    FanMethod,
}

#[derive(Debug, Clone, Copy)]
enum MaxSpeed {
    CurrentTable,
    DefaultTable,
    TestData,
}

#[derive(Debug, Clone)]
struct Profile {
    cpu: Endpoint,
    gpu: Endpoint,
    required: &'static [Endpoint],
    /// Endpoint and the capability that reads its speed.
    system: Vec<(Endpoint, i32)>,
    temperature: Source,
    speed: Source,
    max: MaxSpeed,
    motherboard: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub cpu_temperature: Option<i32>,
    pub gpu_temperature: Option<i32>,
    pub motherboard_temperature: Option<i32>,
    pub fans: Vec<Fan>,
}

#[derive(Debug, Clone)]
pub struct Fan {
    pub name: String,
    pub rpm: Option<i32>,
    pub max_rpm: Option<i32>,
}

pub struct Sensors {
    profile: Profile,
    max_rpm: Vec<Option<i32>>,
}

impl Sensors {
    pub fn detect() -> Result<Self> {
        let endpoints = match wmi::query(ROOT_WMI, "SELECT * FROM LENOVO_FAN_TABLE_DATA") {
            Ok(rows) => rows
                .iter()
                .map(|r| Ok((r.int("Sensor_ID")?, r.int("Fan_Id")?)))
                .collect::<Result<HashSet<_>>>()?,
            Err(Error::AccessDenied) => return Err(Error::AccessDenied),
            Err(_) => HashSet::new(),
        };
        let profile = match select(&endpoints) {
            Some(p) => p,
            None if test_data_max(1).is_ok() || test_data_max(2).is_ok() => test_data_profile(),
            None => return Err(Error::Unsupported("sensors".into())),
        };
        let max_rpm = fans(&profile)
            .map(|(_, endpoint, _)| max_speed(profile.max, endpoint).ok())
            .collect();
        Ok(Self { profile, max_rpm })
    }

    pub fn read(&self) -> Reading {
        let p = &self.profile;
        let temperature = |id, sensor| {
            let value = match p.temperature {
                Source::None => return None,
                Source::Capability => feature_value(id),
                Source::FanMethod => fan_method(
                    "Fan_GetCurrentSensorTemperature",
                    ("SensorID", sensor),
                    "CurrentSensorTemperature",
                ),
            };
            value.ok().filter(|v| *v > 0)
        };
        Reading {
            cpu_temperature: temperature(cap::CPU_TEMPERATURE, 3),
            gpu_temperature: temperature(cap::GPU_TEMPERATURE, 4),
            motherboard_temperature: p
                .motherboard
                .then(|| feature_value(cap::MOTHERBOARD_TEMPERATURE).ok())
                .flatten()
                .filter(|v| *v > 0),
            fans: fans(p)
                .zip(&self.max_rpm)
                .map(|((name, endpoint, id), max_rpm)| Fan {
                    name,
                    rpm: match p.speed {
                        Source::None => None,
                        Source::Capability => feature_value(id).ok(),
                        Source::FanMethod => fan_method(
                            "Fan_GetCurrentFanSpeed",
                            ("FanID", endpoint.1),
                            "CurrentFanSpeed",
                        )
                        .ok(),
                    }
                    .filter(|v| *v >= 0),
                    max_rpm: *max_rpm,
                })
                .collect(),
        }
    }
}

fn fans(p: &Profile) -> impl Iterator<Item = (String, Endpoint, i32)> + '_ {
    let main = [
        ("CPU fan".to_owned(), p.cpu, cap::CPU_FAN_SPEED),
        ("GPU fan".to_owned(), p.gpu, cap::GPU_FAN_SPEED),
    ];
    let system = p
        .system
        .iter()
        .enumerate()
        .map(|(i, (endpoint, id))| (format!("System fan {}", i + 1), *endpoint, *id));
    main.into_iter().chain(system)
}

/// Known layouts, most specific first. The order is significant.
fn profiles() -> [Profile; 6] {
    let base = Profile {
        cpu: (4, 1),
        gpu: (5, 2),
        required: &[],
        system: vec![],
        temperature: Source::Capability,
        speed: Source::Capability,
        max: MaxSpeed::CurrentTable,
        motherboard: true,
    };
    [
        Profile {
            system: vec![
                ((1, 4), cap::SYSTEM_FAN_SPEED),
                ((5, 5), cap::EXTRA_SYSTEM_FAN_SPEED),
            ],
            ..base.clone()
        },
        Profile {
            cpu: (1, 1),
            system: vec![((4, 4), cap::SYSTEM_FAN_SPEED)],
            ..base.clone()
        },
        Profile {
            cpu: (1, 1),
            required: &[(4, 1)],
            ..base.clone()
        },
        Profile {
            motherboard: false,
            ..base.clone()
        },
        Profile {
            cpu: (3, 0),
            gpu: (4, 1),
            temperature: Source::FanMethod,
            speed: Source::FanMethod,
            motherboard: false,
            ..base.clone()
        },
        Profile {
            cpu: (0, 0),
            gpu: (0, 1),
            temperature: Source::FanMethod,
            speed: Source::FanMethod,
            max: MaxSpeed::DefaultTable,
            motherboard: false,
            ..base
        },
    ]
}

fn test_data_profile() -> Profile {
    Profile {
        cpu: (0, 1),
        gpu: (0, 2),
        required: &[],
        system: vec![],
        temperature: Source::None,
        speed: Source::Capability,
        max: MaxSpeed::TestData,
        motherboard: false,
    }
}

fn select(endpoints: &HashSet<Endpoint>) -> Option<Profile> {
    profiles().into_iter().find_map(|mut p| {
        let has_required = [p.cpu, p.gpu]
            .iter()
            .chain(p.required)
            .all(|e| endpoints.contains(e));
        let needs_system_fan = !p.system.is_empty();
        p.system.retain(|(e, _)| endpoints.contains(e));
        (has_required && !(needs_system_fan && p.system.is_empty())).then_some(p)
    })
}

fn fan_method(method: &str, param: (&str, i32), output: &str) -> Result<i32> {
    wmi::call("LENOVO_FAN_METHOD", method, &[param])?.int(output)
}

fn max_speed(source: MaxSpeed, (sensor, fan): Endpoint) -> Result<i32> {
    let column = match source {
        MaxSpeed::TestData => return test_data_max(fan),
        MaxSpeed::CurrentTable => "CurrentFanMaxSpeed",
        MaxSpeed::DefaultTable => "DefaultFanMaxSpeed",
    };
    let rows = wmi::query(
        ROOT_WMI,
        &format!(
            "SELECT * FROM LENOVO_FAN_TABLE_DATA WHERE Sensor_ID = {sensor} AND Fan_Id = {fan}"
        ),
    )?;
    let speeds: Vec<i32> = rows.iter().map(|r| r.int(column)).collect::<Result<_>>()?;
    speeds
        .into_iter()
        .max()
        .ok_or_else(|| Error::Unsupported("fan maximum speed".into()))
}

fn test_data_max(fan: i32) -> Result<i32> {
    let find = |row: &Object| {
        let index = row.array("FanId").ok()?.iter().position(|id| *id == fan)?;
        row.array("FanMaxSpeed").ok()?.get(index).copied()
    };
    wmi::query(ROOT_WMI, "SELECT * FROM LENOVO_FAN_TEST_DATA")?
        .iter()
        .find_map(find)
        .ok_or_else(|| Error::Unsupported("fan test data".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(e: &[Endpoint]) -> Option<Profile> {
        select(&e.iter().copied().collect())
    }

    #[test]
    fn selects_profile_in_order() {
        let p = pick(&[(4, 1), (5, 2), (1, 4)]).unwrap();
        assert_eq!((p.cpu, p.system.len(), p.motherboard), ((4, 1), 1, true));

        let p = pick(&[(1, 1), (5, 2), (4, 1)]).unwrap();
        assert_eq!((p.cpu, p.system.len()), ((1, 1), 0));

        let p = pick(&[(4, 1), (5, 2)]).unwrap();
        assert_eq!((p.cpu, p.motherboard), ((4, 1), false));

        assert_eq!(pick(&[(3, 0), (4, 1)]).unwrap().speed, Source::FanMethod);
        assert!(pick(&[(9, 9)]).is_none());
    }
}
