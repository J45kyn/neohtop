//! The Users tab: who is signed in. What each one uses is added up from the process list.
use super::explain;
use serde::Serialize;
use windows::{
    core::{HSTRING, PWSTR},
    Win32::System::{
        RemoteDesktop::{
            WTSDisconnectSession, WTSEnumerateSessionsW, WTSFreeMemory, WTSLogoffSession,
            WTSQuerySessionInformationW, WTSUserName, WTS_SESSION_INFOW,
        },
        Threading::GetCurrentProcessId,
    },
};

#[derive(Debug, Serialize)]
pub struct Session {
    id: u32,
    user: String,
    status: &'static str,
    current: bool,
}

fn user_name(id: u32) -> String {
    let (mut buffer, mut bytes) = (PWSTR::null(), 0u32);
    unsafe {
        if WTSQuerySessionInformationW(None, id, WTSUserName, &mut buffer, &mut bytes).is_err() {
            return String::new();
        }
        let name = buffer.to_string().unwrap_or_default();
        WTSFreeMemory(buffer.0.cast());
        name
    }
}

fn list() -> Result<Vec<Session>, String> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let (mut sessions, mut count) = (std::ptr::null_mut::<WTS_SESSION_INFOW>(), 0u32);
    unsafe {
        let mut current = 0;
        ProcessIdToSessionId(GetCurrentProcessId(), &mut current).map_err(explain)?;
        WTSEnumerateSessionsW(None, 0, 1, &mut sessions, &mut count).map_err(explain)?;
        let found = std::slice::from_raw_parts(sessions, count as usize)
            .iter()
            .map(|s| Session {
                id: s.SessionId,
                user: user_name(s.SessionId),
                status: match s.State.0 {
                    0 => "Active",
                    1 => "Connected",
                    4 => "Disconnected",
                    _ => "Other",
                },
                current: s.SessionId == current,
            })
            .filter(|s| !s.user.is_empty()) // Windows' own sessions have no user.
            .collect();
        WTSFreeMemory(sessions.cast());
        Ok(found)
    }
}

/// Shows a message on another user's screen.
#[tauri::command]
pub async fn tm_send_message(id: u32, title: String, message: String) -> Result<(), String> {
    use windows::Win32::{
        System::RemoteDesktop::WTSSendMessageW,
        UI::WindowsAndMessaging::{MB_OK, MESSAGEBOX_RESULT},
    };
    if message.trim().is_empty() {
        return Err("Type a message first.".into());
    }
    let (title, message) = (HSTRING::from(title), HSTRING::from(message));
    let mut answer = MESSAGEBOX_RESULT::default();
    // The lengths are in bytes.
    unsafe {
        WTSSendMessageW(
            None,
            id,
            &title,
            title.len() as u32 * 2,
            &message,
            message.len() as u32 * 2,
            MB_OK,
            0,
            &mut answer,
            false,
        )
    }
    .map_err(explain)
}

#[tauri::command]
pub fn tm_users() -> Result<Vec<Session>, String> {
    list()
}

#[tauri::command]
pub fn tm_user_action(id: u32, action: String) -> Result<(), String> {
    if !list()?.iter().any(|s| s.id == id) {
        return Err("This user is no longer signed in.".into());
    }
    match action.as_str() {
        "disconnect" => unsafe { WTSDisconnectSession(None, id, false) },
        "sign_out" => unsafe { WTSLogoffSession(None, id, false) },
        _ => return Err("Unknown action".into()),
    }
    .map_err(explain)
}

#[cfg(test)]
mod tests {
    #[test]
    fn real_users_are_listed() {
        let users = super::list().unwrap();
        println!("{users:?}");
        assert!(users.iter().any(|u| u.current));
    }
}
