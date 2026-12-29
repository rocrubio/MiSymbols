//! Win+. and Win+; through a low-level keyboard hook on its own thread.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::insert::{send, virtual_key};

/// Marks the input this app injects, so that the hook ignores it.
pub const INJECTED: usize = 0x4d69_5379;
/// An unassigned key: pressing it while Win is down keeps Start closed.
pub const MASK_KEY: u16 = 0xe8;
const WM_REHOOK: u32 = WM_APP + 1;

#[derive(Clone, Copy, Default, Debug)]
pub struct Modifiers {
    pub win: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// The key that types ';' in a layout, and whether it needs Shift for that.
#[derive(Clone, Copy, Debug)]
pub struct Semicolon {
    pub vk: u16,
    pub shift: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Pass,
    Swallow,
    /// Swallow, and show or hide the panel.
    Toggle,
}

/// Longer than any auto-repeat delay or interval Windows can be set to.
const REPEAT_GAP_MS: u32 = 1100;

/// Which key presses have been swallowed and still await their release, with
/// the time of the latest event of each.
#[derive(Default)]
pub struct HookState {
    held: Vec<(u16, u32)>,
}

impl HookState {
    pub fn key(
        &mut self,
        vk: u16,
        down: bool,
        time: u32,
        modifiers: Modifiers,
        semicolon: Option<Semicolon>,
        paused: bool,
    ) -> Action {
        let held = self.held.iter().position(|&(k, _)| k == vk);
        if !down {
            return match held {
                Some(i) => {
                    self.held.swap_remove(i);
                    Action::Swallow
                }
                None => Action::Pass,
            };
        }
        if let Some(i) = held {
            // Auto-repeat goes on after Win is let go, and must not be typed.
            if time.wrapping_sub(self.held[i].1) <= REPEAT_GAP_MS {
                self.held[i].1 = time;
                return Action::Swallow;
            }
            // The release was lost (e.g. the session was locked): forget it.
            self.held.swap_remove(i);
        }
        if paused || !modifiers.win || modifiers.ctrl || modifiers.alt {
            return Action::Pass;
        }
        let hit = vk == VK_OEM_PERIOD.0
            || semicolon.is_some_and(|s| s.vk == vk && (modifiers.shift || !s.shift));
        if !hit {
            return Action::Pass;
        }
        self.held.push((vk, time));
        Action::Toggle
    }
}

fn pressed(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn semicolon() -> Option<Semicolon> {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let scan = VkKeyScanExW(u16::from(b';'), GetKeyboardLayout(thread));
        let (vk, state) = ((scan as u16) & 0xff, (scan as u16) >> 8);
        // Layouts needing Ctrl or AltGr for ';' have no Win+; chord.
        (scan != -1 && state & !1 == 0).then_some(Semicolon {
            vk,
            shift: state & 1 != 0,
        })
    }
}

static PAUSED: AtomicBool = AtomicBool::new(false);
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static STATE: RefCell<HookState> = RefCell::default();
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != INJECTED {
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let modifiers = Modifiers {
                win: pressed(VK_LWIN) || pressed(VK_RWIN),
                ctrl: pressed(VK_CONTROL),
                alt: pressed(VK_MENU),
                shift: pressed(VK_SHIFT),
            };
            let semicolon = (down && modifiers.win).then(semicolon).flatten();
            let action = STATE.with(|s| {
                s.borrow_mut().key(
                    event.vkCode as u16,
                    down,
                    event.time,
                    modifiers,
                    semicolon,
                    PAUSED.load(Ordering::Relaxed),
                )
            });
            match action {
                Action::Pass => {}
                Action::Swallow => return LRESULT(1),
                Action::Toggle => {
                    send(&[virtual_key(MASK_KEY, true), virtual_key(MASK_KEY, false)]);
                    let target = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
                    let message = MESSAGE.load(Ordering::Relaxed) as u32;
                    let _ = unsafe { PostMessageW(Some(target), message, WPARAM(0), LPARAM(0)) };
                    return LRESULT(1);
                }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn install() -> Option<HHOOK> {
    STATE.with(|s| *s.borrow_mut() = HookState::default());
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(module.into()), 0).ok()
    }
}

/// The running hook; dropping it removes the hook.
pub struct Hook {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Hook {
    /// Posts `message` to `target` each time the hotkey is pressed.
    pub fn start(target: HWND, message: u32) -> Option<Self> {
        TARGET.store(target.0 as isize, Ordering::Relaxed);
        MESSAGE.store(message as isize, Ordering::Relaxed);
        let (ready, wait) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("hotkey".into())
            .stack_size(64 * 1024)
            .spawn(move || unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let mut msg = MSG::default();
                // Create the queue before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let mut hook = install();
                let _ = ready.send(hook.map(|_| GetCurrentThreadId()));
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_REHOOK {
                        if let Some(old) = hook.take() {
                            let _ = UnhookWindowsHookEx(old);
                        }
                        hook = install();
                    }
                }
                if let Some(old) = hook {
                    let _ = UnhookWindowsHookEx(old);
                }
            })
            .ok()?;
        let thread = wait.recv().ok().flatten()?;
        Some(Self {
            thread,
            join: Some(join),
        })
    }

    pub fn set_paused(&self, paused: bool) {
        PAUSED.store(paused, Ordering::Relaxed);
    }

    /// Windows may drop hooks across sleep or a locked session: install afresh.
    pub fn reinstall(&self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_REHOOK, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: u16 = 0xbe;
    const COMMA: u16 = 0xbc;
    const US: Option<Semicolon> = Some(Semicolon {
        vk: 0xba,
        shift: false,
    });
    const SPANISH: Option<Semicolon> = Some(Semicolon {
        vk: COMMA,
        shift: true,
    });

    fn win() -> Modifiers {
        Modifiers {
            win: true,
            ..Default::default()
        }
    }

    #[test]
    fn swallows_the_press_repeats_and_release() {
        let mut s = HookState::default();
        assert_eq!(s.key(PERIOD, true, 0, win(), US, false), Action::Toggle);
        assert_eq!(s.key(PERIOD, true, 0, win(), US, false), Action::Swallow);
        // Win released first: the period's release is still swallowed.
        let none = Modifiers::default();
        assert_eq!(s.key(PERIOD, false, 0, none, US, false), Action::Swallow);
        assert_eq!(s.key(PERIOD, false, 0, none, US, false), Action::Pass);
        assert_eq!(s.key(PERIOD, true, 0, none, US, false), Action::Pass);
    }

    #[test]
    fn semicolon_follows_the_layout() {
        let mut s = HookState::default();
        assert_eq!(s.key(0xba, true, 0, win(), US, false), Action::Toggle);
        // Spanish: ';' is Shift+comma, and Win+comma keeps peeking at the desktop.
        assert_eq!(s.key(COMMA, true, 0, win(), SPANISH, false), Action::Pass);
        let shift = Modifiers {
            shift: true,
            ..win()
        };
        assert_eq!(s.key(COMMA, true, 0, shift, SPANISH, false), Action::Toggle);
    }

    #[test]
    fn other_chords_and_pause_pass() {
        let mut s = HookState::default();
        for m in [
            Modifiers::default(),
            Modifiers {
                ctrl: true,
                ..win()
            },
            Modifiers { alt: true, ..win() },
        ] {
            assert_eq!(s.key(PERIOD, true, 0, m, US, false), Action::Pass);
        }
        assert_eq!(s.key(PERIOD, true, 0, win(), US, true), Action::Pass);
        assert_eq!(
            s.key(u16::from(b'A'), true, 0, win(), US, false),
            Action::Pass
        );
    }

    #[test]
    fn repeats_after_letting_go_of_win_are_not_typed() {
        let mut s = HookState::default();
        let none = Modifiers::default();
        assert_eq!(s.key(PERIOD, true, 1000, win(), US, false), Action::Toggle);
        // The first repeat after the longest delay, then fast ones.
        for time in [2000, 2033, 2066, 3100] {
            assert_eq!(s.key(PERIOD, true, time, none, US, false), Action::Swallow);
        }
        assert_eq!(s.key(PERIOD, false, 3110, none, US, false), Action::Swallow);
        assert_eq!(s.key(PERIOD, true, 3120, none, US, false), Action::Pass);
    }

    #[test]
    fn repeats_are_timed_across_the_clock_wrapping() {
        let mut s = HookState::default();
        s.key(PERIOD, true, u32::MAX - 10, win(), US, false);
        assert_eq!(s.key(PERIOD, true, 20, win(), US, false), Action::Swallow);
    }

    #[test]
    fn a_lost_release_does_not_eat_the_next_period() {
        let mut s = HookState::default();
        s.key(PERIOD, true, 0, win(), US, false);
        let none = Modifiers::default();
        assert_eq!(s.key(PERIOD, true, 5000, none, US, false), Action::Pass);
        assert_eq!(s.key(PERIOD, false, 5050, none, US, false), Action::Pass);
        // Nor the next hotkey.
        s.key(PERIOD, true, 9000, win(), US, false);
        assert_eq!(s.key(PERIOD, true, 20000, win(), US, false), Action::Toggle);
    }
}
