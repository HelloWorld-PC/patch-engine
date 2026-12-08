//! Blocking-process detection and polite quit/force-quit helpers.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use patch_engine_core::{App, Result};

/// Read the executable name of every running process.
pub fn running_process_names() -> Result<Vec<String>> {
    let output = Command::new("ps")
        .args(["-axo", "comm="])
        .output()
        .map_err(|e| format!("ps -axo comm=: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "ps failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(parse_process_names(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

/// Parse `ps -axo comm=` output into executable basenames.
pub fn parse_process_names(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            Path::new(line)
                .file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .map(str::to_string)
        })
        .collect()
}

/// Which of the catalog's blocking process names are running.
pub fn blocking_running(app: &App) -> Result<Vec<String>> {
    if app.blocking_processes.is_empty() {
        return Ok(Vec::new());
    }
    let running = running_process_names()?;
    Ok(matched_blocking(&app.blocking_processes, &running))
}

/// Match catalog process names against running process names, case-insensitively.
pub fn matched_blocking(blocking: &[String], running: &[String]) -> Vec<String> {
    blocking
        .iter()
        .filter(|name| {
            running
                .iter()
                .any(|process| process.eq_ignore_ascii_case(name))
        })
        .cloned()
        .collect()
}

/// Ask the app to quit, then force any blocking process that is still running.
///
/// Returns the processes that were still running at the end. A non-empty result
/// means the install should be retried on the next run.
pub fn stop_blocking_processes(app: &App) -> Result<Vec<String>> {
    let running = blocking_running(app)?;
    if running.is_empty() {
        return Ok(Vec::new());
    }

    let _ = quit_bundle(&app.bundle_id);
    for name in &running {
        let _ = Command::new("killall").args(["-TERM", name]).status();
    }
    std::thread::sleep(Duration::from_secs(3));

    let still = blocking_running(app)?;
    for name in &still {
        let _ = Command::new("killall").args(["-9", name]).status();
    }
    if !still.is_empty() {
        std::thread::sleep(Duration::from_secs(1));
    }
    blocking_running(app)
}

fn quit_bundle(bundle_id: &str) -> Result<()> {
    let escaped = bundle_id.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("tell application id \"{escaped}\" to quit");
    let _ = Command::new("osascript").args(["-e", &script]).output();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_executable_basenames() {
        let output = "\
/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder
/Applications/Google Chrome.app/Contents/MacOS/Google Chrome

";
        assert_eq!(
            parse_process_names(output),
            vec!["Finder".to_string(), "Google Chrome".to_string()]
        );
    }

    #[test]
    fn matches_blocking_names_case_insensitively() {
        let blocking = vec!["Slack".to_string(), "Cursor".to_string()];
        let running = vec!["slack".to_string(), "Finder".to_string()];
        assert_eq!(
            matched_blocking(&blocking, &running),
            vec!["Slack".to_string()]
        );
    }
}
