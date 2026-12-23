//! Window effects and customization
//!
//! Provides platform-specific window effects like transparency and vibrancy.

use tauri::WebviewWindow;

#[cfg(target_os = "windows")]
use window_vibrancy::apply_acrylic;
#[cfg(target_os = "macos")]
use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};

/// Applies Windows-specific window effects
#[cfg(target_os = "windows")]
pub fn setup_window_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_acrylic(window, Some((0, 0, 25, 125)))?;
    Ok(())
}

/// Applies macOS-specific window effects
#[cfg(target_os = "macos")]
pub fn setup_window_effects(window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    apply_vibrancy(
        window,
        NSVisualEffectMaterial::HudWindow,
        Some(NSVisualEffectState::Active),
        None,
    )?;
    Ok(())
}

/// No-op for platforms without specific window effects
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn setup_window_effects(_window: &WebviewWindow) -> Result<(), Box<dyn std::error::Error>> {
    Ok(())
}

/// Switches a window between clear, tinted glass and the normal Windows acrylic.
/// Windows 11's own acrylic turns everything behind it into nearly the same grey, so liquid glass
/// uses the older blur, which lets the colors through. The tint must match `liquidGlassPlane` in theme-tokens.js.
#[tauri::command]
pub fn set_liquid_glass(window: WebviewWindow, on: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if window.label() != "overview" {
        glass::set(&window, on).map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, on);
    Ok(())
}

#[cfg(target_os = "windows")]
mod glass {
    use std::ffi::c_void;
    use tauri::WebviewWindow;
    use windows::core::{s, w, BOOL};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    };
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct AttributeData {
        attribute: u32,
        data: *mut c_void,
        size: usize,
    }
    type SetAttribute = unsafe extern "system" fn(HWND, *mut AttributeData) -> BOOL;

    const WCA_ACCENT_POLICY: u32 = 19;
    const DISABLED: u32 = 0;
    const ACRYLIC_BLUR_BEHIND: u32 = 4;
    /// Alpha 0x66 (40 %), then blue, green, red of #14161c.
    const TINT: u32 = 0x661C_1614;

    pub fn set(window: &WebviewWindow, on: bool) -> Result<(), Box<dyn std::error::Error>> {
        let hwnd = HWND(window.hwnd()?.0);
        let backdrop = if on {
            DWMSBT_NONE
        } else {
            DWMSBT_TRANSIENTWINDOW
        };
        let mut policy = AccentPolicy {
            state: if on { ACRYLIC_BLUR_BEHIND } else { DISABLED },
            flags: 0,
            color: TINT,
            animation: 0,
        };
        let mut data = AttributeData {
            attribute: WCA_ACCENT_POLICY,
            data: (&mut policy as *mut AccentPolicy).cast(),
            size: std::mem::size_of::<AccentPolicy>(),
        };
        // SAFETY: the window is alive, and both structures live until the calls return.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop as *const _ as *const c_void).cast(),
                std::mem::size_of_val(&backdrop) as u32,
            )?;
            let user32 = GetModuleHandleW(w!("user32.dll"))?;
            let set = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))
                .ok_or("this Windows has no window blur")?;
            let set: SetAttribute = std::mem::transmute(set);
            if !set(hwnd, &mut data).as_bool() {
                return Err("Windows refused the window blur".into());
            }
        }
        Ok(())
    }
}
