//! `catalog export` and `catalog diff` reports.

use std::collections::BTreeMap;
use std::path::Path;

use clap::ValueEnum;
use patch_engine_core::version_source::version_from_url;
use patch_engine_core::{Manifest, Result};
use serde::Serialize;

use crate::catalog_load;
use crate::snapshots;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ReportFormat {
    Markdown,
    Json,
}

#[derive(Debug, Serialize)]
struct ExportData {
    digest: String,
    generated_at: Option<String>,
    schema_version: u32,
    apps: Vec<ExportApp>,
}

#[derive(Debug, Clone, Serialize)]
struct ExportApp {
    id: String,
    name: String,
    version: Option<String>,
    install_mode: String,
    managed_by: Option<String>,
    team_id: Option<String>,
    download_url: Option<String>,
    min_os: Option<String>,
    blocking_processes: Vec<String>,
}

#[derive(Debug, Serialize)]
struct DiffData {
    from: Option<Identity>,
    to: Identity,
    summary: Summary,
    added: Vec<ExportApp>,
    removed: Vec<ExportApp>,
    changed: Vec<ChangedApp>,
    catalog: Vec<ExportApp>,
}

#[derive(Debug, Serialize)]
struct Identity {
    digest: String,
    generated_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct Summary {
    added: usize,
    removed: usize,
    changed: usize,
    team_id_changed: usize,
}

#[derive(Debug, Serialize)]
struct ChangedApp {
    id: String,
    name: String,
    fields: BTreeMap<String, FieldChange>,
    team_id_changed: bool,
}

#[derive(Debug, Serialize)]
struct FieldChange {
    from: Option<String>,
    to: Option<String>,
}

pub async fn export(
    source: &str,
    catalog_key: Option<&Path>,
    format: ReportFormat,
    out: Option<&Path>,
) -> Result<()> {
    let loaded = catalog_load::load(source, catalog_key, None).await?;
    let data = export_data(
        &loaded.manifest,
        &loaded.digest,
        loaded.generated_at.as_deref(),
    );

    let body = match format {
        ReportFormat::Json => serde_json::to_string_pretty(&data)? + "\n",
        ReportFormat::Markdown => export_markdown(&data),
    };

    write(out, &body)
}

pub async fn diff(
    to_source: &str,
    catalog_key: Option<&Path>,
    from: Option<&str>,
    since: Option<&str>,
    format: ReportFormat,
    out: Option<&Path>,
) -> Result<()> {
    let to = catalog_load::load(to_source, catalog_key, None).await?;

    let from = match (from, since) {
        (Some(source), None) => {
            let loaded = catalog_load::load(source, catalog_key, None).await?;
            Some(FromCatalog {
                manifest: loaded.manifest,
                digest: loaded.digest,
                generated_at: loaded.generated_at,
            })
        }
        (None, Some(since)) => Some(resolve_since(since)?),
        (Some(_), Some(_)) => {
            return Err("pass either --from or --since, not both".into());
        }
        (None, None) => {
            return Err("pass --from <path|url> or --since <date|yesterday|24h>".into());
        }
    };

    let data = diff_data(
        from.as_ref(),
        &to.manifest,
        &to.digest,
        to.generated_at.as_deref(),
    );

    let body = match format {
        ReportFormat::Json => serde_json::to_string_pretty(&data)? + "\n",
        ReportFormat::Markdown => diff_markdown(&data),
    };

    write(out, &body)
}

fn export_data(manifest: &Manifest, digest: &str, generated_at: Option<&str>) -> ExportData {
    ExportData {
        digest: digest.to_string(),
        generated_at: generated_at.map(str::to_string),
        schema_version: manifest.schema_version,
        apps: apps(manifest),
    }
}

#[derive(Debug)]
struct FromCatalog {
    manifest: Manifest,
    digest: String,
    generated_at: Option<String>,
}

fn diff_data(
    from: Option<&FromCatalog>,
    to: &Manifest,
    to_digest: &str,
    to_generated_at: Option<&str>,
) -> DiffData {
    let before: BTreeMap<String, ExportApp> = from
        .map(|catalog| {
            apps(&catalog.manifest)
                .into_iter()
                .map(|app| (app.id.clone(), app))
                .collect()
        })
        .unwrap_or_default();
    let after = apps(to);
    let after_map: BTreeMap<String, &ExportApp> =
        after.iter().map(|app| (app.id.clone(), app)).collect();

    let added: Vec<ExportApp> = after
        .iter()
        .filter(|app| !before.contains_key(&app.id))
        .cloned()
        .collect();
    let removed: Vec<ExportApp> = before
        .values()
        .filter(|app| !after_map.contains_key(app.id.as_str()))
        .cloned()
        .collect();

    let mut changed = Vec::new();
    for app in &after {
        let Some(previous) = before.get(&app.id) else {
            continue;
        };
        let mut fields = BTreeMap::new();

        for (field, from_value, to_value) in [
            ("version", &previous.version, &app.version),
            ("download_url", &previous.download_url, &app.download_url),
            ("team_id", &previous.team_id, &app.team_id),
            (
                "install_mode",
                &Some(previous.install_mode.clone()),
                &Some(app.install_mode.clone()),
            ),
            ("managed_by", &previous.managed_by, &app.managed_by),
            ("min_os", &previous.min_os, &app.min_os),
        ] {
            if from_value != to_value {
                fields.insert(
                    field.to_string(),
                    FieldChange {
                        from: from_value.clone(),
                        to: to_value.clone(),
                    },
                );
            }
        }

        if !fields.is_empty() {
            changed.push(ChangedApp {
                id: app.id.clone(),
                name: app.name.clone(),
                team_id_changed: fields.contains_key("team_id"),
                fields,
            });
        }
    }

    let from_identity = from.map(|catalog| Identity {
        digest: catalog.digest.clone(),
        generated_at: catalog.generated_at.clone(),
    });

    DiffData {
        from: from_identity,
        to: Identity {
            digest: to_digest.to_string(),
            generated_at: to_generated_at.map(str::to_string),
        },
        summary: Summary {
            added: added.len(),
            removed: removed.len(),
            changed: changed.len(),
            team_id_changed: changed.iter().filter(|app| app.team_id_changed).count(),
        },
        added,
        removed,
        changed,
        catalog: after,
    }
}

fn apps(manifest: &Manifest) -> Vec<ExportApp> {
    let mut apps: Vec<ExportApp> = manifest
        .apps
        .iter()
        .map(|app| {
            let download_url = pick_url(app);
            let version = download_url
                .as_deref()
                .and_then(|url| version_from_url(url).ok());

            ExportApp {
                id: app.id.clone(),
                name: app.name.clone(),
                version,
                install_mode: app.install_mode.as_str().to_string(),
                managed_by: app.managed_by.map(|manager| manager.as_str().to_string()),
                team_id: non_empty(&app.expected_team_id),
                download_url,
                min_os: app.min_os.clone(),
                blocking_processes: app.blocking_processes.clone(),
            }
        })
        .collect();
    apps.sort_by(|a, b| a.id.cmp(&b.id));
    apps
}

fn pick_url(app: &patch_engine_core::App) -> Option<String> {
    for url in [
        app.download_url.universal.as_deref(),
        app.download_url.arm64.as_deref(),
        app.download_url.x86_64.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !url.trim().is_empty() {
            return Some(url.to_string());
        }
    }
    None
}

fn non_empty(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.to_string())
}

fn export_markdown(data: &ExportData) -> String {
    let mut lines = vec![
        "# Catalog export".to_string(),
        String::new(),
        format!("- Digest: `{}`", data.digest),
        format!(
            "- Generated at: {}",
            data.generated_at.as_deref().unwrap_or("not recorded")
        ),
        format!("- Schema version: {}", data.schema_version),
        format!("- Apps: {}", data.apps.len()),
        String::new(),
        "| App | Version | Install mode | Manager | Team ID | Minimum OS |".to_string(),
        "| --- | --- | --- | --- | --- | --- |".to_string(),
    ];

    for app in &data.apps {
        lines.push(format!(
            "| {} (`{}`) | {} | {} | {} | {} | {} |",
            escape(&app.name),
            escape(&app.id),
            app.version.as_deref().unwrap_or("—"),
            app.install_mode,
            app.managed_by.as_deref().unwrap_or("—"),
            app.team_id.as_deref().unwrap_or("—"),
            app.min_os.as_deref().unwrap_or("—"),
        ));
    }

    lines.join("\n") + "\n"
}

fn diff_markdown(data: &DiffData) -> String {
    let mut lines = vec![
        "# Catalog diff".to_string(),
        String::new(),
        format!(
            "- From: {}",
            data.from
                .as_ref()
                .map(|identity| format!("`{}`", identity.digest))
                .unwrap_or_else(|| "empty catalog".into())
        ),
        format!("- To: `{}`", data.to.digest),
        format!("- Added: {}", data.summary.added),
        format!("- Removed: {}", data.summary.removed),
        format!("- Changed: {}", data.summary.changed),
        format!("- Team ID changes: {}", data.summary.team_id_changed),
        String::new(),
        "## Added".to_string(),
        String::new(),
    ];

    if data.added.is_empty() {
        lines.push("None.".into());
    } else {
        for app in &data.added {
            lines.push(format!(
                "- **{}** (`{}`) {}",
                escape(&app.name),
                escape(&app.id),
                app.version.as_deref().unwrap_or("")
            ));
        }
    }

    lines.extend([String::new(), "## Removed".into(), String::new()]);
    if data.removed.is_empty() {
        lines.push("None.".into());
    } else {
        for app in &data.removed {
            lines.push(format!(
                "- **{}** (`{}`)",
                escape(&app.name),
                escape(&app.id)
            ));
        }
    }

    lines.extend([
        String::new(),
        "## Changed".into(),
        String::new(),
        "| App | Field | From | To |".into(),
        "| --- | --- | --- | --- |".into(),
    ]);

    if data.changed.is_empty() {
        lines.push("| — | — | — | — |".into());
    } else {
        for app in &data.changed {
            for (field, change) in &app.fields {
                lines.push(format!(
                    "| {} (`{}`) | {} | {} | {} |",
                    escape(&app.name),
                    escape(&app.id),
                    field,
                    escape(change.from.as_deref().unwrap_or("—")),
                    escape(change.to.as_deref().unwrap_or("—")),
                ));
            }
        }
    }

    lines.extend([
        String::new(),
        "## Catalog".into(),
        String::new(),
        "| App | Version | Install mode | Team ID |".into(),
        "| --- | --- | --- | --- |".into(),
    ]);
    for app in &data.catalog {
        lines.push(format!(
            "| {} (`{}`) | {} | {} | {} |",
            escape(&app.name),
            escape(&app.id),
            app.version.as_deref().unwrap_or("—"),
            app.install_mode,
            app.team_id.as_deref().unwrap_or("—"),
        ));
    }

    lines.join("\n") + "\n"
}

fn resolve_since(value: &str) -> Result<FromCatalog> {
    let at = parse_since(value)?;

    if let Some(snapshot) = snapshots::find_at_or_before(at)? {
        return Ok(FromCatalog {
            manifest: snapshot.manifest,
            digest: snapshot.digest,
            generated_at: snapshot.generated_at,
        });
    }

    if let Some(manifest) = from_git(at)? {
        let digest = manifest.digest()?;
        return Ok(FromCatalog {
            manifest,
            digest,
            generated_at: None,
        });
    }

    Err(
        format!("no local or git catalog snapshot at or before {value}; pass --from explicitly")
            .into(),
    )
}

fn parse_since(value: &str) -> Result<i64> {
    let now = jiff::Timestamp::now().as_second();
    let lower = value.trim().to_lowercase();

    if lower == "yesterday" {
        return Ok(now - 86_400);
    }
    if lower == "today" {
        return Ok(now);
    }
    if let Some(days) = lower
        .strip_suffix('d')
        .and_then(|value| value.parse::<i64>().ok())
    {
        return Ok(now - days * 86_400);
    }
    if let Some(hours) = lower
        .strip_suffix('h')
        .and_then(|value| value.parse::<i64>().ok())
    {
        return Ok(now - hours * 3_600);
    }
    if let Ok(timestamp) = value.parse::<jiff::Timestamp>() {
        return Ok(timestamp.as_second());
    }
    if let Ok(timestamp) = format!("{value}T00:00:00Z").parse::<jiff::Timestamp>() {
        return Ok(timestamp.as_second());
    }

    Err(format!(
        "could not read {value:?}; use an RFC 3339 timestamp, YYYY-MM-DD, yesterday, 24h or 7d"
    )
    .into())
}

fn from_git(at: i64) -> Result<Option<Manifest>> {
    let date = jiff::Timestamp::from_second(at)
        .map_err(|error| format!("invalid timestamp: {error}"))?
        .to_string();
    let commit = std::process::Command::new("git")
        .args([
            "rev-list",
            "-1",
            &format!("--before={date}"),
            "--",
            "catalog/catalog.json",
        ])
        .output();

    let Ok(commit) = commit else {
        return Ok(None);
    };
    if !commit.status.success() {
        return Ok(None);
    }
    let commit = String::from_utf8_lossy(&commit.stdout).trim().to_string();
    if commit.is_empty() {
        return Ok(None);
    }

    let file = std::process::Command::new("git")
        .args(["show", &format!("{commit}:catalog/catalog.json")])
        .output();
    let Ok(file) = file else {
        return Ok(None);
    };
    if !file.status.success() {
        return Ok(None);
    }

    let value: serde_json::Value = serde_json::from_slice(&file.stdout)?;
    let manifest = value.get("manifest").cloned().unwrap_or(value);
    Ok(Some(serde_json::from_value(manifest)?))
}

fn write(out: Option<&Path>, body: &str) -> Result<()> {
    match out {
        Some(path) => {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            std::fs::write(path, body).map_err(|e| format!("{}: {e}", path.display()))?;
            eprintln!("wrote {}", path.display());
            Ok(())
        }
        None => {
            print!("{body}");
            Ok(())
        }
    }
}

fn escape(value: &str) -> String {
    value.replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_relative_and_absolute_since_values() {
        let now = jiff::Timestamp::now().as_second();
        assert!((parse_since("yesterday").unwrap() - (now - 86_400)).abs() <= 2);
        assert!((parse_since("24h").unwrap() - (now - 86_400)).abs() <= 2);
        assert!((parse_since("7d").unwrap() - (now - 7 * 86_400)).abs() <= 2);
        assert_eq!(parse_since("2026-12-11T19:38:14Z").unwrap(), 1_797_017_894);
        assert_eq!(parse_since("2026-12-11").unwrap(), 1_796_947_200);
        assert!(parse_since("not-a-date").is_err());
    }

    fn manifest(id: &str, team: &str, version: &str) -> Manifest {
        use patch_engine_core::catalog::{App, DownloadUrls, InstallerType, VersionSource};

        Manifest::from_apps(vec![App {
            id: id.into(),
            name: id.into(),
            bundle_id: format!("com.example.{id}"),
            install_path: "/Applications/Test.app".into(),
            version_source: Some(VersionSource::FixedUrl {
                url: format!("https://example.com/Test-{version}.pkg"),
            }),
            download_url: DownloadUrls {
                universal: Some(format!("https://example.com/Test-{version}.pkg")),
                ..DownloadUrls::default()
            },
            installer_type: InstallerType::Pkg,
            install_mode: Default::default(),
            managed_by: None,
            expected_team_id: team.into(),
            installed_version_key: Default::default(),
            version_command: None,
            sha256: None,
            blocking_processes: Vec::new(),
            min_os: None,
        }])
    }

    #[test]
    fn extracts_versions_from_download_urls() {
        let data = export_data(&manifest("slack", "TEAM-A", "1.0.0"), "sha256:abcd", None);
        assert_eq!(data.digest, "sha256:abcd");
        assert_eq!(data.apps.len(), 1);
        assert_eq!(data.apps[0].version.as_deref(), Some("1.0.0"));
        assert_eq!(data.apps[0].team_id.as_deref(), Some("TEAM-A"));
    }

    #[test]
    fn diff_calls_out_team_id_and_version_changes() {
        let before = manifest("slack", "TEAM-A", "1.0.0");
        let after = manifest("slack", "TEAM-B", "1.1.0");
        let data = diff_data(
            Some(&FromCatalog {
                digest: "sha256:before".into(),
                generated_at: None,
                manifest: before,
            }),
            &after,
            "sha256:after",
            None,
        );

        assert_eq!(data.summary.changed, 1);
        assert_eq!(data.summary.team_id_changed, 1);
        assert_eq!(
            data.changed[0].fields["team_id"].from.as_deref(),
            Some("TEAM-A")
        );
        assert_eq!(
            data.changed[0].fields["team_id"].to.as_deref(),
            Some("TEAM-B")
        );
        assert_eq!(
            data.changed[0].fields["version"].to.as_deref(),
            Some("1.1.0")
        );
    }

    #[test]
    fn escape_protects_table_cells() {
        assert_eq!(escape("A|B"), "A\\|B");
    }
}
