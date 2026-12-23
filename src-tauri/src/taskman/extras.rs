//! The less common Task Manager features: the many extra Details columns, wait chains, UAC virtualization,
//! window commands and the power estimate.
use super::{actions::open_exact, explain, processes::frame, text, Owned};
use crate::state::AppState;
use serde::Serialize;
use std::{collections::HashMap, time::Instant};
use tauri::Manager;
use windows::{
    core::{BOOL, PWSTR},
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, STATUS_INFO_LENGTH_MISMATCH},
        Security::{
            GetTokenInformation, SetTokenInformation, TokenVirtualizationAllowed,
            TokenVirtualizationEnabled, TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT,
            TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
        },
        Storage::Packaging::Appx::GetPackageFullName,
        System::{
            Diagnostics::Debug::{
                CloseThreadWaitChainSession, GetThreadWaitChain, OpenThreadWaitChainSession,
                WctStatusBlocked, WctThreadType, OPEN_THREAD_WAIT_CHAIN_SESSION_FLAGS,
                WAITCHAIN_NODE_INFO, WAIT_CHAIN_THREAD_OPTIONS, WCT_MAX_NODE_COUNT,
            },
            Threading::{
                GetGuiResources, GetProcessDEPPolicy, GetProcessMitigationPolicy, OpenProcessToken,
                ProcessUserShadowStackPolicy, GR_GDIOBJECTS, GR_USEROBJECTS,
                PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
            },
            WindowsProgramming::{SYSTEM_PROCESS_INFORMATION, SYSTEM_THREAD_INFORMATION},
        },
        UI::{
            HiDpi::GetProcessDpiAwareness,
            WindowsAndMessaging::{
                EnumWindows, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic,
                IsWindowVisible, SetForegroundWindow, ShowWindowAsync, GW_OWNER, SW_MAXIMIZE,
                SW_MINIMIZE, SW_RESTORE,
            },
        },
    },
};

/// One entry of the list Windows keeps of all processes. It needs no access to the process itself.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Kernel {
    pub suspended: bool,
    pub session: u32,
    pub cpu_seconds: f64,
    pub cycles: u64,
    pub working_set: u64,
    pub peak_working_set: u64,
    pub commit: u64,
    pub paged_pool: u64,
    pub nonpaged_pool: u64,
    pub page_faults: u32,
    pub io_reads: i64,
    pub io_writes: i64,
    pub io_other: i64,
    pub io_read_bytes: i64,
    pub io_write_bytes: i64,
    pub io_other_bytes: i64,
    #[serde(skip)]
    pub thread_ids: Vec<u32>,
}

const WAITING: u32 = 5;
const SUSPENDED: u32 = 5;

pub fn kernel() -> HashMap<u32, Kernel> {
    // u64 keeps the buffer aligned for the structures inside.
    let mut buffer = vec![0u64; 1 << 18];
    loop {
        let (size, mut needed) = ((buffer.len() * 8) as u32, 0u32);
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_INFORMATION_CLASS(5), // SystemProcessInformation
                buffer.as_mut_ptr().cast(),
                size,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH && buffer.len() < 1 << 24 {
            buffer = vec![0u64; needed as usize / 8 + (1 << 15)];
            continue;
        }
        if status.is_err() {
            return HashMap::new();
        }
        break;
    }
    let mut found = HashMap::new();
    let mut offset = 0usize;
    loop {
        // SAFETY: Windows filled the buffer; every offset it gives stays inside and is aligned to 8 bytes.
        let (process, threads) = unsafe {
            let start = buffer.as_ptr().cast::<u8>().add(offset);
            let process = &*start.cast::<SYSTEM_PROCESS_INFORMATION>();
            let first = start.add(size_of::<SYSTEM_PROCESS_INFORMATION>());
            (
                process,
                std::slice::from_raw_parts(
                    first.cast::<SYSTEM_THREAD_INFORMATION>(),
                    process.NumberOfThreads as usize,
                ),
            )
        };
        // Undocumented start of the structure: private memory, two counts, cycles, then three times.
        let time = |at: usize| {
            u64::from_ne_bytes(process.Reserved1[at..at + 8].try_into().expect("8 bytes"))
        };
        let [io_reads, io_writes, io_other, io_read_bytes, io_write_bytes, io_other_bytes] =
            process.Reserved7;
        found.insert(
            process.UniqueProcessId.0 as usize as u32,
            Kernel {
                suspended: !threads.is_empty()
                    && threads
                        .iter()
                        .all(|t| t.ThreadState == WAITING && t.WaitReason == SUSPENDED),
                session: process.SessionId,
                cycles: time(16),
                cpu_seconds: (time(32) + time(40)) as f64 / 1e7,
                working_set: process.WorkingSetSize as u64,
                peak_working_set: process.PeakWorkingSetSize as u64,
                commit: process.PagefileUsage as u64,
                paged_pool: process.QuotaPagedPoolUsage as u64,
                nonpaged_pool: process.QuotaNonPagedPoolUsage as u64,
                page_faults: process.Reserved4,
                io_reads,
                io_writes,
                io_other,
                io_read_bytes,
                io_write_bytes,
                io_other_bytes,
                thread_ids: threads
                    .iter()
                    .map(|t| t.ClientId.UniqueThread.0 as usize as u32)
                    .collect(),
            },
        );
        if process.NextEntryOffset == 0 {
            return found;
        }
        offset += process.NextEntryOffset as usize;
    }
}

/// Window-related objects a process holds.
pub fn objects(process: HANDLE) -> (u32, u32) {
    unsafe {
        (
            GetGuiResources(process, GR_USEROBJECTS),
            GetGuiResources(process, GR_GDIOBJECTS),
        )
    }
}

pub fn package(process: HANDLE) -> String {
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    let found = unsafe { GetPackageFullName(process, &mut length, Some(PWSTR(name.as_mut_ptr()))) };
    if found.is_ok() {
        text(&name)
    } else {
        String::new()
    }
}

pub fn dpi_awareness(process: HANDLE) -> &'static str {
    match unsafe { GetProcessDpiAwareness(Some(process)) }.map(|a| a.0) {
        Ok(0) => "Unaware",
        Ok(1) => "System",
        Ok(2) => "Per-monitor",
        _ => "",
    }
}

/// Data execution prevention and hardware-enforced stack protection. Both need more access than the rest.
pub fn protection(pid: u32, is_32_bit: bool) -> (&'static str, &'static str) {
    let Ok(handle) = super::processes::open(pid, PROCESS_QUERY_INFORMATION) else {
        return ("", "");
    };
    let (mut dep, mut permanent, mut stack) = (0u32, BOOL(0), 0u32);
    let dep = if !is_32_bit {
        "Enabled" // 64-bit programs cannot run without it.
    } else if unsafe { GetProcessDEPPolicy(handle.0, &mut dep, &mut permanent) }.is_err() {
        ""
    } else if dep & 1 != 0 {
        "Enabled"
    } else {
        "Disabled"
    };
    let read = unsafe {
        GetProcessMitigationPolicy(
            handle.0,
            ProcessUserShadowStackPolicy,
            (&raw mut stack).cast(),
            4,
        )
    };
    let stack = match stack {
        _ if read.is_err() => "",
        s if s & 1 == 0 => "Disabled",
        s if s & 16 != 0 => "All modules",
        _ => "Compatible modules only",
    };
    (dep, stack)
}

fn token(process: HANDLE, access: TOKEN_ACCESS_MASK) -> Result<Owned, String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, access, &mut token) }.map_err(explain)?;
    Ok(Owned(token))
}
fn token_flag(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> Option<bool> {
    let (mut value, mut size) = (0u32, 0u32);
    unsafe { GetTokenInformation(token, class, Some((&raw mut value).cast()), 4, &mut size) }
        .ok()
        .map(|_| value != 0)
}

/// Whether Windows redirects this program's writes to protected folders into the user's own.
pub fn virtualization(process: HANDLE) -> &'static str {
    let Ok(token) = token(process, TOKEN_QUERY) else {
        return "";
    };
    if token_flag(token.0, TokenVirtualizationAllowed) != Some(true) {
        return "Not allowed";
    }
    match token_flag(token.0, TokenVirtualizationEnabled) {
        Some(true) => "Enabled",
        Some(false) => "Disabled",
        None => "",
    }
}

pub fn set_virtualization(pid: u32, start_time: u64, on: bool) -> Result<(), String> {
    let process = open_exact(pid, start_time, PROCESS_QUERY_LIMITED_INFORMATION)?;
    if virtualization(process.0) == "Not allowed" {
        return Err("Windows does not allow UAC virtualization for this process.".into());
    }
    let token = token(process.0, TOKEN_QUERY | TOKEN_ADJUST_DEFAULT)?;
    let value = on as u32;
    unsafe {
        SetTokenInformation(
            token.0,
            TokenVirtualizationEnabled,
            (&raw const value).cast(),
            4,
        )
    }
    .map_err(explain)
}

/// "Switch to", "Minimize" and "Maximize" for a program's main window.
pub fn window_command(pid: u32, start_time: u64, action: &str) -> Result<(), String> {
    struct Search {
        pid: u32,
        window: HWND,
    }
    unsafe extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
        let search = &mut *(search.0 as *mut Search);
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|w| !w.is_invalid());
        let main = pid == search.pid
            && IsWindowVisible(window).as_bool()
            && !owned
            && GetWindowTextLengthW(window) > 0;
        if main {
            search.window = window;
        }
        (!main).into()
    }
    open_exact(pid, start_time, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut search = Search {
        pid,
        window: HWND::default(),
    };
    unsafe {
        // Stopping at the first match counts as an error here, so the result says nothing.
        let _ = EnumWindows(Some(each), LPARAM(&raw mut search as isize));
        if search.window.is_invalid() {
            return Err("This process has no window.".into());
        }
        match action {
            "minimize" => _ = ShowWindowAsync(search.window, SW_MINIMIZE),
            "maximize" => _ = ShowWindowAsync(search.window, SW_MAXIMIZE),
            _ => {
                if IsIconic(search.window).as_bool() {
                    let _ = ShowWindowAsync(search.window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(search.window);
            }
        }
    }
    Ok(())
}

/// One thread that waits, and what it waits for, in order.
#[derive(Debug, Serialize)]
pub struct Chain {
    thread: u32,
    /// The threads wait for each other, so none of them can ever continue.
    deadlock: bool,
    steps: Vec<Step>,
}
#[derive(Debug, Serialize)]
pub struct Step {
    pid: u32,
    thread: u32,
    process: String,
    /// What kind of thing the step before waited on.
    through: &'static str,
    running: bool,
}

fn wait_chains(state: &AppState, pid: u32, start_time: u64) -> Result<Vec<Chain>, String> {
    struct Session(*mut core::ffi::c_void);
    impl Drop for Session {
        fn drop(&mut self) {
            unsafe { CloseThreadWaitChainSession(self.0) }
        }
    }
    open_exact(pid, start_time, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let names = frame(state)?
        .processes
        .iter()
        .map(|p| (p.pid, p.name.clone()))
        .collect::<HashMap<_, _>>();
    let threads = kernel().remove(&pid).unwrap_or_default().thread_ids;
    let session = Session(unsafe {
        OpenThreadWaitChainSession(OPEN_THREAD_WAIT_CHAIN_SESSION_FLAGS(0), None)
    });
    if session.0.is_null() {
        return Err(explain(windows::core::Error::from_thread()));
    }
    let mut chains = vec![];
    for thread in threads {
        let mut nodes = [WAITCHAIN_NODE_INFO::default(); WCT_MAX_NODE_COUNT as usize];
        let (mut count, mut cycle) = (WCT_MAX_NODE_COUNT, BOOL(0));
        // 7: also follow waits into other processes.
        let read = unsafe {
            GetThreadWaitChain(
                session.0,
                None,
                WAIT_CHAIN_THREAD_OPTIONS(7),
                thread,
                &mut count,
                nodes.as_mut_ptr(),
                &mut cycle,
            )
        };
        if read.is_err() {
            continue; // It ended, or it belongs to Windows.
        }
        let mut through = "";
        let mut steps = vec![];
        for node in &nodes[..(count as usize).min(nodes.len())] {
            if node.ObjectType != WctThreadType {
                through = match node.ObjectType.0 {
                    1 => "a critical section",
                    2 => "a window message",
                    3 => "a mutex",
                    4 => "a local call (ALPC)",
                    5 | 9 => "a COM call",
                    7 => "another process to end",
                    11 => "the network",
                    12 => "a network drive",
                    _ => "something unknown",
                };
                continue;
            }
            let found = unsafe { node.Anonymous.ThreadObject };
            steps.push(Step {
                pid: found.ProcessId,
                thread: found.ThreadId,
                process: names.get(&found.ProcessId).cloned().unwrap_or_default(),
                through: std::mem::take(&mut through),
                running: node.ObjectStatus != WctStatusBlocked,
            });
        }
        // A thread that only waits for its next piece of work is not stuck on anything.
        if cycle.as_bool() || steps.len() > 1 {
            chains.push(Chain {
                thread,
                deadlock: cycle.as_bool(),
                steps,
            });
        }
    }
    Ok(chains)
}

#[tauri::command]
pub async fn tm_wait_chains(
    app: tauri::AppHandle,
    pid: u32,
    start_time: u64,
) -> Result<Vec<Chain>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        wait_chains(&app.state::<AppState>(), pid, start_time)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn tm_always_on_top(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    window.set_always_on_top(on).map_err(|e| e.to_string())
}

/// Windows keeps its power measurements to itself, so this is an estimate from what costs power.
pub struct Power {
    average: f64,
    at: Instant,
}
impl Power {
    pub fn update(known: Option<Power>, cpu: f64, gpu: f64, disk: f64) -> (Power, f64) {
        let now = cpu + gpu + disk / 20_971_520.0;
        let at = Instant::now();
        let average = known.map_or(now, |old| {
            // Follows the last minute or two.
            let weight = 1.0 - (-(at - old.at).as_secs_f64() / 60.0).exp();
            old.average + (now - old.average) * weight
        });
        (Power { average, at }, now)
    }
    pub fn trend(&self) -> &'static str {
        Self::level(self.average)
    }
    pub fn level(score: f64) -> &'static str {
        match score {
            s if s < 1.0 => "Very low",
            s if s < 5.0 => "Low",
            s if s < 15.0 => "Moderate",
            s if s < 35.0 => "High",
            _ => "Very high",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc, Mutex};

    #[test]
    fn this_process_is_read_correctly() {
        let found = kernel();
        assert!(found.len() > 10);
        let me = &found[&std::process::id()];
        println!("{me:?}");
        assert!(me.working_set > 1 << 20 && me.commit > 0 && me.peak_working_set >= me.working_set);
        assert!(
            me.cycles > 0 && me.cpu_seconds < 600.0 && !me.suspended && !me.thread_ids.is_empty()
        );
        println!(
            "suspended: {}",
            found.values().filter(|k| k.suspended).count()
        );
        let handle =
            super::super::processes::open(std::process::id(), PROCESS_QUERY_LIMITED_INFORMATION)
                .unwrap();
        println!(
            "{:?} {} {} {:?}",
            objects(handle.0),
            dpi_awareness(handle.0),
            virtualization(handle.0),
            protection(std::process::id(), false)
        );
        assert_eq!(package(handle.0), "");
        assert_eq!(protection(std::process::id(), false).0, "Enabled");
    }

    /// Two threads that each hold the lock the other one wants. Windows must report the deadlock.
    #[test]
    fn a_deadlock_is_found() {
        use windows::Win32::System::Threading::{
            CreateMutexW, GetCurrentThreadId, WaitForSingleObject, INFINITE,
        };
        let make = || unsafe { CreateMutexW(None, false, None) }.unwrap().0 as usize;
        let (a, b) = (make(), make());
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let (send, receive) = mpsc::channel();
        let send = Arc::new(Mutex::new(send));
        for (first, second) in [(a, b), (b, a)] {
            let (barrier, send) = (barrier.clone(), send.clone());
            std::thread::spawn(move || unsafe {
                WaitForSingleObject(HANDLE(first as _), INFINITE);
                barrier.wait();
                send.lock().unwrap().send(GetCurrentThreadId()).unwrap();
                WaitForSingleObject(HANDLE(second as _), INFINITE);
            });
        }
        let stuck = [receive.recv().unwrap(), receive.recv().unwrap()];
        std::thread::sleep(std::time::Duration::from_millis(500));
        let state = AppState::new();
        let me = std::process::id();
        let start = frame(&state)
            .unwrap()
            .processes
            .iter()
            .find(|p| p.pid == me)
            .unwrap()
            .start_time;
        let chains = wait_chains(&state, me, start).unwrap();
        println!("{chains:#?}");
        for thread in stuck {
            assert!(chains.iter().any(|c| c.thread == thread && c.deadlock));
        }
    }

    #[test]
    fn power_follows_use() {
        let (first, now) = Power::update(None, 50.0, 0.0, 0.0);
        assert_eq!(
            (Power::level(now), first.trend()),
            ("Very high", "Very high")
        );
        let (second, now) = Power::update(Some(first), 0.0, 0.0, 0.0);
        assert_eq!(
            (Power::level(now), second.trend()),
            ("Very low", "Very high")
        );
    }
}
