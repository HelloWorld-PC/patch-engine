//! Jamf configuration profile: policy values, allowed apps and catalog URL.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use patch_engine_core::check::{CheckRow, CheckStatus};
use patch_engine_core::{App, PolicyConfig, PolicyOverride, Result};

/// Managed profile domain.
pub const DOMAIN: &str = "com.helloworldpc.patch-engine";

/// Default fleet check interval when the profile does not set one.
pub const DEFAULT_CHECK_INTERVAL_HOURS: u32 = 4;

/// Smallest accepted fleet check interval.
pub const MIN_CHECK_INTERVAL_HOURS: u32 = 1;

/// Largest accepted fleet check interval.
pub const MAX_CHECK_INTERVAL_HOURS: u32 = 24;

/// Values delivered by the profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub policy: PolicyConfig,
    pub allowed_apps: Option<Vec<String>>,
    pub blocked_apps: Option<Vec<String>>,
    pub app_overrides: Option<BTreeMap<String, PolicyOverride>>,
    pub catalog_url: Option<String>,
    /// Public key for a per-environment signed catalog.
    pub catalog_public_key: Option<String>,
    /// Managed fleet check interval in hours. Only the managed profile sets it.
    pub check_interval_hours: u32,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            policy: PolicyConfig::default(),
            allowed_apps: None,
            blocked_apps: None,
            app_overrides: None,
            catalog_url: None,
            catalog_public_key: None,
            check_interval_hours: DEFAULT_CHECK_INTERVAL_HOURS,
        }
    }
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
        let app_overrides = app_override_map(dict)?;
        let catalog_url = match dict.get("catalog_url") {
            None => None,
            Some(value) => Some(
                value
                    .as_string()
                    .ok_or("profile catalog_url must be a string")?
                    .to_string(),
            ),
        };
        let catalog_public_key = match dict.get("catalog_public_key") {
            None => None,
            Some(value) => Some(
                value
                    .as_string()
                    .ok_or("profile catalog_public_key must be a string")?
                    .to_string(),
            ),
        };
        let check_interval_hours = check_interval(dict);

        Ok(Self {
            policy,
            allowed_apps,
            blocked_apps,
            app_overrides,
            catalog_url,
            catalog_public_key,
            check_interval_hours,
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

    /// Effective policy for an app id or display name.
    pub fn policy_for_id_name(&self, id: &str, name: &str, base: &PolicyConfig) -> PolicyConfig {
        self.app_overrides
            .as_ref()
            .and_then(|overrides| {
                overrides
                    .iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(id) || key.eq_ignore_ascii_case(name))
                    .map(|(_, policy)| policy)
            })
            .map(|policy| policy.apply_to(base))
            .unwrap_or(*base)
    }

    /// Effective policy for a catalog app.
    pub fn policy_for(&self, app: &App, base: &PolicyConfig) -> PolicyConfig {
        self.policy_for_id_name(&app.id, &app.name, base)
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

fn app_override_map(dict: &plist::Dictionary) -> Result<Option<BTreeMap<String, PolicyOverride>>> {
    let Some(value) = dict.get("app_overrides") else {
        return Ok(None);
    };
    let entries = value
        .as_dictionary()
        .ok_or("profile app_overrides must be a dictionary")?;
    let mut overrides = BTreeMap::new();
    let mut seen = HashSet::new();
    for (app, value) in entries {
        let app = app.trim();
        if app.is_empty() {
            return Err("profile app_overrides must not contain an empty app key".into());
        }
        if !seen.insert(app.to_lowercase()) {
            return Err(format!("profile app_overrides has duplicate key {app}").into());
        }
        let values = value
            .as_dictionary()
            .ok_or_else(|| format!("profile app_overrides.{app} must be a dictionary"))?;
        let mut policy = PolicyOverride::default();
        for (key, value) in values {
            match key.as_str() {
                "deferrals" => {
                    let value = value.as_unsigned_integer().ok_or_else(|| {
                        format!("profile app_overrides.{app}.deferrals must be an unsigned integer")
                    })?;
                    policy.max_deferrals = Some(u32::try_from(value).map_err(|_| {
                        format!("profile app_overrides.{app}.deferrals is too large")
                    })?);
                }
                "deadline_days" => {
                    let value = value.as_signed_integer().ok_or_else(|| {
                        format!("profile app_overrides.{app}.deadline_days must be an integer")
                    })?;
                    if value < 0 {
                        return Err(format!(
                            "profile app_overrides.{app}.deadline_days must be zero or greater"
                        )
                        .into());
                    }
                    policy.deadline_days = Some(value);
                }
                "countdown_minutes" => {
                    let value = value
                        .as_unsigned_integer()
                        .ok_or_else(|| format!("profile app_overrides.{app}.countdown_minutes must be an unsigned integer"))?;
                    policy.countdown_seconds = Some(value.saturating_mul(60).max(1));
                }
                "quiet_hours_start" => {
                    let value = value
                        .as_unsigned_integer()
                        .ok_or_else(|| format!("profile app_overrides.{app}.quiet_hours_start must be an unsigned integer"))?;
                    policy.quiet_start_hour = Some(hour(
                        value,
                        &format!("app_overrides.{app}.quiet_hours_start"),
                    )?);
                }
                "quiet_hours_end" => {
                    let value = value
                        .as_unsigned_integer()
                        .ok_or_else(|| format!("profile app_overrides.{app}.quiet_hours_end must be an unsigned integer"))?;
                    policy.quiet_end_hour = Some(hour(
                        value,
                        &format!("app_overrides.{app}.quiet_hours_end"),
                    )?);
                }
                other => {
                    return Err(
                        format!("profile app_overrides.{app}.{other} is not supported").into(),
                    );
                }
            }
        }
        overrides.insert(app.to_string(), policy);
    }
    Ok(Some(overrides))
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

/// Read the managed check interval, falling back to four hours with a warning.
///
/// The profile is the only source. There is no user or environment override, so
/// a managed fleet cannot be slowed down by a local file.
fn check_interval(dict: &plist::Dictionary) -> u32 {
    let Some(value) = dict.get("check_interval_hours") else {
        return DEFAULT_CHECK_INTERVAL_HOURS;
    };
    let hours = value.as_unsigned_integer();
    match hours {
        Some(hours)
            if (MIN_CHECK_INTERVAL_HOURS as u64..=MAX_CHECK_INTERVAL_HOURS as u64)
                .contains(&hours) =>
        {
            hours as u32
        }
        Some(hours) => {
            tracing::warn!(
                value = hours,
                "profile check_interval_hours must be between {MIN_CHECK_INTERVAL_HOURS} and {MAX_CHECK_INTERVAL_HOURS}; using {DEFAULT_CHECK_INTERVAL_HOURS} hours"
            );
            DEFAULT_CHECK_INTERVAL_HOURS
        }
        None => {
            tracing::warn!(
                "profile check_interval_hours must be an integer between {MIN_CHECK_INTERVAL_HOURS} and {MAX_CHECK_INTERVAL_HOURS}; using {DEFAULT_CHECK_INTERVAL_HOURS} hours"
            );
            DEFAULT_CHECK_INTERVAL_HOURS
        }
    }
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
        let mut overrides = plist::Dictionary::new();
        let mut slack = plist::Dictionary::new();
        slack.insert("deferrals".into(), plist::Value::from(1u64));
        slack.insert("deadline_days".into(), plist::Value::from(2i64));
        slack.insert("countdown_minutes".into(), plist::Value::from(1u64));
        slack.insert("quiet_hours_start".into(), plist::Value::from(22u64));
        slack.insert("quiet_hours_end".into(), plist::Value::from(6u64));
        overrides.insert("slack".into(), plist::Value::Dictionary(slack));
        dict.insert("app_overrides".into(), plist::Value::Dictionary(overrides));
        dict.insert(
            "catalog_url".into(),
            plist::Value::from("https://example.com/catalog.json"),
        );
        dict.insert(
            "catalog_public_key".into(),
            plist::Value::from(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            ),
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
        assert_eq!(profile.check_interval_hours, DEFAULT_CHECK_INTERVAL_HOURS);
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
        assert_eq!(
            profile.catalog_public_key.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let override_policy = profile
            .app_overrides
            .as_ref()
            .and_then(|overrides| overrides.get("slack"))
            .unwrap();
        assert_eq!(override_policy.max_deferrals, Some(1));
        assert_eq!(override_policy.deadline_days, Some(2));
        assert_eq!(override_policy.countdown_seconds, Some(60));
        assert_eq!(override_policy.quiet_start_hour, Some(22));
        assert_eq!(override_policy.quiet_end_hour, Some(6));
    }

    #[test]
    fn an_override_changes_only_its_app() {
        let profile = Profile {
            app_overrides: Some(BTreeMap::from([(
                "slack".into(),
                PolicyOverride {
                    max_deferrals: Some(1),
                    ..PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let base = PolicyConfig::default();
        let slack = profile.policy_for(&app("slack", "Slack"), &base);
        let chrome = profile.policy_for(&app("chrome", "Google Chrome"), &base);
        assert_eq!(slack.max_deferrals, 1);
        assert_eq!(chrome.max_deferrals, base.max_deferrals);
        assert_eq!(chrome.deadline_days, base.deadline_days);
    }

    #[test]
    fn matches_overrides_by_name_only_and_case_insensitively() {
        let profile = Profile {
            app_overrides: Some(BTreeMap::from([(
                "Slack".into(),
                PolicyOverride {
                    max_deferrals: Some(1),
                    ..PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let base = PolicyConfig::default();
        let by_name = profile.policy_for(&app("com.tinyspeck.slackmacgap", "Slack"), &base);
        assert_eq!(by_name.max_deferrals, 1);

        let profile = Profile {
            app_overrides: Some(BTreeMap::from([(
                "SLACK".into(),
                PolicyOverride {
                    max_deferrals: Some(2),
                    ..PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let by_id = profile.policy_for(&app("slack", "Slack for Enterprise"), &base);
        let by_name = profile.policy_for(&app("com.tinyspeck.slackmacgap", "slack"), &base);
        assert_eq!(by_id.max_deferrals, 2);
        assert_eq!(by_name.max_deferrals, 2);
    }

    #[test]
    fn zero_countdown_minutes_clamps_to_one_second() {
        let mut dict = plist::Dictionary::new();
        dict.insert("countdown_minutes".into(), plist::Value::from(0u64));
        let mut slack = plist::Dictionary::new();
        slack.insert("countdown_minutes".into(), plist::Value::from(0u64));
        let mut overrides = plist::Dictionary::new();
        overrides.insert("slack".into(), plist::Value::Dictionary(slack));
        dict.insert("app_overrides".into(), plist::Value::Dictionary(overrides));
        let profile = Profile::from_value(&plist::Value::Dictionary(dict)).unwrap();
        assert_eq!(profile.policy.countdown_seconds, 1);
        assert_eq!(
            profile
                .app_overrides
                .as_ref()
                .and_then(|overrides| overrides.get("slack"))
                .and_then(|policy| policy.countdown_seconds),
            Some(1)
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
    fn check_interval_defaults_to_four_and_accepts_one_to_24() {
        let mut dict = plist::Dictionary::new();
        let profile = Profile::from_value(&plist::Value::Dictionary(dict.clone())).unwrap();
        assert_eq!(profile.check_interval_hours, DEFAULT_CHECK_INTERVAL_HOURS);
        assert_eq!(
            Profile::default().check_interval_hours,
            DEFAULT_CHECK_INTERVAL_HOURS
        );

        for hours in [
            MIN_CHECK_INTERVAL_HOURS as u64,
            MAX_CHECK_INTERVAL_HOURS as u64,
        ] {
            dict.insert("check_interval_hours".into(), plist::Value::from(hours));
            let profile = Profile::from_value(&plist::Value::Dictionary(dict.clone())).unwrap();
            assert_eq!(profile.check_interval_hours, hours as u32);
        }
    }

    #[test]
    fn invalid_check_intervals_fall_back_to_four() {
        for value in [
            plist::Value::from(0u64),
            plist::Value::from(25u64),
            plist::Value::from(1.5f64),
            plist::Value::from("hourly"),
        ] {
            let mut dict = plist::Dictionary::new();
            dict.insert("check_interval_hours".into(), value);
            let profile = Profile::from_value(&plist::Value::Dictionary(dict)).unwrap();
            assert_eq!(profile.check_interval_hours, DEFAULT_CHECK_INTERVAL_HOURS);
        }
    }

    #[test]
    fn missing_keys_keep_defaults() {
        let profile =
            Profile::from_value(&plist::Value::Dictionary(plist::Dictionary::new())).unwrap();
        assert_eq!(profile.policy, PolicyConfig::default());
        assert!(profile.allowed_apps.is_none());
        assert!(profile.blocked_apps.is_none());
        assert!(profile.app_overrides.is_none());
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

        let mut overrides = plist::Dictionary::new();
        let mut slack = plist::Dictionary::new();
        slack.insert("unknown".into(), plist::Value::from(1u64));
        overrides.insert("slack".into(), plist::Value::Dictionary(slack));
        let mut dict = plist::Dictionary::new();
        dict.insert("app_overrides".into(), plist::Value::Dictionary(overrides));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut overrides = plist::Dictionary::new();
        let mut slack = plist::Dictionary::new();
        slack.insert("quiet_hours_start".into(), plist::Value::from(24u64));
        overrides.insert("slack".into(), plist::Value::Dictionary(slack));
        let mut dict = plist::Dictionary::new();
        dict.insert("app_overrides".into(), plist::Value::Dictionary(overrides));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut overrides = plist::Dictionary::new();
        let mut slack = plist::Dictionary::new();
        slack.insert("deadline_days".into(), plist::Value::from(-1i64));
        overrides.insert("slack".into(), plist::Value::Dictionary(slack));
        let mut dict = plist::Dictionary::new();
        dict.insert("app_overrides".into(), plist::Value::Dictionary(overrides));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());

        let mut dict = plist::Dictionary::new();
        dict.insert("app_overrides".into(), plist::Value::from("slack"));
        assert!(Profile::from_value(&plist::Value::Dictionary(dict)).is_err());
    }
}
