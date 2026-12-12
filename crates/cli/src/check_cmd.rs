use std::path::Path;

use patch_engine_core::{
    check::{check_apps, CheckRow, CheckStatus},
    App, Result,
};

use crate::catalog_load;

pub async fn run(
    source: &str,
    user_mode: bool,
    catalog_key: Option<&Path>,
    json: bool,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    let profile = crate::profile::Profile::load()?;
    #[cfg(target_os = "macos")]
    let profile_key = profile.catalog_public_key.as_deref();
    #[cfg(not(target_os = "macos"))]
    let profile_key: Option<&str> = None;

    let catalog = catalog_load::load(source, catalog_key, profile_key).await?;
    #[cfg(target_os = "macos")]
    record_catalog(&catalog)?;
    let manifest = &catalog.manifest;
    let fetcher = &catalog.fetcher;
    let os = crate::os::version();
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut rows = check_apps(
        &manifest.apps,
        fetcher,
        |app| installed_version(app, user_mode),
        os.as_deref(),
    )
    .await;

    #[cfg(target_os = "macos")]
    {
        profile.mark_blocked(&mut rows);
    }
    if json {
        print_json(&rows)?;
    } else {
        print_rows(&rows);
    }
    Ok(())
}

/// Remember the catalog identity so `status --json` can report it offline.
#[cfg(target_os = "macos")]
fn record_catalog(catalog: &catalog_load::LoadedCatalog) -> Result<()> {
    use patch_engine_core::State;

    let path = patch_engine_macos::state_path()?;
    let mut state = State::load(&path)?;
    let loaded_at = patch_engine_core::clock::now().timestamp().as_second();
    state.catalog = Some(catalog.state(loaded_at));
    state.save(&path)?;
    Ok(())
}

fn print_json(rows: &[CheckRow]) -> Result<()> {
    let value = json_report(rows);
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn json_report(rows: &[CheckRow]) -> serde_json::Value {
    let mut rows: Vec<&CheckRow> = rows.iter().collect();
    rows.sort_by(|a, b| {
        a.app_name
            .cmp(&b.app_name)
            .then_with(|| a.app_id.cmp(&b.app_id))
    });
    let apps = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "app_id": row.app_id,
                "app_name": row.app_name,
                "installed": row.installed,
                "latest": row.latest,
                "status": row.status.to_string(),
                "install_mode": row.install_mode.as_str(),
                "managed_by": row.managed_by.map(|manager| manager.as_str()),
                "error": row.error,
            })
        })
        .collect::<Vec<_>>();
    let count = |status: CheckStatus| rows.iter().filter(|row| row.status == status).count();
    let update_only_absent = rows
        .iter()
        .filter(|row| row.is_update_only_absent())
        .count();
    serde_json::json!({
        "apps": apps,
        "summary": {
            "update": count(CheckStatus::Update),
            "not_installed": count(CheckStatus::NotInstalled) - update_only_absent,
            "update_only_not_installed": update_only_absent,
            "blocked": count(CheckStatus::Blocked),
            "managed_elsewhere": count(CheckStatus::ManagedElsewhere),
            "unsupported_os": count(CheckStatus::UnsupportedOs),
            "up_to_date": count(CheckStatus::UpToDate),
            "error": count(CheckStatus::Error),
        }
    })
}

fn installed_version(app: &App, user_mode: bool) -> Result<Option<String>> {
    #[cfg(target_os = "macos")]
    {
        if user_mode {
            let root_path = app.install_path(false)?;
            if !root_path.starts_with("/Applications") {
                // User mode only manages app bundles under /Applications. Pkg
                // entries such as Java, Node and Python live elsewhere and are
                // not installed into ~/Applications.
                return Ok(None);
            }
        }
        patch_engine_macos::installed_version(app, user_mode)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, user_mode);
        Ok(None)
    }
}

fn print_rows(rows: &[CheckRow]) {
    let mut rows: Vec<&CheckRow> = rows.iter().collect();
    rows.sort_by(|a, b| {
        a.app_name
            .cmp(&b.app_name)
            .then_with(|| a.app_id.cmp(&b.app_id))
    });

    let name_width = rows
        .iter()
        .map(|row| row.app_name.chars().count())
        .max()
        .unwrap_or(0)
        .max("APP".len());
    let installed_width = rows
        .iter()
        .map(|row| display_version(&row.installed).chars().count())
        .max()
        .unwrap_or(0)
        .max("INSTALLED".len());
    let latest_width = rows
        .iter()
        .map(|row| display_version(&row.latest).chars().count())
        .max()
        .unwrap_or(0)
        .max("LATEST".len());

    println!(
        "{:<name_width$}  {:<installed_width$}  {:<latest_width$}  STATUS",
        "APP",
        "INSTALLED",
        "LATEST",
        name_width = name_width,
        installed_width = installed_width,
        latest_width = latest_width
    );

    for row in &rows {
        println!(
            "{:<name_width$}  {:<installed_width$}  {:<latest_width$}  {}",
            row.app_name,
            display_version(&row.installed),
            display_version(&row.latest),
            display_status(row),
            name_width = name_width,
            installed_width = installed_width,
            latest_width = latest_width
        );
    }

    for row in rows.iter().filter(|row| row.status == CheckStatus::Error) {
        if let Some(error) = &row.error {
            eprintln!("error: {}: {error}", row.app_name);
        }
    }

    for row in rows
        .iter()
        .filter(|row| row.status == CheckStatus::UnsupportedOs)
    {
        if let Some(error) = &row.error {
            eprintln!("skip: {}: {error}", row.app_name);
        }
    }

    let updates = rows
        .iter()
        .filter(|row| row.status == CheckStatus::Update)
        .count();
    let not_installed = rows
        .iter()
        .filter(|row| row.status == CheckStatus::NotInstalled && !row.is_update_only_absent())
        .count();
    let up_to_date = rows
        .iter()
        .filter(|row| row.status == CheckStatus::UpToDate)
        .count();
    let blocked = rows
        .iter()
        .filter(|row| row.status == CheckStatus::Blocked)
        .count();
    let managed = rows
        .iter()
        .filter(|row| row.status == CheckStatus::ManagedElsewhere)
        .count();
    let unsupported = rows
        .iter()
        .filter(|row| row.status == CheckStatus::UnsupportedOs)
        .count();
    let errors = rows
        .iter()
        .filter(|row| row.status == CheckStatus::Error)
        .count();

    println!();
    println!(
        "{updates} update, {not_installed} not installed, {blocked} blocked, {managed} managed elsewhere, {unsupported} unsupported OS, {up_to_date} up to date, {errors} error(s)"
    );
}

fn display_version(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}

fn display_status(row: &CheckRow) -> String {
    if row.is_update_only_absent() {
        "not installed (update only)".into()
    } else if let Some(manager) = row.managed_by {
        format!("managed elsewhere ({})", manager.as_str())
    } else {
        row.status.to_string()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use patch_engine_core::App;

    fn app(install_path: &str) -> App {
        serde_json::from_str(&format!(
            r#"{{
              "id": "x",
              "name": "X",
              "bundle_id": "com.example.x",
              "install_path": "{install_path}",
              "installer_type": "pkg",
              "expected_team_id": "X",
              "download_url": {{ "universal": "https://example.com/x.pkg" }},
              "version_source": {{ "type": "fixed_url", "url": "https://example.com/x-1.pkg" }}
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn user_mode_skips_paths_outside_applications() {
        let app = app("/usr/local");
        assert_eq!(installed_version(&app, true).unwrap(), None);
    }
}

#[cfg(test)]
mod output_tests {
    use super::*;
    use patch_engine_core::InstallMode;

    fn row(id: &str, status: CheckStatus, install_mode: InstallMode) -> CheckRow {
        CheckRow {
            app_id: id.into(),
            app_name: id.into(),
            installed: None,
            latest: Some("2.0".into()),
            status,
            install_mode,
            managed_by: None,
            error: None,
        }
    }

    #[test]
    fn update_only_absent_has_its_own_display_status() {
        let absent_update_only = row("office", CheckStatus::NotInstalled, InstallMode::UpdateOnly);
        assert_eq!(
            display_status(&absent_update_only),
            "not installed (update only)"
        );
        let absent_install = row("slack", CheckStatus::NotInstalled, InstallMode::Install);
        assert_eq!(display_status(&absent_install), "not installed");
    }

    #[test]
    fn json_summary_separates_update_only_absent_apps() {
        let rows = [
            row("office", CheckStatus::NotInstalled, InstallMode::UpdateOnly),
            row("slack", CheckStatus::NotInstalled, InstallMode::Install),
        ];
        let report = json_report(&rows);
        assert_eq!(report["summary"]["not_installed"], 1);
        assert_eq!(report["summary"]["update_only_not_installed"], 1);
        assert_eq!(report["apps"][0]["install_mode"], "update_only");
    }

    #[test]
    fn managed_apps_are_counted_and_show_their_manager() {
        let mut managed = row("pages", CheckStatus::ManagedElsewhere, InstallMode::Install);
        managed.managed_by = Some(patch_engine_core::ManagedBy::AppStore);
        let rows = [managed];
        let report = json_report(&rows);
        assert_eq!(report["summary"]["managed_elsewhere"], 1);
        assert_eq!(report["apps"][0]["managed_by"], "app_store");
        assert_eq!(display_status(&rows[0]), "managed elsewhere (app_store)");
    }

    #[test]
    fn blocked_apps_are_counted_and_shown_as_blocked() {
        let rows = [
            row("brave", CheckStatus::Blocked, InstallMode::Install),
            row("slack", CheckStatus::Update, InstallMode::Install),
        ];
        let report = json_report(&rows);
        assert_eq!(report["summary"]["blocked"], 1);
        assert_eq!(display_status(&rows[0]), "blocked");
    }
}
