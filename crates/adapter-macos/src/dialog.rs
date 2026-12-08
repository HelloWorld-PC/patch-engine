//! swiftDialog driver: JSON prompts, a command file for progress, and exit codes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use patch_engine_core::{DeferChoice, Result};
use serde_json::{json, Value};

/// One pending app shown in a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptApp {
    pub name: String,
    pub installed: Option<String>,
    pub latest: Option<String>,
}

/// What the user chose in the update prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptChoice {
    UpdateNow,
    Defer,
    /// Cmd+Q counts as a one-hour deferral.
    DeferHour,
    Cancelled,
}

/// A running dialog process and its command file.
pub struct DialogSession {
    json_path: PathBuf,
    command_path: PathBuf,
    child: Child,
}

impl DialogSession {
    /// Write the JSON, then start swiftDialog in the console user's session.
    pub fn start(json: &Value) -> Result<Self> {
        let console = crate::system::console_user()?
            .ok_or("no console user is logged in; cannot show a dialog")?;
        let dir = dialog_dir()?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let base = dir.join(format!("dialog-{}-{stamp}", std::process::id()));
        let json_path = base.with_extension("json");
        let command_path = base.with_extension("log");
        std::fs::write(&json_path, serde_json::to_vec_pretty(json)?)
            .map_err(|e| format!("{}: {e}", json_path.display()))?;
        std::fs::File::create(&command_path)
            .map_err(|e| format!("{}: {e}", command_path.display()))?;

        let binary = dialog_binary()?;
        let mut command = Command::new("launchctl");
        command
            .args(["asuser", &console.uid.to_string()])
            .arg(&binary)
            .args(["--jsonfile"])
            .arg(&json_path)
            .args(["--commandfile"])
            .arg(&command_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let child = command
            .spawn()
            .map_err(|e| format!("launchctl asuser {} {}: {e}", console.uid, binary.display()))?;

        Ok(Self {
            json_path,
            command_path,
            child,
        })
    }

    /// Append a command file line.
    pub fn send(&self, line: &str) -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.command_path)
            .map_err(|e| format!("{}: {e}", self.command_path.display()))?;
        writeln!(file, "{line}").map_err(|e| format!("{}: {e}", self.command_path.display()))?;
        file.flush()
            .map_err(|e| format!("{}: {e}", self.command_path.display()))?;
        Ok(())
    }

    /// Update the progress bar and its label.
    pub fn progress(&self, percent: u8, text: &str) -> Result<()> {
        self.send(&format!("progress: {}", percent.min(100)))?;
        self.send(&format!("progresstext: {text}"))?;
        Ok(())
    }

    /// Wait for the dialog to exit.
    pub fn wait(&mut self) -> Result<i32> {
        let status = self
            .child
            .wait()
            .map_err(|e| format!("waiting for dialog: {e}"))?;
        Ok(status.code().unwrap_or(1))
    }

    /// Ask the dialog to close and wait for it.
    pub fn finish(mut self) -> Result<()> {
        let _ = self.send("quit:");
        let _ = self.wait();
        Ok(())
    }
}

impl Drop for DialogSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.json_path);
        let _ = std::fs::remove_file(&self.command_path);
    }
}

/// Show the normal update prompt.
pub fn prompt(apps: &[PromptApp], deferrals_left: u32) -> Result<PromptChoice> {
    let mut session = DialogSession::start(&prompt_json(apps, deferrals_left))?;
    let code = session.wait()?;
    Ok(parse_prompt_exit(code))
}

/// Show the deferral-duration prompt.
pub fn defer_prompt() -> Result<Option<DeferChoice>> {
    let mut session = DialogSession::start(&defer_json())?;
    let code = session.wait()?;
    Ok(parse_defer_exit(code))
}

/// Show the mandatory countdown dialog.
pub fn countdown(apps: &[PromptApp], seconds: u64) -> Result<()> {
    let mut session = DialogSession::start(&countdown_json(apps, seconds))?;
    let code = session.wait()?;
    if countdown_proceeds(code) {
        Ok(())
    } else {
        Err(format!("countdown dialog exited with code {code}").into())
    }
}

/// Start a progress dialog that the caller closes with [`DialogSession::finish`].
pub fn progress(title: &str, message: &str) -> Result<DialogSession> {
    DialogSession::start(&progress_json(title, message))
}

/// Show a non-blocking pseudo notification after a silent install.
pub fn banner(title: &str, message: &str) -> Result<()> {
    let console = crate::system::console_user()?
        .ok_or("no console user is logged in; cannot show a banner")?;
    let binary = dialog_binary()?;
    Command::new("launchctl")
        .args(["asuser", &console.uid.to_string()])
        .arg(&binary)
        .args([
            "--notification",
            "--style",
            "pseudo",
            "--title",
            title,
            "--message",
            message,
            "--timer",
            "10",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("swiftDialog banner: {e}"))?;
    Ok(())
}

pub fn prompt_json(apps: &[PromptApp], deferrals_left: u32) -> Value {
    json!({
        "title": "App updates available",
        "message": format!("{}\n\nDeferrals left: {deferrals_left}", app_list(apps)),
        "icon": "SF=arrow.triangle.2.circlepath",
        "button1text": "Update now",
        "button2text": "Defer"
    })
}

pub fn defer_json() -> Value {
    json!({
        "title": "Defer updates",
        "message": "How long would you like to defer the update?",
        "icon": "SF=clock",
        "button1text": "1 hour",
        "button2text": "4 hours",
        "infobutton": true,
        "infobuttontext": "Tomorrow",
        "quitoninfo": true
    })
}

pub fn countdown_json(apps: &[PromptApp], seconds: u64) -> Value {
    let title = if seconds >= 60 {
        format!("Updating in {} minutes", seconds.div_ceil(60))
    } else {
        format!("Updating in {seconds} seconds")
    };
    json!({
        "title": title,
        "message": format!("{}\n\nThis update starts automatically when the timer reaches zero.", app_list(apps)),
        "icon": "SF=arrow.triangle.2.circlepath",
        "button1text": "Update now",
        "timer": seconds.to_string()
    })
}

pub fn progress_json(title: &str, message: &str) -> Value {
    json!({
        "title": title,
        "message": message,
        "icon": "SF=arrow.triangle.2.circlepath",
        "progress": "0",
        "progresstext": "Starting...",
        "button1text": "none",
        "timer": "600"
    })
}

fn app_list(apps: &[PromptApp]) -> String {
    let lines = apps
        .iter()
        .map(|app| {
            let installed = app.installed.as_deref().unwrap_or("not installed");
            let latest = app.latest.as_deref().unwrap_or("unknown");
            format!("- **{}**: {installed} → {latest}", app.name)
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("The following updates are available:\n\n{lines}")
}

pub fn parse_prompt_exit(code: i32) -> PromptChoice {
    match code {
        0 => PromptChoice::UpdateNow,
        2 => PromptChoice::Defer,
        10 => PromptChoice::DeferHour,
        _ => PromptChoice::Cancelled,
    }
}

pub fn parse_defer_exit(code: i32) -> Option<DeferChoice> {
    match code {
        0 => Some(DeferChoice::Hour),
        2 => Some(DeferChoice::FourHours),
        3 => Some(DeferChoice::Tomorrow),
        10 => Some(DeferChoice::Hour),
        _ => None,
    }
}

pub fn countdown_proceeds(code: i32) -> bool {
    // 4 is swiftDialog 3's timer code; 20 is the value the PoC spec documents.
    matches!(code, 0 | 4 | 10 | 20)
}

fn dialog_dir() -> Result<PathBuf> {
    let dir = crate::cache_dir()?.join("dialog");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

fn dialog_binary() -> Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("PATCH_ENGINE_DIALOG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!("PATCH_ENGINE_DIALOG={}: not a file", path.display()).into());
    }
    for candidate in [
        "/usr/local/bin/dialog",
        "/Library/Application Support/Dialog/Dialog.app/Contents/MacOS/Dialog",
    ] {
        let path = Path::new(candidate);
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
    }
    Err(
        "swiftDialog not found; install it at /usr/local/bin/dialog or set PATCH_ENGINE_DIALOG"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<PromptApp> {
        vec![
            PromptApp {
                name: "Slack".into(),
                installed: Some("4.0.0".into()),
                latest: Some("4.1.0".into()),
            },
            PromptApp {
                name: "Cursor".into(),
                installed: None,
                latest: Some("0.50.0".into()),
            },
        ]
    }

    #[test]
    fn prompt_lists_apps_and_deferrals() {
        let value = prompt_json(&apps(), 2);
        let message = value["message"].as_str().unwrap();
        assert!(message.contains("Slack"));
        assert!(message.contains("not installed"));
        assert!(message.contains("Deferrals left: 2"));
        assert_eq!(value["button1text"], "Update now");
        assert_eq!(value["button2text"], "Defer");
    }

    #[test]
    fn defer_prompt_has_three_choices() {
        let value = defer_json();
        assert_eq!(value["button1text"], "1 hour");
        assert_eq!(value["button2text"], "4 hours");
        assert_eq!(value["infobuttontext"], "Tomorrow");
    }

    #[test]
    fn countdown_has_a_timer() {
        let value = countdown_json(&apps(), 300);
        assert_eq!(value["timer"], "300");
        assert!(value["title"].as_str().unwrap().contains("minutes"));
    }

    #[test]
    fn maps_exit_codes() {
        assert_eq!(parse_prompt_exit(0), PromptChoice::UpdateNow);
        assert_eq!(parse_prompt_exit(2), PromptChoice::Defer);
        assert_eq!(parse_prompt_exit(10), PromptChoice::DeferHour);
        assert_eq!(parse_prompt_exit(1), PromptChoice::Cancelled);
        assert_eq!(parse_defer_exit(0), Some(DeferChoice::Hour));
        assert_eq!(parse_defer_exit(2), Some(DeferChoice::FourHours));
        assert_eq!(parse_defer_exit(3), Some(DeferChoice::Tomorrow));
        assert_eq!(parse_defer_exit(10), Some(DeferChoice::Hour));
        assert_eq!(parse_defer_exit(1), None);
        assert!(countdown_proceeds(4));
        assert!(countdown_proceeds(20));
        assert!(!countdown_proceeds(2));
    }
}
