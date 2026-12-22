//! Toggleable hardware features (C#: `Features/*.cs`).
//!
//! Feature and state names match the C# command line, so scripts keep working.

use std::{sync::OnceLock, thread::sleep, time::Duration};

use crate::{
    battery,
    driver::{
        self, IOCTL_ENERGY_BATTERY_CHARGE_MODE, IOCTL_ENERGY_BATTERY_NIGHT_CHARGE,
        IOCTL_ENERGY_SETTINGS,
    },
    machine::{capability, feature_value, game_zone, set_feature_value, set_game_zone, Machine},
    registry,
    wmi::{self, ROOT_WMI},
    Error, Result,
};

#[derive(Debug, PartialEq)]
pub struct State {
    pub name: &'static str,
    pub label: &'static str,
    value: i32,
}

const fn state(name: &'static str, label: &'static str, value: i32) -> State {
    State { name, label, value }
}

static OFF_ON: [State; 2] = [state("Off", "Off", 0), state("On", "On", 1)];

const QUIET: i32 = 0;
const BALANCE: i32 = 1;
const PERFORMANCE: i32 = 2;
const EXTREME: i32 = 223;
const CUSTOM: i32 = 254;
static POWER_MODE: [State; 5] = [
    state("Quiet", "Quiet", QUIET),
    state("Balance", "Balance", BALANCE),
    state("Performance", "Performance", PERFORMANCE),
    state("Extreme", "Extreme", EXTREME),
    state("GodMode", "Custom", CUSTOM),
];

const CONSERVATION: i32 = 0;
const NORMAL: i32 = 1;
const RAPID_CHARGE: i32 = 2;
static BATTERY: [State; 3] = [
    state("Conservation", "Conservation", CONSERVATION),
    state("Normal", "Normal", NORMAL),
    state("RapidCharge", "Rapid charge", RAPID_CHARGE),
];

static ALWAYS_ON_USB: [State; 3] = [
    state("Off", "Off", 0),
    state("OnWhenSleeping", "On, when sleeping", 1),
    state("OnAlways", "On, always", 2),
];

/// Bit 0 is the AC adapter, bit 1 is USB power delivery.
static INSTANT_BOOT: [State; 4] = [
    state("Off", "Off", 0),
    state("AcAdapter", "AC adapter", 1),
    state("UsbPowerDelivery", "USB power delivery", 2),
    state(
        "AcAdapterAndUsbPowerDelivery",
        "AC adapter and USB power delivery",
        3,
    ),
];

static HYBRID_MODE: [State; 4] = [
    state("On", "Hybrid", 0),
    state("OnIGPUOnly", "Hybrid, iGPU only", 1),
    state("OnAuto", "Hybrid, auto", 2),
    state("Off", "dGPU", 3),
];

#[derive(Clone, Copy)]
enum Kind {
    PowerMode,
    Battery,
    BatteryNightCharge,
    AlwaysOnUsb,
    InstantBoot,
    FlipToStart,
    HybridMode,
    OverDrive,
    FnLock,
    WinKey,
    PortsBacklight,
}

pub struct Feature {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    states: &'static [State],
    kind: Kind,
}

macro_rules! feature {
    ($name:literal, $title:literal, $description:literal, $states:expr, $kind:ident) => {
        Feature {
            name: $name,
            title: $title,
            description: $description,
            states: $states,
            kind: Kind::$kind,
        }
    };
}

pub static ALL: [Feature; 11] = [
    feature!(
        "power-mode",
        "Power mode",
        "Also changed with Fn+Q.",
        &POWER_MODE,
        PowerMode
    ),
    feature!(
        "battery",
        "Battery mode",
        "Conservation limits charge to extend battery life.",
        &BATTERY,
        Battery
    ),
    feature!(
        "battery-night-charge",
        "Night charge",
        "Charge slowly overnight.",
        &OFF_ON,
        BatteryNightCharge
    ),
    feature!(
        "always-on-usb",
        "Always on USB",
        "Charge USB devices while the laptop is off or asleep.",
        &ALWAYS_ON_USB,
        AlwaysOnUsb
    ),
    feature!(
        "instant-boot",
        "Instant boot",
        "Turn on when a charger is connected.",
        &INSTANT_BOOT,
        InstantBoot
    ),
    feature!(
        "flip-to-start",
        "Flip to start",
        "Turn on when the lid is opened.",
        &OFF_ON,
        FlipToStart
    ),
    feature!(
        "hybrid-mode",
        "GPU working mode",
        "Read-only in the Rust port.",
        &HYBRID_MODE,
        HybridMode
    ),
    feature!(
        "over-drive",
        "Display overdrive",
        "Faster pixel response.",
        &OFF_ON,
        OverDrive
    ),
    feature!(
        "fn-lock",
        "Fn lock",
        "Use F1-F12 without holding Fn.",
        &OFF_ON,
        FnLock
    ),
    feature!(
        "win-key",
        "Windows key",
        "Turn off to avoid accidental presses in games.",
        &OFF_ON,
        WinKey
    ),
    feature!(
        "ports-backlight",
        "Ports backlight",
        "Lights for the rear ports.",
        &OFF_ON,
        PortsBacklight
    ),
];

/// Features this machine has, and whether some could not be checked without administrator rights.
pub fn supported() -> Result<(Vec<&'static Feature>, bool)> {
    let (mut found, mut needs_admin) = (Vec::new(), false);
    for f in &ALL {
        match f.is_supported() {
            Ok(true) => found.push(f),
            Ok(false) => {}
            Err(Error::AccessDenied) => needs_admin = true,
            Err(e) => return Err(e),
        }
    }
    Ok((found, needs_admin))
}

pub fn find(name: &str) -> Result<&'static Feature> {
    ALL.iter()
        .find(|f| f.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| Error::Other(format!("unknown feature: {name}")))
}

impl Feature {
    pub fn is_read_only(&self) -> bool {
        matches!(self.kind, Kind::HybridMode)
    }

    /// `Ok(false)` means the hardware lacks it; errors such as missing rights are returned.
    pub fn is_supported(&self) -> Result<bool> {
        let reads = || match self.read() {
            Ok(_) => Ok(true),
            Err(Error::AccessDenied) => Err(Error::AccessDenied),
            Err(_) => Ok(false),
        };
        match self.kind {
            Kind::PowerMode => Ok(Machine::get()?.smart_fan_version > 0),
            Kind::Battery | Kind::BatteryNightCharge => {
                if battery::is_present() {
                    reads()
                } else {
                    Ok(false)
                }
            }
            Kind::AlwaysOnUsb | Kind::FnLock => reads(),
            Kind::InstantBoot => {
                let machine = Machine::get()?;
                Ok(machine.has_capability(capability::INSTANT_BOOT_AC)
                    && machine.has_capability(capability::INSTANT_BOOT_USB_PD))
            }
            Kind::FlipToStart => Ok(Machine::get()?.has_capability(capability::FLIP_TO_START)),
            Kind::HybridMode => {
                Ok(has_game_zone("IsSupportGSync")? || has_game_zone("IsSupportIGPUMode")?)
            }
            Kind::OverDrive => {
                Ok(Machine::get()?.supports_capability_over_drive()
                    || has_game_zone("IsSupportOD")?)
            }
            Kind::WinKey => has_game_zone("IsSupportDisableWinKey"),
            Kind::PortsBacklight => {
                if Machine::get()?.is_excluded_from_lenovo_lighting() {
                    return Ok(false);
                }
                let found = wmi::query(
                    ROOT_WMI,
                    "SELECT * FROM LENOVO_LIGHTING_DATA WHERE Lighting_ID = 5 \
                     AND Control_Interface = 1 AND Lighting_Type = 0",
                );
                match found {
                    Ok(rows) if !rows.is_empty() => reads(),
                    Err(Error::AccessDenied) => Err(Error::AccessDenied),
                    _ => Ok(false),
                }
            }
        }
    }

    /// Every state, including those this machine lacks or that cannot be chosen.
    pub fn all_states(&self) -> &'static [State] {
        self.states
    }

    /// States the user may choose on this machine.
    pub fn states(&self) -> Result<Vec<&'static State>> {
        let has_extreme =
            matches!(self.kind, Kind::PowerMode) && Machine::get()?.supports_extreme_mode();
        Ok(self
            .states
            .iter()
            .filter(|s| match (self.kind, s.value) {
                (Kind::PowerMode, EXTREME) => has_extreme,
                // Custom mode must be entered with its preset applied; that is not ported yet.
                (Kind::PowerMode, CUSTOM) => false,
                _ => true,
            })
            .collect())
    }

    pub fn get(&self) -> Result<&'static State> {
        let value = self.read()?;
        self.states
            .iter()
            .find(|s| s.value == value)
            .ok_or_else(|| Error::Other(format!("{}: unknown state {value}", self.name)))
    }

    pub fn set(&self, name: &str) -> Result<()> {
        if self.is_read_only() {
            return Err(Error::Other(format!(
                "{} is read-only in the Rust port",
                self.name
            )));
        }
        if !self.is_supported()? {
            return Err(Error::Unsupported(self.name.into()));
        }
        let state = self
            .states()?
            .into_iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| Error::Other(format!("{}: invalid state {name}", self.name)))?;
        self.write(state.value)
    }

    fn read(&self) -> Result<i32> {
        match self.kind {
            Kind::PowerMode => Ok(game_zone("GetSmartFanMode")? - 1),
            Kind::Battery => Ok(decode_battery(driver::energy_call(
                IOCTL_ENERGY_BATTERY_CHARGE_MODE,
                0xFF,
            )?)),
            Kind::BatteryNightCharge => decode_night_charge(driver::energy_call(
                IOCTL_ENERGY_BATTERY_NIGHT_CHARGE,
                0x11,
            )?),
            Kind::AlwaysOnUsb => Ok(decode_always_on_usb(driver::energy_call(
                IOCTL_ENERGY_SETTINGS,
                0x2,
            )?)),
            Kind::FnLock => {
                let on = driver::energy_call(IOCTL_ENERGY_SETTINGS, 0x2)? & (1 << 10) != 0;
                Ok((on != is_fn_lock_inverted()?).into())
            }
            Kind::InstantBoot => {
                let ac = feature_value(capability::INSTANT_BOOT_AC)? & 1;
                let usb = feature_value(capability::INSTANT_BOOT_USB_PD)? & 1;
                Ok(ac | usb << 1)
            }
            Kind::FlipToStart => feature_value(capability::FLIP_TO_START),
            Kind::HybridMode => {
                if has_game_zone("IsSupportGSync")? && game_zone("GetGSyncStatus")? == 1 {
                    Ok(3)
                } else if has_game_zone("IsSupportIGPUMode")? {
                    game_zone("GetIGPUModeStatus")
                } else {
                    Ok(0)
                }
            }
            Kind::OverDrive => {
                if Machine::get()?.supports_capability_over_drive() {
                    feature_value(capability::OVER_DRIVE)
                } else {
                    game_zone("GetODStatus")
                }
            }
            Kind::WinKey => game_zone("GetWinKeyStatus"),
            Kind::PortsBacklight => wmi::call(
                "LENOVO_LIGHTING_METHOD",
                "Get_Lighting_Current_Status",
                &[("Lighting_ID", 5)],
            )?
            .int("Current_State_Type"),
        }
    }

    fn write(&self, value: i32) -> Result<()> {
        match self.kind {
            Kind::PowerMode => self.write_power_mode(value),
            Kind::Battery => {
                self.write_driver(
                    IOCTL_ENERGY_BATTERY_CHARGE_MODE,
                    encode_battery(value),
                    value,
                )?;
                // Vantage and the C# app restore the mode stored here.
                registry::write_user_string(
                    r"Software\Lenovo\VantageService\AddinData\IdeaNotebookAddin",
                    "BatteryChargeMode",
                    ["Storage", "Normal", "Quick"][value as usize],
                )
            }
            Kind::BatteryNightCharge => {
                let code = if value == 1 { 0x8000_0012 } else { 0x12 };
                self.write_driver(IOCTL_ENERGY_BATTERY_NIGHT_CHARGE, &[code], value)
            }
            Kind::AlwaysOnUsb => {
                self.write_driver(IOCTL_ENERGY_SETTINGS, encode_always_on_usb(value), value)
            }
            Kind::FnLock => {
                let on = (value == 1) != is_fn_lock_inverted()?;
                self.write_driver(IOCTL_ENERGY_SETTINGS, &[if on { 0xE } else { 0xF }], value)
            }
            Kind::InstantBoot => {
                set_feature_value(capability::INSTANT_BOOT_AC, value & 1)?;
                set_feature_value(capability::INSTANT_BOOT_USB_PD, value >> 1)
            }
            Kind::FlipToStart => set_feature_value(capability::FLIP_TO_START, value),
            Kind::OverDrive => {
                if Machine::get()?.supports_capability_over_drive() {
                    set_feature_value(capability::OVER_DRIVE, value)
                } else {
                    set_game_zone("SetODStatus", value)
                }
            }
            Kind::WinKey => set_game_zone("SetWinKeyStatus", value),
            Kind::PortsBacklight => wmi::call(
                "LENOVO_LIGHTING_METHOD",
                "Set_Lighting_Current_Status",
                &[
                    ("Lighting_ID", 5),
                    ("Current_State_Type", value),
                    ("Current_Brightness_Level", 0),
                ],
            )
            .map(drop),
            Kind::HybridMode => unreachable!("rejected by set()"),
        }
    }

    fn write_power_mode(&self, value: i32) -> Result<()> {
        if matches!(value, PERFORMANCE | EXTREME) && !battery::is_on_ac() {
            return Err(Error::Other(
                "this power mode needs the power adapter".into(),
            ));
        }
        let current = self.read()?;
        if current == CUSTOM {
            // The C# app also resets GPU power limits here; that is not ported yet.
            return Err(Error::Other(
                "Custom mode is active; leave it with Fn+Q or the C# app".into(),
            ));
        }
        if Machine::get()?.has_quiet_to_performance_bug()
            && current == QUIET
            && value == PERFORMANCE
        {
            set_game_zone("SetSmartFanMode", BALANCE + 1)?;
            sleep(Duration::from_millis(500));
        }
        set_game_zone("SetSmartFanMode", value + 1)
    }

    /// Sends driver codes, then waits up to 500 ms for the state to change.
    fn write_driver(&self, ioctl: u32, codes: &[u32], expected: i32) -> Result<()> {
        for code in codes {
            driver::energy_call(ioctl, *code)?;
            sleep(Duration::from_millis(20));
        }
        for _ in 0..10 {
            if self.read()? == expected {
                return Ok(());
            }
            sleep(Duration::from_millis(50));
        }
        Err(Error::Other(format!(
            "{}: the driver did not apply the change",
            self.name
        )))
    }
}

/// Only needs the model name, so Fn lock works without administrator rights.
fn is_fn_lock_inverted() -> Result<bool> {
    static INVERTED: OnceLock<bool> = OnceLock::new();
    if let Some(i) = INVERTED.get() {
        return Ok(*i);
    }
    let inverted = Machine::identity()?.is_fn_lock_inverted();
    Ok(*INVERTED.get_or_init(|| inverted))
}

/// A missing method means the feature is missing; missing rights are still an error.
fn has_game_zone(method: &str) -> Result<bool> {
    match game_zone(method) {
        Ok(v) => Ok(v > 0),
        Err(Error::AccessDenied) => Err(Error::AccessDenied),
        Err(_) => Ok(false),
    }
}

fn decode_battery(raw: u32) -> i32 {
    if raw & 0x20 != 0 {
        CONSERVATION
    } else if raw & 0x04 != 0 {
        RAPID_CHARGE
    } else {
        NORMAL
    }
}

fn encode_battery(value: i32) -> &'static [u32] {
    match value {
        CONSERVATION => &[0x08, 0x03],
        RAPID_CHARGE => &[0x05, 0x07],
        _ => &[0x05, 0x08],
    }
}

fn decode_night_charge(raw: u32) -> Result<i32> {
    if raw & 1 == 0 {
        return Err(Error::Unsupported("battery-night-charge".into()));
    }
    Ok((raw & (1 << 4) != 0).into())
}

fn decode_always_on_usb(raw: u32) -> i32 {
    let raw = raw.swap_bytes();
    match (raw & (1 << 31) != 0, raw & (1 << 23) != 0) {
        (false, _) => 0,
        (true, false) => 1,
        (true, true) => 2,
    }
}

fn encode_always_on_usb(value: i32) -> &'static [u32] {
    match value {
        1 => &[0xA, 0x12],
        2 => &[0xA, 0x13],
        _ => &[0xB, 0x12],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_codes_match_csharp() {
        assert_eq!(decode_battery(0x20 | 0x04), CONSERVATION);
        assert_eq!(decode_battery(0x04), RAPID_CHARGE);
        assert_eq!(decode_battery(0), NORMAL);
        assert_eq!(encode_battery(CONSERVATION), [0x08, 0x03]);
        assert_eq!(encode_battery(NORMAL), [0x05, 0x08]);
        assert_eq!(encode_battery(RAPID_CHARGE), [0x05, 0x07]);
    }

    #[test]
    fn night_charge_needs_valid_bit() {
        assert!(decode_night_charge(0x10).is_err());
        assert_eq!(decode_night_charge(0x11).unwrap(), 1);
        assert_eq!(decode_night_charge(0x01).unwrap(), 0);
    }

    #[test]
    fn always_on_usb_bits() {
        assert_eq!(decode_always_on_usb(0), 0);
        assert_eq!(decode_always_on_usb(0x80), 1);
        assert_eq!(decode_always_on_usb(0x8080), 2);
        assert_eq!(decode_always_on_usb(0x8000), 0);
    }

    #[test]
    fn names_are_unique_and_found() {
        for f in &ALL {
            assert!(std::ptr::eq(find(f.name).unwrap(), f));
        }
        assert!(find("nope").is_err());
    }
}
