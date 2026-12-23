//! Processes and Details: what Task Manager shows about each process, and the Performance readings.
use super::{counters as c, explain, extras, text, token_elevated, Owned, TaskManager};
use crate::{monitoring::ProcessInfo, state::AppState};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};
use tauri::Manager;
use windows::{
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL, HWND, LPARAM},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        Security::{Authorization::ConvertStringSidToSidW, LookupAccountSidW, PSID, SID_NAME_USE},
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION},
            SystemInformation::IMAGE_FILE_MACHINE,
            Threading::{
                GetPriorityClass, GetProcessInformation, IsProcessCritical, IsWow64Process2,
                OpenProcess, ProcessPowerThrottling, QueryFullProcessImageNameW,
                IDLE_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
                PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
            IsHungAppWindow, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
        },
    },
};

/// Facts that stay the same for as long as a process runs.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Fixed {
    pub path: String,
    pub title: String,
    pub user_name: String,
    pub architecture: &'static str,
    pub elevated: Option<bool>,
    pub critical: bool,
    pub publisher: String,
    pub package: String,
    pub dpi_awareness: &'static str,
    pub dep: &'static str,
    pub stack_protection: &'static str,
}
#[derive(Default)]
pub struct Cache {
    fixed: HashMap<(u32, u64), Fixed>,
    titles: HashMap<String, String>,
    users: HashMap<String, String>,
    publishers: HashMap<String, String>,
    power: HashMap<(u32, u64), extras::Power>,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub pid: u32,
    pub start_time: u64,
    #[serde(flatten)]
    pub fixed: Fixed,
    pub group: &'static str,
    /// The process this one is shown under on the Processes tab; itself when it stands alone.
    pub owner: u32,
    pub window: Option<String>,
    pub responding: bool,
    /// Share of the whole processor, as Task Manager shows it.
    pub cpu_total: f32,
    pub memory_private: u64,
    pub disk_rate: f64,
    pub network_rate: Option<f64>,
    pub gpu_usage: f64,
    pub gpu_engine: Option<String>,
    pub gpu_memory: u64,
    pub gpu_shared_memory: u64,
    pub threads: u32,
    pub handles: u32,
    pub priority: Option<&'static str>,
    pub efficiency: bool,
    pub name: String,
    pub command: String,
    pub power: &'static str,
    pub power_trend: &'static str,
    pub user_objects: u32,
    pub gdi_objects: u32,
    pub virtualization: &'static str,
    #[serde(flatten)]
    pub kernel: extras::Kernel,
}

pub const PRIORITIES: [(&str, u32); 6] = [
    ("Realtime", 0x100),
    ("High", 0x80),
    ("Above normal", 0x8000),
    ("Normal", 0x20),
    ("Below normal", 0x4000),
    ("Low", 0x40),
];

pub fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Result<Owned, String> {
    unsafe { OpenProcess(access, false, pid) }
        .map(Owned)
        .map_err(explain)
}

pub fn path_of(process: HANDLE) -> String {
    let mut buffer = vec![0u16; 4096];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .map(|_| text(&buffer))
    .unwrap_or_default()
}

/// The program's own description of itself, such as "Google Chrome" for chrome.exe.
pub fn description(path: &str) -> Option<String> {
    file_text(path, "FileDescription")
}
pub fn publisher(path: &str) -> Option<String> {
    file_text(path, "CompanyName")
}
fn file_text(path: &str, field: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let read = |block: &str| {
            let (mut pointer, mut length) = (std::ptr::null_mut(), 0u32);
            VerQueryValueW(
                data.as_ptr().cast(),
                &HSTRING::from(block),
                &mut pointer,
                &mut length,
            )
            .as_bool()
            .then_some((pointer, length))
            .filter(|(p, l)| !p.is_null() && *l > 0)
        };
        let (language, _) = read(r"\VarFileInfo\Translation")?;
        let language = language.cast::<u16>();
        let block = format!(
            r"\StringFileInfo\{:04x}{:04x}\{field}",
            language.read_unaligned(),
            language.add(1).read_unaligned()
        );
        let (value, length) = read(&block)?;
        // The length comes from the file itself: never read past the block it is in.
        let room = units_left(&data, value as usize);
        let value = text(std::slice::from_raw_parts(
            value.cast(),
            (length as usize).min(room),
        ));
        Some(value.trim().to_owned()).filter(|v| !v.is_empty())
    }
}

/// How many UTF-16 units of `data` there are from `address` on.
fn units_left(data: &[u8], address: usize) -> usize {
    (data.as_ptr() as usize + data.len()).saturating_sub(address) / 2
}

#[cfg(test)]
mod bounds {
    #[test]
    fn a_version_text_cannot_reach_past_its_block() {
        let data = [0u8; 10];
        let start = data.as_ptr() as usize;
        assert_eq!(super::units_left(&data, start + 4), 3);
        assert_eq!(super::units_left(&data, start + 40), 0);
    }
}

fn account(sid: &str) -> Option<String> {
    unsafe {
        let mut parsed = PSID::default();
        ConvertStringSidToSidW(&HSTRING::from(sid), &mut parsed).ok()?;
        let (mut name, mut domain) = ([0u16; 256], [0u16; 256]);
        let (mut name_length, mut domain_length) = (256, 256);
        let mut kind = SID_NAME_USE::default();
        let found = LookupAccountSidW(
            PCWSTR::null(),
            parsed,
            Some(PWSTR(name.as_mut_ptr())),
            &mut name_length,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_length,
            &mut kind,
        );
        LocalFree(Some(HLOCAL(parsed.0)));
        found.ok().map(|_| text(&name))
    }
}

impl Cache {
    fn fixed(&mut self, process: &ProcessInfo, handle: Option<HANDLE>) -> Fixed {
        if let Some(known) = self.fixed.get(&(process.pid, process.start_time)) {
            return known.clone();
        }
        let path = handle.map(path_of).unwrap_or_default();
        let title = if path.is_empty() {
            process.name.clone()
        } else {
            self.titles
                .entry(path.clone())
                .or_insert_with(|| description(&path).unwrap_or_else(|| process.name.clone()))
                .clone()
        };
        let user_name = self
            .users
            .entry(process.user.clone())
            .or_insert_with(|| account(&process.user).unwrap_or_default())
            .clone();
        let mut critical = BOOL(0);
        let mut architecture = "";
        if let Some(handle) = handle {
            let mut machine = IMAGE_FILE_MACHINE::default();
            let mut native = IMAGE_FILE_MACHINE::default();
            unsafe {
                let _ = IsProcessCritical(handle, &mut critical);
                if IsWow64Process2(handle, &mut machine, Some(&mut native)).is_ok() {
                    // Zero means "not emulated": the program matches the PC.
                    architecture = match if machine.0 == 0 { native.0 } else { machine.0 } {
                        0x8664 => "x64",
                        0x014c => "x86",
                        0xaa64 => "ARM64",
                        _ => "",
                    };
                }
            }
        }
        let publisher = if path.is_empty() {
            String::new()
        } else {
            self.publishers
                .entry(path.clone())
                .or_insert_with(|| publisher(&path).unwrap_or_default())
                .clone()
        };
        let (dep, stack_protection) = extras::protection(process.pid, architecture == "x86");
        let fixed = Fixed {
            publisher,
            package: handle.map(extras::package).unwrap_or_default(),
            dpi_awareness: handle.map_or("", extras::dpi_awareness),
            dep,
            stack_protection,
            path,
            title,
            user_name,
            architecture,
            elevated: handle.and_then(token_elevated),
            critical: critical.as_bool(),
        };
        self.fixed
            .insert((process.pid, process.start_time), fixed.clone());
        fixed
    }
}

type Windows = HashMap<u32, (String, bool)>;

/// Programs with a window you could switch to, by process: the window's title and whether it responds.
fn open_windows() -> Windows {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        let found = &mut *(found.0 as *mut Windows);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|w| !w.is_invalid());
        if IsWindowVisible(window).as_bool() && cloaked == 0 && !tool && !owned {
            let mut title = [0u16; 256];
            if GetWindowTextW(window, &mut title) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                let title = text(&title);
                // The desktop itself is a window of Explorer's.
                if title != "Program Manager" {
                    found
                        .entry(pid)
                        .or_insert_with(|| (title, !IsHungAppWindow(window).as_bool()));
                }
            }
        }
        true.into()
    }
    let mut found = Windows::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut found as isize));
    }
    found
}

/// "pid_2112_luid_0x00000000_0x00012a33_phys_0_eng_0_engtype_3D" as (2112, "luid:0:12a33", "0", "3D").
fn engine(name: &str) -> Option<(u32, String, &str, &str)> {
    let (pid, rest) = name.strip_prefix("pid_")?.split_once('_')?;
    let (_, number) = rest.split_once("_eng_")?;
    let (number, kind) = number.split_once("_engtype_")?;
    Some((pid.parse().ok()?, adapter(rest)?, number, kind))
}
/// The same adapter name the GPU list uses.
fn adapter(name: &str) -> Option<String> {
    let mut parts = name[name.find("luid_")? + 5..].split('_');
    let mut next = || u32::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    Some(format!("luid:{:x}:{:x}", next()?, next()?))
}

/// Children running the same program are shown under the first one, as Task Manager groups a browser's many processes.
fn owners(processes: &[ProcessInfo], paths: &HashMap<u32, String>) -> HashMap<u32, u32> {
    let parents = processes
        .iter()
        .map(|p| (p.pid, (p.ppid, p.start_time)))
        .collect::<HashMap<_, _>>();
    processes
        .iter()
        .map(|p| {
            let mut top = p.pid;
            let mut seen = HashSet::from([top]);
            while let Some((parent, started)) = parents.get(&top) {
                // A parent that started later only reuses the number of the real, ended parent.
                let same = parents.get(parent).is_some_and(|(_, s)| s <= started)
                    && paths.get(parent).is_some_and(|x| !x.is_empty())
                    && paths.get(parent) == paths.get(&p.pid);
                if !same || !seen.insert(*parent) {
                    break;
                }
                top = *parent;
            }
            (p.pid, top)
        })
        .collect()
}

pub fn frame(state: &AppState) -> Result<Arc<crate::sampling::Frame>, String> {
    let mut hub = state.hub.lock().map_err(|e| e.to_string())?;
    Ok(hub.read(state)?.frame)
}
fn reading(manager: &TaskManager) -> Result<Arc<c::Reading>, String> {
    let mut counters = manager.counters.lock().map_err(|e| e.to_string())?;
    if counters.is_none() {
        *counters = Some(c::Counters::new()?);
    }
    Ok(counters.as_mut().expect("just set").read())
}

pub fn efficiency(process: HANDLE) -> bool {
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ..Default::default()
    };
    unsafe {
        GetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw mut state).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok()
            && state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0
            && GetPriorityClass(process) == IDLE_PRIORITY_CLASS.0
    }
}

pub fn collect(state: &AppState, manager: &TaskManager) -> Result<Vec<Row>, String> {
    let frame = frame(state)?;
    let reading = reading(manager)?;
    let memory = reading.by_process(c::PROCESS_MEMORY);
    let threads = reading.by_process(c::PROCESS_THREADS);
    let handles = reading.by_process(c::PROCESS_HANDLES);
    let io = reading.by_process(c::PROCESS_IO);
    // Task Manager shows the busiest engine of a process, not the sum of all engines.
    let mut gpu = HashMap::<u32, (f64, String)>::new();
    for (name, value) in reading.all(c::GPU_ENGINE) {
        if let Some((pid, _, _, kind)) = engine(name) {
            let best = gpu.entry(pid).or_default();
            if *value > best.0 {
                *best = (*value, kind.to_owned());
            }
        }
    }
    let per_process = |counter| {
        let mut found = HashMap::<u32, f64>::new();
        for (name, value) in reading.all(counter) {
            let pid = name
                .strip_prefix("pid_")
                .and_then(|n| n.split('_').next()?.parse().ok());
            if let Some(pid) = pid {
                *found.entry(pid).or_default() += value;
            }
        }
        found
    };
    let gpu_memory = per_process(c::GPU_PROCESS);
    let gpu_shared_memory = per_process(c::GPU_PROCESS_SHARED);
    let windows = open_windows();
    let mut kernel = extras::kernel();
    let cores = frame.stats.cpu_usage.len().max(1) as f32;
    let system_folder = super::windows_dir().to_string_lossy().to_lowercase() + r"\";

    let mut cache = manager.processes.lock().map_err(|e| e.to_string())?;
    let current = frame
        .processes
        .iter()
        .map(|p| (p.pid, p.start_time))
        .collect::<HashSet<_>>();
    cache.fixed.retain(|key, _| current.contains(key));
    cache.power.retain(|key, _| current.contains(key));
    let mut power = std::mem::take(&mut cache.power);
    let known = frame
        .processes
        .iter()
        .map(|p| {
            let handle = open(p.pid, PROCESS_QUERY_LIMITED_INFORMATION).ok();
            (cache.fixed(p, handle.as_ref().map(|h| h.0)), handle)
        })
        .collect::<Vec<_>>();
    drop(cache);

    let paths = frame
        .processes
        .iter()
        .zip(&known)
        .map(|(p, (fixed, _))| (p.pid, fixed.path.to_lowercase()))
        .collect::<HashMap<_, _>>();
    let owners = owners(&frame.processes, &paths);
    let apps = windows
        .keys()
        .filter_map(|pid| owners.get(pid))
        .collect::<HashSet<_>>();
    let rows = frame
        .processes
        .iter()
        .zip(known)
        .map(|(p, (fixed, handle))| {
            let owner = owners[&p.pid];
            let path = &paths[&p.pid];
            let group = if apps.contains(&owner) {
                "app"
            } else if path.is_empty() || path.starts_with(&system_folder) {
                "windows"
            } else {
                "background"
            };
            let class = handle
                .as_ref()
                .map_or(0, |h| unsafe { GetPriorityClass(h.0) });
            let (gpu_usage, gpu_engine) = gpu.remove(&p.pid).unwrap_or_default();
            let window = windows.get(&p.pid);
            let disk_rate = io.get(&p.pid).copied().unwrap_or(0.0);
            let key = (p.pid, p.start_time);
            let (trend, now) = extras::Power::update(
                power.remove(&key),
                (p.cpu_usage / cores) as f64,
                gpu_usage,
                disk_rate,
            );
            let power_trend = trend.trend();
            power.insert(key, trend);
            let (user_objects, gdi_objects) =
                handle.as_ref().map_or((0, 0), |h| extras::objects(h.0));
            Row {
                pid: p.pid,
                start_time: p.start_time,
                group,
                owner,
                window: window.map(|w| w.0.clone()),
                responding: window.is_none_or(|w| w.1),
                cpu_total: p.cpu_usage / cores,
                memory_private: memory.get(&p.pid).map_or(p.memory_usage, |v| *v as u64),
                disk_rate,
                network_rate: reading
                    .network
                    .as_ref()
                    .map(|n| n.get(&p.pid).copied().unwrap_or(0.0)),
                gpu_usage,
                gpu_engine: (gpu_usage > 0.0).then_some(gpu_engine),
                gpu_memory: gpu_memory.get(&p.pid).map_or(0, |v| *v as u64),
                gpu_shared_memory: gpu_shared_memory.get(&p.pid).map_or(0, |v| *v as u64),
                threads: threads.get(&p.pid).map_or(0, |v| *v as u32),
                handles: handles.get(&p.pid).map_or(0, |v| *v as u32),
                priority: PRIORITIES.iter().find(|x| x.1 == class).map(|x| x.0),
                efficiency: handle.as_ref().is_some_and(|h| efficiency(h.0)),
                name: p.name.clone(),
                command: p.command.clone(),
                power: extras::Power::level(now),
                power_trend,
                user_objects,
                gdi_objects,
                virtualization: handle.as_ref().map_or("", |h| extras::virtualization(h.0)),
                kernel: kernel.remove(&p.pid).unwrap_or_default(),
                fixed,
            }
        })
        .collect();
    manager.processes.lock().map_err(|e| e.to_string())?.power = power;
    Ok(rows)
}

#[tauri::command]
pub async fn tm_processes(app: tauri::AppHandle) -> Result<Vec<Row>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        collect(&app.state::<AppState>(), &app.state::<TaskManager>())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Debug, Serialize)]
pub struct Core {
    name: String,
    usage: f64,
    kernel: f64,
}
#[derive(Debug, Serialize)]
pub struct Memory {
    total: u64,
    in_use: u64,
    available: u64,
    committed: u64,
    commit_limit: u64,
    cached: u64,
    modified: u64,
    free: u64,
    paged_pool: u64,
    nonpaged_pool: u64,
    /// What Windows squeezed into less memory instead of writing it to the disk.
    compressed: u64,
}
#[derive(Debug, Serialize)]
pub struct Disk {
    name: String,
    active: f64,
    response_ms: f64,
    read: f64,
    write: f64,
}
#[derive(Debug, Serialize)]
pub struct Network {
    name: String,
    received: f64,
    sent: f64,
    link: f64,
}
#[derive(Debug, Serialize)]
pub struct Gpu {
    id: String,
    name: String,
    usage: f64,
    engines: BTreeMap<String, f64>,
    dedicated_used: f64,
    dedicated_total: Option<u64>,
    shared_used: f64,
    temperature: Option<f64>,
}
#[derive(Debug, Serialize)]
pub struct Performance {
    cpu: f64,
    kernel: f64,
    /// Percent of the processor's base speed.
    speed: f64,
    cores: Vec<Core>,
    processes: u32,
    threads: u32,
    handles: u32,
    uptime: u64,
    memory: Memory,
    disks: Vec<Disk>,
    networks: Vec<Network>,
    gpus: Vec<Gpu>,
}

pub fn performance(state: &AppState, manager: &TaskManager) -> Result<Performance, String> {
    let frame = frame(state)?;
    let r = reading(manager)?;
    let mut info = PERFORMANCE_INFORMATION::default();
    unsafe { K32GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32) }
        .ok()
        .map_err(explain)?;
    let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
    let modified = r.single(c::MODIFIED) as u64;
    let free = r.single(c::FREE) as u64;

    let mut cores = r
        .all(c::CPU)
        .iter()
        .filter(|(name, _)| !name.contains("_Total"))
        .map(|(name, usage)| Core {
            name: name.clone(),
            usage: usage.clamp(0.0, 100.0),
            kernel: r.one(c::CPU_KERNEL, name).unwrap_or(0.0).clamp(0.0, 100.0),
        })
        .collect::<Vec<_>>();
    // Names are "group,number".
    cores.sort_by_key(|core| {
        let (group, number) = core.name.split_once(',').unwrap_or(("0", &core.name));
        (group.parse::<u32>().ok(), number.parse::<u32>().ok())
    });

    // Every process has its own entry per engine: add those up first, then take the busiest engine.
    let mut engines = HashMap::<(String, &str, &str), f64>::new();
    for (name, value) in r.all(c::GPU_ENGINE) {
        if let Some((_, adapter, number, kind)) = engine(name) {
            *engines.entry((adapter, number, kind)).or_default() += value;
        }
    }
    let mut gpus = crate::gpu::adapters()
        .into_iter()
        .map(|device| {
            let mut kinds = BTreeMap::<String, f64>::new();
            for ((adapter, _, kind), value) in &engines {
                if *adapter == device.id {
                    let best = kinds.entry((*kind).to_owned()).or_default();
                    *best = best.max(value.clamp(0.0, 100.0));
                }
            }
            let used = |counter| {
                r.all(counter)
                    .iter()
                    .filter(|(name, _)| adapter(name).as_ref() == Some(&device.id))
                    .fold(0.0, |total, (_, value)| total + value)
            };
            Gpu {
                usage: kinds.values().copied().fold(0.0, f64::max),
                engines: kinds,
                dedicated_used: used(c::GPU_DEDICATED),
                shared_used: used(c::GPU_SHARED),
                dedicated_total: device.memory_total,
                temperature: frame
                    .gpus
                    .iter()
                    .find(|g| g.name == device.name)
                    .and_then(|g| g.temperature),
                name: device.name,
                id: device.id,
            }
        })
        .collect::<Vec<_>>();
    // A virtual display lists the same card a second time, without any engines.
    let working = gpus
        .iter()
        .filter(|g| !g.engines.is_empty())
        .map(|g| g.name.clone())
        .collect::<HashSet<_>>();
    gpus.retain(|g| !g.engines.is_empty() || !working.contains(&g.name));

    Ok(Performance {
        cpu: r.one(c::CPU, "_Total").unwrap_or(0.0).clamp(0.0, 100.0),
        kernel: r
            .one(c::CPU_KERNEL, "_Total")
            .unwrap_or(0.0)
            .clamp(0.0, 100.0),
        speed: r.one(c::CPU_SPEED, "_Total").unwrap_or(0.0),
        cores,
        processes: info.ProcessCount,
        threads: info.ThreadCount,
        handles: info.HandleCount,
        uptime: frame.stats.uptime,
        memory: Memory {
            total: bytes(info.PhysicalTotal),
            available: bytes(info.PhysicalAvailable),
            in_use: bytes(info.PhysicalTotal - info.PhysicalAvailable).saturating_sub(modified),
            committed: bytes(info.CommitTotal),
            commit_limit: bytes(info.CommitLimit),
            cached: bytes(info.PhysicalAvailable).saturating_sub(free) + modified,
            modified,
            free,
            paged_pool: bytes(info.KernelPaged),
            nonpaged_pool: bytes(info.KernelNonpaged),
            compressed: frame
                .processes
                .iter()
                .find(|p| p.name == "Memory Compression" || p.name == "MemCompression")
                .map_or(0, |p| p.memory_usage),
        },
        disks: r
            .all(c::DISK_IDLE)
            .iter()
            .filter(|(name, _)| name != "_Total")
            .map(|(name, idle)| Disk {
                active: (100.0 - idle).clamp(0.0, 100.0),
                response_ms: r.one(c::DISK_RESPONSE, name).unwrap_or(0.0) * 1000.0,
                read: r.one(c::DISK_READ, name).unwrap_or(0.0),
                write: r.one(c::DISK_WRITE, name).unwrap_or(0.0),
                name: name.clone(),
            })
            .collect(),
        networks: r
            .all(c::NET_IN)
            .iter()
            .map(|(name, received)| Network {
                received: *received,
                sent: r.one(c::NET_OUT, name).unwrap_or(0.0),
                link: r.one(c::NET_LINK, name).unwrap_or(0.0),
                name: name.clone(),
            })
            .collect(),
        gpus,
    })
}

#[tauri::command]
pub async fn tm_performance(app: tauri::AppHandle) -> Result<Performance, String> {
    tauri::async_runtime::spawn_blocking(move || {
        performance(&app.state::<AppState>(), &app.state::<TaskManager>())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counter_names_are_understood() {
        let name = "pid_2112_luid_0x00000000_0x00012A33_phys_0_eng_3_engtype_VideoDecode";
        assert_eq!(
            engine(name),
            Some((2112, "luid:0:12a33".to_owned(), "3", "VideoDecode"))
        );
        assert_eq!(engine("_Total"), None);
    }

    #[test]
    fn real_performance_is_plausible() {
        let (state, manager) = (AppState::new(), TaskManager::default());
        let p = performance(&state, &manager).unwrap();
        println!("{p:#?}");
        assert_eq!(p.cores.len(), state.sys.lock().unwrap().cpus().len());
        assert!(p.speed > 0.0 && p.processes > 10 && p.threads > p.processes);
        assert!(p.memory.in_use < p.memory.total && p.memory.committed < p.memory.commit_limit);
        assert!(!p.disks.is_empty() && !p.networks.is_empty() && !p.gpus.is_empty());
    }
}
