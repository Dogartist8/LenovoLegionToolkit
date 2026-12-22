use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ,
    },
};

use crate::Result;

pub fn read_machine_string(path: &str, name: &str) -> Result<String> {
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(path),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
        Ok(PCWSTR(buffer.as_ptr()).to_string().unwrap_or_default())
    }
}

pub fn write_user_string(path: &str, name: &str, value: &str) -> Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size_of_val(&data[..]) as u32,
        )
        .ok()?;
    }
    Ok(())
}
