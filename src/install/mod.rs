//! What setup cannot do by itself: the logon task, closing and starting the
//! app, and removing what it wrote. Inno Setup (`installer/misymbols.iss`)
//! copies the files and owns the Start menu shortcut and the "Installed apps"
//! entry, and calls these steps through hidden arguments.
//!
//! The installed app runs elevated, so nothing it runs or loads may come from a
//! place the user can write to. This file builds the strings; `system.rs` acts.

mod system;

pub use system::{
    is_elevated, is_installed_copy, quit, report, run_task, set_startup, startup_enabled, step,
};

pub const NAME: &str = "MiSymbols";
const EXE: &str = "misymbols.exe";

/// What the installer or uninstaller asks for.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Step {
    /// May this account install, and does the app start with Windows?
    Check,
    /// Close the running app.
    Stop,
    /// Create the logon task and start the app.
    Finish { at_logon: bool },
    /// Start the old app again after a failed setup.
    Run,
    /// Close the app, delete the task and, if asked, the settings.
    Remove { data: bool },
}

/// Exit codes of [`Step::Check`], which `misymbols.iss` reads.
pub const CHECK_NEW: u8 = 0;
pub const CHECK_STARTS: u8 = 10;
pub const CHECK_DOES_NOT_START: u8 = 11;
pub const CHECK_OTHER_ACCOUNT: u8 = 2;
pub const CHECK_UNKNOWN_ACCOUNT: u8 = 3;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The scheduled task: at this user's logon, with the highest privileges, no
/// time limit, also on battery, and startable on demand. `at_logon` is the
/// "Start with Windows" switch: it disables the trigger, never the task.
pub fn task_xml(sid: &str, exe: &str, at_logon: bool) -> String {
    let (sid, exe) = (xml_escape(sid), xml_escape(exe));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts MiSymbols (Win+.) at sign-in.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>{at_logon}</Enabled>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--background</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Full control for administrators and the system; the installing user may only
/// read and run the task, so it cannot be repointed without elevation.
pub fn task_sddl(sid: &str) -> String {
    format!("D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;{sid})")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "S-1-5-21-1111111111-2222222222-3333333333-1001";
    const PATH: &str = r"C:\Program Files\MiSymbols\misymbols.exe";

    #[test]
    fn task_settings() {
        let xml = task_xml(SID, PATH, true);
        for wanted in [
            "<RunLevel>HighestAvailable</RunLevel>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<AllowStartOnDemand>true</AllowStartOnDemand>",
            "<Command>C:\\Program Files\\MiSymbols\\misymbols.exe</Command>",
            "<Arguments>--background</Arguments>",
        ] {
            assert!(xml.contains(wanted), "{wanted}");
        }
        assert_eq!(xml.matches(SID).count(), 2);
        assert!(task_xml(SID, PATH, false).contains("<Enabled>false</Enabled>\n      <UserId>"));
        assert!(task_xml(SID, r"C:\a&b\x.exe", true).contains("C:\\a&amp;b\\x.exe"));
    }

    #[test]
    fn the_user_may_run_but_not_change_the_task() {
        let sddl = task_sddl(SID);
        assert!(sddl.ends_with(&format!("(A;;GRGX;;;{SID})")));
        assert!(sddl.starts_with("D:P(A;;FA;;;BA)"));
    }
}
