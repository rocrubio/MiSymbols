//! The notification area icon and its menu.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const OPEN: usize = 1;
pub const PAUSE: usize = 2;
pub const STARTUP: usize = 3;
pub const QUIT: usize = 4;

fn data(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        ..Default::default()
    }
}

/// Adds the icon; `message` is sent to `window` for clicks on it.
pub fn add(window: HWND, message: u32, paused: bool) {
    let mut icon = data(window);
    icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    icon.uCallbackMessage = message;
    icon.hIcon = unsafe {
        GetModuleHandleW(None)
            .and_then(|m| {
                // The icon group in the resources has ordinal 1.
                LoadImageW(
                    Some(m.into()),
                    PCWSTR(std::ptr::without_provenance(1)),
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXSMICON),
                    GetSystemMetrics(SM_CYSMICON),
                    LR_DEFAULTCOLOR | LR_SHARED,
                )
            })
            .map(|h| HICON(h.0))
            .or_else(|_| LoadIconW(None, IDI_APPLICATION))
            .unwrap_or_default()
    };
    let tip = if paused {
        w!("MiSymbols (paused)")
    } else {
        w!("MiSymbols (Win+.)")
    };
    let tip = unsafe { tip.as_wide() };
    icon.szTip[..tip.len()].copy_from_slice(tip);
    unsafe {
        if !Shell_NotifyIconW(NIM_ADD, &icon).as_bool() {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &icon);
        }
        icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &icon);
    }
}

pub fn remove(window: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window)) };
}

/// Shows the menu at the pointer and returns the chosen command (0 for none).
/// `startup` is `None` when the app is not installed or cannot change it.
pub fn menu(window: HWND, paused: bool, startup: Option<bool>) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        let check = |on| if on { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, OPEN, w!("Open"));
        let _ = AppendMenuW(menu, MF_STRING | check(paused), PAUSE, w!("Pause"));
        let flags = match startup {
            Some(on) => MF_STRING | check(on),
            None => MF_STRING | MF_GRAYED,
        };
        let _ = AppendMenuW(menu, flags, STARTUP, w!("Start with Windows"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Quit"));
        let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without this the menu would not close when clicking elsewhere.
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            at.x,
            at.y,
            None,
            window,
            None,
        );
        let _ = PostMessageW(
            Some(window),
            WM_NULL,
            Default::default(),
            Default::default(),
        );
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    }
}
