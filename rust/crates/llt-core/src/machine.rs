//! Model detection (C#: `Utils/Compatibility.cs`).

use std::sync::OnceLock;

use crate::{
    registry,
    wmi::{self, CIMV2, ROOT_WMI},
    Result,
};

/// `CapabilityID` values used by this port.
pub mod capability {
    pub const FLIP_TO_START: i32 = 0x0003_0000;
    pub const SUPPORTED_POWER_MODES: i32 = 0x0007_0000;
    pub const LEGION_ZONE_VERSION: i32 = 0x0009_0000;
    pub const OVER_DRIVE: i32 = 0x001A_0000;
    pub const INSTANT_BOOT_AC: i32 = 0x0301_0001;
    pub const INSTANT_BOOT_USB_PD: i32 = 0x0301_0002;
    pub const CPU_FAN_SPEED: i32 = 0x0403_0001;
    pub const GPU_FAN_SPEED: i32 = 0x0403_0002;
    pub const SYSTEM_FAN_SPEED: i32 = 0x0403_0004;
    pub const EXTRA_SYSTEM_FAN_SPEED: i32 = 0x0403_0005;
    pub const MOTHERBOARD_TEMPERATURE: i32 = 0x0501_0000;
    pub const CPU_TEMPERATURE: i32 = 0x0504_0000;
    pub const GPU_TEMPERATURE: i32 = 0x0505_0000;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Series {
    Legion5,
    LegionPro5,
    LegionSlim5,
    Legion7,
    LegionPro7,
    Legion9,
    LegionGo,
    LenovoSlim,
    LegionLegacy,
    IdeaPad,
    IdeaPadGaming,
    Loq,
    Yoga,
    ThinkBook,
    Motorola,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Machine {
    pub vendor: String,
    pub machine_type: String,
    pub model: String,
    pub bios: String,
    pub series: Series,
    pub generation: u32,
    pub smart_fan_version: i32,
    pub legion_zone_version: i32,
    /// Firmware power-mode bits: 0 quiet, 1 balance, 2 performance, 4 extreme, 16 custom.
    power_modes: i32,
    /// `LENOVO_CAPABILITY_DATA_00`; empty on models that do not have it.
    capabilities: Vec<i32>,
}

impl Machine {
    /// Model identity. Works without administrator rights.
    pub fn identity() -> Result<Self> {
        let rows = wmi::query(CIMV2, "SELECT * FROM Win32_ComputerSystemProduct")?;
        let row = rows
            .first()
            .ok_or_else(|| crate::Error::Other("no computer information in WMI".into()))?;
        let machine_type = row.string("Name")?;
        let model = row.string("Version")?;
        let bios =
            registry::read_machine_string(r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSVersion")
                .unwrap_or_default();
        Ok(Self {
            vendor: row.string("Vendor")?,
            series: series(&model, &machine_type),
            generation: generation(&model),
            bios: bios.trim().to_owned(),
            machine_type,
            model,
            smart_fan_version: -1,
            legion_zone_version: -1,
            power_modes: 0,
            capabilities: Vec::new(),
        })
    }

    /// Identity plus firmware capabilities, read once per process.
    pub fn get() -> Result<&'static Self> {
        static MACHINE: OnceLock<Machine> = OnceLock::new();
        if let Some(m) = MACHINE.get() {
            return Ok(m);
        }
        let mut m = Self::identity()?;
        // Fail (and do not cache) if firmware WMI is unreachable, instead of reporting a machine
        // with no features.
        wmi::query(ROOT_WMI, "SELECT * FROM LENOVO_GAMEZONE_DATA")?;
        m.capabilities = wmi::query(ROOT_WMI, "SELECT * FROM LENOVO_CAPABILITY_DATA_00")
            .and_then(|rows| rows.iter().map(|r| r.int("IDs")).collect())
            .unwrap_or_default();
        m.power_modes = feature_value(capability::SUPPORTED_POWER_MODES)
            .or_else(|_| {
                wmi::call("LENOVO_OTHER_METHOD", "GetSupportThermalMode", &[])?.int("mode")
            })
            .unwrap_or(0);
        m.smart_fan_version = game_zone("IsSupportSmartFan").unwrap_or(-1);
        m.legion_zone_version = feature_value(capability::LEGION_ZONE_VERSION)
            .or_else(|_| {
                wmi::call("LENOVO_OTHER_METHOD", "Get_Support_LegionZone_Version", &[])?
                    .int("Version")
            })
            .unwrap_or(-1);
        Ok(MACHINE.get_or_init(|| m))
    }

    pub fn has_capability(&self, id: i32) -> bool {
        self.capabilities.contains(&id)
    }

    pub fn supports_extreme_mode(&self) -> bool {
        self.power_modes & (1 << 4) != 0
            && (matches!(self.smart_fan_version, 6..=8)
                || matches!(self.legion_zone_version, 3..=5))
    }

    /// Fn Lock is reported inverted on some series.
    pub fn is_fn_lock_inverted(&self) -> bool {
        matches!(
            self.series,
            Series::IdeaPad
                | Series::IdeaPadGaming
                | Series::Yoga
                | Series::ThinkBook
                | Series::Motorola
                | Series::Unknown
        )
    }

    pub fn has_quiet_to_performance_bug(&self) -> bool {
        self.has_bios_prefix("J2CN")
    }

    pub fn is_excluded_from_lenovo_lighting(&self) -> bool {
        (self.series == Series::Legion7 && self.generation == 6)
            || (self.has_bios_prefix("GKCN") && self.bios_version().is_some_and(|v| v < 54))
    }

    pub fn supports_capability_over_drive(&self) -> bool {
        self.has_capability(capability::OVER_DRIVE)
            && !(matches!(self.series, Series::Legion7 | Series::LegionPro7)
                && self.generation >= 10)
    }

    fn has_bios_prefix(&self, prefix: &str) -> bool {
        self.bios
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
    }

    /// First two consecutive digits, as in `GKCN54WW`.
    fn bios_version(&self) -> Option<u32> {
        self.bios
            .as_bytes()
            .windows(2)
            .find(|w| w.iter().all(u8::is_ascii_digit))
            .map(|w| u32::from(w[0] - b'0') * 10 + u32::from(w[1] - b'0'))
    }
}

pub(crate) fn feature_value(id: i32) -> Result<i32> {
    wmi::call("LENOVO_OTHER_METHOD", "GetFeatureValue", &[("IDs", id)])?.int("Value")
}

pub(crate) fn set_feature_value(id: i32, value: i32) -> Result<()> {
    wmi::call(
        "LENOVO_OTHER_METHOD",
        "SetFeatureValue",
        &[("IDs", id), ("value", value)],
    )?;
    Ok(())
}

pub(crate) fn game_zone(method: &str) -> Result<i32> {
    wmi::call("LENOVO_GAMEZONE_DATA", method, &[])?.int("Data")
}

pub(crate) fn set_game_zone(method: &str, value: i32) -> Result<()> {
    wmi::call("LENOVO_GAMEZONE_DATA", method, &[("Data", value)])?;
    Ok(())
}

fn series(model: &str, machine_type: &str) -> Series {
    match machine_type {
        "83F0" | "83F1" | "83M0" | "83NX" | "83N2" | "83LY" | "83DG" | "83EW" | "83EG" | "83JJ"
        | "82RC" | "82RB" | "82TB" | "83EF" | "82RE" | "82RD" | "83Q7" | "83Q6" | "83RW"
        | "83VK" => return Series::Legion5,
        "83DH" | "83EX" | "82Y5" | "82Y9" | "82YA" | "83D6" => return Series::LegionSlim5,
        "83LT" | "83F3" | "83DF" | "83F2" | "83LU" | "82WM" | "83NN" | "82WK" | "82JQ" => {
            return Series::LegionPro5
        }
        "83KY" | "83FD" | "82UH" | "82TD" | "82N6" | "83V9" => return Series::Legion7,
        "83RU" | "83F5" | "83DE" | "82WR" | "82WQ" | "82WS" => return Series::LegionPro7,
        "83G0" | "83EY" => return Series::Legion9,
        "83E1" => return Series::LegionGo,
        _ => {}
    }
    // Order matters: "IdeaPad Gaming" before "IdeaPad".
    const KEYWORDS: [(&str, Series); 10] = [
        ("loq", Series::Loq),
        ("ideapad gaming", Series::IdeaPadGaming),
        ("ideapad", Series::IdeaPad),
        ("xiaoxin", Series::IdeaPad),
        ("yoga", Series::Yoga),
        ("lenovo slim", Series::LenovoSlim),
        ("thinkbook", Series::ThinkBook),
        ("legion", Series::LegionLegacy),
        ("motorola", Series::Motorola),
        ("motobook", Series::Motorola),
    ];
    let model = model.to_lowercase();
    KEYWORDS
        .iter()
        .find(|(k, _)| model.contains(k))
        .map_or(Series::Unknown, |(_, s)| *s)
}

fn generation(model: &str) -> u32 {
    let c: Vec<char> = model.chars().collect();
    let number = |start: usize, max: usize| {
        c[start..]
            .iter()
            .take(max)
            .map_while(|d| d.to_digit(10))
            .fold(0, |n, d| n * 10 + d)
    };
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);

    // "16IRX9": a number after three letters.
    if let Some(i) =
        (3..c.len()).find(|&i| digit(i) && c[i - 3..i].iter().all(char::is_ascii_alphabetic))
    {
        return number(i, 2);
    }
    // "G6"
    if let Some(i) = (1..c.len()).find(|&i| digit(i) && c[i - 1].eq_ignore_ascii_case(&'g')) {
        return number(i, 9);
    }
    // A separate 1-2 digit number that is not a screen size.
    model
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|s| matches!(s.len(), 1 | 2))
        .filter_map(|s| s.parse().ok())
        .find(|n| !(14..=18).contains(n))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_generation() {
        assert_eq!(generation("Legion 5 16IRX9"), 9);
        assert_eq!(generation("Legion Pro 5 16IAX10H"), 10);
        assert_eq!(generation("ThinkBook 16p G4"), 4);
        assert_eq!(generation("Legion 16 7"), 7);
        assert_eq!(generation(""), 0);
    }

    #[test]
    fn detects_series() {
        assert_eq!(series("Legion 5 16IRX9", "83DG"), Series::Legion5);
        assert_eq!(
            series("IdeaPad Gaming 3 15ACH6", "82K2"),
            Series::IdeaPadGaming
        );
        assert_eq!(series("LOQ 15IRH8", "82XV"), Series::Loq);
        assert_eq!(series("something", "0000"), Series::Unknown);
    }

    #[test]
    fn parses_bios() {
        let mut m = Machine::identity().unwrap();
        m.series = Series::LegionLegacy;
        m.bios = "GKCN53WW".into();
        assert!(m.is_excluded_from_lenovo_lighting());
        m.bios = "GKCN54WW".into();
        assert!(!m.is_excluded_from_lenovo_lighting());
    }
}
