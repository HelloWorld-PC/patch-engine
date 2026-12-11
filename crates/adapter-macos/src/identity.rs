//! Hardware identity for fleet reports.
//!
//! The report carries a hashed hardware identifier, not the raw serial, plus
//! the hostname and OS version a control plane needs to label the device.

use std::process::Command;

use patch_engine_core::{hash_machine_id, AssetIdentity, Result};

/// Collect the identity for this Mac.
pub fn machine_identity() -> Result<AssetIdentity> {
    let ioreg =
        command_output("ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]).unwrap_or_default();
    let hardware = command_output("system_profiler", &["SPHardwareDataType"]).unwrap_or_default();

    let serial = ioreg_value(&ioreg, "IOPlatformSerialNumber")
        .or_else(|| system_profiler_value(&hardware, "Serial Number (system)"))
        .ok_or("cannot read the hardware serial number")?;

    Ok(AssetIdentity {
        machine_id: hash_machine_id(&serial),
        hostname: computer_name(),
        os: os_version(),
        serial: Some(serial),
        model: system_profiler_value(&hardware, "Model Name"),
    })
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn computer_name() -> String {
    command_output("scutil", &["--get", "ComputerName"])
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .or_else(|| {
            command_output("hostname", &[])
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "Mac".into())
}

fn os_version() -> String {
    command_output("sw_vers", &["-productVersion"])
        .map(|version| version.trim().to_string())
        .filter(|version| !version.is_empty())
        .map(|version| format!("macOS {version}"))
        .unwrap_or_else(|| "macOS unknown".into())
}

fn ioreg_value(output: &str, key: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name.trim().trim_matches('"') != key {
            return None;
        }
        let value = value.trim().trim_matches('"').trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

fn system_profiler_value(output: &str, key: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let value = line.trim().strip_prefix(key)?.strip_prefix(':')?.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_platform_serial() {
        let output = r#"
+-o IOPlatformExpertDevice  <class IOPlatformExpertDevice, id 0x100000100>
    {
      "IOPlatformSerialNumber" = "H52DT2XGHL"
      "IOPlatformUUID" = "00000000-0000-0000-0000-000000000000"
    }
"#;
        assert_eq!(
            ioreg_value(output, "IOPlatformSerialNumber").as_deref(),
            Some("H52DT2XGHL")
        );
        assert_eq!(
            ioreg_value(output, "IOPlatformUUID").as_deref(),
            Some("00000000-0000-0000-0000-000000000000")
        );
    }

    #[test]
    fn parses_the_hardware_profile() {
        let output = r#"Hardware:

    Hardware Overview:

      Model Name: MacBook Pro
      Model Identifier: MacBookPro18,3
      Serial Number (system): H52DT2XGHL
"#;
        assert_eq!(
            system_profiler_value(output, "Model Name").as_deref(),
            Some("MacBook Pro")
        );
        assert_eq!(
            system_profiler_value(output, "Serial Number (system)").as_deref(),
            Some("H52DT2XGHL")
        );
    }

    #[test]
    fn ignores_missing_values() {
        assert!(ioreg_value("", "IOPlatformSerialNumber").is_none());
        assert!(system_profiler_value("      Model Name:\n", "Model Name").is_none());
    }
}
