use std::path::Path;

use patch_engine_core::{
    check::{check_apps, CheckRow, CheckStatus},
    manifest, App, Fetcher, Result,
};

pub async fn run(source: &str, user_mode: bool, catalog_key: Option<&Path>) -> Result<()> {
    let fetcher = Fetcher::new()?;

    let key = match catalog_key {
        Some(path) => {
            tracing::debug!("using catalog key {}", path.display());
            Some(manifest::read_verifying_key(path)?)
        }
        None => manifest::embedded_public_key()?,
    };

    if cfg!(not(debug_assertions)) && key.is_none() {
        return Err(
            "release build has no catalog public key; rebuild with PATCH_ENGINE_CATALOG_PUBKEY"
                .into(),
        );
    }

    let (manifest, signed) = manifest::load_catalog(source, key.as_ref(), &fetcher).await?;
    if !signed {
        tracing::warn!("unsigned catalog directory; release builds only accept a signed manifest");
    }

    let rows = check_apps(&manifest.apps, &fetcher, |app| {
        installed_version(app, user_mode)
    })
    .await;
    print_rows(&rows);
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
