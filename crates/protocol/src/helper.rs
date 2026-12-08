//! Request and response types for the root helper.

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};

/// Installed-version keys understood by the engine and helper.
pub const SUPPORTED_INSTALLED_VERSION_KEYS: &[&str] = &["short", "bundle", "node", "python"];

/// The engine asks the helper to install one verified artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRequest {
    pub request_id: String,
    pub app_id: String,
    pub app_name: String,
    pub bundle_id: String,
    pub install_path: String,
    pub installer_type: String,
    #[serde(default = "default_installed_version_key")]
    pub installed_version_key: String,
    pub expected_team_id: String,
    pub artifact_path: String,
}

impl InstallRequest {
    /// Validate the request before trusting any of its paths.
    pub fn validate(&self) -> Result<(), String> {
        if self.request_id.is_empty()
            || !self
                .request_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(
                "request_id must be non-empty and contain only letters, digits, '-' or '_'".into(),
            );
        }
        for (name, value) in [
            ("app_id", &self.app_id),
            ("bundle_id", &self.bundle_id),
            ("expected_team_id", &self.expected_team_id),
        ] {
            if value.trim().is_empty() {
                return Err(format!("{name} is empty"));
            }
        }
        if !self.install_path.starts_with("/Applications/") {
            return Err("install_path must be under /Applications/".into());
        }
        if Path::new(&self.install_path)
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err("install_path must not contain '..'".into());
        }
        if !Path::new(&self.artifact_path).is_absolute() {
            return Err("artifact_path must be absolute".into());
        }
        match self.installer_type.as_str() {
            "dmg" | "pkg" | "zip" | "pkg_in_dmg" => {}
            other => return Err(format!("unsupported installer_type {other:?}")),
        }
        if !SUPPORTED_INSTALLED_VERSION_KEYS.contains(&self.installed_version_key.as_str()) {
            return Err(format!(
                "unsupported installed_version_key {:?}",
                self.installed_version_key
            ));
        }
        Ok(())
    }
}

fn default_installed_version_key() -> String {
    "short".into()
}

/// The helper's reply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallResponse {
    pub request_id: String,
    pub ok: bool,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_path: Option<String>,
}

impl InstallResponse {
    pub fn success(
        request_id: impl Into<String>,
        message: impl Into<String>,
        installed_path: Option<String>,
    ) -> Self {
        Self {
            request_id: request_id.into(),
            ok: true,
            message: message.into(),
            installed_path,
        }
    }

    pub fn failure(request_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            request_id: request_id.into(),
            ok: false,
            message: message.into(),
            installed_path: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request() -> InstallRequest {
        InstallRequest {
            request_id: "42-123".into(),
            app_id: "slack".into(),
            app_name: "Slack".into(),
            bundle_id: "com.tinyspeck.slackmacgap".into(),
            install_path: "/Applications/Slack.app".into(),
            installer_type: "pkg".into(),
            installed_version_key: "short".into(),
            expected_team_id: "BQR82RBBHL".into(),
            artifact_path: "/Users/me/Library/Caches/patch-engine/slack.pkg".into(),
        }
    }

    #[test]
    fn round_trips() {
        let request = sample_request();
        request.validate().unwrap();
        let json = serde_json::to_string(&request).unwrap();
        assert_eq!(
            serde_json::from_str::<InstallRequest>(&json).unwrap(),
            request
        );

        let response = InstallResponse::success(
            "42-123",
            "installed",
            Some("/Applications/Slack.app".into()),
        );
        let json = serde_json::to_string(&response).unwrap();
        assert_eq!(
            serde_json::from_str::<InstallResponse>(&json).unwrap(),
            response
        );
    }

    #[test]
    fn rejects_bad_paths() {
        let mut request = sample_request();
        request.install_path = "/Applications/../Evil.app".into();
        assert!(request.validate().is_err());

        let mut request = sample_request();
        request.install_path = "/Library/Slack.app".into();
        assert!(request.validate().is_err());

        let mut request = sample_request();
        request.artifact_path = "relative.pkg".into();
        assert!(request.validate().is_err());
    }

    #[test]
    fn rejects_bad_request_ids_and_types() {
        let mut request = sample_request();
        request.request_id = "../escape".into();
        assert!(request.validate().is_err());

        let mut request = sample_request();
        request.installer_type = "tar".into();
        assert!(request.validate().is_err());

        let mut request = sample_request();
        request.installed_version_key = "chromium".into();
        assert!(request.validate().is_err());

        for key in SUPPORTED_INSTALLED_VERSION_KEYS {
            let mut request = sample_request();
            request.installed_version_key = (*key).into();
            request.validate().unwrap();
        }
    }
}
