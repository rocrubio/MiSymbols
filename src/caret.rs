//! Where to open: next to the text caret of the focused window, if any app
//! reports one, else next to the mouse pointer.

use std::sync::mpsc;
use std::time::Duration;

use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow,
    DEVMODEW, ENUM_CURRENT_SETTINGS, HMONITOR, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The longest the panel waits for a caret before using the pointer.
const PATIENCE: Duration = Duration::from_millis(60);

/// The caret of `window`'s focused control, in physical screen pixels. The
/// queries go to another process, so they run on a thread that can be left
/// behind if it hangs.
pub fn locate(window: HWND) -> Option<RECT> {
    if window.is_invalid() || unsafe { IsHungAppWindow(window) }.as_bool() {
        return None;
    }
    let handle = window.0 as isize;
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .name("caret".into())
        .spawn(move || {
            let window = HWND(handle as *mut _);
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                let found = win32_caret(window)
                    .or_else(|| msaa_caret(window))
                    .or_else(|| uia_caret());
                let _ = send.send(found);
                CoUninitialize();
            }
        })
        .ok()?;
    receive.recv_timeout(PATIENCE).ok().flatten()
}

fn gui_thread(window: HWND) -> Option<GUITHREADINFO> {
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        GetGUIThreadInfo(thread, &mut info).ok()?;
    }
    Some(info)
}

/// The classic system caret (Win32 edit controls, many editors).
fn win32_caret(window: HWND) -> Option<RECT> {
    let info = gui_thread(window)?;
    let r = info.rcCaret;
    if info.hwndCaret.is_invalid() || r.bottom <= r.top {
        return None;
    }
    // The rectangle is in the caret window's own client coordinates, which are
    // smaller than pixels if Windows stretches that window: from its corner,
    // which ClientToScreen gives in pixels, scale the offsets up to match.
    let caret_window = info.hwndCaret;
    let scale = unsafe {
        let drawn_at = GetDpiForWindow(caret_window);
        let monitor = MonitorFromWindow(caret_window, MONITOR_DEFAULTTONEAREST);
        monitor_dpi(monitor) as f32 / drawn_at.max(1) as f32
    };
    let screen = |mut p: POINT| {
        unsafe { ClientToScreen(caret_window, &mut p) }
            .as_bool()
            .then_some(p)
    };
    let origin = screen(POINT::default())?;
    let convert = |x, y| {
        let p = screen(POINT { x, y })?;
        let stretch = |from: i32, to: i32| from + ((to - from) as f32 * scale).round() as i32;
        Some(POINT {
            x: stretch(origin.x, p.x),
            y: stretch(origin.y, p.y),
        })
    };
    let (a, b) = (convert(r.left, r.top)?, convert(r.right, r.bottom)?);
    Some(RECT {
        left: a.x,
        top: a.y,
        right: b.x,
        bottom: b.y,
    })
}

/// The MSAA caret object.
fn msaa_caret(window: HWND) -> Option<RECT> {
    let focus = gui_thread(window)
        .map(|i| i.hwndFocus)
        .filter(|f| !f.is_invalid())
        .unwrap_or(window);
    unsafe {
        let mut object = std::ptr::null_mut();
        AccessibleObjectFromWindow(
            focus,
            OBJID_CARET.0 as u32,
            &IAccessible::IID as *const GUID,
            &mut object,
        )
        .ok()?;
        if object.is_null() {
            return None;
        }
        let caret = IAccessible::from_raw(object);
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        caret
            .accLocation(
                &mut x,
                &mut y,
                &mut w,
                &mut h,
                &VARIANT::from(CHILDID_SELF as i32),
            )
            .ok()?;
        (h > 0 && (x, y) != (0, 0)).then_some(RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        })
    }
}

/// The UI Automation text pattern (Chromium and other modern apps).
unsafe fn uia_caret() -> Option<RECT> {
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        let element = automation.GetFocusedElement().ok()?;
        let range =
            match element.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
                Ok(pattern) => {
                    let mut active = Default::default();
                    pattern.GetCaretRange(&mut active).ok()?
                }
                Err(_) => element
                    .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                    .ok()?
                    .GetSelection()
                    .ok()?
                    .GetElement(0)
                    .ok()?,
            };
        first_rectangle(&range).or_else(|| {
            // A caret is an empty range with no rectangle: widen it.
            let wider = range.Clone().ok()?;
            wider.ExpandToEnclosingUnit(TextUnit_Character).ok()?;
            first_rectangle(&wider).map(|r| RECT {
                right: r.left + 1,
                ..r
            })
        })
    }
}

unsafe fn first_rectangle(range: &IUIAutomationTextRange) -> Option<RECT> {
    use windows::Win32::System::Ole::*;
    unsafe {
        let array = range.GetBoundingRectangles().ok()?;
        if array.is_null() {
            return None;
        }
        let mut found = None;
        let count = SafeArrayGetUBound(array, 1).unwrap_or(-1) + 1;
        let mut data = std::ptr::null_mut();
        if count >= 4 && SafeArrayAccessData(array, &mut data).is_ok() {
            // Left, top, width, height as doubles.
            let r = std::slice::from_raw_parts(data.cast::<f64>(), 4);
            if r[3] > 0.0 {
                found = Some(RECT {
                    left: r[0] as i32,
                    top: r[1] as i32,
                    right: (r[0] + r[2]) as i32,
                    bottom: (r[1] + r[3]) as i32,
                });
            }
            let _ = SafeArrayUnaccessData(array);
        }
        let _ = SafeArrayDestroy(array);
        found
    }
}

pub struct Monitor {
    pub work: RECT,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Seconds between two refreshes.
    pub refresh: f32,
}

/// The refresh interval of the display a monitor shows; 60 Hz if unknown.
fn refresh_of(info: &MONITORINFOEXW) -> f32 {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let read = unsafe {
        EnumDisplaySettingsW(
            PCWSTR(info.szDevice.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
    };
    // 0 and 1 stand for "the hardware's default".
    match mode.dmDisplayFrequency {
        hertz if read.as_bool() && hertz > 1 => 1.0 / hertz as f32,
        _ => 1.0 / 60.0,
    }
}

fn monitor_dpi(monitor: HMONITOR) -> u32 {
    let (mut dpi, mut unused) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused) };
    dpi
}

pub fn monitor_at(point: POINT) -> Monitor {
    unsafe {
        let monitor: HMONITOR = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast());
        Monitor {
            work: info.monitorInfo.rcWork,
            scale: monitor_dpi(monitor) as f32 / 96.0,
            refresh: refresh_of(&info),
        }
    }
}

/// Top left of a window of `size`: below the anchor, or above it when there is
/// no room, and always wholly inside the work area.
pub fn place(anchor: RECT, size: (i32, i32), work: RECT, gap: i32) -> (i32, i32) {
    let (width, height) = size;
    let mut y = anchor.bottom + gap;
    if y + height > work.bottom && anchor.top - gap - height >= work.top {
        y = anchor.top - gap - height;
    }
    let x = anchor.left.min(work.right - width).max(work.left);
    (x, y.min(work.bottom - height).max(work.top))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_reports_a_plausible_refresh() {
        let refresh = monitor_at(POINT::default()).refresh;
        assert!(refresh > 1.0 / 1000.0 && refresh < 1.0 / 20.0, "{refresh}");
    }
    use windows::core::w;
    use windows::Win32::UI::HiDpi::{
        SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, DPI_AWARENESS_CONTEXT_UNAWARE,
    };

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    const SIZE: (i32, i32) = (360, 420);

    /// A window of our own with a system caret, made while the thread has the
    /// given DPI awareness, and the caret found for it by an aware thread.
    fn caret_of(awareness: DPI_AWARENESS_CONTEXT) -> (RECT, RECT) {
        unsafe {
            let outer = SetThreadDpiAwarenessContext(awareness);
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("MiSymbols caret test"),
                WS_POPUP,
                300,
                200,
                200,
                100,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            // Never shown: a caret's place is reported for a hidden window too,
            // and tests put nothing on the screen.
            CreateCaret(window, None, 2, 20).unwrap();
            SetCaretPos(40, 30).unwrap();
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // Where the window's corner really is, and its scale.
            let mut origin = POINT::default();
            ClientToScreen(window, &mut origin).ok().unwrap();
            let mut frame = RECT::default();
            GetWindowRect(window, &mut frame).unwrap();
            let logical = if awareness == DPI_AWARENESS_CONTEXT_UNAWARE {
                200
            } else {
                frame.right - frame.left
            };
            let scale = (frame.right - frame.left) as f32 / logical as f32;
            let at = |v: i32| (v as f32 * scale).round() as i32;
            let expected = rect(
                origin.x + at(40),
                origin.y + at(30),
                origin.x + at(42),
                origin.y + at(50),
            );
            let found = win32_caret(window);
            let _ = DestroyCaret();
            let _ = DestroyWindow(window);
            SetThreadDpiAwarenessContext(outer);
            (found.expect("no caret"), expected)
        }
    }

    /// On a scaled monitor this shows any scaling applied twice or not at all.
    #[test]
    fn the_caret_is_found_in_physical_pixels() {
        for awareness in [
            DPI_AWARENESS_CONTEXT_UNAWARE,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        ] {
            let (found, expected) = caret_of(awareness);
            println!("{awareness:?}: found {found:?}, expected {expected:?}");
            for (a, b) in [
                (found.left, expected.left),
                (found.top, expected.top),
                (found.right, expected.right),
                (found.bottom, expected.bottom),
            ] {
                assert!((a - b).abs() <= 2, "{found:?} instead of {expected:?}");
            }
        }
    }

    #[test]
    fn below_the_caret_or_above_it_at_the_bottom() {
        let work = rect(0, 0, 1920, 1040);
        assert_eq!(place(rect(100, 100, 101, 120), SIZE, work, 6), (100, 126));
        assert_eq!(place(rect(100, 900, 101, 920), SIZE, work, 6), (100, 474));
        assert_eq!(place(rect(1900, 10, 1901, 30), SIZE, work, 6), (1560, 36));
    }

    #[test]
    fn stays_on_a_monitor_at_negative_coordinates() {
        let work = rect(-1920, 487, 0, 1500);
        let (x, y) = place(rect(-1950, 480, -1949, 500), SIZE, work, 6);
        assert_eq!((x, y), (-1920, 506));
        let (x, y) = place(rect(-5, 1495, -4, 1499), SIZE, work, 6);
        assert_eq!((x, y), (-360, 1069));
    }

    #[test]
    fn a_work_area_shorter_than_the_panel_keeps_the_top_visible() {
        let work = rect(0, 0, 800, 300);
        assert_eq!(place(rect(10, 150, 11, 170), SIZE, work, 6), (10, 0));
    }
}
