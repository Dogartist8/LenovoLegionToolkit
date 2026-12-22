//! Launches the bundled L5P-Keyboard-RGB app, which provides the software effects
//! (ambient light, ripple, disco, custom effects...) that the firmware does not have.

use std::{path::PathBuf, process::Command};

use crate::{data_dir, software, Error, Result};

const EXE: &str = "legion-kb-rgb.exe";

/// The app next to this executable, or the build output when running from the source tree.
pub fn find() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [
        dir.join(EXE),
        dir.join("../../L5P-Keyboard-RGB/target/release").join(EXE),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

pub fn launch() -> Result<()> {
    if software::is_keyboard_app_running()? {
        return Err(Error::Other(
            "the keyboard effects app is already running".into(),
        ));
    }
    let exe = find().ok_or_else(|| Error::Other(format!("{EXE} was not found; build it first")))?;
    // It reads and writes `settings.json` in its working directory, so it needs a folder that is
    // writable and is not the toolkit's own, which has a different settings.json.
    let dir = data_dir()?.join("keyboard-rgb");
    std::fs::create_dir_all(&dir)?;
    Command::new(exe).current_dir(dir).spawn()?;
    Ok(())
}
