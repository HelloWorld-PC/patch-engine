//! Jamf configuration profile: policy values, allowed apps and catalog URL.

use std::path::PathBuf;

use patch_engine_core::check::{CheckRow, CheckStatus};
use patch_engine_core::{App, PolicyConfig, Result};

/// Managed profile domain.
pub const DOMAIN: &str = "com.helloworldpc.patch-engine";

/// Values delivered by the profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Profile {
    pub policy: PolicyConfig,
    pub allowed_apps: Option<Vec<String>>,
    pub blocked_apps: Option<Vec<String>>,
    pub catalog_url: Option<String>,
}

impl Profile {
    /// Read the managed profile, or return defaults when it is absent.
    pub fn load() -> Result<Self> {
        let path = PathBuf::from("/Library/Managed Preferences").join(format!("{DOMAIN}.plist"));
        if !path.exists() {
            return Ok(Self::default());
        }
        let value =
            plist::Value::from_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_value(&value).map_err(|e| format!("{}: {e}", path.display()).into())
    }

    /// Parse a profile value. Keys not present keep their defaults.
    pub fn from_value(value: &plist::Value) -> Result<Self> {
        let dict = value
            .as_dictionary()
            .ok_or("configuration profile is not a dictionary")?;
        let mut policy = PolicyConfig::default();

        if let Some(value) = unsigned(dict, "deferrals")? {
            policy.max_deferrals =
                u32::try_from(value).map_err(|_| "profile deferrals is too large")?;
        }
        if let Some(value) = signed(dict, "deadline_days")? {
            if value < 0 {
                return Err("profile deadline_days must be zero or greater".into());
            }
            policy.deadline_days = value;
        }
        if let Some(value) = unsigned(dict, "countdown_minutes")? {
            policy.countdown_seconds = value.saturating_mul(60).max(1);
        }
        if let Some(value) = unsigned(dict, "quiet_hours_start")? {
            policy.quiet_start_hour = hour(value, "quiet_hours_start")?;
        }
        if let Some(value) = unsigned(dict, "quiet_hours_end")? {
            policy.quiet_end_hour = hour(value, "quiet_hours_end")?;
        }

        let allowed_apps = string_array(dict, "allowed_apps")?;
        let blocked_apps = blocked_string_array(dict, "blocked_apps")?;
        let catalog_url = match dict.get("catalog_url") {
            None => None,
            Some(value) => Some(
                value
                    .as_string()
                    .ok_or("profile catalog_url must be a string")?
                    .to_string(),
            ),
        };

        Ok(Self {
            policy,
            allowed_apps,
            blocked_apps,
            catalog_url,
        })
    }

    /// Whether `allowed_apps` permits this app. A missing list allows everything.
    pub fn allows(&self, app: &App) -> bool {
        self.allowed_apps.as_ref().is_none_or(|apps| {
            apps.iter().any(|allowed| {
                allowed.eq_ignore_ascii_case(&app.id) || allowed.eq_ignore_ascii_case(&app.name)
            })
        })
    }

    /// Whether the profile blocks this app by id or display name.
    pub fn blocks(&self, app: &App) -> bool {
        self.blocks_id_name(&app.id, &app.name)
    }

    /// Case-insensitive (Unicode-aware) deny-list match by id or display name.
    pub fn blocks_id_name(&self, id: &str, name: &str) -> bool {
        self.blocked_apps.as_ref().is_some_and(|apps| {
            let id = id.to_lowercase();
            let name = name.to_lowercase();
            apps.iter().any(|blocked| {
                let blocked = blocked.to_lowercase();
                blocked == id || blocked == name
            })
        })
    }

    /// Mark every checked row that the profile blocks.
    pub fn mark_blocked(&self, rows: &mut [CheckRow]) {
        for row in rows {
            if self.blocks_id_name(&row.app_id, &row.app_name) {
                row.status = CheckStatus::Blocked;
                row.error = None;
            }
        }
    }
}

fn string_array(dict: &plist::Dictionary, key: &str) -> Result<Option<Vec<String>>> {
    match dict.get(key) {
        None => Ok(None),
        Some(value) => {
            let values = value
                .as_array()
                .ok_or_else(|| format!("profile {key} must be an array"))?;
            let mut apps = Vec::with_capacity(values.len());
            for value in values {
                let app = value
                    .as_string()
                    .ok_or_else(|| format!("profile {key} must contain only strings"))?;
                apps.push(app.to_string());
            }
            Ok(Some(apps))
        }
    }
}

fn blocked_string_array(dict: &plist::Dictionary, key: &str) -> Result<Option<Vec<String>>> {
    let Some(values) = string_array(dict, key)? else {
        return Ok(None);
    };
    let mut apps = Vec::with_capacity(values.len());
    for value in values {
        let app = value.trim();
        if app.is_empty() {
            return Err(format!("profile {key} must not contain empty entries").into());
        }
        apps.push(app.to_string());
    }
    Ok(Some(apps))
}

fn unsigned(dict: &plist::Dictionary, key: &str) -> Result<Option<u64>> {
    match dict.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_unsigned_integer()
            .map(Some)
            .ok_or_else(|| format!("profile {key} must be an unsigned integer").into()),
    }
}

fn signed(dict: &plist::Dictionary, key: &str) -> Result<Option<i64>> {
    match dict.get(key) {
        None => Ok(None),
        Some(value) => value
            .as_signed_integer()
            .map(Some)
            .ok_or_else(|| format!("profile {key} must be an integer").into()),
    }
}

fn hour(value: u64, key: &str) -> Result<u32> {
    if value > 23 {
        return Err(format!("profile {key} must be between 0 and 23").into());
    }
    Ok(value as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile_value() -> plist::Value {
        let mut dict = plist::Dictionary::new();
        dict.insert("deferrals".into(), plist::Value::from(2u64));
        dict.insert("deadline_days".into(), plist::Value::from(7i64));
        dict.insert("countdown_minutes".into(), plist::Value::from(2u64));
        dict.insert("quiet_hours_start".into(), plist::Value::from(20u64));
        dict.insert("quiet_hours_end".into(), plist::Value::from(7u64));
        dict.insert(
            "allowed_apps".into(),
            plist::Value::Array(vec![
                plist::Value::from("slack"),
                plist::Value::from("chrome"),
            ]),
        );
        dict.insert(
            "blocked_apps".into(),
            plist::Value::Array(vec![
                plist::Value::from("Brave Browser"),
                plist::Value::from("teamviewer"),
            ]),
        );
        dict.insert(
            "catalog_url".into(),
            plist::Value::from("https://example.com/catalog.json"),
        );
        plist::Value::Dictionary(dict)
    }

    #[test]
    fn parses_a_full_profile() {
        let profile = Profile::from_value(&profile_value()).unwrap();
        assert_eq!(profile.policy.max_deferrals, 2);
        assert_eq!(profile.policy.deadline_days, 7);
        assert_eq!(profile.policy.countdown_seconds, 120);
        assert_eq!(profile.policy.quiet_start_hour, 20);
        assert_eq!(profile.policy.quiet_end_hour, 7);
        assert_eq!(
            profile.allowed_apps,
            Some(vec!["slack".into(), "chrome".into()])
        );
        assert_eq!(
            profile.blocked_apps,
            Some(vec!["Brave Browser".into(), "teamviewer".into()])
        );
        assert_eq!(
            profile.catalog_url.as_deref(),
            Some("https://example.com/catalog.json")
        );
    }

    #[test]
    fn matches_blocked_apps_by_id_or_name_case_insensitively() {
        let profile = Profile {
            blocked_apps: Some(vec!["Brave Browser".into(), "teamviewer".into()]),
            ..Profile::default()
        };
        assert!(profile.blocks_id_name("brave", "BRAVE BROWSER"));
        assert!(profile.blocks_id_name("com.teamviewer.TeamViewer", "TeamViewer"));
        assert!(!profile.blocks_id_name("slack", "Slack"));
    }

    #[test]
    fn matches_blocked_names_case_insensitively_beyond_ascii() {
        let profile = Profile {
            blocked_apps: Some(vec!["Café".into()]),
            ..Profile::default()
        };
        assert!(profile.blocks_id_name("café", "CAFÉ"));
    }

    fn app(id: &str, name: &str) -> App {
        serde_json::from_str(&format!(
            r#"{{
              "id": "{id}",
              "name": "{name}",
              "bundle_id": "com.example.{id}",
              "install_path": "/Applications/{name}.app",
              "installer_type": "pkg",
              "expected_team_id": "X",
              "download_url": {{ "universal": "https://example.com/{id}.pkg" }},
              "version_source": {{ "type": "fixed_url", "url": "https://example.com/{id}.pkg" }}
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn allowed_and_blocked_both_match_but_block_wins() {
        let profile = Profile {
            allowed_apps: Some(vec!["brave".into()]),
            blocked_apps: Some(vec!["Brave Browser".into()]),
            ..Profile::default()
        };
        let app = app("brave", "Brave Browser");
        assert!(profile.allows(&app));
        assert!(profile.blocks(&app));

        let mut rows = vec![CheckRow {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            installed: Some("1.0".into()),
            latest: Some("2.0".into()),
            status: CheckStatus::Update,
            install_mode: patch_engine_core::InstallMode::Install,
            managed_by: None,
            error: None,
        }];
        profile.mark_blocked(&mut rows);
        assert_eq!(rows[0].status, CheckStatus::Blocked);
        assert!(!rows[0].needs_update());
    }

    #[test]
    fn missing_keys_keep_defaults() {
        let profile =
            Profile::from_value(&plist::Value::Dictionary(plist::Dictionary::new())).unwrap();
        assert_eq!(profile.policy, PolicyConfig::default());
        assert!(profile.allowed_apps.is_none());
        assert!(profile.blocked_apps.is_none());
        assert!(profile.catalog_url.is_none());
    }

    #[test]
    fn rejects_bad_values() {
        let mut dict = plist::Dictionary::new();
        dict.insert("deferrals".into(), plist::Value::from("two"));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert("quiet_hours_start".into(), plist::Value::from(24u64));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert("deadline_days".into(), plist::Value::from(-1i64));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert("blocked_apps".into(), plist::Value::from("brave"));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert(
            "blocked_apps".into(),
            plist::Value::Array(vec![plist::Value::from(7u64)]),
        );
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert(
            "blocked_apps".into(),
            plist::Value::Array(vec![plist::Value::from("  ")]),
        );
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());
    }
}
