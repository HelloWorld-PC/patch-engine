//! Catalog of apps the engine can keep up to date. One TOML file per app.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

/// One catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub bundle_id: String,
    pub install_path: String,
    /// Where the latest version comes from. Managed entries have no source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_source: Option<VersionSource>,
    #[serde(default)]
    pub download_url: DownloadUrls,
    #[serde(default)]
    pub installer_type: InstallerType,
    /// Whether the app may be installed when absent. Defaults to `install`.
    #[serde(default, skip_serializing_if = "is_install_mode_default")]
    pub install_mode: InstallMode,
    /// A manager that owns this app. Managed entries are never installed or updated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<ManagedBy>,
    #[serde(default)]
    pub expected_team_id: String,
    /// Which Info.plist version to compare. Defaults to the short version.
    #[serde(default, skip_serializing_if = "is_short_installed_version")]
    pub installed_version_key: InstalledVersionKey,
    /// Command and arguments used by `installed_version_key = "command"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default)]
    pub blocking_processes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_os: Option<String>,
}

impl App {
    /// Basic sanity checks for an entry loaded from TOML.
    pub fn validate(&self) -> Result<()> {
        if self.id.trim().is_empty() {
            return Err("catalog entry has an empty id".into());
        }
        if self.name.trim().is_empty() {
            return Err(format!("{}: name is empty", self.id).into());
        }
        if self.bundle_id.trim().is_empty() {
            return Err(format!("{}: bundle_id is empty", self.id).into());
        }
        if !self.install_path.starts_with('/') {
            return Err(format!("{}: install_path must be absolute", self.id).into());
        }
        if Path::new(&self.install_path)
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(format!("{}: install_path must not contain '..'", self.id).into());
        }
        if self.managed_by.is_none() && self.expected_team_id.trim().is_empty() {
            return Err(format!("{}: expected_team_id is empty", self.id).into());
        }
        if self.managed_by.is_none() && self.download_url.is_empty() {
            return Err(format!("{}: at least one download_url is required", self.id).into());
        }
        if let Some(sha256) = &self.sha256 {
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("{}: sha256 must be 64 hex characters", self.id).into());
            }
        }
        if self.installed_version_key == InstalledVersionKey::Command
            && self
                .version_command
                .as_ref()
                .is_none_or(|command| command.is_empty() || command[0].trim().is_empty())
        {
            return Err(format!(
                "{}: version_command is required for installed_version_key = \"command\"",
                self.id
            )
            .into());
        }
        if let Some(version_source) = &self.version_source {
            if let VersionSource::SparkleFeed {
                prefer_build_version,
                ..
            } = version_source
            {
                let paired = matches!(
                    (prefer_build_version, self.installed_version_key),
                    (true, InstalledVersionKey::Bundle) | (false, InstalledVersionKey::Short)
                );
                if !paired {
                    return Err(format!(
                        "{}: sparkle prefer_build_version and installed_version_key must agree",
                        self.id
                    )
                    .into());
                }
            }
            version_source.validate(&self.id)?;
        } else if self.managed_by.is_none() {
            return Err(format!("{}: version_source is required", self.id).into());
        }
        Ok(())
    }

    /// Where the app lives, optionally under the user's home in no-root mode.
    ///
    /// User mode fails closed when `HOME` is unset, and only maps paths under
    /// `/Applications/` into `~/Applications/`. It never falls back to a
    /// system path.
    pub fn install_path(&self, user_mode: bool) -> Result<PathBuf> {
        self.install_path_with_home(user_mode, std::env::var_os("HOME").map(PathBuf::from))
    }

    fn install_path_with_home(&self, user_mode: bool, home: Option<PathBuf>) -> Result<PathBuf> {
        if !user_mode {
            return Ok(PathBuf::from(&self.install_path));
        }

        let home = home.ok_or_else(|| {
            format!(
                "{}: HOME is not set; user mode cannot resolve ~/Applications",
                self.id
            )
        })?;
        let rest = self.install_path.strip_prefix("/Applications/").ok_or_else(|| {
            format!(
                "{}: install_path {} is not under /Applications, so it cannot be mapped to ~/Applications",
                self.id, self.install_path
            )
        })?;
        Ok(home.join("Applications").join(rest))
    }
}

/// Which Info.plist version scheme the catalog compares against.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstalledVersionKey {
    /// `CFBundleShortVersionString`, falling back to `CFBundleVersion`.
    #[default]
    Short,
    /// `CFBundleVersion`, for feeds that publish a build number.
    Bundle,
    /// `/usr/local/bin/node --version`, for the Node pkg layout.
    Node,
    /// `.../Versions/3.x/bin/python3 --version`, for python.org frameworks.
    Python,
    /// `Contents/Home/release`, for Temurin JDK pkg installs.
    Java,
    /// `Contents/Home/release`, normalised from `1.8.0_514` to `8.0.514`.
    Java8,
    /// Run `version_command` and read the first dotted version from its output.
    Command,
}

impl InstalledVersionKey {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Bundle => "bundle",
            Self::Node => "node",
            Self::Python => "python",
            Self::Java => "java",
            Self::Java8 => "java8",
            Self::Command => "command",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let key = match value {
            "short" => Self::Short,
            "bundle" => Self::Bundle,
            "node" => Self::Node,
            "python" => Self::Python,
            "java" => Self::Java,
            "java8" => Self::Java8,
            "command" => Self::Command,
            _ => return None,
        };
        patch_engine_protocol::helper::SUPPORTED_INSTALLED_VERSION_KEYS
            .contains(&key.as_str())
            .then_some(key)
    }
}

/// The supported installer shapes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallerType {
    Dmg,
    #[default]
    Pkg,
    Zip,
    PkgInDmg,
}

impl InstallerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Dmg => "dmg",
            Self::Pkg => "pkg",
            Self::Zip => "zip",
            Self::PkgInDmg => "pkg_in_dmg",
        }
    }
}

/// Who owns an app that patch-engine must not install or update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedBy {
    Mdm,
    AppStore,
    Softwareupdate,
}

impl ManagedBy {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mdm => "mdm",
            Self::AppStore => "app_store",
            Self::Softwareupdate => "softwareupdate",
        }
    }
}

/// Whether a catalog app may be installed on a Mac that does not have it.
///
/// `update_only` entries are updated when present but never installed on a
/// clean Mac. This models the "allowed only where already installed" class in
/// an IT app matrix.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    /// Install when absent, update when present.
    #[default]
    Install,
    /// Update when present, never install when absent.
    UpdateOnly,
}

impl InstallMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::UpdateOnly => "update_only",
        }
    }
}

/// Download URLs, one per architecture. `universal` is the fallback.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadUrls {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arm64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x86_64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub universal: Option<String>,
}

impl DownloadUrls {
    /// Pick the best URL for an architecture such as `arm64` or `x86_64`.
    pub fn for_arch(&self, arch: &str) -> Option<&str> {
        match arch {
            "arm64" | "aarch64" => {
                non_empty(self.arm64.as_deref()).or_else(|| non_empty(self.universal.as_deref()))
            }
            "x86_64" | "x64" => {
                non_empty(self.x86_64.as_deref()).or_else(|| non_empty(self.universal.as_deref()))
            }
            _ => non_empty(self.universal.as_deref()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.arm64
            .as_deref()
            .is_none_or(|url| url.trim().is_empty())
            && self
                .x86_64
                .as_deref()
                .is_none_or(|url| url.trim().is_empty())
            && self
                .universal
                .as_deref()
                .is_none_or(|url| url.trim().is_empty())
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|url| !url.trim().is_empty())
}

fn is_short_installed_version(value: &InstalledVersionKey) -> bool {
    *value == InstalledVersionKey::Short
}

fn is_install_mode_default(value: &InstallMode) -> bool {
    *value == InstallMode::Install
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Where the latest version comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VersionSource {
    /// Fetch JSON and read a string at a JSON Pointer such as `/current/version`.
    VendorJson {
        url: String,
        #[serde(default)]
        json_pointer: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        method: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        /// Extract the first dotted numeric version from the JSON value.
        ///
        /// Some vendors publish `9.6.0,46406` or `4.42,2026-12`. This keeps the
        /// comparable version and drops the build suffix.
        #[serde(default, skip_serializing_if = "is_false")]
        leading_version: bool,
    },
    /// Read the first item of a Sparkle appcast.
    SparkleFeed {
        url: String,
        /// Prefer `sparkle:version` (a build number) over the short version.
        #[serde(default, skip_serializing_if = "is_false")]
        prefer_build_version: bool,
    },
    /// Follow no redirects and read the version from a header, `Location` by default.
    RedirectHeader {
        url: String,
        #[serde(default = "default_location_header")]
        header: String,
    },
    /// The version is part of a fixed URL.
    FixedUrl { url: String },
    /// A version pinned by the publisher, with no network request.
    FixedVersion { version: String },
}

impl VersionSource {
    fn validate(&self, app_id: &str) -> Result<()> {
        let url = match self {
            Self::VendorJson {
                url,
                json_pointer,
                method,
                body,
                leading_version: _,
            } => {
                if !json_pointer.is_empty() && !json_pointer.starts_with('/') {
                    return Err(
                        format!("{app_id}: vendor_json json_pointer must start with '/'").into(),
                    );
                }
                if let Some(method) = method {
                    match method.to_ascii_lowercase().as_str() {
                        "get" | "post" => {}
                        other => {
                            return Err(format!(
                                "{app_id}: vendor_json method must be get or post, got {other:?}"
                            )
                            .into())
                        }
                    }
                }
                if method
                    .as_deref()
                    .is_some_and(|method| method.eq_ignore_ascii_case("post"))
                    && body.as_deref().is_none_or(|body| body.trim().is_empty())
                {
                    return Err(format!("{app_id}: vendor_json POST requires a body").into());
                }
                if body.is_some()
                    && !method
                        .as_deref()
                        .is_some_and(|method| method.eq_ignore_ascii_case("post"))
                {
                    return Err(
                        format!("{app_id}: vendor_json body requires method = \"post\"").into(),
                    );
                }
                url
            }
            Self::SparkleFeed { url, .. } | Self::FixedUrl { url } => url,
            Self::FixedVersion { version } => {
                if version.trim().is_empty() {
                    return Err(format!("{app_id}: fixed_version version is empty").into());
                }
                return Ok(());
            }
            Self::RedirectHeader { url, header } => {
                if header.trim().is_empty() {
                    return Err(format!("{app_id}: redirect_header header is empty").into());
                }
                url
            }
        };
        if url.trim().is_empty() {
            return Err(format!("{app_id}: version_source url is empty").into());
        }
        Ok(())
    }
}

fn default_location_header() -> String {
    "location".into()
}

/// Load every `*.toml` file in `dir`, validate it, and sort by app id.
pub fn load_dir(dir: &Path) -> Result<Vec<App>> {
    let mut apps = Vec::new();
    let mut ids = HashSet::new();

    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry?.path();
        if path.extension().is_none_or(|ext| ext != "toml") {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let app: App = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        app.validate()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !ids.insert(app.id.clone()) {
            return Err(format!("{}: duplicate app id {:?}", path.display(), app.id).into());
        }
        apps.push(app);
    }

    apps.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(apps)
}

/// A [`CatalogSource`](crate::traits::CatalogSource) backed by a directory.
#[derive(Debug, Clone)]
pub struct DirCatalog {
    pub dir: PathBuf,
}

impl crate::traits::CatalogSource for DirCatalog {
    fn apps(&self) -> Result<Vec<App>> {
        load_dir(&self.dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    const FULL_ENTRY: &str = r#"
        id = "slack"
        name = "Slack"
        bundle_id = "com.tinyspeck.slackmacgap"
        install_path = "/Applications/Slack.app"
        installer_type = "pkg"
        expected_team_id = "BQR82RBBHL"
        blocking_processes = ["Slack"]
        min_os = "15.0"

        [download_url]
        universal = "https://example.com/slack.pkg"

        [version_source]
        type = "vendor_json"
        url = "https://example.com/releases.json"
        json_pointer = "/current/version"
    "#;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-catalog-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn parses_a_full_entry() {
        let app: App = toml::from_str(FULL_ENTRY).unwrap();
        assert_eq!(app.id, "slack");
        assert_eq!(app.bundle_id, "com.tinyspeck.slackmacgap");
        assert_eq!(app.installer_type, InstallerType::Pkg);
        assert_eq!(app.install_mode, InstallMode::Install);
        assert_eq!(app.expected_team_id, "BQR82RBBHL");
        assert_eq!(app.blocking_processes, ["Slack"]);
        assert_eq!(app.min_os.as_deref(), Some("15.0"));
        assert_eq!(
            app.download_url.for_arch("arm64"),
            Some("https://example.com/slack.pkg")
        );
        assert_eq!(
            app.version_source,
            Some(VersionSource::VendorJson {
                url: "https://example.com/releases.json".into(),
                json_pointer: "/current/version".into(),
                method: None,
                body: None,
                leading_version: false,
            })
        );
    }

    #[test]
    fn parses_update_only_install_mode() {
        let entry = FULL_ENTRY.replace(
            "min_os = \"15.0\"",
            "min_os = \"15.0\"\n        install_mode = \"update_only\"",
        );
        let app: App = toml::from_str(&entry).unwrap();
        assert_eq!(app.install_mode, InstallMode::UpdateOnly);
        assert_eq!(app.install_mode.as_str(), "update_only");
        let json = serde_json::to_value(&app).unwrap();
        assert_eq!(json["install_mode"], "update_only");
    }

    #[test]
    fn parses_a_managed_entry_without_installer_fields() {
        let app: App = toml::from_str(
            r#"
            id = "pages"
            name = "Pages"
            bundle_id = "com.apple.iWork.Pages"
            install_path = "/Applications/Pages.app"
            managed_by = "app_store"
            "#,
        )
        .unwrap();
        app.validate().unwrap();
        assert_eq!(app.managed_by, Some(ManagedBy::AppStore));
        assert!(app.version_source.is_none());
        assert!(app.download_url.is_empty());
        assert_eq!(app.installer_type, InstallerType::Pkg);
        assert!(app.expected_team_id.is_empty());
        assert_eq!(app.managed_by.unwrap().as_str(), "app_store");
    }

    #[test]
    fn rejects_an_unknown_manager() {
        let entry = FULL_ENTRY.replace(
            "min_os = \"15.0\"",
            "min_os = \"15.0\"\n        managed_by = \"brew\"",
        );
        assert!(toml::from_str::<App>(&entry).is_err());
    }

    #[test]
    fn rejects_an_unknown_install_mode() {
        let entry = FULL_ENTRY.replace(
            "min_os = \"15.0\"",
            "min_os = \"15.0\"\n        install_mode = \"sometimes\"",
        );
        assert!(toml::from_str::<App>(&entry).is_err());
    }

    #[test]
    fn parses_python_and_node_version_keys() {
        assert_eq!(
            InstalledVersionKey::parse("node"),
            Some(InstalledVersionKey::Node)
        );
        assert_eq!(
            InstalledVersionKey::parse("python"),
            Some(InstalledVersionKey::Python)
        );
        assert_eq!(InstalledVersionKey::Node.as_str(), "node");
        assert_eq!(
            InstalledVersionKey::parse("java"),
            Some(InstalledVersionKey::Java)
        );
        assert_eq!(
            InstalledVersionKey::parse("java8"),
            Some(InstalledVersionKey::Java8)
        );
        assert_eq!(
            InstalledVersionKey::parse("command"),
            Some(InstalledVersionKey::Command)
        );
    }

    #[test]
    fn every_protocol_version_key_round_trips() {
        for key in patch_engine_protocol::helper::SUPPORTED_INSTALLED_VERSION_KEYS {
            let parsed = InstalledVersionKey::parse(key).unwrap();
            assert_eq!(parsed.as_str(), *key);
        }
    }

    #[test]
    fn parses_a_build_version_entry() {
        let app: App = toml::from_str(
            r#"
            id = "brave"
            name = "Brave Browser"
            bundle_id = "com.brave.Browser"
            install_path = "/Applications/Brave Browser.app"
            installer_type = "dmg"
            expected_team_id = "KL8N8XSYF4"
            installed_version_key = "bundle"

            [download_url]
            universal = "https://example.com/Brave-Browser.dmg"

            [version_source]
            type = "sparkle_feed"
            url = "https://example.com/appcast.xml"
            prefer_build_version = true
            "#,
        )
        .unwrap();

        assert_eq!(app.installed_version_key, InstalledVersionKey::Bundle);
        assert_eq!(
            app.version_source,
            Some(VersionSource::SparkleFeed {
                url: "https://example.com/appcast.xml".into(),
                prefer_build_version: true,
            })
        );
    }

    #[test]
    fn rejects_a_sparkle_version_key_mismatch() {
        let app: App = toml::from_str(
            r#"
            id = "mismatch"
            name = "Mismatch"
            bundle_id = "com.example.mismatch"
            install_path = "/Applications/Mismatch.app"
            installer_type = "dmg"
            expected_team_id = "BQR82RBBHL"
            installed_version_key = "short"

            [download_url]
            universal = "https://example.com/Mismatch.dmg"

            [version_source]
            type = "sparkle_feed"
            url = "https://example.com/appcast.xml"
            prefer_build_version = true
            "#,
        )
        .unwrap();
        assert!(app.validate().is_err());
    }

    #[test]
    fn applies_defaults_and_renames_installer_types() {
        let app: App = toml::from_str(
            r#"
            id = "arc"
            name = "Arc"
            bundle_id = "company.thebrowser.Browser"
            install_path = "/Applications/Arc.app"
            installer_type = "pkg_in_dmg"
            expected_team_id = "S6N382Y83G"

            [download_url]
            arm64 = "https://example.com/arc-arm64.dmg"

            [version_source]
            type = "redirect_header"
            url = "https://example.com/arc/latest"
            "#,
        )
        .unwrap();

        assert_eq!(app.installer_type, InstallerType::PkgInDmg);
        assert!(app.sha256.is_none());
        assert!(app.blocking_processes.is_empty());
        assert!(app.min_os.is_none());
        assert_eq!(app.download_url.for_arch("x86_64"), None);
        assert_eq!(
            app.version_source,
            Some(VersionSource::RedirectHeader {
                url: "https://example.com/arc/latest".into(),
                header: "location".into(),
            })
        );
    }

    #[test]
    fn rejects_a_relative_install_path() {
        let mut app: App = toml::from_str(FULL_ENTRY).unwrap();
        app.install_path = "Applications/Slack.app".into();
        assert!(app.validate().is_err());
    }

    #[test]
    fn rejects_a_parent_dir_install_path() {
        let mut app: App = toml::from_str(FULL_ENTRY).unwrap();
        app.install_path = "/Applications/../Evil.app".into();
        assert!(app.validate().is_err());
    }

    #[test]
    fn user_mode_install_path_fails_closed_without_home() {
        let app: App = toml::from_str(FULL_ENTRY).unwrap();
        assert!(app.install_path_with_home(true, None).is_err());

        let home = PathBuf::from("/Users/example");
        assert_eq!(
            app.install_path_with_home(true, Some(home.clone()))
                .unwrap(),
            home.join("Applications/Slack.app")
        );
        assert_eq!(
            app.install_path_with_home(false, None).unwrap(),
            PathBuf::from("/Applications/Slack.app")
        );
    }

    #[test]
    fn user_mode_rejects_a_non_applications_path() {
        let mut app: App = toml::from_str(FULL_ENTRY).unwrap();
        app.install_path = "/Library/Slack.app".into();
        assert!(app
            .install_path_with_home(true, Some(PathBuf::from("/Users/example")))
            .is_err());
    }

    #[test]
    fn rejects_a_bad_sha256() {
        let mut app: App = toml::from_str(FULL_ENTRY).unwrap();
        app.sha256 = Some("not-a-hash".into());
        assert!(app.validate().is_err());
    }

    #[test]
    fn loads_and_sorts_a_directory() {
        let dir = temp_dir("sort");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("b.toml"),
            FULL_ENTRY.replace("id = \"slack\"", "id = \"b\""),
        )
        .unwrap();
        fs::write(
            dir.join("a.toml"),
            FULL_ENTRY.replace("id = \"slack\"", "id = \"a\""),
        )
        .unwrap();
        fs::write(dir.join("README.md"), "ignored").unwrap();

        let apps = load_dir(&dir).unwrap();
        assert_eq!(
            apps.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_duplicate_ids() {
        let dir = temp_dir("duplicate");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("one.toml"), FULL_ENTRY).unwrap();
        fs::write(dir.join("two.toml"), FULL_ENTRY).unwrap();

        let error = load_dir(&dir).unwrap_err().to_string();
        assert!(error.contains("duplicate app id"));

        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn parses_leading_version_and_command_probe() {
        let entry = r#"
id = "aws-cli"
name = "AWS CLI"
bundle_id = "com.amazon.aws.cli2"
install_path = "/usr/local"
installer_type = "pkg"
expected_team_id = "94KV3E626L"
installed_version_key = "command"
version_command = ["/usr/local/bin/aws", "--version"]

[download_url]
universal = "https://example.com/aws.pkg"

[version_source]
type = "vendor_json"
url = "https://example.com/version.json"
json_pointer = "/version"
leading_version = true
"#;
        let app: App = toml::from_str(entry).unwrap();
        assert_eq!(app.installed_version_key, InstalledVersionKey::Command);
        assert_eq!(
            app.version_command.as_deref(),
            Some(&["/usr/local/bin/aws".to_string(), "--version".to_string()][..])
        );
        assert!(matches!(
            app.version_source,
            Some(VersionSource::VendorJson {
                leading_version: true,
                ..
            })
        ));
    }

    #[test]
    fn command_probe_requires_a_command() {
        let entry = r#"
id = "aws-cli"
name = "AWS CLI"
bundle_id = "com.amazon.aws.cli2"
install_path = "/usr/local"
installer_type = "pkg"
expected_team_id = "94KV3E626L"
installed_version_key = "command"

[download_url]
universal = "https://example.com/aws.pkg"

[version_source]
type = "fixed_url"
url = "https://example.com/aws.pkg"
"#;
        let app: App = toml::from_str(entry).unwrap();
        assert!(app.validate().is_err());
    }
}
