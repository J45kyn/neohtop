//! The Windows Task Manager tabs: processes, performance, app history, startup apps, users and services.
pub mod actions;
mod counters;
pub mod extras;
pub mod hardware;
pub mod history;
mod nettrace;
pub mod processes;
pub mod services;
pub mod startup;
pub mod users;

pub use nettrace::stop as stop_network_trace;

use std::sync::Mutex;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, WaitForSingleObject,
            PROCESS_SYNCHRONIZE,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

#[derive(Default)]
pub struct TaskManager {
    counters: Mutex<Option<counters::Counters>>,
    processes: Mutex<processes::Cache>,
    services: Mutex<services::Cache>,
}

/// Closes a Windows handle when it goes out of scope.
pub(crate) struct Owned(pub HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub(crate) fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Windows errors, worded for the person using the app.
pub(crate) fn explain(error: windows::core::Error) -> String {
    if error.code().0 as u32 == 0x8007_0005 {
        "Windows refused this. Restart NeoHtop as administrator and try again.".into()
    } else {
        error.message()
    }
}

pub(crate) fn token_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Owned(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
        .ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}

/// The Windows folder as Windows itself knows it: any of the user's programs can change the SystemRoot variable,
/// and a bare file name is searched for, while NeoHtop may run as administrator.
pub(crate) fn windows_dir() -> std::path::PathBuf {
    let mut buffer = [0u16; 260];
    let length = unsafe {
        windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW(Some(&mut buffer))
    } as usize;
    String::from_utf16_lossy(&buffer[..length]).into()
}

pub(crate) fn explorer() -> String {
    windows_dir()
        .join("explorer.exe")
        .to_string_lossy()
        .into_owned()
}

/// Starts something through the Windows shell. `verb` is "open" or "runas" (asks for administrator rights).
pub(crate) fn shell(verb: &str, file: &str, arguments: &str) -> Result<(), String> {
    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from(verb),
            &HSTRING::from(file),
            &HSTRING::from(arguments),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecute reports success as any value above 32.
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(explain(windows::core::Error::from_thread()))
    }
}

#[tauri::command]
pub fn tm_elevated() -> bool {
    token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false)
}

#[tauri::command]
pub async fn tm_restart_elevated(app: tauri::AppHandle, tab: String) -> Result<(), String> {
    if !tab.chars().all(|c| c.is_ascii_lowercase()) {
        return Err("Unknown tab".into());
    }
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    shell(
        "runas",
        &program.to_string_lossy(),
        &format!("--wait-for {} --tab {tab}", std::process::id()),
    )?;
    app.exit(0);
    Ok(())
}

/// The tab named on the command line, if any (MyNotch and the administrator restart use this).
pub fn tab_argument(arguments: &[String]) -> Option<String> {
    let index = arguments.iter().position(|a| a == "--tab")?;
    arguments.get(index + 1).cloned()
}

#[tauri::command]
pub fn tm_start_tab() -> Option<String> {
    tab_argument(&std::env::args().collect::<Vec<_>>())
}

/// After "Restart as administrator", the old copy must be gone before this one claims to be the only one.
pub fn wait_for_previous() {
    let arguments = std::env::args().collect::<Vec<_>>();
    let Some(pid) = arguments
        .iter()
        .position(|a| a == "--wait-for")
        .and_then(|i| arguments.get(i + 1)?.parse().ok())
    else {
        return;
    };
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let handle = Owned(handle);
            WaitForSingleObject(handle.0, 10_000);
        }
    }
}
