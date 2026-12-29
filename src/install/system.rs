//! The parts of installing that touch Windows.

use std::path::{Path, PathBuf};

use windows::core::{w, BSTR, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use super::*;
use crate::config;
use crate::win::{known_folder, pcwstr, wide};

const OLD_UNINSTALL_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MiSymbols");

type Outcome<T = ()> = Result<T, String>;

fn context<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) -> Outcome<T> {
    result.map_err(|e| format!("{what}: {e}"))
}

pub fn report(message: &str) {
    let text = wide(message);
    unsafe {
        MessageBoxW(
            None,
            pcwstr(&text),
            w!("MiSymbols"),
            MB_ICONERROR | MB_OK | MB_SETFOREGROUND,
        )
    };
}

fn token(process: HANDLE) -> Option<HANDLE> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    Some(token)
}

pub fn is_elevated() -> bool {
    let Some(token) = token(unsafe { GetCurrentProcess() }) else {
        return false;
    };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0;
    unsafe {
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// The string SID of the user a process runs as.
fn user_of(process: HANDLE) -> Option<String> {
    let token = token(process)?;
    // Room for a TOKEN_USER and the SID it points to.
    let mut buffer = [0u64; 32];
    let mut size = 0;
    unsafe {
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            std::mem::size_of_val(&buffer) as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.ok()?;
        let user = &*(buffer.as_ptr().cast::<TOKEN_USER>());
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text).ok()?;
        let sid = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        sid
    }
}

pub(crate) fn current_user() -> Outcome<String> {
    user_of(unsafe { GetCurrentProcess() }).ok_or_else(|| "cannot read the user".into())
}

/// The user signed in to the desktop: the owner of the shell's process.
fn desktop_user() -> Option<String> {
    unsafe {
        let shell = GetShellWindow();
        let mut id = 0;
        GetWindowThreadProcessId(shell, Some(&mut id));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let user = user_of(process);
        let _ = CloseHandle(process);
        user
    }
}

/// Refuses unless the desktop user is known to be the one installing.
fn same_user(me: String, desktop: Option<String>) -> Outcome<String> {
    match desktop {
        Some(desktop) if desktop == me => Ok(me),
        Some(_) => Err(
            "Administrator permission was given with a different account. \
             Sign in with an administrator account and run this again from there."
                .into(),
        ),
        None => Err(
            "Could not check which account is signed in to the desktop, so nothing was changed. \
             Make sure the desktop and taskbar are running, then try again."
                .into(),
        ),
    }
}

fn require_same_user() -> Outcome<String> {
    same_user(current_user()?, desktop_user())
}

/// Runs this exe again as administrator and waits for it.
fn elevate(argument: PCWSTR) -> Outcome {
    let exe = context("own path", std::env::current_exe())?;
    let exe = wide(&exe.to_string_lossy());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: pcwstr(&exe),
        lpParameters: argument,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        context(
            "administrator permission is needed",
            ShellExecuteExW(&mut info),
        )?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        // The elevated copy has already explained a failure.
        match (read, code) {
            (Ok(()), 0) => Ok(()),
            _ => Err("the elevated step failed".into()),
        }
    }
}

fn install_folder() -> Outcome<PathBuf> {
    known_folder(&FOLDERID_ProgramFiles)
        .map(|p| p.join(NAME))
        .ok_or_else(|| "cannot find Program Files".into())
}

fn installed_exe() -> Outcome<PathBuf> {
    Ok(install_folder()?.join(EXE))
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Whether this process runs from the installation folder.
pub fn is_installed_copy() -> bool {
    matches!(
        (std::env::current_exe(), installed_exe()),
        (Ok(a), Ok(b)) if same_file(&a, &b)
    )
}

/// Asks the instance behind `window` to quit.
fn post_quit(window: HWND) -> windows::core::Result<()> {
    unsafe {
        PostMessageW(
            Some(window),
            crate::app::quit_message(),
            WPARAM(0),
            LPARAM(0),
        )
    }
}

/// Closes the running instance and waits for its process to end.
fn stop_running() -> Outcome {
    let Some(window) = crate::app::running("") else {
        return Ok(());
    };
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, id);
        context("cannot ask the running app to close", post_quit(window))?;
        if let Ok(process) = process {
            let waited = WaitForSingleObject(process, 10_000);
            let _ = CloseHandle(process);
            if waited != WAIT_OBJECT_0 {
                return Err("the running app did not close".into());
            }
        }
    }
    Ok(())
}

/// `--quit`. An unelevated process cannot reach an elevated instance.
pub fn quit() -> Outcome {
    let Some(window) = crate::app::running("") else {
        return Ok(());
    };
    match post_quit(window) {
        Ok(()) => Ok(()),
        Err(_) if !is_elevated() => elevate(w!("--quit")),
        Err(e) => Err(e.to_string()),
    }
}

/// COM for the task scheduler; harmless if already initialised.
fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn task_folder() -> Outcome<ITaskFolder> {
    com();
    unsafe {
        let service: ITaskService = context(
            "task scheduler",
            CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER),
        )?;
        let empty = VARIANT::default;
        context(
            "task scheduler",
            service.Connect(&empty(), &empty(), &empty(), &empty()),
        )?;
        context("task folder", service.GetFolder(&BSTR::from("\\")))
    }
}

fn register_task(xml: &str, sid: &str, flags: TASK_CREATION) -> Outcome {
    let folder = task_folder()?;
    let result = unsafe {
        folder.RegisterTask(
            &BSTR::from(NAME),
            &BSTR::from(xml),
            flags.0,
            &VARIANT::from(BSTR::from(sid)),
            &VARIANT::default(),
            TASK_LOGON_INTERACTIVE_TOKEN,
            &VARIANT::from(BSTR::from(task_sddl(sid))),
        )
    };
    match result {
        // A validation-only call succeeds without returning a task.
        Err(e) if e.code().is_ok() => Ok(()),
        other => context("cannot create the scheduled task", other).map(drop),
    }
}

fn task() -> Outcome<IRegisteredTask> {
    let folder = task_folder()?;
    context("scheduled task", unsafe {
        folder.GetTask(&BSTR::from(NAME))
    })
}

/// Starts the installed task, which runs elevated without asking.
pub fn run_task() -> Outcome {
    let task = task()?;
    context("cannot start the scheduled task", unsafe {
        task.Run(&VARIANT::default())
    })?;
    Ok(())
}

/// Whether the task starts at sign-in; `None` when there is no task.
pub fn startup_enabled() -> Option<bool> {
    let task = task().ok()?;
    unsafe {
        let triggers = task.Definition().ok()?.Triggers().ok()?;
        let trigger: ITrigger = triggers.get_Item(1).ok()?;
        let mut enabled = VARIANT_BOOL::default();
        trigger.Enabled(&mut enabled).ok()?;
        Some(enabled.as_bool())
    }
}

pub fn set_startup(enabled: bool) -> Outcome {
    let sid = current_user()?;
    let exe = installed_exe()?;
    let xml = task_xml(&sid, &exe.to_string_lossy(), enabled);
    register_task(&xml, &sid, TASK_CREATE_OR_UPDATE)
}

/// The "Installed apps" entry the version 0 installer wrote; Inno Setup writes
/// its own.
fn remove_old_entry() {
    unsafe {
        let _ = RegDeleteKeyExW(
            HKEY_LOCAL_MACHINE,
            OLD_UNINSTALL_KEY,
            KEY_WOW64_64KEY.0,
            None,
        );
    }
}

fn check() -> u8 {
    let (Ok(me), desktop) = (current_user(), desktop_user()) else {
        return CHECK_UNKNOWN_ACCOUNT;
    };
    match desktop {
        None => CHECK_UNKNOWN_ACCOUNT,
        Some(desktop) if desktop != me => CHECK_OTHER_ACCOUNT,
        Some(_) => match startup_enabled() {
            None => CHECK_NEW,
            Some(true) => CHECK_STARTS,
            Some(false) => CHECK_DOES_NOT_START,
        },
    }
}

/// The task runs elevated, so it may only ever point into Program Files.
fn finish(at_logon: bool) -> Outcome {
    require_same_user()?;
    if !is_installed_copy() {
        return Err("this is not the installed copy".into());
    }
    set_startup(at_logon)?;
    run_task()
}

fn remove(data: bool) -> Outcome {
    require_same_user()?;
    stop_running()?;
    if task().is_ok() {
        let folder = task_folder()?;
        context("cannot delete the scheduled task", unsafe {
            folder.DeleteTask(&BSTR::from(NAME), 0)
        })?;
    }
    remove_old_entry();
    if data {
        if let Some(dir) = config::default_dir() {
            config::delete(&dir);
        }
    }
    Ok(())
}

/// Runs a step for setup and returns the process's exit code.
pub fn step(step: Step) -> u8 {
    if !is_elevated() {
        eprintln!("misymbols: setup steps need administrator permission");
        return 1;
    }
    let outcome = match step {
        Step::Check => return check(),
        Step::Stop => stop_running(),
        Step::Finish { at_logon } => finish(at_logon),
        Step::Run => run_task(),
        Step::Remove { data } => remove(data),
    };
    match outcome {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("misymbols: {message}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };

    /// Asks the scheduler to check the definition without registering it.
    #[test]
    fn the_scheduler_accepts_the_task_without_creating_it() {
        let sid = current_user().unwrap();
        let exe = installed_exe().unwrap();
        for at_logon in [true, false] {
            let xml = task_xml(&sid, &exe.to_string_lossy(), at_logon);
            register_task(&xml, &sid, TASK_VALIDATE_ONLY).unwrap();
        }
        // The check is real: a broken definition is refused.
        let broken = task_xml(&sid, "x", true).replace("PT0S", "forever");
        assert!(register_task(&broken, &sid, TASK_VALIDATE_ONLY).is_err());
    }

    #[test]
    fn only_the_desktop_user_may_install() {
        let me = || "S-1-5-21-1".to_string();
        assert_eq!(same_user(me(), Some(me())), Ok(me()));
        let other = same_user(me(), Some("S-1-5-21-2".into())).unwrap_err();
        assert!(other.contains("different account"));
        let unknown = same_user(me(), None).unwrap_err();
        assert!(unknown.contains("Could not check"));
    }

    #[test]
    fn the_security_descriptor_parses() {
        let sddl = wide(&task_sddl(&current_user().unwrap()));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                pcwstr(&sddl),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
            .unwrap();
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        }
    }
}
