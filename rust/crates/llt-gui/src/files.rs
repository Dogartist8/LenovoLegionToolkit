//! The Windows open and save dialogs.

use std::path::PathBuf;

use windows::{
    core::{w, PWSTR},
    Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OPENFILENAMEW,
    },
};

/// Blocks until the dialog closes. `None` when it was cancelled.
pub fn open_json() -> Option<PathBuf> {
    dialog("", false)
}

pub fn save_json(name: &str) -> Option<PathBuf> {
    // Characters that Windows does not allow in file names.
    dialog(
        &name.replace(|c: char| c.is_control() || "<>:\"/\\|?*".contains(c), "_"),
        true,
    )
}

fn dialog(name: &str, save: bool) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    for (to, from) in path.iter_mut().zip(name.encode_utf16().take(200)) {
        *to = from;
    }
    let mut info = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: w!("Presets and effects (*.json)\0*.json\0"),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        lpstrDefExt: w!("json"),
        Flags: OFN_NOCHANGEDIR
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let chosen = unsafe {
        if save {
            GetSaveFileNameW(&mut info)
        } else {
            GetOpenFileNameW(&mut info)
        }
    };
    let length = path.iter().position(|c| *c == 0)?;
    chosen
        .as_bool()
        .then(|| String::from_utf16_lossy(&path[..length]).into())
}
