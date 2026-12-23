//! The App history tab. Windows records processor time and network use per app in its own database (SRUM),
//! which only administrators may read. NeoHtop works on a temporary copy and never touches the original.
use serde::Serialize;
use std::{
    collections::HashMap,
    ffi::c_void,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};
use windows::core::{w, HSTRING};
use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
    },
    Storage::FileSystem::CreateDirectoryW,
    Storage::Jet::{
        JetAttachDatabaseW, JetBeginSessionW, JetCreateInstanceW, JetGetDatabaseFileInfoW,
        JetGetTableColumnInfoW, JetInit, JetMove, JetOpenDatabaseW, JetOpenTableW,
        JetRetrieveColumn, JetSetSystemParameterW, JetTerm, JET_COLUMNDEF, JET_INSTANCE, JET_SESID,
    },
    Storage::StructuredStorage::{JET_API_PTR, JET_TABLEID},
};

const RESOURCES: &str = "{D10CA2FE-6FCF-4F6D-848E-B2E99266FA89}";
const NETWORK: &str = "{973F5D5C-1D90-4944-BE8E-24B94231A174}";
const NAMES: &str = "SruDbIdMapTable";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Default, Serialize)]
pub struct App {
    name: String,
    path: String,
    /// Processor cycles. The page divides them by the processor's base speed.
    cycles: f64,
    received: f64,
    sent: f64,
}
#[derive(Debug, Serialize)]
pub struct History {
    apps: Vec<App>,
    /// Milliseconds since 1970.
    since: Option<f64>,
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}
fn check(step: &str, code: i32) -> Result<(), String> {
    // Positive codes are only warnings.
    if code >= 0 {
        Ok(())
    } else {
        Err(format!(
            "Windows' app history could not be read ({step}: {code})"
        ))
    }
}

/// Deletes the working copy, also when something goes wrong half way.
struct Folder(PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Creates a folder that only Windows and administrators can open, inheriting nothing from its parent.
fn create_locked(path: &Path) -> Result<(), String> {
    let explain = |e: windows::core::Error| {
        format!("Windows' app history could not be copied. {}", e.message())
    };
    unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
        .map_err(explain)?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let made = CreateDirectoryW(&HSTRING::from(path.as_os_str()), Some(&attributes));
        LocalFree(Some(HLOCAL(descriptor.0)));
        made.map_err(explain)
    }
}

fn copy() -> Result<(Folder, PathBuf), String> {
    let windows = super::windows_dir();
    let root = windows.display();
    // This copy of an administrator-only file is read with full rights, so no normal program may touch it. Not a Temp
    // folder: with rights on the parent it could be renamed and replaced, and in the Windows folder nobody has those.
    let folder = Folder(windows.join(format!("neohtop-history-{}", uuid::Uuid::new_v4())));
    create_locked(&folder.0)?;
    let target = folder.0.join("SRUDB.dat");
    let tool = |arguments: &[&str]| {
        Command::new(format!(r"{root}\System32\esentutl.exe"))
            .args(arguments)
            .current_dir(&folder.0)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())
    };
    let file = target.to_string_lossy();
    // Windows keeps the database open; "/vss" copies it from a snapshot instead.
    let source = format!(r"{root}\System32\sru\SRUDB.dat");
    let output = tool(&["/y", &source, "/vss", "/d", &file])?;
    if !target.exists() {
        let message = String::from_utf8_lossy(&output.stdout);
        let reason = message.lines().rev().find(|l| !l.trim().is_empty());
        return Err(format!(
            "Windows' app history could not be copied. {}",
            reason.unwrap_or_default().trim()
        ));
    }
    // A copy of an open database counts as damaged until it is repaired.
    tool(&["/p", &file, "/o"])?;
    Ok((folder, target))
}

struct Database {
    instance: JET_INSTANCE,
    session: JET_SESID,
    id: u32,
}
impl Drop for Database {
    fn drop(&mut self) {
        unsafe { JetTerm(self.instance) };
    }
}
impl Database {
    fn open(file: &Path) -> Result<Self, String> {
        const PAGE_SIZE: u32 = 64; // JET_paramDatabasePageSize
        const RECOVERY: u32 = 34; // JET_paramRecovery
        let file = wide(&file.to_string_lossy());
        unsafe {
            let mut page = 0u32;
            let pointer = (&raw mut page).cast::<c_void>();
            let code = JetGetDatabaseFileInfoW(file.as_ptr(), pointer, 4, 17); // JET_DbInfoPageSize
            check("page size", code)?;
            let page = JET_API_PTR(page as usize);
            check(
                "setup",
                JetSetSystemParameterW(None, None, PAGE_SIZE, Some(page), None),
            )?;
            let mut instance = JET_INSTANCE::default();
            let name = wide(&format!("neohtop-{}", uuid::Uuid::new_v4()));
            check(
                "create",
                JetCreateInstanceW(&mut instance, Some(name.as_ptr())),
            )?;
            let mut database = Self {
                instance,
                session: JET_SESID::default(),
                id: 0,
            };
            let off = wide("Off");
            let code = JetSetSystemParameterW(
                Some(&mut database.instance),
                None,
                RECOVERY,
                None,
                Some(off.as_ptr()),
            );
            check("recovery", code)?;
            check("start", JetInit(Some(&mut database.instance)))?;
            let code = JetBeginSessionW(database.instance, &mut database.session, None, None);
            check("session", code)?;
            // 1 is JET_bitDbReadOnly.
            check(
                "attach",
                JetAttachDatabaseW(database.session, file.as_ptr(), 1),
            )?;
            let code = JetOpenDatabaseW(database.session, file.as_ptr(), None, &mut database.id, 1);
            check("open", code)?;
            Ok(database)
        }
    }

    /// Calls `each` with the chosen columns of every row.
    fn rows(
        &self,
        table: &str,
        columns: &[&str],
        mut each: impl FnMut(&[Vec<u8>]),
    ) -> Result<(), String> {
        unsafe {
            let mut id = JET_TABLEID::default();
            let name = wide(table);
            let code = JetOpenTableW(self.session, self.id, name.as_ptr(), None, 0, 4, &mut id); // 4: read only
            check("table", code)?;
            let mut ids = vec![];
            for column in columns {
                let mut definition = JET_COLUMNDEF::default();
                let name = wide(column);
                let code = JetGetTableColumnInfoW(
                    self.session,
                    id,
                    Some(name.as_ptr()),
                    (&raw mut definition).cast(),
                    size_of::<JET_COLUMNDEF>() as u32,
                    0,
                );
                check(column, code)?;
                ids.push(definition.columnid);
            }
            let mut step = i32::MIN; // JET_MoveFirst
            while JetMove(self.session, id, step, 0) >= 0 {
                step = 1;
                let values = ids
                    .iter()
                    .map(|column| {
                        let mut data = vec![0u8; 2048];
                        let mut size = 0u32;
                        let code = JetRetrieveColumn(
                            self.session,
                            id,
                            *column,
                            Some(data.as_mut_ptr().cast()),
                            data.len() as u32,
                            Some(&mut size),
                            0,
                            None,
                        );
                        // 1004 is an empty field.
                        let size = if code < 0 || code == 1004 {
                            0
                        } else {
                            size as usize
                        };
                        data.truncate(size);
                        data
                    })
                    .collect::<Vec<_>>();
                each(&values);
            }
            Ok(())
        }
    }
}

fn integer(bytes: &[u8]) -> i64 {
    match bytes.len() {
        8 => i64::from_le_bytes(bytes.try_into().expect("8 bytes")),
        4 => i32::from_le_bytes(bytes.try_into().expect("4 bytes")) as i64,
        _ => 0,
    }
}
/// Dates are stored as days since 30 December 1899.
fn date(bytes: &[u8]) -> Option<f64> {
    let days = f64::from_le_bytes(bytes.try_into().ok()?);
    Some((days - 25_569.0) * 86_400_000.0)
}

/// Turns the database's name for an app into one a person recognises.
fn friendly(id: &str) -> (String, String) {
    if let Some(service) = id.strip_prefix("!!") {
        // "!!svchost.exe!2024/01/01:00:00:00!abc!Service" for what runs inside Windows itself.
        let parts = service.split('!').collect::<Vec<_>>();
        let name = parts.last().filter(|p| !p.is_empty()).unwrap_or(&parts[0]);
        return ((*name).to_owned(), parts[0].to_owned());
    }
    if id.starts_with('\\') {
        let file = id.rsplit('\\').next().unwrap_or(id);
        return (file.to_owned(), id.to_owned());
    }
    // A Store app: "Microsoft.WindowsTerminal_1.2.3.0_x64__8wekyb3d8bbwe".
    let name = id.split('_').next().unwrap_or(id);
    (name.to_owned(), id.to_owned())
}

/// `from` leaves out everything recorded before that time, in milliseconds since 1970.
fn summarize(file: &Path, from: Option<f64>) -> Result<History, String> {
    let database = Database::open(file)?;
    let mut names = HashMap::<i64, String>::new();
    database.rows(NAMES, &["IdType", "IdIndex", "IdBlob"], |row| {
        // Type 3 is a user, the others are apps.
        if row[0].first() != Some(&3) {
            let text = row[2]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>();
            names.insert(integer(&row[1]), super::text(&text));
        }
    })?;
    let mut apps = HashMap::<(String, String), App>::new();
    let mut since: Option<f64> = None;
    let mut add = |row: &[Vec<u8>], change: &dyn Fn(&mut App, f64, f64)| {
        let Some(id) = names.get(&integer(&row[1])).filter(|n| !n.is_empty()) else {
            return;
        };
        if let Some(date) = date(&row[0]) {
            if from.is_some_and(|from| date < from) {
                return;
            }
            since = Some(since.map_or(date, |s| s.min(date)));
        }
        let key = friendly(id);
        let app = apps.entry(key.clone()).or_insert_with(|| App {
            name: key.0,
            path: key.1,
            ..App::default()
        });
        change(
            app,
            integer(&row[2]).max(0) as f64,
            integer(&row[3]).max(0) as f64,
        );
    };
    database.rows(
        RESOURCES,
        &[
            "TimeStamp",
            "AppId",
            "ForegroundCycleTime",
            "BackgroundCycleTime",
        ],
        |row| {
            add(row, &|app, foreground, background| {
                app.cycles += foreground + background
            })
        },
    )?;
    database.rows(
        NETWORK,
        &["TimeStamp", "AppId", "BytesRecvd", "BytesSent"],
        |row| {
            add(row, &|app, received, sent| {
                app.received += received;
                app.sent += sent;
            })
        },
    )?;
    Ok(History {
        apps: apps.into_values().collect(),
        since,
    })
}

fn read(from: Option<f64>) -> Result<History, String> {
    // The database engine's settings belong to the whole program, so only one reading runs at a time.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().map_err(|e| e.to_string())?;
    let (_folder, file) = copy()?;
    summarize(&file, from)
}

#[tauri::command]
pub async fn tm_history(from: Option<f64>) -> Result<History, String> {
    if !super::tm_elevated() {
        return Err("Windows shows its app history only to administrators.".into());
    }
    tauri::async_runtime::spawn_blocking(move || read(from))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_copy_folder_is_closed_to_the_user() {
        let folder = std::env::temp_dir().join(format!("neohtop-rights-{}", uuid::Uuid::new_v4()));
        create_locked(&folder).unwrap();
        let listed =
            std::process::Command::new(crate::taskman::windows_dir().join(r"System32\icacls.exe"))
                .arg(&folder)
                .output()
                .unwrap();
        let _ = std::fs::remove_dir(&folder);
        let rights = String::from_utf8_lossy(&listed.stdout)
            .replace(&*folder.to_string_lossy(), "")
            .to_lowercase();
        assert_eq!(rights.matches("(oi)(ci)(f)").count(), 2, "{rights}");
        assert!(
            !rights.contains(&std::env::var("USERNAME").unwrap().to_lowercase()),
            "{rights}"
        );
    }

    #[test]
    fn app_names_are_readable() {
        assert_eq!(
            friendly(r"\device\harddiskvolume3\a\game.exe").0,
            "game.exe"
        );
        assert_eq!(
            friendly("Microsoft.WindowsTerminal_1.2_x64__8w").0,
            "Microsoft.WindowsTerminal"
        );
        assert_eq!(
            friendly("!!svchost.exe!2024/01/01:00:00:00!1c!BITS").0,
            "BITS"
        );
        assert_eq!(date(&25_569.0f64.to_le_bytes()), Some(0.0));
    }
    /// Needs administrator rights: cargo test -- --ignored
    #[test]
    #[ignore]
    fn real_history_is_read() {
        let mut history = read(None).unwrap();
        history.apps.sort_by(|a, b| b.cycles.total_cmp(&a.cycles));
        println!("{} apps since {:?}", history.apps.len(), history.since);
        for app in history.apps.iter().take(8) {
            println!("{app:?}");
        }
        assert!(history.apps.iter().any(|a| a.cycles > 0.0));
        assert!(history.apps.iter().any(|a| a.received > 0.0));
    }
}
