//! Persistent run state: deferrals, deadlines and the last run error.
//!
//! The file is written atomically so a crash cannot lose a deferral.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Result;

/// Per-app state for one pending update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppState {
    /// Display name, stored so `status --json` does not need the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    /// Version seen at the start of the last run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_version: Option<String>,
    /// Latest version seen at the start of the last run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    /// Unix time of the first prompt for the current update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_prompt_at: Option<i64>,
    /// How many times the user has deferred this update.
    #[serde(default)]
    pub deferrals: u32,
    /// Unix time before which the app should not be prompted again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defer_until: Option<i64>,
    /// The manager that owns this app, if another tool manages it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<String>,
    /// Last install error for this app, kept across runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// How a completed `run` ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    UpToDate,
    Installed,
    Deferred,
    Skipped,
    Failed,
}

impl RunOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UpToDate => "up_to_date",
            Self::Installed => "installed",
            Self::Deferred => "deferred",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }
}

/// One bounded history entry for a completed `run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    /// Unix time when the run finished.
    pub at: i64,
    pub outcome: RunOutcome,
    #[serde(default)]
    pub installed: u32,
    #[serde(default)]
    pub failed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// How many run records are kept.
pub const HISTORY_LIMIT: usize = 20;

/// How many outcomes are kept per app.
pub const APP_HISTORY_LIMIT: usize = 10;

/// One per-app outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppOutcome {
    Installed,
    Failed,
    Deferred,
    Skipped,
}

impl AppOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Failed => "failed",
            Self::Deferred => "deferred",
            Self::Skipped => "skipped",
        }
    }
}

/// One bounded per-app history entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppHistoryEntry {
    /// Unix time when the outcome was recorded.
    pub at: i64,
    /// Display name, stored so status does not need the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    pub outcome: AppOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// The catalog the agent last loaded successfully.
///
/// Stored in the state file so `status --json` can identify the catalog
/// without network access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogState {
    pub source: String,
    /// Full `sha256:<hex>` of the canonical manifest bytes.
    pub digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    pub schema_version: u32,
    /// Unix time when the agent loaded this catalog.
    pub loaded_at: i64,
}

/// The complete state file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// Unix time of the last completed run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<i64>,
    /// Unix time of the last successful catalog check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_check: Option<i64>,
    /// Last run-level error, such as a quiet-hours skip or a dialog failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// The last successfully loaded catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CatalogState>,
    /// State per app id.
    #[serde(default)]
    pub apps: BTreeMap<String, AppState>,
    /// The bounded history of completed runs, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<RunRecord>,
    /// Bounded per-app outcomes, oldest first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub app_history: BTreeMap<String, Vec<AppHistoryEntry>>,
}

impl State {
    /// Load the state file, treating a missing file as a fresh state.
    ///
    /// A malformed file is an error instead of being silently replaced, so a
    /// broken write cannot throw away deferrals.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| format!("{}: invalid state file: {e}", path.display()).into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("{}: {error}", path.display()).into()),
        }
    }

    /// Write the state file atomically.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("state.json");
        let temp = path.with_file_name(format!(".{file_name}.tmp"));
        let bytes = serde_json::to_vec_pretty(self)?;
        if let Err(error) = std::fs::write(&temp, bytes) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("{}: {error}", temp.display()).into());
        }
        if let Err(error) = std::fs::rename(&temp, path) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("{}: {error}", path.display()).into());
        }
        Ok(())
    }

    /// Return the state for an app, creating an empty entry if needed.
    pub fn app_mut(&mut self, id: &str) -> &mut AppState {
        self.apps.entry(id.to_string()).or_default()
    }

    /// Drop an app's state after a successful update.
    pub fn completed(&mut self, id: &str) {
        self.apps.remove(id);
    }

    /// Record a run-level error without disturbing per-app deferrals.
    pub fn fail(&mut self, error: impl Into<String>) {
        self.last_error = Some(error.into());
    }

    /// Append a run record, dropping the oldest entries past the limit.
    pub fn record_run(&mut self, record: RunRecord) {
        self.history.push(record);
        if self.history.len() > HISTORY_LIMIT {
            let excess = self.history.len() - HISTORY_LIMIT;
            self.history.drain(0..excess);
        }
    }

    /// Append a per-app outcome, dropping the oldest entries past the limit.
    pub fn record_app_outcome(&mut self, id: &str, entry: AppHistoryEntry) {
        let history = self.app_history.entry(id.to_string()).or_default();
        history.push(entry);
        if history.len() > APP_HISTORY_LIMIT {
            let excess = history.len() - APP_HISTORY_LIMIT;
            history.drain(0..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-state-{name}-{}-{stamp}.json",
            std::process::id()
        ))
    }

    #[test]
    fn history_is_bounded() {
        let mut state = State::default();
        for at in 0..(HISTORY_LIMIT as i64 + 5) {
            state.record_run(RunRecord {
                at,
                outcome: RunOutcome::UpToDate,
                installed: 0,
                failed: 0,
                detail: None,
            });
        }
        assert_eq!(state.history.len(), HISTORY_LIMIT);
        assert_eq!(state.history.first().map(|run| run.at), Some(5));
        assert_eq!(
            state.history.last().map(|run| run.at),
            Some(HISTORY_LIMIT as i64 + 4)
        );
    }

    #[test]
    fn per_app_history_is_bounded() {
        let mut state = State::default();
        for at in 0..(APP_HISTORY_LIMIT as i64 + 2) {
            state.record_app_outcome(
                "slack",
                AppHistoryEntry {
                    at,
                    app_name: Some("Slack".into()),
                    outcome: AppOutcome::Installed,
                    version: Some("1.0".into()),
                    detail: None,
                },
            );
        }
        let history = state.app_history.get("slack").unwrap();
        assert_eq!(history.len(), APP_HISTORY_LIMIT);
        assert_eq!(history.first().map(|entry| entry.at), Some(2));
    }

    #[test]
    fn history_is_kept_per_app() {
        let mut state = State::default();
        state.record_app_outcome(
            "slack",
            AppHistoryEntry {
                at: 1,
                app_name: Some("Slack".into()),
                outcome: AppOutcome::Failed,
                version: None,
                detail: Some("network".into()),
            },
        );
        state.record_app_outcome(
            "chrome",
            AppHistoryEntry {
                at: 2,
                app_name: Some("Chrome".into()),
                outcome: AppOutcome::Deferred,
                version: None,
                detail: None,
            },
        );
        assert_eq!(state.app_history["slack"].len(), 1);
        assert_eq!(state.app_history["chrome"].len(), 1);
    }

    #[test]
    fn a_missing_file_is_a_fresh_state() {
        let path = temp_path("missing");
        assert_eq!(State::load(&path).unwrap(), State::default());
        assert!(!path.exists());
    }

    #[test]
    fn old_state_without_app_history_loads() {
        let path = temp_path("old-history");
        std::fs::write(&path, r#"{"last_run":1700000000}"#).unwrap();
        let state = State::load(&path).unwrap();
        assert_eq!(state.last_run, Some(1_700_000_000));
        assert!(state.app_history.is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn round_trips_and_writes_atomically() {
        let path = temp_path("round-trip");
        let mut state = State {
            last_run: Some(1_700_000_000),
            ..State::default()
        };
        let slack = state.app_mut("slack");
        slack.first_prompt_at = Some(1_700_000_000);
        slack.deferrals = 2;
        slack.defer_until = Some(1_700_003_600);
        slack.last_error = Some("network".into());

        state.save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap(), state);
        assert!(!path
            .with_file_name(format!(
                ".{}.tmp",
                path.file_name().unwrap().to_str().unwrap()
            ))
            .exists());

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_corrupt_file_is_an_error() {
        let path = temp_path("corrupt");
        std::fs::write(&path, b"{not json").unwrap();
        assert!(State::load(&path)
            .unwrap_err()
            .to_string()
            .contains("invalid state file"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn completed_drops_the_entry() {
        let mut state = State::default();
        state.app_mut("slack").deferrals = 1;
        state.completed("slack");
        assert!(state.apps.is_empty());
    }

    #[test]
    fn a_run_error_does_not_clear_deferrals() {
        let mut state = State::default();
        state.app_mut("slack").deferrals = 2;
        state.fail("dialog failed");
        assert_eq!(state.apps["slack"].deferrals, 2);
        assert_eq!(state.last_error.as_deref(), Some("dialog failed"));
    }
}
