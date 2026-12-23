//! What Task Manager can do to a process, and "Run new task".
use super::{
    explain,
    processes::{frame, open, path_of, PRIORITIES},
    shell, Owned,
};
use crate::state::AppState;
use std::{os::windows::io::AsRawHandle, path::Path, time::Duration};
use tauri::Manager;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Foundation::{FILETIME, HANDLE},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Diagnostics::Debug::{MiniDumpWithFullMemory, MiniDumpWriteDump},
            Threading::{
                GetPriorityClass, GetProcessAffinityMask, GetProcessTimes, ProcessPowerThrottling,
                SetPriorityClass, SetProcessAffinityMask, SetProcessInformation, TerminateProcess,
                IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS,
                PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
                PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SET_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ,
            },
        },
        UI::Shell::{SHObjectProperties, SHOP_FILEPATH},
    },
};

/// Windows reuses process numbers, so the start time must match as well before anything is done to a process.
pub(super) fn open_exact(
    pid: u32,
    start_time: u64,
    access: PROCESS_ACCESS_RIGHTS,
) -> Result<Owned, String> {
    let handle = open(pid, access | PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut created = FILETIME::default();
    let mut ignored = [FILETIME::default(); 3];
    let [exit, kernel, user] = &mut ignored;
    unsafe { GetProcessTimes(handle.0, &mut created, exit, kernel, user) }.map_err(explain)?;
    let ticks = (created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64;
    let started = (ticks / 10_000_000).saturating_sub(11_644_473_600);
    if started.abs_diff(start_time) > 1 {
        return Err("This process has already ended.".into());
    }
    Ok(handle)
}

pub(crate) fn end(pid: u32, start_time: u64) -> Result<(), String> {
    let handle = open_exact(pid, start_time, PROCESS_TERMINATE)?;
    unsafe { TerminateProcess(handle.0, 1) }.map_err(explain)
}

fn end_tree(state: &AppState, pid: u32, start_time: u64) -> Result<(), String> {
    let frame = frame(state)?;
    let mut tree = vec![(pid, start_time)];
    let mut index = 0;
    while let Some((parent, started)) = tree.get(index).copied() {
        for child in &frame.processes {
            let entry = (child.pid, child.start_time);
            if child.ppid == parent && child.start_time >= started && !tree.contains(&entry) {
                tree.push(entry);
            }
        }
        index += 1;
    }
    end(pid, start_time)?; // If the main one is refused, its children stay as well.
    let kept = tree[1..]
        .iter()
        .filter(|(pid, start)| {
            // One that ended along with its parent is fine.
            end(*pid, *start).is_err()
                && open_exact(*pid, *start, PROCESS_QUERY_LIMITED_INFORMATION).is_ok()
        })
        .count();
    if kept == 0 {
        Ok(())
    } else {
        Err(format!("{kept} of its processes could not be ended."))
    }
}

fn restart_explorer(pid: u32, start_time: u64) -> Result<(), String> {
    let handle = open_exact(pid, start_time, PROCESS_TERMINATE)?;
    if !path_of(handle.0)
        .to_lowercase()
        .ends_with(r"\windows\explorer.exe")
    {
        return Err("Only Windows Explorer can be restarted.".into());
    }
    unsafe { TerminateProcess(handle.0, 1) }.map_err(explain)?;
    // Windows normally starts it again by itself, with the right permissions.
    std::thread::sleep(Duration::from_secs(3));
    let mut system = sysinfo::System::new();
    system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let running = system
        .processes()
        .values()
        .any(|p| p.name().eq_ignore_ascii_case("explorer.exe"));
    if running {
        Ok(())
    } else {
        shell("open", &super::explorer(), "")
    }
}

fn set_priority(pid: u32, start_time: u64, name: Option<&str>) -> Result<(), String> {
    let class = PRIORITIES
        .iter()
        .find(|p| Some(p.0) == name)
        .ok_or("Unknown priority")?
        .1;
    let handle = open_exact(pid, start_time, PROCESS_SET_INFORMATION)?;
    unsafe { SetPriorityClass(handle.0, PROCESS_CREATION_FLAGS(class)) }.map_err(explain)?;
    // Windows quietly gives "High" when it does not allow "Realtime".
    if unsafe { GetPriorityClass(handle.0) } != class {
        return Err("Windows set a lower priority. Realtime needs administrator rights.".into());
    }
    Ok(())
}

fn set_efficiency(pid: u32, start_time: u64, on: bool) -> Result<(), String> {
    let handle = open_exact(pid, start_time, PROCESS_SET_INFORMATION)?;
    // Off hands the choice back to Windows rather than forcing full speed.
    let mask = if on {
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED
    } else {
        0
    };
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: mask,
        StateMask: mask,
    };
    let class = if on {
        IDLE_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    unsafe {
        SetProcessInformation(
            handle.0,
            ProcessPowerThrottling,
            (&raw const throttling).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .map_err(explain)?;
        SetPriorityClass(handle.0, class).map_err(explain)
    }
}

fn dump(state: &AppState, pid: u32, start_time: u64) -> Result<String, String> {
    let frame = frame(state)?;
    let process = frame
        .processes
        .iter()
        .find(|p| p.pid == pid && p.start_time == start_time)
        .ok_or("This process has already ended.")?;
    let handle = open_exact(pid, start_time, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let folder = std::env::temp_dir();
    let mut free = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(folder.as_os_str()),
            Some(&mut free),
            None,
            None,
        )
    }
    .map_err(explain)?;
    // A full dump is about as large as the memory the process reserved. Leave Windows a gigabyte.
    let size = process.virtual_memory.max(process.memory_usage);
    if free < size + (1 << 30) {
        return Err("Not enough free space on the Windows drive for a memory dump.".into());
    }
    let name = process
        .name
        .replace(|c: char| !c.is_alphanumeric() && c != '.' && c != '-', "_");
    // A new, unguessable name: an existing file or link is never written through.
    let path = folder.join(format!(
        "{name}-{pid}-{}.dmp",
        uuid::Uuid::new_v4().simple()
    ));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let written = unsafe {
        MiniDumpWriteDump(
            handle.0,
            pid,
            HANDLE(file.as_raw_handle()),
            MiniDumpWithFullMemory,
            None,
            None,
            None,
        )
    };
    drop(file);
    if let Err(error) = written {
        let _ = std::fs::remove_file(&path);
        return Err(explain(error));
    }
    Ok(format!(
        "Saved to {}. A dump can hold passwords: delete it after use.",
        path.display()
    ))
}

fn act(
    state: &AppState,
    pid: u32,
    start_time: u64,
    action: &str,
    value: Option<&str>,
) -> Result<String, String> {
    let path = || {
        let handle = open_exact(pid, start_time, PROCESS_QUERY_LIMITED_INFORMATION)?;
        Some(path_of(handle.0))
            .filter(|p| !p.is_empty())
            .ok_or_else(|| "Windows does not reveal where this process's file is.".to_owned())
    };
    match action {
        "end" => end(pid, start_time),
        "end_tree" => end_tree(state, pid, start_time),
        "restart_explorer" => restart_explorer(pid, start_time),
        "priority" => set_priority(pid, start_time, value),
        "efficiency" => set_efficiency(pid, start_time, value == Some("on")),
        "virtualization" => super::extras::set_virtualization(pid, start_time, value == Some("on")),
        "switch_to" | "minimize" | "maximize" => {
            super::extras::window_command(pid, start_time, action)
        }
        "dump" => return dump(state, pid, start_time),
        "affinity" => {
            let handle = open_exact(pid, start_time, PROCESS_QUERY_LIMITED_INFORMATION)?;
            let (mut mine, mut all) = (0, 0);
            unsafe { GetProcessAffinityMask(handle.0, &mut mine, &mut all) }.map_err(explain)?;
            return Ok(format!("{mine} {all}"));
        }
        "set_affinity" => {
            let mask = value
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|m| *m != 0)
                .ok_or("Choose at least one processor.")?;
            let handle = open_exact(pid, start_time, PROCESS_SET_INFORMATION)?;
            unsafe { SetProcessAffinityMask(handle.0, mask) }.map_err(explain)
        }
        "location" => shell(
            "open",
            &super::explorer(),
            &format!("/select,\"{}\"", path()?),
        ),
        "properties" => {
            let path = HSTRING::from(path()?);
            unsafe { SHObjectProperties(None, SHOP_FILEPATH, &path, PCWSTR::null()) }
                .as_bool()
                .then_some(())
                .ok_or_else(|| "Windows could not show the properties.".into())
        }
        _ => Err("Unknown action".into()),
    }
    .map(|_| String::new())
}

#[tauri::command]
pub async fn tm_process_action(
    app: tauri::AppHandle,
    pid: u32,
    start_time: u64,
    action: String,
    value: Option<String>,
) -> Result<String, String> {
    if action == "properties" {
        // This window needs a thread that keeps handling messages: the app's own.
        let (send, receive) = std::sync::mpsc::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let _ = send.send(act(
                &handle.state::<AppState>(),
                pid,
                start_time,
                &action,
                None,
            ));
        })
        .map_err(|e| e.to_string())?;
        return receive.recv().map_err(|e| e.to_string())?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        act(&state, pid, start_time, &action, value.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Splits what was typed in "Run new task" into the program and its arguments.
fn split_command(line: &str) -> (&str, &str) {
    let line = line.trim();
    if let Some((program, rest)) = line.strip_prefix('"').and_then(|l| l.split_once('"')) {
        return (program, rest.trim());
    }
    if Path::new(line).exists() {
        return (line, "");
    }
    line.split_once(' ').unwrap_or((line, ""))
}

#[tauri::command]
pub async fn tm_run(command: String, administrator: bool) -> Result<(), String> {
    let (program, arguments) = split_command(&command);
    if program.is_empty() {
        return Err("Type a program, folder or web address.".into());
    }
    // The Performance tab's button: never the first file of that name on the search path.
    let resmon = super::windows_dir()
        .join(r"System32\resmon.exe")
        .to_string_lossy()
        .into_owned();
    let program = if program == "resmon.exe" {
        resmon.as_str()
    } else {
        program
    };
    if administrator {
        shell("runas", program, arguments)
    } else if !super::tm_elevated() {
        shell("open", program, arguments)
    } else if arguments.is_empty() {
        // Explorer runs without administrator rights, so what it opens does too.
        shell("open", &super::explorer(), &format!("\"{program}\""))
    } else {
        Err("NeoHtop has administrator rights, so this would too. Tick the administrator box to allow that.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        processes::{collect, Row},
        TaskManager,
    };
    use super::*;

    #[test]
    fn a_reused_pid_is_not_ended() {
        // This process with another start time stands for a new program under an old PID.
        assert!(end(std::process::id(), 1).is_err());
    }

    #[test]
    fn commands_are_split_into_program_and_arguments() {
        assert_eq!(
            split_command(r#""C:\a b\c.exe" -x y"#),
            (r"C:\a b\c.exe", "-x y")
        );
        assert_eq!(
            split_command(r"C:\Program Files"),
            (r"C:\Program Files", "")
        );
        assert_eq!(split_command("notepad a.txt"), ("notepad", "a.txt"));
        assert_eq!(split_command("  "), ("", ""));
    }

    /// Reads this PC for real, then tries the actions on a program started only for the test.
    #[test]
    fn real_processes_are_read_and_changed() {
        let (state, manager) = (AppState::new(), TaskManager::default());
        let mut child = std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let rows = collect(&state, &manager).unwrap();
        println!("{} processes", rows.len());
        for group in ["app", "background", "windows"] {
            let names = rows
                .iter()
                .filter(|r| r.group == group && r.owner == r.pid)
                .map(|r| r.fixed.title.as_str())
                .collect::<Vec<_>>();
            println!(
                "{group}: {} {:?}",
                names.len(),
                &names[..names.len().min(12)]
            );
        }
        let id = child.id();
        let find = |rows: Vec<Row>| rows.into_iter().find(|r| r.pid == id).unwrap();
        let now = || find(collect(&state, &manager).unwrap());
        let row = find(rows);
        println!("{row:?}");
        assert!(row.memory_private > 0 && row.threads > 0 && row.handles > 0);
        assert!(row.fixed.path.to_lowercase().ends_with("ping.exe"));
        assert_eq!(row.priority, Some("Normal"));
        let (pid, start) = (row.pid, row.start_time);

        act(&state, pid, start, "priority", Some("Below normal")).unwrap();
        assert_eq!(now().priority, Some("Below normal"));
        act(&state, pid, start, "efficiency", Some("on")).unwrap();
        assert!(now().efficiency);
        act(&state, pid, start, "efficiency", Some("off")).unwrap();
        assert!(!now().efficiency);
        act(&state, pid, start, "set_affinity", Some("3")).unwrap();
        let affinity = act(&state, pid, start, "affinity", None).unwrap();
        assert!(affinity.starts_with("3 "));

        let wrong = act(&state, pid, start - 100, "end", None);
        assert!(wrong.is_err() && child.try_wait().unwrap().is_none());
        act(&state, pid, start, "end", None).unwrap();
        assert!(child.wait().is_ok());
    }
}
