//! The Services tab.
use super::{explain, TaskManager};
use serde::Serialize;
use std::{collections::HashMap, time::Duration};
use tauri::Manager;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Services::{
        CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
        QueryServiceConfig2W, QueryServiceStatus, StartServiceW, ENUM_SERVICE_STATUS_PROCESSW,
        SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT, SC_MANAGER_ENUMERATE_SERVICE,
        SERVICE_CONFIG_DESCRIPTION, SERVICE_CONTROL_STOP, SERVICE_DESCRIPTIONW,
        SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
        SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32,
    },
};

#[derive(Clone, Debug, Serialize)]
struct Fixed {
    description: String,
    group: String,
    start: &'static str,
}
#[derive(Default)]
pub struct Cache(HashMap<String, Fixed>);

#[derive(Debug, Serialize)]
pub struct Service {
    name: String,
    title: String,
    pid: Option<u32>,
    status: &'static str,
    #[serde(flatten)]
    fixed: Fixed,
}

struct Opened(SC_HANDLE);
impl Drop for Opened {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

fn manager(access: u32) -> Result<Opened, String> {
    unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access) }
        .map(Opened)
        .map_err(explain)
}

fn fixed(manager: &Opened, name: &str) -> Fixed {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(format!(r"SYSTEM\CurrentControlSet\Services\{name}"));
    let number = |value: &str| key.as_ref().ok()?.get_value::<u32, _>(value).ok();
    let start = match (number("Start"), number("DelayedAutostart")) {
        (Some(2), Some(1)) => "Automatic (delayed)",
        (Some(2), _) => "Automatic",
        (Some(3), _) => "Manual",
        (Some(4), _) => "Disabled",
        _ => "",
    };
    // Shared services run as "svchost.exe -k GROUP".
    let image = key
        .as_ref()
        .ok()
        .and_then(|k| k.get_value::<String, _>("ImagePath").ok())
        .unwrap_or_default();
    let mut words = image.split_whitespace().skip_while(|w| *w != "-k").skip(1);
    Fixed {
        description: describe(manager, name).unwrap_or_default(),
        group: words.next().unwrap_or_default().to_owned(),
        start,
    }
}

fn describe(manager: &Opened, name: &str) -> Option<String> {
    unsafe {
        let service =
            Opened(OpenServiceW(manager.0, &HSTRING::from(name), SERVICE_QUERY_CONFIG).ok()?);
        // Aligned for the structure that Windows writes at the front.
        let mut buffer = vec![0u64; 1024];
        let bytes = std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), 8192);
        let mut needed = 0;
        QueryServiceConfig2W(
            service.0,
            SERVICE_CONFIG_DESCRIPTION,
            Some(bytes),
            &mut needed,
        )
        .ok()?;
        let description = &*buffer.as_ptr().cast::<SERVICE_DESCRIPTIONW>();
        if description.lpDescription.is_null() {
            return None;
        }
        description.lpDescription.to_string().ok()
    }
}

fn list(cache: &mut Cache) -> Result<Vec<Service>, String> {
    let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)?;
    let (mut needed, mut count) = (0u32, 0u32);
    let mut buffer = vec![0u64; 32 * 1024]; // 256 KB, the most Windows accepts here.
    let mut resume = 0u32;
    let mut services = vec![];
    loop {
        let result = unsafe {
            let bytes =
                std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8);
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            )
        };
        let more = match result {
            Ok(()) => false,
            Err(error) if error.code().0 as u32 == 0x8007_00EA => true, // More to come.
            Err(error) => return Err(explain(error)),
        };
        let entries = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count as usize,
            )
        };
        for entry in entries {
            let name = unsafe { entry.lpServiceName.to_string() }.unwrap_or_default();
            let status = &entry.ServiceStatusProcess;
            services.push(Service {
                title: unsafe { entry.lpDisplayName.to_string() }.unwrap_or_default(),
                pid: (status.dwProcessId != 0).then_some(status.dwProcessId),
                status: match status.dwCurrentState.0 {
                    1 => "Stopped",
                    2 => "Starting",
                    3 => "Stopping",
                    4 => "Running",
                    5 => "Resuming",
                    6 => "Pausing",
                    7 => "Paused",
                    _ => "Unknown",
                },
                fixed: cache
                    .0
                    .entry(name.clone())
                    .or_insert_with(|| fixed(&manager, &name))
                    .clone(),
                name,
            });
        }
        if !more {
            return Ok(services);
        }
    }
}

fn change(name: &str, action: &str) -> Result<(), String> {
    let manager = manager(SC_MANAGER_CONNECT)?;
    let access = match action {
        "start" => SERVICE_START,
        "stop" => SERVICE_STOP,
        "restart" => SERVICE_START | SERVICE_STOP,
        _ => return Err("Unknown action".into()),
    };
    unsafe {
        let service = OpenServiceW(
            manager.0,
            &HSTRING::from(name),
            access | SERVICE_QUERY_STATUS,
        );
        let service = Opened(service.map_err(explain)?);
        let wait = |goal| {
            for _ in 0..60 {
                let mut status = SERVICE_STATUS::default();
                QueryServiceStatus(service.0, &mut status).map_err(explain)?;
                if status.dwCurrentState == goal {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err("The service did not respond within 15 seconds.".to_owned())
        };
        if action != "start" {
            let mut status = SERVICE_STATUS::default();
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut status).map_err(explain)?;
            wait(SERVICE_STOPPED)?;
        }
        if action != "stop" {
            StartServiceW(service.0, None).map_err(explain)?;
            wait(SERVICE_RUNNING)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn tm_services(app: tauri::AppHandle) -> Result<Vec<Service>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<TaskManager>();
        let mut cache = state.services.lock().map_err(|e| e.to_string())?;
        list(&mut cache)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn tm_service_action(name: String, action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || change(&name, &action))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_services_are_listed() {
        let services = list(&mut Cache::default()).unwrap();
        println!("{} services", services.len());
        let rpc = services.iter().find(|s| s.name == "RpcSs").unwrap();
        println!("{rpc:?}");
        assert!(rpc.status == "Running" && rpc.pid.is_some());
        assert!(rpc.fixed.start == "Automatic" && !rpc.fixed.description.is_empty());
    }
    /// Needs administrator rights. Uses a small service that is normally off and that no other service needs.
    #[test]
    #[ignore]
    fn admin_services_start_and_stop() {
        let status = || {
            let services = list(&mut Cache::default()).unwrap();
            services
                .iter()
                .find(|s| s.name == "PerfHost")
                .unwrap()
                .status
                .to_string()
        };
        assert_eq!(status(), "Stopped");
        change("PerfHost", "start").unwrap();
        assert_eq!(status(), "Running");
        change("PerfHost", "restart").unwrap();
        assert_eq!(status(), "Running");
        change("PerfHost", "stop").unwrap();
        assert_eq!(status(), "Stopped");
        println!("started, restarted and stopped PerfHost");
    }
}
