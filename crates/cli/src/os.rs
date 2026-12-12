//! The macOS version the agent is running on, for `min_os` checks.

pub fn version() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}
