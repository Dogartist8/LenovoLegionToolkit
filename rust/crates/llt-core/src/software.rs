//! Detection of other programs that control the same hardware
//! (C#: `SoftwareDisabler/VantageDisabler.cs`). Detection only; nothing is stopped or disabled.

use windows::{
    core::HSTRING,
    Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Services::{
                CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
                SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS, SERVICE_STATUS, SERVICE_STOPPED,
            },
        },
    },
};

use crate::Result;

const VANTAGE_PROCESSES: [&str; 6] = [
    "BGHelper",
    "Lenovo.Modern.ImController",
    "Lenovo.Vantage",
    "LenovoVantage",
    "QSHelper",
    "ScheduleEventAction",
];
const VANTAGE_SERVICES: [&str; 2] = ["ImControllerService", "LenovoVantageService"];

pub fn is_vantage_running() -> Result<bool> {
    Ok(VANTAGE_SERVICES.iter().any(|s| is_service_running(s))
        || running_processes()?.iter().any(|p| {
            VANTAGE_PROCESSES
                .iter()
                .any(|v| starts_with_ignore_case(p, v))
        }))
}

/// Whether the L5P-Keyboard-RGB app is running; its effects overwrite presets.
pub fn is_keyboard_app_running() -> Result<bool> {
    Ok(running_processes()?
        .iter()
        .any(|p| p.eq_ignore_ascii_case("legion-kb-rgb.exe")))
}

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn is_service_running(name: &str) -> bool {
    unsafe {
        let Ok(manager) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
            return false;
        };
        let mut running = false;
        if let Ok(service) = OpenServiceW(manager, &HSTRING::from(name), SERVICE_QUERY_STATUS) {
            let mut status = SERVICE_STATUS::default();
            running = QueryServiceStatus(service, &mut status).is_ok()
                && status.dwCurrentState != SERVICE_STOPPED;
            let _ = CloseServiceHandle(service);
        }
        let _ = CloseServiceHandle(manager);
        running
    }
}

fn running_processes() -> Result<Vec<String>> {
    let mut names = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(snapshot, &mut entry);
        while next.is_ok() {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]));
            next = Process32NextW(snapshot, &mut entry);
        }
        let _ = CloseHandle(snapshot);
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_processes() {
        assert!(!running_processes().unwrap().is_empty());
        assert!(starts_with_ignore_case(
            "lenovovantage-(x).exe",
            "LenovoVantage"
        ));
        assert!(!starts_with_ignore_case("Len", "LenovoVantage"));
    }
}
