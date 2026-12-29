//! The resident process: single instance, the hidden main window, and opening,
//! closing and inserting on behalf of the panel.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{
    CoFreeUnusedLibraries, CoInitializeEx, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GetProcessHeap, HeapCompact, HEAP_FLAGS};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::caret;
use crate::cli::Command;
use crate::config::{self, Settings};
use crate::data::Item;
use crate::draw::{build_templates, Template};
use crate::fonts::Fonts;
use crate::gpu::{self, Driver, Gpu};
use crate::hotkey::{Hook, MASK_KEY};
use crate::insert;
use crate::install;
use crate::model::{Model, View, HEIGHT, WIDTH};
use crate::panel::{self, Effect, Panel, WM_MOUSELEAVE};
use crate::snapshot;
use crate::stage::{self, Stage};
use crate::stats::Frames;
use crate::theme::{self, Theme};
use crate::tray;
use crate::win::{pcwstr, wide};

const WM_HOTKEY_PRESSED: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const WM_TEMPLATES: u32 = WM_APP + 3;
const WM_CLOSE_PANEL: u32 = WM_APP + 4;
const WM_FOREGROUND: u32 = WM_APP + 5;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
const WTS_SESSION_UNLOCK: usize = 0x8;

struct App {
    main: HWND,
    settings: Settings,
    settings_dir: Option<PathBuf>,
    /// Appended to names so that a test instance stays apart.
    suffix: String,
    tray: bool,
    hook: Hook,
    panel: Option<Panel>,
    /// Watches for another window coming to the front, only while open.
    watch: Option<HWINEVENTHOOK>,
    building: bool,
    /// A test instance, which may be asked to record its frame times.
    test: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static SIGNALS: Cell<Signals> = const { Cell::new(Signals { open: 0, quit: 0, taskbar: 0 }) };
}

#[derive(Clone, Copy)]
struct Signals {
    open: u32,
    quit: u32,
    taskbar: u32,
}

static BUILT: Mutex<Option<Arc<Vec<Template>>>> = Mutex::new(None);

/// Runs `f` on the application, unless it is already in use further up the
/// stack (window messages arriving during a call into Windows).
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn signal(name: PCWSTR) -> u32 {
    unsafe { RegisterWindowMessageW(name) }
}

pub fn open_message() -> u32 {
    signal(w!("MiSymbols.Open"))
}

pub fn quit_message() -> u32 {
    signal(w!("MiSymbols.Quit"))
}

fn class(kind: &str, suffix: &str) -> Vec<u16> {
    wide(&format!("MiSymbols.{kind}{suffix}"))
}

/// The program a window belongs to.
fn image_of(window: HWND) -> Option<PathBuf> {
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut name = [0u16; 1024];
        let mut size = name.len() as u32;
        let queried = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(name.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        queried.ok()?;
        Some(PathBuf::from(crate::win::from_wide(&name)))
    }
}

/// Whether a program may be an instance of this app: any program can register
/// the same window class.
fn trusted_image(image: &Path, own: Option<&Path>) -> bool {
    let same = |a: &std::ffi::OsStr, b: &str| a.eq_ignore_ascii_case(b);
    own.is_some_and(|own| image.as_os_str().eq_ignore_ascii_case(own.as_os_str()))
        || image
            .file_name()
            .is_some_and(|name| same(name, "misymbols.exe"))
}

/// The hidden window of a running instance.
pub fn running(suffix: &str) -> Option<HWND> {
    let class = class("Main", suffix);
    let own = std::env::current_exe().ok();
    let mut previous = None;
    while let Ok(window) = unsafe { FindWindowExW(None, previous, pcwstr(&class), None) } {
        if image_of(window).is_some_and(|image| trusted_image(&image, own.as_deref())) {
            return Some(window);
        }
        previous = Some(window);
    }
    None
}

fn post(window: HWND, message: u32) -> windows::core::Result<()> {
    unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) }
}

/// Asks a running instance to show the panel, waiting for one that is starting.
pub fn signal_open(suffix: &str) -> bool {
    for _ in 0..50 {
        if let Some(window) = running(suffix) {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            // Lets the other process take the keyboard.
            let _ = unsafe { AllowSetForegroundWindow(process) };
            // Refused until an elevated instance has let the message through.
            if post(window, open_message()).is_ok() {
                return true;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// A Start menu launch of the installed copy: has the elevated task do the work.
/// Returns the instance claim only if this process has to stay resident itself,
/// which is never once the task has been started.
fn start_installed<T>(
    run_task: impl FnOnce() -> bool,
    claim: impl FnOnce() -> Option<T>,
    signal: impl FnOnce(),
) -> Option<T> {
    if !run_task() {
        if let Some(kept) = claim() {
            return Some(kept);
        }
    }
    signal();
    None
}

/// Claims the single-instance name. `None`: another instance holds it.
fn claim(suffix: &str) -> Option<HANDLE> {
    let name = wide(&format!("Local\\MiSymbols.Instance{suffix}"));
    unsafe {
        // Access is denied when an elevated instance owns the name.
        let mutex = CreateMutexW(None, false, pcwstr(&name)).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return None;
        }
        Some(mutex)
    }
}

pub fn run(
    command: Command,
    instance: Option<String>,
    settings_dir: Option<String>,
) -> Result<(), String> {
    let test = instance.is_some() || settings_dir.is_some();
    if test && install::is_elevated() {
        return Err("the test options are not available when elevated".into());
    }
    if test {
        match std::env::var("MISYMBOLS_THEME").as_deref() {
            Ok("light") => theme::force_dark(false),
            Ok("dark") => theme::force_dark(true),
            _ => {}
        }
    }
    let suffix = instance.map(|i| format!(".{i}")).unwrap_or_default();
    let Some(mutex) = claim(&suffix) else {
        if command == Command::Open {
            signal_open(&suffix);
        }
        return Ok(());
    };
    // Launched from the Start menu while not running: start the elevated task.
    if command == Command::Open && !test && install::is_installed_copy() && !install::is_elevated()
    {
        let _ = unsafe { CloseHandle(mutex) };
        let kept = start_installed(
            || install::run_task().is_ok(),
            || claim(&suffix),
            || {
                signal_open(&suffix);
            },
        );
        return match kept {
            Some(_kept) => resident(suffix, None, false, true),
            None => Ok(()),
        };
    }
    let settings_dir = settings_dir.map(PathBuf::from);
    resident(suffix, settings_dir, test, command == Command::Open)
}

fn register(name: &[u16], procedure: WNDPROC, style: WNDCLASS_STYLES) -> Result<(), String> {
    unsafe {
        let class = WNDCLASSW {
            style,
            lpfnWndProc: procedure,
            hInstance: GetModuleHandleW(None).map_err(|e| e.to_string())?.into(),
            lpszClassName: pcwstr(name),
            hCursor: LoadCursorW(None, IDC_ARROW).map_err(|e| e.to_string())?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err("cannot register a window class".into());
        }
    }
    Ok(())
}

fn resident(
    suffix: String,
    settings_dir: Option<PathBuf>,
    test: bool,
    open_now: bool,
) -> Result<(), String> {
    let tray = !test;
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| e.to_string())?;
    let main_class = class("Main", &suffix);
    register(&main_class, Some(main_procedure), WNDCLASS_STYLES(0))?;
    register(&class("Panel", &suffix), Some(panel_procedure), CS_DBLCLKS)?;
    let signals = Signals {
        open: open_message(),
        quit: quit_message(),
        taskbar: signal(w!("TaskbarCreated")),
    };
    SIGNALS.set(signals);
    // A normal (not message-only) window, so that broadcasts reach it.
    let main = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            pcwstr(&main_class),
            w!("MiSymbols"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    // An elevated instance accepts these from unelevated processes: the signal
    // to open, Explorer's restart notice and clicks on the tray icon.
    for message in [signals.open, signals.taskbar, WM_TRAY] {
        let _ = unsafe { ChangeWindowMessageFilterEx(main, message, MSGFLT_ALLOW, None) };
    }
    let hook = Hook::start(main, WM_HOTKEY_PRESSED).ok_or("cannot install the keyboard hook")?;
    let settings_dir = settings_dir.or_else(config::default_dir);
    let settings = settings_dir
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    hook.set_paused(settings.paused);
    if tray {
        tray::add(main, WM_TRAY, settings.paused);
    }
    let _ = unsafe { WTSRegisterSessionNotification(main, NOTIFY_FOR_THIS_SESSION) };
    APP.set(Some(App {
        main,
        settings,
        settings_dir,
        suffix,
        tray,
        hook,
        panel: None,
        watch: None,
        building: false,
        test,
    }));
    if open_now {
        let _ = post(main, signals.open);
    }
    trim();
    message_loop();
    // Dropping the app removes the hook.
    drop(APP.take());
    Ok(())
}

/// Handles messages until asked to quit, and while the panel moves draws one
/// frame for each refresh of its monitor. At rest it only waits for messages.
fn message_loop() {
    let mut message = MSG::default();
    loop {
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let pacing = with(|app| {
            let panel = app.panel.as_ref().filter(|p| p.wants_frame())?;
            Some(panel.stage.gpu.waitable().filter(|_| !panel.ready))
        });
        match pacing.flatten() {
            None => wait_for_messages(INFINITE),
            // Input that arrives first is handled first, so that the frame
            // shows it.
            Some(Some(refresh)) => {
                let woke = unsafe {
                    MsgWaitForMultipleObjectsEx(
                        Some(&[refresh]),
                        100,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    )
                };
                if woke == WAIT_OBJECT_0 || woke == WAIT_TIMEOUT {
                    with(|app| app.panel.as_mut().map(|p| p.ready = true));
                }
            }
            Some(None) => {
                let done = with(|app| app.panel.as_mut().map(Panel::frame));
                if done.flatten() == Some(true) {
                    destroy_panel();
                }
            }
        }
    }
}

/// Sleeps until there is a message to handle. Unlike `WaitMessage`, this wakes
/// for a message sent from outside too (a change of DPI or theme), which may
/// have left the panel wanting frames.
fn wait_for_messages(timeout: u32) {
    let _ = unsafe { MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
}

/// Gives back the memory the panel used.
fn trim() {
    unsafe {
        CoFreeUnusedLibraries();
        if let Ok(heap) = GetProcessHeap() {
            HeapCompact(heap, HEAP_FLAGS(0));
        }
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

fn window_class(window: HWND) -> String {
    let mut name = [0u16; 128];
    unsafe { GetClassNameW(window, &mut name) };
    crate::win::from_wide(&name)
}

/// Whether a window can sensibly receive what is picked.
fn accepts_text(window: HWND) -> bool {
    const SHELL: [&str; 6] = [
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "Progman",
        "WorkerW",
    ];
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && process != GetCurrentProcessId()
            && cloaked == 0
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
            && GetWindowTextLengthW(window) > 0
            && !SHELL.contains(&window_class(window).as_str())
    }
}

/// The first window that accepts, preferring one that is not always on top:
/// those come first in the Z order whether or not the user was in them.
fn below_topmost<T: Copy>(
    windows: impl Iterator<Item = T>,
    accepts: impl Fn(T) -> bool,
    topmost: impl Fn(T) -> bool,
) -> Option<T> {
    let mut fallback = None;
    for window in windows.filter(|&w| accepts(w)) {
        if !topmost(window) {
            return Some(window);
        }
        fallback.get_or_insert(window);
    }
    fallback
}

fn topmost(window: HWND) -> bool {
    unsafe { GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// The window the user was in before the tray or Start menu.
fn previous_window() -> HWND {
    let front = unsafe { GetForegroundWindow() };
    if !front.is_invalid() && accepts_text(front) {
        return front;
    }
    let valid = |w: windows::core::Result<HWND>| w.ok().filter(|w| !w.is_invalid());
    let order = std::iter::successors(valid(unsafe { GetTopWindow(None) }), |&w| {
        valid(unsafe { GetWindow(w, GW_HWNDNEXT) })
    });
    below_topmost(order, accepts_text, topmost).unwrap_or_default()
}

/// The point the panel grows out of: the side facing the caret or pointer.
fn origin(anchor: RECT, x: i32, y: i32, scale: f32) -> (f32, f32) {
    let across = ((anchor.left + anchor.right) / 2 - x) as f32 / scale;
    let below = y >= anchor.bottom;
    (
        across.clamp(24.0, WIDTH - 24.0),
        if below { 0.0 } else { HEIGHT },
    )
}

/// Builds the panel for a window that is not shown yet.
fn build_panel(
    window: HWND,
    target: HWND,
    at: (i32, i32),
    (scale, refresh): (f32, f32),
    frames: Frames,
) -> windows::core::Result<Panel> {
    let (settings_tones, test) =
        with(|app| (app.settings.tones.clone(), app.test)).unwrap_or_default();
    let (panel_size, window_size) = stage::sizes(scale);
    let translucent = theme::transparency_enabled();
    let unit = stage::unit(scale);
    let driver = match std::env::var("MISYMBOLS_DRIVER") {
        Ok(name) if test && name == "software" => Driver::Software,
        _ => Driver::Hardware,
    };
    // The device is the slowest part: made while the screen is read.
    let (device, backdrop) = std::thread::scope(|scope| {
        let device = scope.spawn(move || gpu::device(driver));
        // Taken before the window is shown, so that it is not in the picture.
        let backdrop = translucent
            .then(|| snapshot::capture(at.0, at.1, window_size.0, window_size.1))
            .flatten()
            .map(|image| snapshot::prepare(&image, scale));
        (device.join(), backdrop)
    });
    let device = device.map_err(|_| windows::core::Error::empty())??;
    let mut gpu = Gpu::new(device, Some(window), panel_size, window_size, unit)?;
    if let Some(backdrop) = &backdrop {
        gpu.set_backdrop(backdrop)?;
    }
    let theme = Theme::new(theme::system_dark(), backdrop.is_some());
    let model = Model::new(View::Symbols, "", settings_tones);
    let reduced = !theme::animations_enabled();
    let stage = Stage::new(model, gpu, theme, unit, reduced)?;
    Ok(Panel::new(window, target, stage, (unit, refresh), frames))
}

/// Shows the panel, at the caret for the hotkey and at the pointer otherwise.
fn open(hotkey: bool) {
    let asked = Instant::now();
    if !hotkey {
        // Windows silently drops a hook that once answered too slowly, and
        // whoever is using the tray or a second launch may be missing it.
        with(|app| app.hook.reinstall());
    }
    match with(|app| app.panel.as_ref().map(|p| (p.hwnd, p.closing()))).flatten() {
        Some((panel, false)) => {
            take_foreground(panel);
            return;
        }
        Some((_, true)) => {
            destroy_panel();
            // Until the old one has left the screen.
            for _ in 0..2 {
                let _ = unsafe { DwmFlush() };
            }
        }
        None => {}
    }
    let Some((suffix, test)) = with(|app| (app.suffix.clone(), app.test)) else {
        return;
    };
    let target = if hotkey {
        unsafe { GetForegroundWindow() }
    } else {
        previous_window()
    };
    let caret = hotkey.then(|| caret::locate(target)).flatten();
    let anchor = caret.unwrap_or_else(|| {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        RECT {
            left: p.x,
            top: p.y,
            right: p.x,
            bottom: p.y,
        }
    });
    let monitor = caret::monitor_at(POINT {
        x: anchor.left,
        y: anchor.top,
    });
    let (panel_size, window_size) = stage::sizes(monitor.scale);
    let margin = (window_size.0 - panel_size.0) as i32 / 2;
    let gap = (6.0 * monitor.scale) as i32;
    // The window, shadow and all, stays inside the work area, so the panel is
    // never flush against an edge of the screen.
    let work = RECT {
        left: monitor.work.left + margin,
        top: monitor.work.top + margin,
        right: monitor.work.right - margin,
        bottom: monitor.work.bottom - margin,
    };
    let size = (panel_size.0 as i32, panel_size.1 as i32);
    let (x, y) = caret::place(anchor, size, work, gap);
    let at = (x - margin, y - margin);
    let class = class("Panel", &suffix);
    // Nothing but what DirectComposition shows: no redirection surface.
    let Ok(window) = (unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            pcwstr(&class),
            w!("MiSymbols"),
            WS_POPUP,
            at.0,
            at.1,
            window_size.0 as i32,
            window_size.1 as i32,
            None,
            None,
            None,
            None,
        )
    }) else {
        return;
    };
    let file = test
        .then(|| std::env::var_os("MISYMBOLS_FRAMES"))
        .flatten()
        .map(PathBuf::from);
    let frames = Frames::new(file, asked);
    let screen = (monitor.scale, monitor.refresh);
    let panel = build_panel(window, target, at, screen, frames).and_then(|mut panel| {
        panel.stage.origin = origin(anchor, x, y, stage::unit(monitor.scale));
        panel.first_frame()?;
        Ok(panel)
    });
    let panel = match panel {
        Ok(panel) => panel,
        Err(_) => {
            let _ = unsafe { DestroyWindow(window) };
            return;
        }
    };
    with(|app| app.panel = Some(panel));
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNORMAL);
    }
    take_foreground(window);
    watch_foreground();
    // Ready before the first stroke; freed again when the panel closes.
    need_templates();
}

/// Windows does not always tell a window that was given the foreground this
/// way when it loses it again, so listen for the change itself.
fn watch_foreground() {
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if !hook.is_invalid() {
        with(|app| app.watch = Some(hook));
    }
}

unsafe extern "system" fn foreground_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if let Some(main) = with(|app| app.main) {
        let _ = post(main, WM_FOREGROUND);
    }
}

/// Windows only lets some processes take the foreground; joining the current
/// foreground thread's input makes the request count.
fn take_foreground(window: HWND) {
    unsafe {
        let _ = SetForegroundWindow(window);
        let current = GetForegroundWindow();
        if current == window {
            return;
        }
        let other = GetWindowThreadProcessId(current, None);
        let mine = GetCurrentThreadId();
        if other != 0 && AttachThreadInput(mine, other, true).as_bool() {
            let _ = SetForegroundWindow(window);
            let _ = AttachThreadInput(mine, other, false);
        }
    }
}

/// Brings the panel back after typing into the target with it still open.
fn refocus() {
    let Some(Some(window)) =
        with(|app| app.panel.as_ref().filter(|p| !p.closing()).map(|p| p.hwnd))
    else {
        return;
    };
    // The user's own keys came after ours, so ask to be the last to send input.
    insert::send(&[
        insert::virtual_key(MASK_KEY, true),
        insert::virtual_key(MASK_KEY, false),
    ]);
    take_foreground(window);
    with(|app| app.panel.as_mut().map(|p| p.keep_open = false));
}

/// Starts closing the panel. It is destroyed once it has faded away, and
/// nothing waits for that: typing into the target happens at once.
fn close(restore_focus: bool) {
    if let Some(Some(hook)) = with(|app| app.watch.take()) {
        let _ = unsafe { UnhookWinEvent(hook) };
    }
    let Some(Some((window, target))) = with(|app| {
        let panel = app.panel.as_mut().filter(|p| !p.closing())?;
        panel.close();
        Some((panel.hwnd, panel.target))
    }) else {
        return;
    };
    unsafe {
        let _ = ReleaseCapture();
        if restore_focus && GetForegroundWindow() == window {
            let _ = SetForegroundWindow(target);
        }
    }
}

/// Destroys the panel and everything it loaded.
fn destroy_panel() {
    if let Some(Some(hook)) = with(|app| app.watch.take()) {
        let _ = unsafe { UnhookWinEvent(hook) };
    }
    let Some(Some(mut panel)) = with(|app| app.panel.take()) else {
        return;
    };
    panel.keep_open = true;
    let window = panel.hwnd;
    // The graphics resources go first, then the window they drew into.
    drop(panel);
    let _ = unsafe { DestroyWindow(window) };
    if let Ok(mut built) = BUILT.lock() {
        *built = None;
    }
    trim();
}

fn save_settings(app: &App) {
    if let Some(dir) = &app.settings_dir {
        let _ = app.settings.save(dir);
    }
}

/// Puts the chosen item into the window that was in front.
fn pick(item: Item, tone: u8, keep: bool) {
    let Some(Some((window, target))) = with(|app| {
        let panel = app.panel.as_mut()?;
        panel.keep_open = true;
        let (window, target) = (panel.hwnd, panel.target);
        if panel.stage.model.tones != app.settings.tones {
            app.settings.tones = panel.stage.model.tones.clone();
            save_settings(app);
        }
        Some((window, target))
    }) else {
        return;
    };
    insert::release_modifiers();
    // Never type unless the intended window really is in front.
    if insert::focus(target) {
        insert::send(&insert::text_inputs(item.text(tone)));
    }
    if keep {
        // Come back once the input has been delivered.
        unsafe { SetTimer(Some(window), panel::TIMER_REFOCUS, 120, None) };
    } else {
        close(false);
    }
}

fn need_templates() {
    let Some(Some(main)) =
        with(|app| (!std::mem::replace(&mut app.building, true)).then_some(app.main.0 as isize))
    else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("templates".into())
        .spawn(move || {
            // Typing in the panel comes first.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            let templates = Fonts::new()
                .map(|f| build_templates(&f))
                .unwrap_or_default();
            if let Ok(mut built) = BUILT.lock() {
                *built = Some(Arc::new(templates));
            }
            let _ = post(HWND(main as *mut _), WM_TEMPLATES);
        });
    if spawned.is_err() {
        with(|app| app.building = false);
    }
}

fn templates_ready() {
    let templates = BUILT.lock().ok().and_then(|mut b| b.take());
    let missed = with(|app| {
        app.building = false;
        match (app.panel.as_mut(), templates) {
            (Some(panel), Some(templates)) => {
                panel.set_templates(templates);
                false
            }
            // Built for a panel that closed before they arrived, which took
            // them with it: this one still needs its own.
            (Some(panel), None) => !panel.has_templates(),
            (None, _) => false,
        }
    });
    if missed == Some(true) {
        need_templates();
    }
    // Built for a panel that has closed meanwhile: freed above.
    if with(|app| app.panel.is_none()) == Some(true) {
        trim();
    }
}

fn perform(effect: Effect) {
    match effect {
        Effect::None => {}
        Effect::Close => close(true),
        Effect::Pick { item, tone, keep } => pick(item, tone, keep),
        Effect::Refocus => refocus(),
    }
}

fn toggle_pause() {
    with(|app| {
        app.settings.paused = !app.settings.paused;
        app.hook.set_paused(app.settings.paused);
        if !app.settings.paused {
            app.hook.reinstall();
        }
        save_settings(app);
        if app.tray {
            tray::add(app.main, WM_TRAY, app.settings.paused);
        }
    });
}

fn tray_menu() {
    let Some((main, paused)) = with(|app| (app.main, app.settings.paused)) else {
        return;
    };
    // Only an elevated, installed instance can change the scheduled task.
    let startup = install::is_elevated()
        .then(install::startup_enabled)
        .flatten();
    match tray::menu(main, paused, startup) {
        tray::OPEN => open(false),
        tray::PAUSE => toggle_pause(),
        tray::STARTUP => {
            if let Some(on) = startup {
                if let Err(message) = install::set_startup(!on) {
                    install::report(&message);
                }
            }
        }
        tray::QUIT => {
            let _ = unsafe { DestroyWindow(main) };
        }
        _ => {}
    }
}

fn panel_is_open() -> bool {
    with(|app| app.panel.as_ref().is_some_and(|p| !p.closing())) == Some(true)
}

unsafe extern "system" fn main_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let signals = SIGNALS.get();
    match message {
        WM_HOTKEY_PRESSED => {
            if panel_is_open() {
                close(true);
            } else {
                open(true);
            }
        }
        m if m == signals.open => open(false),
        m if m == signals.quit => {
            let _ = unsafe { DestroyWindow(window) };
        }
        m if m == signals.taskbar => {
            with(|app| {
                if app.tray {
                    tray::add(app.main, WM_TRAY, app.settings.paused);
                }
            });
        }
        WM_TRAY => match (lparam.0 & 0xffff) as u32 {
            // NIN_SELECT (left click) and NIN_KEYSELECT.
            0x400 | 0x401 => open(false),
            WM_CONTEXTMENU => tray_menu(),
            _ => {}
        },
        WM_TEMPLATES => templates_ready(),
        WM_CLOSE_PANEL => {
            let current = with(|app| app.panel.as_ref().map(|p| p.hwnd.0 as usize)).flatten();
            if current == Some(wparam.0) {
                close(false);
            }
        }
        WM_FOREGROUND => {
            let front = unsafe { GetForegroundWindow() };
            let lost = with(|app| {
                app.panel
                    .as_ref()
                    .is_some_and(|p| !p.keep_open && p.hwnd != front)
            });
            if lost == Some(true) {
                close(false);
            }
        }
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC => {
            with(|app| app.hook.reinstall());
        }
        WM_WTSSESSION_CHANGE if wparam.0 == WTS_SESSION_UNLOCK => {
            with(|app| app.hook.reinstall());
        }
        WM_SETTINGCHANGE => {
            with(|app| app.panel.as_mut().map(|p| p.theme_changed()));
        }
        WM_DESTROY => {
            destroy_panel();
            with(|app| {
                if app.tray {
                    tray::remove(app.main);
                }
            });
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

unsafe extern "system" fn panel_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // The panel of this window, if it is set up and not already in use.
    fn on<T>(window: HWND, f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
        with(|app| app.panel.as_mut().filter(|p| p.hwnd == window).map(f)).flatten()
    }
    let default = || unsafe { DefWindowProcW(window, message, wparam, lparam) };
    match message {
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        WM_ERASEBKGND => return LRESULT(1),
        // While it fades away it takes no keyboard back.
        WM_MOUSEACTIVATE if on(window, |p| p.closing()) == Some(true) => {
            return LRESULT(MA_NOACTIVATE as isize)
        }
        WM_ACTIVATE if wparam.0 & 0xffff == WA_INACTIVE as usize => {
            if on(window, |p| p.keep_open) == Some(false) {
                if let Some(main) = with(|app| app.main) {
                    let _ = unsafe {
                        PostMessageW(
                            Some(main),
                            WM_CLOSE_PANEL,
                            WPARAM(window.0 as usize),
                            LPARAM(0),
                        )
                    };
                }
            }
        }
        WM_CLOSE => perform(Effect::Close),
        WM_KEYDOWN => perform(on(window, |p| p.key_down(wparam)).unwrap_or(Effect::None)),
        WM_CHAR => {
            perform(on(window, |p| p.character(wparam.0 as u16)).unwrap_or(Effect::None));
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP
        | WM_RBUTTONUP | WM_MOUSEWHEEL => {
            let effect = on(window, |p| p.mouse(message, wparam, lparam));
            perform(effect.unwrap_or(Effect::None));
        }
        WM_TIMER => perform(on(window, |p| p.timer(wparam.0)).unwrap_or(Effect::None)),
        // Display settings changed under an open panel: it is for one scale.
        WM_DPICHANGED => close(false),
        _ => return default(),
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_sent_from_outside_ends_the_wait() {
        // A message-only window: nothing appears.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("MiSymbols wait test"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .unwrap();
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {}
        let target = window.0 as isize;
        let sender = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let _ = unsafe {
                SendNotifyMessageW(HWND(target as *mut _), WM_NULL, WPARAM(0), LPARAM(0))
            };
        });
        let start = Instant::now();
        wait_for_messages(5000);
        assert!(start.elapsed().as_secs() < 4, "slept through the message");
        sender.join().unwrap();
        let _ = unsafe { DestroyWindow(window) };
    }

    #[test]
    fn an_always_on_top_window_is_the_last_resort() {
        let accepts = |w: u8| w != 1;
        let topmost = |w: u8| w < 4;
        let pick = |order: &[u8]| below_topmost(order.iter().copied(), accepts, topmost);
        assert_eq!(pick(&[1, 2, 3, 5, 4]), Some(5));
        assert_eq!(pick(&[1, 3, 2]), Some(3));
        assert_eq!(pick(&[1]), None);
    }

    #[test]
    fn once_the_task_started_this_process_never_stays() {
        let run = |task: bool, free: bool| {
            let mut signalled = false;
            let kept = start_installed(|| task, || free.then_some(()), || signalled = true);
            (kept.is_some(), signalled)
        };
        assert_eq!(run(true, true), (false, true));
        assert_eq!(run(false, true), (true, false));
        // Someone else started meanwhile: ask that one.
        assert_eq!(run(false, false), (false, true));
    }

    #[test]
    fn only_this_app_is_taken_for_a_running_instance() {
        let own = Path::new(r"C:\Downloads\misymbols-new.exe");
        let trusted = |p: &str| trusted_image(Path::new(p), Some(own));
        assert!(trusted(r"C:\Program Files\MiSymbols\MiSymbols.exe"));
        assert!(trusted(r"c:\downloads\MISYMBOLS-NEW.EXE"));
        assert!(!trusted(r"C:\Tools\other.exe"));
        assert!(!trusted(r"C:\misymbols.exe\other.exe"));
    }
}
