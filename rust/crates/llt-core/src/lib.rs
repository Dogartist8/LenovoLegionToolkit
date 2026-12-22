//! Hardware access for the Rust port of Lenovo Legion Toolkit.
//!
//! Every constant and encoding here mirrors `LenovoLegionToolkit.Lib`; when changing one, check
//! the C# class named in the module docs. All calls block, so UIs should use a worker thread.

pub mod battery;
mod driver;
pub mod effects;
mod error;
pub mod feature;
pub mod keyboard_app;
pub mod l5p;
pub mod lighting;
pub mod machine;
pub mod player;
mod registry;
pub mod rgb;
mod screen;
pub mod sensors;
pub mod software;
mod wmi;

pub use error::{Error, Result};

use std::path::PathBuf;

/// Settings folder shared with the C# app: `%LOCALAPPDATA%\LenovoLegionToolkit`.
pub fn data_dir() -> Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("LenovoLegionToolkit"))
        .ok_or_else(|| Error::Other("LOCALAPPDATA is not set".into()))
}

/// Lenovo's WMI classes can only be used from an elevated process.
pub fn is_elevated() -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}
