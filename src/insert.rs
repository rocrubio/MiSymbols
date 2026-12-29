//! Typing text into the target window with `SendInput`.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::hotkey::{INJECTED, MASK_KEY};

fn input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED,
            },
        },
    }
}

pub fn virtual_key(vk: u16, down: bool) -> INPUT {
    let up = if down {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    // The right-hand modifiers and Win keys are "extended" keys.
    let extended = [VK_LWIN, VK_RWIN, VK_RCONTROL, VK_RMENU]
        .iter()
        .any(|k| k.0 == vk);
    let extended = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    input(vk, 0, up | extended)
}

/// One down and up per UTF-16 unit: surrogate pairs and joined sequences arrive
/// intact, whatever the keyboard layout.
pub fn text_inputs(text: &str) -> Vec<INPUT> {
    text.encode_utf16()
        .flat_map(|unit| {
            [
                input(0, unit, KEYEVENTF_UNICODE),
                input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ]
        })
        .collect()
}

pub fn send(inputs: &[INPUT]) {
    if !inputs.is_empty() {
        unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    }
}

fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Waits briefly for Win, Ctrl and Alt to be let go, then releases them: they
/// would turn typed characters into shortcuts. Shift is harmless to typing.
pub fn release_modifiers() {
    const KEYS: [VIRTUAL_KEY; 6] = [
        VK_LWIN,
        VK_RWIN,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LMENU,
        VK_RMENU,
    ];
    let start = Instant::now();
    while KEYS.iter().any(|&k| held(k)) && start.elapsed() < Duration::from_millis(400) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut stuck = Vec::new();
    if held(VK_LWIN) || held(VK_RWIN) {
        // Keeps releasing Win from opening the Start menu.
        stuck.extend([virtual_key(MASK_KEY, true), virtual_key(MASK_KEY, false)]);
    }
    stuck.extend(
        KEYS.iter()
            .filter(|&&k| held(k))
            .map(|k| virtual_key(k.0, false)),
    );
    send(&stuck);
}

/// Brings `window` to the front and waits for it to get there.
pub fn focus(window: HWND) -> bool {
    unsafe {
        let _ = SetForegroundWindow(window);
        let start = Instant::now();
        while GetForegroundWindow() != window {
            if start.elapsed() > Duration::from_millis(250) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    // Let the window hand the keyboard to its control.
    std::thread::sleep(Duration::from_millis(30));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surrogates_and_joiners_are_sent_unit_by_unit() {
        let text = "\u{1f468}\u{200d}\u{1f469}";
        let inputs = text_inputs(text);
        let units: Vec<u16> = inputs
            .iter()
            .step_by(2)
            .map(|i| unsafe { i.Anonymous.ki.wScan })
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), text);
        assert_eq!(inputs.len(), 10);
    }
}
