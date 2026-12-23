//! The Startup apps tab. Windows keeps the on/off switch apart from the entry itself, under "StartupApproved".
use super::{
    processes::{description, publisher},
    shell,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use winreg::{
    enums::{
        RegType, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY,
    },
    RegKey, RegValue, HKEY,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const STORE_APPS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

/// Where an entry comes from, so the switch is written to the right place.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    UserRun,
    MachineRun,
    MachineRun32,
    UserFolder,
    MachineFolder,
    StoreApp,
}
use Source::*;

#[derive(Debug, Serialize)]
pub struct Entry {
    /// The value, file or "package\task" name: what the switch is stored under.
    key: String,
    source: Source,
    name: String,
    command: String,
    enabled: bool,
    needs_admin: bool,
    publisher: String,
    /// How much it slowed the last sign-in; none when Windows does not say.
    impact: Option<&'static str>,
}

/// The registry root and the name under StartupApproved.
fn approval(source: Source) -> Option<(HKEY, &'static str)> {
    match source {
        UserRun => Some((HKEY_CURRENT_USER, "Run")),
        UserFolder => Some((HKEY_CURRENT_USER, "StartupFolder")),
        MachineRun => Some((HKEY_LOCAL_MACHINE, "Run")),
        MachineRun32 => Some((HKEY_LOCAL_MACHINE, "Run32")),
        MachineFolder => Some((HKEY_LOCAL_MACHINE, "StartupFolder")),
        StoreApp => None,
    }
}

/// The first byte is odd when the entry is switched off. No record means it was never switched off.
fn is_enabled(record: Option<&[u8]>) -> bool {
    record.and_then(<[u8]>::first).is_none_or(|b| b & 1 == 0)
}

fn record(enabled: bool) -> Vec<u8> {
    let mut bytes = vec![0u8; 12];
    bytes[0] = if enabled { 2 } else { 3 };
    if !enabled {
        // When it was switched off, as Windows counts time: 100 ns steps since 1601.
        let ticks = crate::sampling::now_ms() * 10_000 + 116_444_736_000_000_000;
        bytes[4..].copy_from_slice(&ticks.to_le_bytes());
    }
    bytes
}

/// The program in a command line such as `"C:\x\y.exe" --quiet`.
fn program(command: &str) -> String {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or_default().to_owned();
    }
    match command.to_lowercase().find(".exe") {
        Some(end) if command.is_char_boundary(end + 4) => command[..end + 4].to_owned(),
        _ => command.to_owned(),
    }
}

fn entry(source: Source, key: String, command: String) -> Entry {
    let enabled = approval(source)
        .and_then(|(root, name)| {
            RegKey::predef(root)
                .open_subkey(format!(r"{APPROVED}\{name}"))
                .ok()?
                .get_raw_value(&key)
                .ok()
        })
        .map(|v| is_enabled(Some(&v.bytes)))
        .unwrap_or(true);
    let file = program(&command);
    let plain = Path::new(&key)
        .file_stem()
        .filter(|_| matches!(source, UserFolder | MachineFolder))
        .map_or(key.clone(), |s| s.to_string_lossy().into_owned());
    Entry {
        name: description(&file)
            .filter(|_| !matches!(source, UserFolder | MachineFolder))
            .unwrap_or(plain),
        publisher: publisher(&file).unwrap_or_default(),
        impact: None,
        needs_admin: matches!(source, MachineRun | MachineRun32 | MachineFolder),
        enabled,
        key,
        source,
        command,
    }
}

fn folder(source: Source) -> Option<PathBuf> {
    let base = std::env::var_os(if source == UserFolder {
        "APPDATA"
    } else {
        "ProgramData"
    })?;
    Some(PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs\Startup"))
}

fn list() -> Vec<Entry> {
    let mut entries = vec![];
    for (source, root, view) in [
        (UserRun, HKEY_CURRENT_USER, 0),
        (MachineRun, HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
        (MachineRun32, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
    ] {
        let Ok(key) = RegKey::predef(root).open_subkey_with_flags(RUN, KEY_READ | view) else {
            continue;
        };
        for (name, _) in key.enum_values().flatten() {
            if let Ok(command) = key.get_value::<String, _>(&name) {
                if !command.trim().is_empty() {
                    entries.push(entry(source, name, command));
                }
            }
        }
    }
    for source in [UserFolder, MachineFolder] {
        let files = folder(source).and_then(|f| std::fs::read_dir(f).ok());
        for file in files.into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().into_owned();
            if !name.eq_ignore_ascii_case("desktop.ini") {
                entries.push(entry(source, name, file.path().display().to_string()));
            }
        }
    }
    if let Ok(apps) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(STORE_APPS) {
        for package in apps.enum_keys().flatten() {
            let Ok(tasks) = apps.open_subkey(&package) else {
                continue;
            };
            for task in tasks.enum_keys().flatten() {
                // 0 and 1 are off, 2 is on, 3 and 4 are set by the organisation that manages the PC.
                let state = tasks
                    .open_subkey(&task)
                    .and_then(|t| t.get_value::<u32, _>("State"));
                if let Ok(state) = state {
                    let family = package.split('_').next().unwrap_or(&package);
                    entries.push(Entry {
                        name: family.rsplit('.').next().unwrap_or(family).to_owned(),
                        key: format!(r"{package}\{task}"),
                        command: format!("Store app: {family}"),
                        source: StoreApp,
                        enabled: matches!(state, 2 | 4),
                        needs_admin: false,
                        publisher: String::new(),
                        impact: None,
                    });
                }
            }
        }
    }
    let measured = measured();
    for entry in &mut entries {
        let file = program(&entry.command).to_lowercase();
        entry.impact = match &measured {
            _ if !entry.enabled => Some("None"),
            None => None,
            Some(found) => Some(
                found
                    .get(&file)
                    .map_or("Not measured", |m| impact(m.0, m.1)),
            ),
        };
    }
    entries.sort_by_key(|e| e.name.to_lowercase());
    entries
}

/// Task Manager's own limits: processor time in microseconds, disk use in bytes.
fn impact(cpu: u64, disk: u64) -> &'static str {
    if cpu > 1_000_000 || disk > 3 << 20 {
        "High"
    } else if cpu >= 300_000 || disk >= 300 << 10 {
        "Medium"
    } else {
        "Low"
    }
}

/// Processor time and disk use by program, from one of the logs Windows writes after signing in.
fn read_log(xml: &str) -> HashMap<String, (u64, u64)> {
    let between = |text: &str, from: &str, to: &str| {
        let start = text.find(from)? + from.len();
        Some(text[start..start + text[start..].find(to)?].to_owned())
    };
    let number = |text: &str, tag: &str| {
        let value = between(text, &format!("<{tag}"), &format!("</{tag}>"))?;
        value.split_once('>')?.1.trim().parse::<u64>().ok()
    };
    let mut found = HashMap::<String, (u64, u64)>::new();
    for process in xml.split("<Process ").skip(1) {
        if let Some(name) = between(process, "Name=\"", "\"") {
            let total = found.entry(name.to_lowercase()).or_default();
            total.0 += number(process, "CpuUsage").unwrap_or(0);
            total.1 += number(process, "DiskUsage").unwrap_or(0);
        }
    }
    found
}

/// None when the logs cannot be read: only administrators may open them.
fn measured() -> Option<HashMap<String, (u64, u64)>> {
    let folder = super::windows_dir().join(r"System32\WDI\LogFiles\StartupInfo");
    let newest = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "xml"))
        .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())?;
    let bytes = std::fs::read(newest.path()).ok()?;
    let text = if bytes.starts_with(&[0xff, 0xfe]) {
        let wide = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&wide)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Some(read_log(&text))
}

/// How long the PC's firmware took before Windows started, in seconds.
#[tauri::command]
pub fn tm_bios_time() -> Option<f64> {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Power")
        .and_then(|key| key.get_value::<u32, _>("FwPOSTTime"))
        .ok()
        .map(|ms| ms as f64 / 1000.0)
}

/// Opens the folder or the properties of a startup entry's program.
#[tauri::command]
pub async fn tm_startup_action(
    app: tauri::AppHandle,
    source: Source,
    key: String,
    action: String,
) -> Result<(), String> {
    let entry = list()
        .into_iter()
        .find(|e| e.source == source && e.key == key)
        .ok_or("This startup entry no longer exists.")?;
    let file = program(&entry.command);
    if source == StoreApp || !Path::new(&file).exists() {
        return Err("Windows does not say where this program is.".into());
    }
    match action.as_str() {
        "location" => shell("open", &super::explorer(), &format!("/select,\"{file}\"")),
        // This window needs a thread that keeps handling messages: the app's own.
        "properties" => app
            .run_on_main_thread(move || unsafe {
                let _ = windows::Win32::UI::Shell::SHObjectProperties(
                    None,
                    windows::Win32::UI::Shell::SHOP_FILEPATH,
                    &windows::core::HSTRING::from(file),
                    windows::core::PCWSTR::null(),
                );
            })
            .map_err(|e| e.to_string()),
        _ => Err("Unknown action".into()),
    }
}

fn set(source: Source, key: &str, enabled: bool) -> Result<(), String> {
    // Only entries that really exist can be switched, whatever the page asks for.
    if !list().iter().any(|e| e.source == source && e.key == key) {
        return Err("This startup entry no longer exists.".into());
    }
    let explain = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            "This entry is for every user of the PC. Restart NeoHtop as administrator to change it."
                .to_owned()
        }
        _ => e.to_string(),
    };
    match approval(source) {
        Some((root, name)) => RegKey::predef(root)
            .create_subkey_with_flags(format!(r"{APPROVED}\{name}"), KEY_SET_VALUE)
            .and_then(|(approved, _)| {
                approved.set_raw_value(
                    key,
                    &RegValue {
                        bytes: record(enabled).into(),
                        vtype: RegType::REG_BINARY,
                    },
                )
            }),
        None => RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(format!(r"{STORE_APPS}\{key}"), KEY_SET_VALUE)
            .and_then(|task| task.set_value("State", &if enabled { 2u32 } else { 1u32 })),
    }
    .map_err(explain)
}

#[tauri::command]
pub async fn tm_startup() -> Result<Vec<Entry>, String> {
    tauri::async_runtime::spawn_blocking(list)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn tm_set_startup(source: Source, key: String, enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set(source, &key, enabled))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switch_records_match_windows() {
        assert!(is_enabled(None) && is_enabled(Some(&[2, 0])) && is_enabled(Some(&[6])));
        assert!(!is_enabled(Some(&[3])) && !is_enabled(Some(&[7])));
        assert!(is_enabled(Some(&record(true))) && !is_enabled(Some(&record(false))));
        assert_eq!(record(false).len(), 12);
    }
    #[test]
    fn startup_logs_are_rated_like_task_manager() {
        let log = r#"<StartupData><Process Name="C:\A\b.exe" PID="1"><DiskUsage Units="bytes">4000000</DiskUsage><CpuUsage Units="us">10</CpuUsage></Process><Process Name="c:\a\c.exe"><CpuUsage Units="us">400000</CpuUsage></Process></StartupData>"#;
        let found = read_log(log);
        let rate = |name: &str| impact(found[name].0, found[name].1);
        assert_eq!(rate(r"c:\a\b.exe"), "High");
        assert_eq!(rate(r"c:\a\c.exe"), "Medium");
        assert_eq!(impact(10, 10), "Low");
        println!("firmware time: {:?}", tm_bios_time());
    }
    #[test]
    fn programs_are_found_in_commands() {
        assert_eq!(program(r#""C:\a b\c.exe" --x"#), r"C:\a b\c.exe");
        assert_eq!(program(r"C:\a b\c.EXE -y"), r"C:\a b\c.EXE");
    }
    #[test]
    fn real_entries_are_listed() {
        let entries = list();
        for e in &entries {
            println!(
                "{:<9} {:?} {} | {}",
                if e.enabled { "on" } else { "off" },
                e.source,
                e.name,
                e.key
            );
        }
        assert!(!entries.is_empty());
        assert!(set(UserRun, "no such entry", false).is_err());
    }
    /// Needs administrator rights.
    #[test]
    #[ignore]
    fn admin_startup_impact_is_read() {
        let rated = list()
            .into_iter()
            .filter(|e| e.impact.is_some_and(|i| i != "None"))
            .collect::<Vec<_>>();
        for e in &rated {
            println!("{:?} {}", e.impact, e.name);
        }
        assert!(!rated.is_empty());
    }
}
