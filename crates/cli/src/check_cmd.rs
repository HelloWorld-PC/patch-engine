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
    let (manifest, fetcher) = catalog_load::load(source, catalog_key).await?;
    let rows = check_apps(&manifest.apps, &fetcher, |app| {
        installed_version(app, user_mode)
    })
    .await;
    if json {
        print_json(&rows)?;
    } else {
        print_rows(&rows);
    }
    Ok(())
}

fn print_json(rows: &[CheckRow]) -> Result<()> {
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
                "error": row.error,
            })
        })
        .collect::<Vec<_>>();
    let count = |status: CheckStatus| rows.iter().filter(|row| row.status == status).count();
    let value = serde_json::json!({
        "apps": apps,
        "summary": {
            "update": count(CheckStatus::Update),
            "not_installed": count(CheckStatus::NotInstalled),
            "up_to_date": count(CheckStatus::UpToDate),
            "error": count(CheckStatus::Error),
        }
    });
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(())
}

fn installed_version(app: &App, user_mode: bool) -> Result<Option<String>> {
    #[cfg(target_os = "macos")]
    {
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
            row.status,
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

    let updates = rows
        .iter()
        .filter(|row| row.status == CheckStatus::Update)
        .count();
    let not_installed = rows
        .iter()
        .filter(|row| row.status == CheckStatus::NotInstalled)
        .count();
    let up_to_date = rows
        .iter()
        .filter(|row| row.status == CheckStatus::UpToDate)
        .count();
    let errors = rows
        .iter()
        .filter(|row| row.status == CheckStatus::Error)
        .count();

    println!();
    println!(
        "{updates} update, {not_installed} not installed, {up_to_date} up to date, {errors} error(s)"
    );
}

fn display_version(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}
