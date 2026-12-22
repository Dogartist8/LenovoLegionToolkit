//! Battery details (C#: `System/Battery.cs`).

use windows::{
    core::PCWSTR,
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
            SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
            GUID_DEVCLASS_BATTERY, HDEVINFO, SP_DEVICE_INTERFACE_DATA,
            SP_DEVICE_INTERFACE_DETAIL_DATA_W,
        },
        Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::Power::{
            BatteryInformation, GetSystemPowerStatus, BATTERY_INFORMATION,
            BATTERY_QUERY_INFORMATION, BATTERY_STATUS, BATTERY_WAIT_STATUS,
            IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_STATUS, IOCTL_BATTERY_QUERY_TAG,
            SYSTEM_POWER_STATUS,
        },
    },
};

use crate::{
    driver::{energy_query, ioctl, IOCTL_ENERGY_BATTERY_INFORMATION},
    Error, Result,
};

#[derive(Debug, Clone, Default)]
pub struct Battery {
    pub on_ac: bool,
    pub percent: u8,
    /// Milliwatts; negative while discharging. `None` if the battery does not report it.
    pub rate_mw: Option<i32>,
    pub charge_mwh: u32,
    pub full_charge_mwh: u32,
    pub design_mwh: u32,
    pub cycles: u32,
    pub temperature_c: Option<f64>,
    /// Year, month, day.
    pub manufactured: Option<(u16, u8, u8)>,
}

impl Battery {
    /// Full-charge capacity as a percentage of the design capacity.
    pub fn health(&self) -> Option<f64> {
        (self.design_mwh > 0)
            .then(|| f64::from(self.full_charge_mwh) / f64::from(self.design_mwh) * 100.0)
    }
}

struct Device {
    handle: HANDLE,
    tag: u32,
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

pub fn is_present() -> bool {
    open().is_ok()
}

pub fn is_on_ac() -> bool {
    power_status().is_ok_and(|s| s.ACLineStatus == 1)
}

pub fn read() -> Result<Battery> {
    let device = open()?;
    let query = BATTERY_QUERY_INFORMATION {
        BatteryTag: device.tag,
        InformationLevel: BatteryInformation,
        ..Default::default()
    };
    let mut info = BATTERY_INFORMATION::default();
    ioctl(
        device.handle,
        IOCTL_BATTERY_QUERY_INFORMATION,
        &query,
        &mut info,
    )?;

    let wait = BATTERY_WAIT_STATUS {
        BatteryTag: device.tag,
        ..Default::default()
    };
    let mut status = BATTERY_STATUS::default();
    ioctl(
        device.handle,
        IOCTL_BATTERY_QUERY_STATUS,
        &wait,
        &mut status,
    )?;

    let power = power_status()?;
    // Extra data from Lenovo's driver; the rest is still useful without it.
    let lenovo = lenovo_information();
    Ok(Battery {
        on_ac: power.ACLineStatus == 1,
        percent: power.BatteryLifePercent,
        rate_mw: (status.Rate != i32::MIN).then_some(status.Rate),
        charge_mwh: status.Capacity,
        full_charge_mwh: info.FullChargedCapacity,
        design_mwh: info.DesignedCapacity,
        cycles: info.CycleCount,
        temperature_c: lenovo.and_then(|l| decode_temperature(l.temperature)),
        manufactured: lenovo.and_then(|l| decode_date(l.manufacture_date)),
    })
}

fn power_status() -> Result<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status)? };
    Ok(status)
}

/// Opens the first battery device that has a battery in it.
fn open() -> Result<Device> {
    unsafe {
        let set = SetupDiGetClassDevsW(
            Some(&GUID_DEVCLASS_BATTERY),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )?;
        let device = (0..)
            .map_while(|index| open_interface(set, index))
            .flatten()
            .next();
        let _ = SetupDiDestroyDeviceInfoList(set);
        device.ok_or_else(|| Error::Unsupported("battery".into()))
    }
}

/// `None` when there are no more devices, `Some(None)` when this one has no usable battery.
unsafe fn open_interface(set: HDEVINFO, index: u32) -> Option<Option<Device>> {
    let mut interface = SP_DEVICE_INTERFACE_DATA {
        cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
        ..Default::default()
    };
    SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVCLASS_BATTERY, index, &mut interface).ok()?;

    let mut size = 0;
    // Expected to fail with "insufficient buffer" while reporting the size.
    let _ = SetupDiGetDeviceInterfaceDetailW(set, &interface, None, 0, Some(&mut size), None);
    if (size as usize) < size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() {
        return Some(None);
    }
    // u32 elements keep the structure aligned.
    let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
    let detail: *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W = buffer.as_mut_ptr().cast();
    (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
    if SetupDiGetDeviceInterfaceDetailW(set, &interface, Some(detail), size, None, None).is_err() {
        return Some(None);
    }
    let Ok(handle) = CreateFileW(
        PCWSTR((&raw const (*detail).DevicePath).cast()),
        GENERIC_READ.0 | GENERIC_WRITE.0,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        None,
        OPEN_EXISTING,
        FILE_ATTRIBUTE_NORMAL,
        None,
    ) else {
        return Some(None);
    };
    let mut device = Device { handle, tag: 0 };
    let ok = ioctl(handle, IOCTL_BATTERY_QUERY_TAG, &0u32, &mut device.tag).is_ok();
    Some((ok && device.tag != 0).then_some(device))
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LenovoBattery {
    _unknown1: [u8; 13],
    temperature: u16,
    manufacture_date: u16,
    first_use_date: u16,
    _unknown2: [u8; 64],
}

fn lenovo_information() -> Option<LenovoBattery> {
    (0..3u32).find_map(|index| {
        let mut info = LenovoBattery {
            _unknown1: [0; 13],
            temperature: 0,
            manufacture_date: 0,
            first_use_date: 0,
            _unknown2: [0; 64],
        };
        energy_query(IOCTL_ENERGY_BATTERY_INFORMATION, index, &mut info).ok()?;
        (!matches!(info.temperature, 0 | u16::MAX)).then_some(info)
    })
}

/// Tenths of a kelvin.
fn decode_temperature(raw: u16) -> Option<f64> {
    let c = (f64::from(raw) - 2731.6) / 10.0;
    (c >= 0.0).then_some(c)
}

fn decode_date(raw: u16) -> Option<(u16, u8, u8)> {
    let (year, month, day) = ((raw >> 9) + 1980, (raw >> 5 & 15) as u8, (raw & 31) as u8);
    ((2018..=2030).contains(&year) && (1..=12).contains(&month) && day > 0)
        .then_some((year, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_lenovo_fields() {
        assert_eq!(size_of::<LenovoBattery>(), 84);
        assert_eq!(std::mem::offset_of!(LenovoBattery, temperature), 14);
        assert!((decode_temperature(3032).unwrap() - 30.04).abs() < 0.01);
        assert_eq!(decode_temperature(1000), None);
        assert_eq!(
            decode_date((2024 - 1980) << 9 | 3 << 5 | 15),
            Some((2024, 3, 15))
        );
        assert_eq!(decode_date(0), None);
    }
}
