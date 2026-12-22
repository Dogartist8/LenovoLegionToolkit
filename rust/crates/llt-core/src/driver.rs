//! Lenovo Energy Management driver (C#: `System/Drivers.cs`).

use std::sync::OnceLock;

use windows::{
    core::w,
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_READ_DATA, FILE_SHARE_READ, FILE_SHARE_WRITE,
            FILE_WRITE_DATA, OPEN_EXISTING,
        },
        System::IO::DeviceIoControl,
    },
};

use crate::Result;

pub const IOCTL_ENERGY_BATTERY_INFORMATION: u32 = 0x8310_2138;
pub const IOCTL_ENERGY_SETTINGS: u32 = 0x8310_20E8;
pub const IOCTL_ENERGY_BATTERY_CHARGE_MODE: u32 = 0x8310_20F8;
pub const IOCTL_ENERGY_BATTERY_NIGHT_CHARGE: u32 = 0x8310_2150;

struct Handle(HANDLE);
// SAFETY: a file handle opened for synchronous I/O may be used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

/// Handle to `\\.\EnergyDrv`, kept open for the life of the process.
fn energy() -> Result<HANDLE> {
    static ENERGY: OnceLock<Handle> = OnceLock::new();
    if let Some(h) = ENERGY.get() {
        return Ok(h.0);
    }
    let handle = unsafe {
        CreateFileW(
            w!(r"\\.\EnergyDrv"),
            FILE_READ_DATA.0 | FILE_WRITE_DATA.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )?
    };
    Ok(ENERGY.get_or_init(|| Handle(handle)).0)
}

pub fn energy_call(code: u32, input: u32) -> Result<u32> {
    let mut out = 0u32;
    ioctl(energy()?, code, &input, &mut out)?;
    Ok(out)
}

pub fn energy_query<O: Copy>(code: u32, input: u32, output: &mut O) -> Result<()> {
    ioctl(energy()?, code, &input, output)
}

/// `I` and `O` must be plain data valid for any bit pattern.
pub fn ioctl<I: Copy, O: Copy>(handle: HANDLE, code: u32, input: &I, out: &mut O) -> Result<()> {
    let mut returned = 0;
    unsafe {
        DeviceIoControl(
            handle,
            code,
            Some((input as *const I).cast()),
            size_of::<I>() as u32,
            Some((out as *mut O).cast()),
            size_of::<O>() as u32,
            Some(&mut returned),
            None,
        )?;
    }
    Ok(())
}
