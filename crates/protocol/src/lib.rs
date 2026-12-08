//! Report format sent by the agent and read by dashboards.

pub mod helper;

use serde::{Deserialize, Serialize};

/// Outcome of a patch run for one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    UpToDate,
    UpdateAvailable,
    Deferred,
    Updated,
    Failed,
}

/// One app's state on one machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub hostname: String,
    pub app: String,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub status: Status,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let report = Report {
            hostname: "mac-01".into(),
            app: "Slack".into(),
            installed_version: Some("4.0.0".into()),
            latest_version: Some("4.1.0".into()),
            status: Status::UpdateAvailable,
        };
        let json = serde_json::to_string(&report).unwrap();
        assert_eq!(serde_json::from_str::<Report>(&json).unwrap(), report);
    }
}
