//! macOS adapter: installed version lookup, signature verification and
//! user-mode installers.

#[cfg(target_os = "macos")]
pub mod dialog;
#[cfg(target_os = "macos")]
pub mod helper_client;
#[cfg(target_os = "macos")]
pub mod identity;
#[cfg(target_os = "macos")]
pub mod installer;
#[cfg(target_os = "macos")]
pub mod processes;
#[cfg(target_os = "macos")]
pub mod system;

#[cfg(target_os = "macos")]
mod imp {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use patch_engine_core::version_source::{extract_leading_version, version_from_url};
    use patch_engine_core::{App, InstalledVersionKey, Result};

    /// Read the installed version from the app's `Info.plist`, the Node binary
    /// or the python.org framework, depending on the catalog entry.
    pub fn installed_version(app: &App, user_mode: bool) -> Result<Option<String>> {
        installed_version_at_command(
            &app.install_path(user_mode)?,
            app.installed_version_key,
            app.version_command.as_deref(),
        )
    }

    pub(crate) fn installed_version_at(
        app_path: &Path,
        key: InstalledVersionKey,
    ) -> Result<Option<String>> {
        installed_version_at_command(app_path, key, None)
    }

    pub(crate) fn installed_version_at_command(
        app_path: &Path,
        key: InstalledVersionKey,
        version_command: Option<&[String]>,
    ) -> Result<Option<String>> {
        match key {
            InstalledVersionKey::Short | InstalledVersionKey::Bundle => {
                plist_version(app_path, key)
            }
            InstalledVersionKey::Node => Ok(command_version(&app_path.join("bin/node"), Some("v"))
                .ok()
                .flatten()),
            InstalledVersionKey::Python => {
                if let Some(python) = python_binary(app_path) {
                    if let Ok(Some(version)) = command_version(&python, Some("Python ")) {
                        return Ok(Some(version));
                    }
                }
                plist_version(app_path, InstalledVersionKey::Short)
            }
            InstalledVersionKey::Java => java_version(app_path),
            InstalledVersionKey::Java8 => java8_version(app_path),
            InstalledVersionKey::Command => command_probe(version_command),
        }
    }

    fn plist_version(app_path: &Path, key: InstalledVersionKey) -> Result<Option<String>> {
        let info = app_path.join("Contents/Info.plist");
        if !info.exists() {
            return Ok(None);
        }

        let value =
            plist::Value::from_file(&info).map_err(|e| format!("{}: {e}", info.display()))?;
        let dict = value
            .as_dictionary()
            .ok_or_else(|| format!("{}: not a dictionary", info.display()))?;

        let keys: &[&str] = match key {
            InstalledVersionKey::Short => &["CFBundleShortVersionString", "CFBundleVersion"],
            InstalledVersionKey::Bundle => &["CFBundleVersion"],
            // Defensive: these keys are probed from their own files and the
            // Python/Java fallbacks ask for `Short`, so this arm is not reached.
            InstalledVersionKey::Node
            | InstalledVersionKey::Python
            | InstalledVersionKey::Java
            | InstalledVersionKey::Java8
            | InstalledVersionKey::Command => return Ok(None),
        };
        for key in keys {
            if let Some(version) = dict.get(key).and_then(plist::Value::as_string) {
                let version = version.trim();
                if !version.is_empty() {
                    return Ok(Some(version.to_string()));
                }
            }
        }
        Ok(None)
    }

    fn command_version(program: &Path, prefix: Option<&str>) -> Result<Option<String>> {
        if !program.is_file() {
            return Ok(None);
        }
        let output = Command::new(program)
            .arg("--version")
            .output()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        if !output.status.success() {
            return Ok(None);
        }
        Ok(parse_prefixed_version(&output.stdout, prefix)
            .or_else(|| parse_prefixed_version(&output.stderr, prefix)))
    }

    fn parse_prefixed_version(output: &[u8], prefix: Option<&str>) -> Option<String> {
        String::from_utf8_lossy(output).lines().find_map(|line| {
            let line = line.trim();
            let value = match prefix {
                Some(prefix) => line.strip_prefix(prefix)?,
                None => line,
            };
            version_from_url(value.trim()).ok()
        })
    }

    fn python_binary(app_path: &Path) -> Option<PathBuf> {
        for ancestor in app_path.ancestors() {
            let parent_is_versions = ancestor
                .parent()
                .and_then(|parent| parent.file_name())
                .and_then(|name| name.to_str())
                == Some("Versions");
            if parent_is_versions {
                let candidate = ancestor.join("bin/python3");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    fn command_probe(command: Option<&[String]>) -> Result<Option<String>> {
        let Some(command) = command else {
            return Ok(None);
        };
        let Some((program, args)) = command.split_first() else {
            return Ok(None);
        };
        if program.trim().is_empty() || !std::path::Path::new(program).is_file() {
            return Ok(None);
        }
        let output = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        if !output.status.success() {
            return Ok(None);
        }
        Ok(
            extract_leading_version(&String::from_utf8_lossy(&output.stdout))
                .or_else(|_| extract_leading_version(&String::from_utf8_lossy(&output.stderr)))
                .ok(),
        )
    }

    fn java8_version(app_path: &Path) -> Result<Option<String>> {
        let release = app_path.join("Contents/Home/release");
        if let Ok(text) = std::fs::read_to_string(&release) {
            for line in text.lines() {
                let Some(value) = line.trim().strip_prefix("JAVA_VERSION=") else {
                    continue;
                };
                let value = value.trim().trim_matches('"');
                if let Some(rest) = value.strip_prefix("1.") {
                    return Ok(Some(rest.replace('_', ".")));
                }
                if !value.is_empty() {
                    return Ok(Some(value.to_string()));
                }
            }
        }
        plist_version(app_path, InstalledVersionKey::Short)
    }

    fn java_version(app_path: &Path) -> Result<Option<String>> {
        let release = app_path.join("Contents/Home/release");
        if let Ok(text) = std::fs::read_to_string(&release) {
            for line in text.lines() {
                let Some(value) = line.trim().strip_prefix("JAVA_VERSION=") else {
                    continue;
                };
                let value = value.trim().trim_matches('"');
                if !value.is_empty() {
                    return Ok(Some(value.to_string()));
                }
            }
        }
        plist_version(app_path, InstalledVersionKey::Short)
    }

    /// Check that the app at `path` is signed by the Team ID in the catalog.
    pub fn verify_signature(path: &Path, app: &App) -> Result<bool> {
        crate::installer::verify_app(path, &app.expected_team_id)?;
        Ok(true)
    }
}

#[cfg(target_os = "macos")]
pub use dialog::{
    banner, countdown, defer_prompt, parse_defer_exit, parse_prompt_exit, progress, prompt,
    DialogSession, PromptApp, PromptChoice,
};
#[cfg(target_os = "macos")]
pub use helper_client::install_via_helper;
#[cfg(target_os = "macos")]
pub use identity::machine_identity;
#[cfg(target_os = "macos")]
pub use imp::*;
#[cfg(target_os = "macos")]
pub use installer::{
    cache_dir, install, install_root, verify_artifact, InstallOutcome, InstallSpec,
};
#[cfg(target_os = "macos")]
pub use processes::{blocking_running, stop_blocking_processes};
#[cfg(target_os = "macos")]
pub use system::{
    console_user, home_dir, prompt_suppression, state_path, state_path_for_home, support_dir,
    ConsoleUser,
};

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::imp::{installed_version_at, installed_version_at_command};
    use patch_engine_core::InstalledVersionKey;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "patch-engine-macos-{name}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn executable(path: &std::path::Path, body: &str) {
        fs::write(path, body).unwrap();
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn temp_bundle(name: &str, plist: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "patch-engine-macos-{name}-{}-{stamp}",
            std::process::id()
        ));
        let contents = root.join("Test.app/Contents");
        fs::create_dir_all(&contents).unwrap();
        fs::write(contents.join("Info.plist"), plist).unwrap();
        root
    }

    #[test]
    fn reads_the_short_version() {
        let root = temp_bundle(
            "short",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleShortVersionString</key>
  <string>1.2.3</string>
  <key>CFBundleVersion</key>
  <string>123</string>
</dict>
</plist>"#,
        );
        assert_eq!(
            installed_version_at(&root.join("Test.app"), InstalledVersionKey::Short).unwrap(),
            Some("1.2.3".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_the_bundle_version_when_requested() {
        let root = temp_bundle(
            "bundle-key",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleShortVersionString</key>
  <string>1.2.3</string>
  <key>CFBundleVersion</key>
  <string>123</string>
</dict>
</plist>"#,
        );
        assert_eq!(
            installed_version_at(&root.join("Test.app"), InstalledVersionKey::Bundle).unwrap(),
            Some("123".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn falls_back_to_the_bundle_version() {
        let root = temp_bundle(
            "bundle",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleVersion</key>
  <string>456</string>
</dict>
</plist>"#,
        );
        assert_eq!(
            installed_version_at(&root.join("Test.app"), InstalledVersionKey::Short).unwrap(),
            Some("456".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_a_missing_app_as_not_installed() {
        assert_eq!(
            installed_version_at(
                std::path::Path::new("/does/not/exist.app"),
                InstalledVersionKey::Short
            )
            .unwrap(),
            None
        );
    }

    #[test]
    fn reads_node_from_the_pkg_binary() {
        let root = temp_dir("node");
        fs::create_dir_all(root.join("bin")).unwrap();
        executable(
            &root.join("bin/node"),
            "#!/bin/sh\necho 'warning: old v0.0.0'\necho v26.14.0\n",
        );
        assert_eq!(
            installed_version_at(&root, InstalledVersionKey::Node).unwrap(),
            Some("26.14.0".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_python_from_the_framework_binary() {
        let root = temp_dir("python");
        let version = root.join("Python.framework/Versions/3.14");
        fs::create_dir_all(version.join("bin")).unwrap();
        fs::create_dir_all(version.join("Resources/Python.app")).unwrap();
        executable(
            &version.join("bin/python3"),
            "#!/bin/sh\necho 'warning: old 3.0.0'\necho 'Python 3.14.11'\n",
        );
        assert_eq!(
            installed_version_at(
                &version.join("Resources/Python.app"),
                InstalledVersionKey::Python
            )
            .unwrap(),
            Some("3.14.11".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_java8_and_normalises_the_version() {
        let root = temp_dir("java8");
        let jdk = root.join("temurin-8.jdk");
        fs::create_dir_all(jdk.join("Contents/Home")).unwrap();
        fs::write(
            jdk.join("Contents/Home/release"),
            "JAVA_VERSION=\"1.8.0_514\"\n",
        )
        .unwrap();
        assert_eq!(
            installed_version_at(&jdk, InstalledVersionKey::Java8).unwrap(),
            Some("8.0.514".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_a_command_version() {
        let root = temp_dir("command");
        let tool = root.join("tool");
        executable(
            &tool,
            "#!/bin/sh\necho 'aws-cli/2.15.0 Python/3.11.8 Darwin/25.0.0'\n",
        );
        let command = vec![tool.display().to_string(), "--version".into()];
        assert_eq!(
            installed_version_at_command(&root, InstalledVersionKey::Command, Some(&command))
                .unwrap(),
            Some("2.15.0".into())
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reads_java_from_the_release_file() {
        let root = temp_dir("java");
        let jdk = root.join("temurin-25.jdk");
        fs::create_dir_all(jdk.join("Contents/Home")).unwrap();
        fs::write(
            jdk.join("Contents/Home/release"),
            "IMPLEMENTOR=\"Eclipse Adoptium\"\nJAVA_VERSION=\"25.0.5.1\"\n",
        )
        .unwrap();
        assert_eq!(
            installed_version_at(&jdk, InstalledVersionKey::Java).unwrap(),
            Some("25.0.5.1".into())
        );
        fs::remove_dir_all(root).unwrap();
    }
}
