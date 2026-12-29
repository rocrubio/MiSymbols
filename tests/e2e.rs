//! End to end: the real exe, the real hotkey and real typing, into a window
//! this test creates. Takes the keyboard for some seconds:
//!
//! `cargo test --release --test e2e -- --ignored --test-threads=1`
//!
//! Text is only ever sent while this test's own window, or the panel of the
//! instance it started, is in front. Set `MISYMBOLS_E2E_SHOTS` to a folder to
//! save screenshots of the panel over the test window.
//!
//! An installed copy may be running. The instance started here hooks the
//! keyboard after it, so it gets Win+. first; every open also checks that the
//! installed one stayed closed.

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use misymbols::model::{segment, Model, Rect, View, CANVAS, HEIGHT, PENCIL, WIDTH};
use misymbols::stage::{sizes, to_window, unit};
use misymbols::win::{from_wide, pcwstr, wide};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The started app, stopped by its process handle even if the test fails.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_SETFOCUS => {
                if let Ok(edit) = GetDlgItem(Some(window), 1) {
                    let _ = SetFocus(Some(edit));
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                pattern(window, dc);
                let _ = EndPaint(window, &paint);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

/// A busy, colourful picture for the panel to blur.
unsafe fn pattern(window: HWND, dc: HDC) {
    let mut area = RECT::default();
    unsafe {
        let _ = GetClientRect(window, &mut area);
    }
    // BGR.
    const COLOURS: [u32; 7] = [
        0x5b5eff, 0x3dc4ff, 0xa8c200, 0xff5b8e, 0xff8c2f, 0xffffff, 0x101010,
    ];
    let side = 70;
    for row in 0..area.bottom / side + 1 {
        for column in 0..area.right / side + 1 {
            let tile = RECT {
                left: column * side,
                top: row * side,
                right: (column + 1) * side,
                bottom: (row + 1) * side,
            };
            unsafe {
                let colour = COLOURS[((row * 3 + column) % 7) as usize];
                let brush = CreateSolidBrush(COLORREF(colour));
                FillRect(dc, &tile, brush);
                let _ = DeleteObject(brush.into());
                let _ = SetBkMode(dc, TRANSPARENT);
                let text: Vec<u16> = "Behind".encode_utf16().collect();
                let _ = TextOutW(dc, tile.left + 8, tile.top + 26, &text);
            }
        }
    }
}

/// Our own window with a multiline edit control, on its own thread.
struct Window {
    top: isize,
    edit: isize,
}

impl Window {
    fn new() -> Self {
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let module: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                lpszClassName: w!("MiSymbolsE2E"),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                ..Default::default()
            };
            RegisterClassW(&class);
            let top = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("MiSymbolsE2E"),
                w!("MiSymbols end-to-end test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                80,
                1000,
                850,
                None,
                None,
                Some(module),
                None,
            )
            .unwrap();
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32),
                60,
                10,
                890,
                780,
                Some(top),
                Some(HMENU(std::ptr::without_provenance_mut(1))),
                Some(module),
                None,
            )
            .unwrap();
            let _ = SetFocus(Some(edit));
            send.send((top.0 as isize, edit.0 as isize)).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        });
        let (top, edit) = receive.recv().unwrap();
        Self { top, edit }
    }

    fn top(&self) -> HWND {
        HWND(self.top as *mut _)
    }

    fn text(&self) -> String {
        let mut buffer = [0u16; 512];
        let length = unsafe {
            SendMessageW(
                HWND(self.edit as *mut _),
                WM_GETTEXT,
                Some(WPARAM(buffer.len())),
                Some(LPARAM(buffer.as_mut_ptr() as isize)),
            )
        };
        String::from_utf16_lossy(&buffer[..length.0 as usize])
    }

    fn clear(&self) {
        unsafe {
            SendMessageW(
                HWND(self.edit as *mut _),
                WM_SETTEXT,
                None,
                Some(LPARAM(w!("").as_ptr() as isize)),
            );
        }
    }

    /// Clicks an empty part of our window, as a user clicking elsewhere would.
    fn click(&self) {
        unsafe {
            let mut r = RECT::default();
            GetWindowRect(self.top(), &mut r).unwrap();
            let mut before = POINT::default();
            GetCursorPos(&mut before).unwrap();
            let at = POINT {
                x: r.right - 40,
                y: r.bottom - 40,
            };
            SetCursorPos(at.x, at.y).unwrap();
            let under = WindowFromPoint(at);
            assert_eq!(
                GetAncestor(under, GA_ROOT),
                self.top(),
                "refusing to click: another window is there"
            );
            for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
                let input = INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                };
                assert_eq!(SendInput(&[input], std::mem::size_of::<INPUT>() as i32), 1);
            }
            pause(50);
            let _ = SetCursorPos(before.x, before.y);
        }
    }

    fn take_foreground(&self) {
        // Having sent the last input allows a process to take the foreground.
        key(VIRTUAL_KEY(0xe8), true);
        key(VIRTUAL_KEY(0xe8), false);
        let _ = unsafe { SetForegroundWindow(self.top()) };
        wait_for(
            "the test window in front",
            Duration::from_secs(2),
            || unsafe { GetForegroundWindow() == self.top() },
        );
        pause(100);
    }
}

fn send(input: KEYBDINPUT) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: input },
    };
    let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(sent, 1, "SendInput failed");
}

fn key(vk: VIRTUAL_KEY, down: bool) {
    send(KEYBDINPUT {
        wVk: vk,
        dwFlags: if down {
            KEYBD_EVENT_FLAGS(0)
        } else {
            KEYEVENTF_KEYUP
        },
        ..Default::default()
    });
}

fn tap(vk: VIRTUAL_KEY) {
    key(vk, true);
    key(vk, false);
}

fn cloaked(window: HWND) -> u32 {
    let mut cloaked = 0u32;
    let out = (&mut cloaked as *mut u32).cast();
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, out, 4) };
    cloaked
}

fn visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool() && cloaked(window) == 0
}

fn process_name(window: HWND) -> String {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
            return String::new();
        };
        let mut name = [0u16; 520];
        let mut size = name.len() as u32;
        let _ = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(name.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        let path = from_wide(&name);
        path.rsplit('\\').next().unwrap_or("").to_lowercase()
    }
}

/// How many windows of the Windows emoji panel's host are uncloaked. All stay
/// cloaked until its panel comes up. `FindWindowEx`, unlike `EnumWindows`,
/// also lists the windows of system apps.
fn windows_panel_windows() -> usize {
    let mut total = 0;
    let mut previous = None;
    while let Ok(window) = unsafe { FindWindowExW(None, previous, None, None) } {
        if cloaked(window) == 0 && process_name(window) == "textinputhost.exe" {
            total += 1;
        }
        previous = Some(window);
    }
    total
}

/// Whether a panel of an installed, or otherwise normally started, instance is
/// showing.
fn installed_panel() -> bool {
    unsafe { FindWindowW(w!("MiSymbols.Panel"), None) }.is_ok_and(visible)
}

struct Session {
    window: Window,
    suffix: String,
    baseline_windows_panel: usize,
    opens: Vec<Duration>,
}

impl Session {
    fn panel(&self) -> Option<HWND> {
        let class = wide(&format!("MiSymbols.Panel{}", self.suffix));
        unsafe { FindWindowW(pcwstr(&class), None) }
            .ok()
            .filter(|&w| visible(w))
    }

    fn panel_in_front(&self) -> bool {
        self.panel()
            .is_some_and(|p| unsafe { GetForegroundWindow() } == p)
    }

    /// Presses Win plus `keys` with our window in front, and waits for the panel.
    fn open_with(&mut self, keys: &[VIRTUAL_KEY]) -> HWND {
        assert_eq!(unsafe { GetForegroundWindow() }, self.window.top());
        let start = Instant::now();
        key(VK_LWIN, true);
        for &k in keys {
            key(k, true);
        }
        for &k in keys.iter().rev() {
            key(k, false);
        }
        key(VK_LWIN, false);
        wait_for("the panel", Duration::from_secs(3), || {
            self.panel_in_front()
        });
        let panel = self.panel().unwrap();
        // Returns once the panel's thread is idle again, i.e. it has painted.
        unsafe {
            SendMessageTimeoutW(panel, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 3000, None);
        }
        self.opens.push(start.elapsed());
        pause(350);
        assert!(self.panel_in_front(), "the panel lost the foreground");
        assert!(!installed_panel(), "the installed app's panel opened too");
        assert_eq!(
            windows_panel_windows(),
            self.baseline_windows_panel,
            "the Windows panel opened"
        );
        panel
    }

    fn open(&mut self) -> HWND {
        self.open_with(&[VK_OEM_PERIOD])
    }

    fn type_text(&self, text: &str) {
        for unit in text.encode_utf16() {
            assert!(
                self.panel_in_front(),
                "refusing to type: panel not in front"
            );
            for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
                send(KEYBDINPUT {
                    wScan: unit,
                    dwFlags: flags,
                    ..Default::default()
                });
            }
        }
        pause(120);
    }

    fn press(&self, vk: VIRTUAL_KEY) {
        assert!(
            self.panel_in_front(),
            "refusing to press: panel not in front"
        );
        tap(vk);
        pause(60);
    }

    fn expect(&self, expected: &str) {
        let start = Instant::now();
        while self.window.text() != expected && start.elapsed() < Duration::from_secs(5) {
            pause(10);
        }
        assert_eq!(self.window.text(), expected);
    }

    fn closed(&self) {
        wait_for("the panel to close", Duration::from_secs(3), || {
            self.panel().is_none()
        });
        let start = Instant::now();
        while unsafe { GetForegroundWindow() } != self.window.top() {
            let front = unsafe { GetForegroundWindow() };
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "focus did not come back; a window of {:?} is in front",
                process_name(front)
            );
            pause(1);
        }
        pause(100);
    }

    /// Opens, searches, presses Enter and checks what arrived.
    fn insert(&mut self, query: &str, expected: &str) {
        self.window.clear();
        self.open();
        self.type_text(query);
        self.shot(&format!("search-{}", query.replace(' ', "-")));
        self.press(VK_RETURN);
        self.closed();
        self.expect(expected);
        println!("ok: {query:?} -> {expected:?}");
    }

    fn shot(&self, name: &str) {
        let (Ok(folder), Some(panel)) = (std::env::var("MISYMBOLS_E2E_SHOTS"), self.panel()) else {
            return;
        };
        pause(350);
        screenshot(
            panel,
            self.window.top(),
            &PathBuf::from(folder).join(format!("{name}.png")),
        );
    }
}

/// Saves what the screen shows where the panel is, only when that is wholly
/// over our own window: nothing else of the user's screen is ever saved.
fn screenshot(window: HWND, over: HWND, path: &std::path::Path) {
    unsafe {
        let (mut r, mut area) = (RECT::default(), RECT::default());
        GetWindowRect(window, &mut r).unwrap();
        GetWindowRect(over, &mut area).unwrap();
        // The frame's invisible resize border is not part of our picture.
        if r.left < area.left + 8
            || r.top < area.top
            || r.right > area.right - 8
            || r.bottom > area.bottom - 8
        {
            println!("no picture of {path:?}: panel {r:?} is not over the test window {area:?}");
            return;
        }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        BitBlt(
            memory,
            0,
            0,
            w,
            h,
            Some(screen),
            r.left,
            r.top,
            SRCCOPY | CAPTUREBLT,
        )
        .unwrap();
        SelectObject(memory, old);
        let wic = misymbols::gfx::Wic::new().unwrap();
        let source = wic
            .0
            .CreateBitmapFromHBITMAP(bitmap, HPALETTE::default(), WICBitmapIgnoreAlpha)
            .unwrap();
        wic.save_png(&source, &path.to_string_lossy()).unwrap();
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
}

fn memory(process: HANDLE) -> (f64, f64) {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    unsafe {
        GetProcessMemoryInfo(
            process,
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX2).cast(),
            size,
        )
        .unwrap();
    }
    let mb = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
    (
        mb(counters.PrivateWorkingSetSize),
        mb(counters.PrivateUsage),
    )
}

fn cpu_time(process: HANDLE) -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    unsafe { GetProcessTimes(process, created, exited, kernel, user).unwrap() };
    let ticks = |t: &FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(&times[2]) + ticks(&times[3])) * 100)
}

/// A mouse message to the panel, in the panel's logical coordinates.
fn mouse(panel: HWND, message: u32, x: f32, y: f32) {
    let scale = unit(unsafe { GetDpiForWindow(panel) } as f32 / 96.0);
    let (x, y) = (to_window(x, scale) as i32, to_window(y, scale) as i32);
    let position = LPARAM(((y << 16) | (x & 0xffff)) as isize);
    unsafe { PostMessageW(Some(panel), message, WPARAM(0), position).unwrap() };
    pause(8);
}

fn click(panel: HWND, at: Rect) {
    let (x, y) = at.centre();
    mouse(panel, WM_LBUTTONDOWN, x, y);
    mouse(panel, WM_LBUTTONUP, x, y);
    pause(400);
}

/// The wheel, as a message to the panel: `delta` is in 120ths of a notch.
fn wheel(panel: HWND, delta: i16) {
    let wparam = WPARAM(usize::from(delta as u16) << 16);
    unsafe { PostMessageW(Some(panel), WM_MOUSEWHEEL, wparam, LPARAM(0)).unwrap() };
}

/// Scrolls with a wheel and a touchpad, then switches views, opens the drawing
/// card and the tone picker. Each of the two is timed as one panel.
fn animations(session: &mut Session) {
    let panel = session.open();
    for delta in [-120i16, 120] {
        for _ in 0..12 {
            wheel(panel, delta);
            pause(45);
        }
        pause(500);
    }
    for _ in 0..60 {
        wheel(panel, -17);
        pause(8);
    }
    pause(800);
    session.press(VK_ESCAPE);
    session.closed();

    let panel = session.open();
    for _ in 0..3 {
        click(panel, segment(1));
        click(panel, segment(0));
    }
    for _ in 0..3 {
        click(panel, PENCIL);
        click(panel, PENCIL);
    }
    for letter in ["a", "r", "r", "o", "w"] {
        session.type_text(letter);
        pause(150);
    }
    session.press(VK_ESCAPE);
    pause(400);
    session.press(VK_ESCAPE);
    session.closed();
}

/// The display's refresh interval in milliseconds.
fn refresh_interval() -> f64 {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let read = unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut mode) };
    let hertz = if read.as_bool() {
        mode.dmDisplayFrequency
    } else {
        60
    };
    1000.0 / f64::from(hertz.max(1))
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    values.sort_by(f64::total_cmp);
    let index = ((values.len() as f64 - 1.0) * p).round() as usize;
    values.get(index).copied().unwrap_or(0.0)
}

/// Prints what the app recorded: for each panel its opening time, and the frame
/// times of the two before the last: the scrolling and the transitions.
fn frame_report(file: &std::path::Path) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut panels: Vec<(f64, Vec<(f64, f64)>)> = Vec::new();
    for line in text.lines() {
        let mut fields = line.split(' ');
        let kind = fields.next();
        let mut number = || fields.next().and_then(|f| f.parse::<f64>().ok());
        match kind {
            Some("open") => panels.push((number().unwrap_or(0.0), Vec::new())),
            Some("frame") => {
                if let (Some((_, frames)), Some(work), Some(interval)) =
                    (panels.last_mut(), number(), number())
                {
                    frames.push((work, interval));
                }
            }
            _ => {}
        }
    }
    assert!(panels.len() >= 3, "no frame times were recorded");
    let mut opens: Vec<f64> = panels.iter().map(|p| p.0).collect();
    println!(
        "hotkey message to first frame, ms: median {:.1}, max {:.1}, over {} opens",
        percentile(&mut opens, 0.5),
        percentile(&mut opens, 1.0),
        opens.len()
    );
    let refresh = refresh_interval();
    let count = panels.len();
    for (name, (_, frames)) in ["scrolling", "transitions"]
        .iter()
        .zip(&panels[count - 3..count - 1])
    {
        let mut work: Vec<f64> = frames.iter().map(|f| f.0).collect();
        let mut intervals: Vec<f64> = frames.iter().map(|f| f.1).filter(|&i| i > 0.0).collect();
        let late = intervals.iter().filter(|&&i| i > refresh * 1.5).count();
        println!(
            "{name}: {} frames at a {refresh:.2} ms refresh; work p50 {:.2} p99 {:.2} max {:.2} ms; \
             interval p50 {:.2} p99 {:.2} max {:.2} ms; {late} of {} over 1.5 refreshes",
            work.len(),
            percentile(&mut work, 0.5),
            percentile(&mut work, 0.99),
            percentile(&mut work, 1.0),
            percentile(&mut intervals, 0.5),
            percentile(&mut intervals, 0.99),
            percentile(&mut intervals, 1.0),
            intervals.len(),
        );
    }
}

/// Opens on each monitor (they may differ in DPI and have negative
/// coordinates) and checks that the panel lies wholly inside the work area.
fn every_monitor(session: &mut Session) {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> windows::core::BOOL {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let _ = GetMonitorInfoW(monitor, &mut info);
            let list = &mut *(list.0 as *mut Vec<(RECT, u32)>);
            let (mut dpi, mut other) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
            list.push((info.rcWork, dpi));
        }
        true.into()
    }
    let mut monitors: Vec<(RECT, u32)> = Vec::new();
    let list = LPARAM(&mut monitors as *mut _ as isize);
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), list) };
    for (i, (work, dpi)) in monitors.iter().enumerate() {
        // The test window goes to the bottom right, so that the panel has to
        // be pushed back inside.
        let (w, h) = ((work.right - work.left) / 2, (work.bottom - work.top) / 2);
        unsafe {
            SetWindowPos(
                session.window.top(),
                None,
                work.right - w,
                work.bottom - h,
                w,
                h,
                SWP_NOZORDER,
            )
            .unwrap();
        }
        session.window.take_foreground();
        let panel = session.open();
        let mut r = RECT::default();
        unsafe { GetWindowRect(panel, &mut r).unwrap() };
        println!("monitor {i}: work {work:?} dpi {dpi}, panel {r:?}");
        assert!(
            r.left >= work.left
                && r.top >= work.top
                && r.right <= work.right
                && r.bottom <= work.bottom,
            "panel outside the work area"
        );
        // The window is the panel and the room for its shadow all round.
        let (panel_size, window_size) = sizes(*dpi as f32 / 96.0);
        assert_eq!(r.right - r.left, window_size.0 as i32);
        assert_eq!(
            panel_size.0,
            (WIDTH * unit(*dpi as f32 / 96.0)).round() as u32
        );
        assert_eq!(
            panel_size.1,
            (HEIGHT * unit(*dpi as f32 / 96.0)).round() as u32
        );
        session.press(VK_ESCAPE);
        session.closed();
    }
}

/// Started paused, Win+. must reach Windows, which shows its own panel. This
/// also proves that the check for the Windows panel can see it.
fn paused_passes_the_hotkey_on(session: &Session, settings: &std::path::Path) {
    if misymbols::app::running("").is_some() {
        println!(
            "SKIPPED, NOT TESTED: 'paused passes Win+. on to Windows'. Another MiSymbols is \
             running and would answer the hotkey itself."
        );
        return;
    }
    std::fs::write(settings.join("settings.txt"), "paused\t1\n").unwrap();
    let name = session.suffix.trim_start_matches('.');
    let _app = App(Command::new(env!("CARGO_BIN_EXE_misymbols"))
        .args(["--background", "--instance", name, "--settings-dir"])
        .arg(settings)
        .spawn()
        .unwrap());
    wait_for("the app", Duration::from_secs(10), || {
        misymbols::app::running(&session.suffix).is_some()
    });
    pause(500);
    session.window.click();
    session.window.clear();
    assert_eq!(unsafe { GetForegroundWindow() }, session.window.top());
    key(VK_LWIN, true);
    tap(VK_OEM_PERIOD);
    key(VK_LWIN, false);
    wait_for("the Windows panel", Duration::from_secs(5), || {
        windows_panel_windows() > session.baseline_windows_panel
    });
    assert!(session.panel().is_none(), "our panel opened while paused");
    pause(500);
    assert_eq!(unsafe { GetForegroundWindow() }, session.window.top());
    tap(VK_ESCAPE);
    wait_for("the Windows panel to close", Duration::from_secs(5), || {
        windows_panel_windows() == session.baseline_windows_panel
    });
    println!("ok: while paused, Win+. opens the Windows panel");
}

/// Captures the real panel, with its blur, over a colourful window of ours, in
/// both themes. Only runs when asked for screenshots.
#[test]
#[ignore = "takes the keyboard focus for a few seconds"]
fn glass_over_a_colourful_window() {
    let Ok(folder) = std::env::var("MISYMBOLS_E2E_SHOTS") else {
        return;
    };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let window = Window::new();
    // Only the pattern is to be behind the panel.
    unsafe {
        let _ = ShowWindow(HWND(window.edit as *mut _), SW_HIDE);
        let _ = InvalidateRect(Some(window.top()), None, true);
    }
    for theme in ["light", "dark"] {
        let name = format!("glass{theme}{}", std::process::id());
        let settings = std::env::temp_dir().join(format!("misymbols-{name}"));
        std::fs::create_dir_all(&settings).unwrap();
        let _app = App(Command::new(env!("CARGO_BIN_EXE_misymbols"))
            .args(["--background", "--instance", &name, "--settings-dir"])
            .arg(&settings)
            .env("MISYMBOLS_THEME", theme)
            .spawn()
            .unwrap());
        let suffix = format!(".{name}");
        wait_for("the app", Duration::from_secs(10), || {
            misymbols::app::running(&suffix).is_some()
        });
        let session = Session {
            window: Window {
                top: window.top,
                edit: window.edit,
            },
            suffix,
            baseline_windows_panel: 0,
            opens: Vec::new(),
        };
        for (view, tabs) in [("symbols", 0), ("emoji", 1), ("draw", 0)] {
            session.window.take_foreground();
            let mut before = POINT::default();
            let mut area = RECT::default();
            unsafe {
                GetCursorPos(&mut before).unwrap();
                GetWindowRect(session.window.top(), &mut area).unwrap();
                // No caret is showing, so the panel opens at the pointer.
                SetCursorPos(area.left + 60, area.top + 60).unwrap();
            }
            key(VK_LWIN, true);
            tap(VK_OEM_PERIOD);
            key(VK_LWIN, false);
            wait_for("the panel", Duration::from_secs(3), || {
                session.panel_in_front()
            });
            pause(400);
            for _ in 0..tabs {
                session.press(VK_TAB);
            }
            if view == "draw" {
                click(session.panel().unwrap(), PENCIL);
            }
            pause(700);
            let panel = session.panel().unwrap();
            let mut r = RECT::default();
            unsafe {
                GetWindowRect(panel, &mut r).unwrap();
                let _ = SetCursorPos(before.x, before.y);
            }
            assert!(
                r.left >= area.left
                    && r.top >= area.top
                    && r.right <= area.right
                    && r.bottom <= area.bottom,
                "something else would be captured: panel {r:?}, window {area:?}"
            );
            let file = format!("glass-{theme}-{view}.png");
            screenshot(
                panel,
                session.window.top(),
                &PathBuf::from(&folder).join(file),
            );
            // The first Esc only puts the drawing card away.
            if view == "draw" {
                session.press(VK_ESCAPE);
            }
            session.press(VK_ESCAPE);
            session.closed();
        }
        misymbols::config::delete(&settings);
    }
    unsafe {
        let _ = DestroyWindow(window.top());
    }
}

#[test]
#[ignore = "takes the keyboard focus for a few seconds"]
fn hotkey_search_and_insert() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let name = format!("e2e{}", std::process::id());
    let settings = std::env::temp_dir().join(format!("misymbols-{name}"));
    std::fs::create_dir_all(&settings).unwrap();
    // Thumbs up remembered with the medium skin tone.
    std::fs::write(settings.join("settings.txt"), "tone\t1f44d\t3\n").unwrap();

    let window = Window::new();
    let frames = settings.join("frames.txt");
    let _ = std::fs::remove_file(&frames);
    if misymbols::app::running("").is_some() {
        println!("note: another MiSymbols is running; it is left alone");
    }
    let app = App(Command::new(env!("CARGO_BIN_EXE_misymbols"))
        .args(["--background", "--instance", &name, "--settings-dir"])
        .arg(&settings)
        .env("MISYMBOLS_FRAMES", &frames)
        .spawn()
        .unwrap());
    let process = {
        use std::os::windows::io::AsRawHandle;
        HANDLE(app.0.as_raw_handle())
    };
    let suffix = format!(".{name}");
    wait_for("the app", Duration::from_secs(10), || {
        misymbols::app::running(&suffix).is_some()
    });
    pause(1000);
    let (ws, private) = memory(process);
    println!("idle after start: private working set {ws:.2} MB, private bytes {private:.2} MB");

    window.take_foreground();
    let mut session = Session {
        window,
        suffix,
        baseline_windows_panel: windows_panel_windows(),
        opens: Vec::new(),
    };

    session.insert("ohm", "\u{3a9}");
    session.insert("grinning face", "\u{1f600}");
    session.insert("thumbs up", "\u{1f44d}\u{1f3fd}");
    session.insert(
        "family man woman girl",
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    );
    session.insert("flag spain", "\u{1f1ea}\u{1f1f8}");

    // Shift+Enter inserts and keeps the panel open; Esc clears, then closes.
    session.window.clear();
    session.open();
    session.type_text("ohm");
    key(VK_SHIFT, true);
    session.press(VK_RETURN);
    key(VK_SHIFT, false);
    session.expect("\u{3a9}");
    wait_for("the panel to return", Duration::from_secs(2), || {
        session.panel_in_front()
    });
    pause(100);
    session.press(VK_RETURN);
    session.closed();
    session.expect("\u{3a9}\u{3a9}");
    println!("ok: Shift+Enter keeps the panel open");

    // The hotkey closes an open panel.
    session.open();
    key(VK_LWIN, true);
    tap(VK_OEM_PERIOD);
    key(VK_LWIN, false);
    session.closed();
    println!("ok: hotkey toggles");

    // Win let go first, with the period still held and repeating: nothing of
    // it may reach the search box. Then the tray icon's Open keeps one panel.
    session.window.clear();
    key(VK_LWIN, true);
    key(VK_OEM_PERIOD, true);
    key(VK_LWIN, false);
    wait_for("the panel", Duration::from_secs(3), || {
        session.panel_in_front()
    });
    pause(100);
    key(VK_OEM_PERIOD, true);
    key(VK_OEM_PERIOD, false);
    let panel = session.panel().unwrap();
    let main = misymbols::app::running(&session.suffix).unwrap();
    for _ in 0..2 {
        // WM_TRAY with NIN_SELECT, as a click on the icon sends it.
        unsafe { PostMessageW(Some(main), WM_APP + 2, WPARAM(0), LPARAM(0x400)).unwrap() };
        pause(200);
    }
    assert_eq!(session.panel(), Some(panel), "a second panel was opened");
    let class = wide(&format!("MiSymbols.Panel{}", session.suffix));
    let next = unsafe { FindWindowExW(None, Some(panel), pcwstr(&class), None) };
    let first = unsafe { FindWindowExW(None, None, pcwstr(&class), None) };
    assert!(next.is_err() && first.ok() == Some(panel), "two panels");
    session.type_text("ohm");
    session.press(VK_RETURN);
    session.closed();
    session.expect("\u{3a9}");
    println!("ok: no leaked repeat, and the tray keeps a single panel");

    // Win+; in the active layout.
    let scan = unsafe {
        let thread = GetWindowThreadProcessId(session.window.top(), None);
        VkKeyScanExW(u16::from(b';'), GetKeyboardLayout(thread))
    };
    let vk = VIRTUAL_KEY((scan as u16) & 0xff);
    let keys = if scan >> 8 == 1 {
        vec![VK_SHIFT, vk]
    } else {
        vec![vk]
    };
    session.open_with(&keys);
    session.shot("symbols");
    session.press(VK_ESCAPE);
    session.closed();
    println!("ok: Win+; ({keys:?})");

    // Draw a not-equal sign with the mouse (messages to our panel only).
    session.window.clear();
    let panel = session.open();
    click(panel, PENCIL);
    // A real pointer resting on the canvas would add points to the strokes.
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(session.window.top(), &mut r).unwrap();
        SetCursorPos(r.right - 40, r.bottom - 40).unwrap();
    }
    let strokes = [
        [(86.0, 48.0), (154.0, 48.0)],
        [(86.0, 76.0), (154.0, 76.0)],
        [(139.0, 26.0), (100.0, 98.0)],
    ];
    for [from, to] in strokes {
        let at = |t: f32| {
            (
                CANVAS.x + from.0 + (to.0 - from.0) * t,
                CANVAS.y + from.1 + (to.1 - from.1) * t,
            )
        };
        mouse(panel, WM_LBUTTONDOWN, at(0.0).0, at(0.0).1);
        for i in 1..=12 {
            let (x, y) = at(i as f32 / 12.0);
            mouse(panel, WM_MOUSEMOVE, x, y);
        }
        mouse(panel, WM_LBUTTONUP, at(1.0).0, at(1.0).1);
    }
    pause(2500); // The templates are built on first use.
    session.shot("draw");
    session.press(VK_RETURN);
    session.closed();
    session.expect("\u{2260}");
    println!("ok: drawn \u{2260}");

    // Right-click shows the skin tones; the chosen one is inserted and kept.
    session.window.clear();
    let panel = session.open();
    session.type_text("thumbs up");
    let mut model = Model::new(View::Symbols, "thumbs up", Default::default());
    let (x, y) = model.cell(0).unwrap().centre();
    mouse(panel, WM_RBUTTONUP, x, y);
    session.shot("tones");
    assert!(model.open_popup(0));
    let tone = model.tone_cell(5).unwrap();
    let (x, y) = tone.centre();
    mouse(panel, WM_LBUTTONDOWN, x, y);
    mouse(panel, WM_LBUTTONUP, x, y);
    session.closed();
    session.expect("\u{1f44d}\u{1f3ff}");
    let saved = std::fs::read_to_string(settings.join("settings.txt")).unwrap();
    assert_eq!(saved, "tone\t1f44d\t5\n");
    println!("ok: skin tone chosen and remembered");

    // Esc first clears a search, then closes.
    session.open();
    session.type_text("x");
    session.press(VK_ESCAPE);
    assert!(session.panel_in_front(), "Esc with a search must not close");
    session.press(VK_ESCAPE);
    session.closed();
    println!("ok: Esc clears, then closes");

    // Another window taking over closes the panel.
    session.open();
    session.window.click();
    session.closed();
    println!("ok: clicking outside closes");

    // A second launch asks the running instance to open the panel.
    session.window.take_foreground();
    let mut second = App(Command::new(env!("CARGO_BIN_EXE_misymbols"))
        .args(["--instance", &name, "--settings-dir"])
        .arg(&settings)
        .spawn()
        .unwrap());
    wait_for("the second launch to exit", Duration::from_secs(8), || {
        second.0.try_wait().unwrap().is_some()
    });
    wait_for("the panel", Duration::from_secs(3), || {
        session.panel().is_some()
    });
    pause(300);
    let panel = session.panel().unwrap();
    unsafe {
        PostMessageW(Some(panel), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
    }
    wait_for("the panel to close", Duration::from_secs(3), || {
        session.panel().is_none()
    });
    println!("ok: a second launch opens the panel");

    every_monitor(&mut session);
    // Back where pictures can be taken and the timing is like the rest.
    unsafe {
        SetWindowPos(session.window.top(), None, 100, 80, 1000, 850, SWP_NOZORDER).unwrap();
    }
    session.window.take_foreground();
    animations(&mut session);

    // A panel left open and idle draws nothing once the caret rests.
    session.open();
    pause(7000);
    let before = cpu_time(process);
    pause(5000);
    println!(
        "open and idle for 5 s: CPU used {:?}",
        cpu_time(process) - before
    );
    session.press(VK_ESCAPE);
    session.closed();

    pause(1500);
    let (ws, private) = memory(process);
    let before = cpu_time(process);
    pause(5000);
    let cpu = cpu_time(process) - before;
    let (ws_later, private_later) = memory(process);
    println!("idle after use: private working set {ws:.2} MB, private bytes {private:.2} MB");
    println!("5 s later: {ws_later:.2} MB / {private_later:.2} MB, CPU used {cpu:?}");
    let millis: Vec<u128> = session.opens.iter().map(|d| d.as_millis()).collect();
    println!("hotkey to painted panel, ms: {millis:?}");

    // Clean exit on request.
    let main = misymbols::app::running(&session.suffix).unwrap();
    unsafe {
        PostMessageW(
            Some(main),
            misymbols::app::quit_message(),
            WPARAM(0),
            LPARAM(0),
        )
        .unwrap();
    }
    let mut app = app;
    wait_for("the app to quit", Duration::from_secs(5), || {
        app.0.try_wait().unwrap().is_some()
    });
    frame_report(&frames);
    paused_passes_the_hotkey_on(&session, &settings);
    unsafe {
        let _ = DestroyWindow(session.window.top());
    }
    misymbols::config::delete(&settings);
}
