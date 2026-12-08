//! Console-user detection, state paths and best-effort prompt suppression.

use std::path::{Path, PathBuf};
use std::process::Command;

use patch_engine_core::Result;

/// The user currently logged in at the console.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleUser {
    pub name: String,
    pub uid: u32,
}

/// Directory for the engine's user state.
pub fn support_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME is not set; cannot resolve the state directory")?;
    Ok(home
        .join("Library/Application Support")
        .join("patch-engine"))
}

/// Default state file path.
pub fn state_path() -> Result<PathBuf> {
    Ok(support_dir()?.join("state.json"))
}

/// State file path under a specific user's home, for root-run EAs.
pub fn state_path_for_home(home: &Path) -> PathBuf {
    home.join("Library/Application Support/patch-engine/state.json")
}

/// Resolve a local user's home directory with `dscl`.
pub fn home_dir(user: &str) -> Result<Option<PathBuf>> {
    let output = Command::new("dscl")
        .args([".", "-read", &format!("/Users/{user}"), "NFSHomeDirectory"])
        .output()
        .map_err(|e| format!("dscl {user}: {e}"))?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(parse_dscl_home(&String::from_utf8_lossy(&output.stdout)))
}

pub fn parse_dscl_home(output: &str) -> Option<PathBuf> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("NFSHomeDirectory:"))
        .map(str::trim)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Return the console user, or `None` at the login window.
pub fn console_user() -> Result<Option<ConsoleUser>> {
    let output = Command::new("stat")
        .args(["-f%Su", "/dev/console"])
        .output()
        .map_err(|e| format!("stat /dev/console: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "stat /dev/console failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let name = String::from_utf8_lossy(&output.stdout);
    let Some(name) = parse_console_name(&name) else {
        return Ok(None);
    };

    let uid = Command::new("id")
        .args(["-u", &name])
        .output()
        .map_err(|e| format!("id -u {name}: {e}"))?;
    if !uid.status.success() {
        return Err(format!(
            "id -u {name} failed: {}",
            String::from_utf8_lossy(&uid.stderr).trim()
        )
        .into());
    }
    let uid = String::from_utf8_lossy(&uid.stdout)
        .trim()
        .parse::<u32>()
        .map_err(|e| format!("id -u {name}: invalid uid: {e}"))?;
    Ok(Some(ConsoleUser { name, uid }))
}

/// Parse the console owner name. `root` and `loginwindow` mean nobody is logged in.
pub fn parse_console_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    if name.is_empty() || name == "root" || name == "loginwindow" {
        return None;
    }
    Some(name.to_string())
}

/// Why a prompt should be skipped right now, if at all.
pub fn prompt_suppression() -> Result<Option<&'static str>> {
    if focus_active() {
        return Ok(Some("Focus"));
    }
    if presenting_active()? {
        return Ok(Some("a presentation"));
    }
    Ok(None)
}

/// Best-effort Focus detection from the user's Do Not Disturb database.
///
/// The file is protected by TCC on some releases. An unreadable file means
/// "not in Focus" rather than failing the whole run.
pub fn focus_active() -> bool {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return false;
    };
    let path = home.join("Library/DoNotDisturb/DB/Assertions.json");
    focus_active_at(&path)
}

fn focus_active_at(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    focus_active_from_json(&value)
}

/// Find a non-empty `storeAssertionRecords` array anywhere in the Focus database.
pub fn focus_active_from_json(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => map.iter().any(|(key, value)| {
            (key == "storeAssertionRecords"
                && value.as_array().is_some_and(|records| !records.is_empty()))
                || focus_active_from_json(value)
        }),
        serde_json::Value::Array(values) => values.iter().any(focus_active_from_json),
        _ => false,
    }
}

/// Apps that normally hold a display assertion while presenting.
pub const PRESENTATION_APPS: &[&str] = &[
    "Keynote",
    "Microsoft PowerPoint",
    "Zoom",
    "zoom.us",
    "Google Meet",
    "Webex",
    "FaceTime",
];

/// Best-effort presentation detection.
///
/// A known presentation app must be running and hold a display or idle-sleep
/// assertion. A random video app holding a display assertion should not block
/// updates, so the app check comes first.
pub fn presenting_active() -> Result<bool> {
    if !presentation_app_running()? {
        return Ok(false);
    }
    let output = Command::new("pmset")
        .args(["-g", "assertions"])
        .output()
        .map_err(|e| format!("pmset -g assertions: {e}"))?;
    if !output.status.success() {
        return Ok(false);
    }
    Ok(presentation_from_assertions(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

fn presentation_app_running() -> Result<bool> {
    let running = crate::processes::running_process_names()?;
    Ok(presentation_app_in_names(&running))
}

pub fn presentation_app_in_names(running: &[String]) -> bool {
    running.iter().any(|process| {
        PRESENTATION_APPS
            .iter()
            .any(|app| process.eq_ignore_ascii_case(app))
    })
}

pub fn presentation_from_assertions(output: &str) -> bool {
    output.lines().any(|line| {
        let line = line.trim();
        (line.starts_with("PreventUserIdleDisplaySleep")
            || line.starts_with("PreventUserIdleSystemSleep"))
            && line.split_whitespace().last() == Some("1")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_login_window_users() {
        assert_eq!(parse_console_name("root"), None);
        assert_eq!(parse_console_name("loginwindow\n"), None);
        assert_eq!(parse_console_name(""), None);
        assert_eq!(parse_console_name("marios\n"), Some("marios".to_string()));
    }

    #[test]
    fn parses_a_dscl_home() {
        assert_eq!(
            parse_dscl_home("NFSHomeDirectory: /Users/marios\n"),
            Some(PathBuf::from("/Users/marios"))
        );
        assert_eq!(parse_dscl_home("no home"), None);
    }

    #[test]
    fn detects_a_focus_assertion() {
        let value = serde_json::json!({
            "data": [{
                "storeAssertionRecords": [{
                    "assertionDetails": {
                        "assertionDetailsModeIdentifier": "com.apple.donotdisturb.mode.default"
                    }
                }]
            }]
        });
        assert!(focus_active_from_json(&value));

        let empty = serde_json::json!({
            "data": [{ "storeAssertionRecords": [] }]
        });
        assert!(!focus_active_from_json(&empty));
    }

    #[test]
    fn detects_presentation_assertions() {
        let output = "\
Assertion status system-wide:
   PreventUserIdleDisplaySleep    1
   PreventUserIdleSystemSleep     0
";
        assert!(presentation_from_assertions(output));

        let none = "\
   PreventUserIdleDisplaySleep    0
   PreventUserIdleSystemSleep     0
";
        assert!(!presentation_from_assertions(none));
    }

    #[test]
    fn only_known_presentation_apps_suppress_prompts() {
        assert!(presentation_app_in_names(&[
            "Finder".into(),
            "Keynote".into()
        ]));
        assert!(presentation_app_in_names(&["zoom.us".into()]));
        assert!(!presentation_app_in_names(&[
            "OpenCode".into(),
            "Finder".into()
        ]));
    }
}
