//! macOS adapter: installed version lookup, signature verification and
//! user-mode installers.

#[cfg(target_os = "macos")]
pub mod dialog;
#[cfg(target_os = "macos")]
pub mod helper_client;
#[cfg(target_os = "macos")]
pub mod installer;
#[cfg(target_os = "macos")]
pub mod processes;
#[cfg(target_os = "macos")]
pub mod system;

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;

    use patch_engine_core::{App, InstalledVersionKey, Result};

    /// Read the installed version from the app's `Info.plist`.
    ///
    /// `short` prefers `CFBundleShortVersionString` and falls back to
    /// `CFBundleVersion` only when the short version is missing. `bundle`
    /// compares against `CFBundleVersion`, for feeds that publish a build
    /// number. The catalog's `version_source` must resolve the same scheme.
    pub fn installed_version(app: &App, user_mode: bool) -> Result<Option<String>> {
        installed_version_at(&app.install_path(user_mode)?, app.installed_version_key)
    }

    pub(crate) fn installed_version_at(
        app_path: &Path,
        key: InstalledVersionKey,
    ) -> Result<Option<String>> {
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
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::imp::installed_version_at;
    use patch_engine_core::InstalledVersionKey;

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
}
