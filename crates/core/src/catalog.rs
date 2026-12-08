//! Catalog of apps the engine can keep up to date. One TOML file per app.

use std::path::Path;

use serde::Deserialize;

use crate::Result;

/// One catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct App {
    pub name: String,
    pub bundle_id: String,
    pub team_id: String,
    pub download_url: String,
}

/// Load every `*.toml` file in `dir`, sorted by app name.
pub fn load_dir(dir: &Path) -> Result<Vec<App>> {
    let mut apps = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "toml") {
            apps.push(toml::from_str(&std::fs::read_to_string(path)?)?);
        }
    }
    apps.sort_by(|a: &App, b: &App| a.name.cmp(&b.name));
    Ok(apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_entry() {
        let app: App = toml::from_str(
            r#"
            name = "Slack"
            bundle_id = "com.tinyspeck.slackmacgap"
            team_id = "BQR82RBBHL"
            download_url = "https://example.com/slack.dmg"
            "#,
        )
        .unwrap();
        assert_eq!(app.bundle_id, "com.tinyspeck.slackmacgap");
    }
}
