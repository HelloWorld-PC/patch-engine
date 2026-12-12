use std::path::{Path, PathBuf};

use clap::Subcommand;
use patch_engine_core::{catalog, manifest, Result};

use crate::catalog_report::{self, ReportFormat};

#[derive(Subcommand)]
pub enum CatalogCommand {
    /// Generate an Ed25519 signing key pair
    Keygen {
        /// Directory for catalog.key and catalog.pub
        #[arg(long, default_value = "keys")]
        out: PathBuf,
    },
    /// Compile TOML entries into a JSON manifest, optionally signed
    Build {
        /// Directory with one TOML file per app
        dir: PathBuf,
        /// Output manifest path
        #[arg(long, short)]
        out: PathBuf,
        /// Sign with this private key
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Lint TOML entries for catalog hygiene
    Lint {
        /// Directory with one TOML file per app
        dir: PathBuf,
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Verify a signed manifest
    Verify {
        /// Signed manifest JSON
        manifest: PathBuf,
        /// Public key file
        #[arg(long)]
        key: PathBuf,
    },
    /// Export the current catalog as Markdown or JSON
    Export {
        /// Output format
        #[arg(long, value_enum, default_value = "markdown")]
        format: ReportFormat,
        /// Write to this file instead of stdout
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Compare two catalogs, or the current catalog with an earlier point in time
    Diff {
        /// Earlier catalog path or URL
        #[arg(long)]
        from: Option<String>,
        /// Newer catalog path or URL; defaults to --catalog or the repo catalog
        #[arg(long)]
        to: Option<String>,
        /// Earlier point in time: date, yesterday, 24h or 7d
        #[arg(long)]
        since: Option<String>,
        /// Output format
        #[arg(long, value_enum, default_value = "markdown")]
        format: ReportFormat,
        /// Write to this file instead of stdout
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
}

pub async fn run(
    command: CatalogCommand,
    catalog: Option<&str>,
    catalog_key: Option<&Path>,
) -> Result<()> {
    match command {
        CatalogCommand::Keygen { out } => keygen(&out),
        CatalogCommand::Build { dir, out, key } => build(&dir, &out, key.as_deref()),
        CatalogCommand::Lint { dir, json } => lint(&dir, json),
        CatalogCommand::Verify { manifest, key } => verify(&manifest, &key),
        CatalogCommand::Export { format, out } => {
            let source = catalog.unwrap_or("catalog");
            catalog_report::export(source, catalog_key, format, out.as_deref()).await
        }
        CatalogCommand::Diff {
            from,
            to,
            since,
            format,
            out,
        } => {
            let to = to.as_deref().or(catalog).unwrap_or("catalog");
            catalog_report::diff(
                to,
                catalog_key,
                from.as_deref(),
                since.as_deref(),
                format,
                out.as_deref(),
            )
            .await
        }
    }
}

fn keygen(out: &Path) -> Result<()> {
    let key_path = out.join("catalog.key");
    let pub_path = out.join("catalog.pub");
    if key_path.exists() || pub_path.exists() {
        return Err(format!("refusing to overwrite an existing key in {}", out.display()).into());
    }

    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (signing, verifying) = manifest::generate_keypair();

    write_private_key(
        &key_path,
        &format!("{}\n", manifest::encode_signing_key(&signing)),
    )?;
    std::fs::write(
        &pub_path,
        format!("{}\n", manifest::encode_verifying_key(&verifying)),
    )
    .map_err(|e| format!("{}: {e}", pub_path.display()))?;

    println!("wrote {}", key_path.display());
    println!("wrote {}", pub_path.display());
    Ok(())
}

fn build(dir: &Path, out: &Path, key: Option<&Path>) -> Result<()> {
    let apps = catalog::load_dir(dir)?;
    let manifest = manifest::Manifest::from_apps(apps);

    let (json, signed) = if let Some(key_path) = key {
        let signing = manifest::read_signing_key(key_path)?;
        let generated_at = jiff::Timestamp::now().to_string();
        let signed = manifest::sign_at(&manifest, &signing, Some(generated_at))?;
        (signed.to_pretty_json()?, true)
    } else {
        (manifest.to_pretty_json()?, false)
    };

    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(out, format!("{json}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} ({} apps, {})",
        out.display(),
        manifest.apps.len(),
        if signed { "signed" } else { "unsigned" }
    );
    if !signed {
        eprintln!("warning: unsigned manifests are for development; release builds refuse them");
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
struct LintIssue {
    level: &'static str,
    app_id: String,
    message: String,
}

fn lint(dir: &Path, json_output: bool) -> Result<()> {
    let apps = catalog::load_dir(dir)?;
    let issues = lint_apps(&apps);
    let errors = issues.iter().filter(|issue| issue.level == "error").count();
    let warnings = issues.len() - errors;

    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "apps": apps.len(),
                "errors": errors,
                "warnings": warnings,
                "issues": issues,
            }))?
        );
    } else {
        println!(
            "catalog lint: {} apps, {} warnings, {} errors",
            apps.len(),
            warnings,
            errors
        );

        for issue in &issues {
            println!("  {} {}: {}", issue.level, issue.app_id, issue.message);
        }
    }

    if errors > 0 {
        return Err(format!("{errors} catalog lint error(s)").into());
    }

    Ok(())
}

fn lint_apps(apps: &[catalog::App]) -> Vec<LintIssue> {
    let mut issues = Vec::new();

    for app in apps {
        let mut issue = |level: &'static str, message: String| {
            issues.push(LintIssue {
                level,
                app_id: app.id.clone(),
                message,
            });
        };

        let team = app.expected_team_id.trim();

        if app.managed_by.is_none()
            && (team.len() != 10
                || !team
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric()))
        {
            issue(
                "error",
                "expected_team_id must be 10 alphanumeric characters".into(),
            );
        }

        if !app.bundle_id.contains('.') || app.bundle_id.chars().any(char::is_whitespace) {
            issue(
                "error",
                "bundle_id must look like a reverse-DNS name".into(),
            );
        }

        if !app.install_path.starts_with("/Applications/") {
            issue("warning", "install_path is outside /Applications".into());
        }

        if let Some(min_os) = &app.min_os {
            if !valid_min_os(min_os) {
                issue(
                    "error",
                    format!("min_os {min_os:?} must look like 13.0 or 13.0.1"),
                );
            }
        }

        if app.sha256.is_none() && app.managed_by.is_none() {
            issue("warning", "sha256 is not pinned".into());
        }

        if app
            .blocking_processes
            .iter()
            .any(|process| process.trim().is_empty())
        {
            issue(
                "warning",
                "blocking_processes contains an empty name".into(),
            );
        }

        for (architecture, url) in [
            ("universal", app.download_url.universal.as_deref()),
            ("arm64", app.download_url.arm64.as_deref()),
            ("x86_64", app.download_url.x86_64.as_deref()),
        ] {
            if let Some(url) = url {
                check_url(&mut issue, &format!("download_url.{architecture}"), url);
            }
        }

        if let Some(source) = &app.version_source {
            let url = match source {
                catalog::VersionSource::VendorJson { url, .. }
                | catalog::VersionSource::SparkleFeed { url, .. }
                | catalog::VersionSource::RedirectHeader { url, .. }
                | catalog::VersionSource::FixedUrl { url } => Some(url),
                catalog::VersionSource::FixedVersion { .. } => None,
            };

            if let Some(url) = url {
                check_url(&mut issue, "version_source.url", url);
            }
        }
    }

    issues
}

fn check_url(issue: &mut impl FnMut(&'static str, String), field: &str, url: &str) {
    let trimmed = url.trim();

    if trimmed != url || trimmed.chars().any(char::is_whitespace) {
        issue("error", format!("{field} contains whitespace"));
        return;
    }

    if trimmed.starts_with("https://") {
        return;
    }

    if trimmed.starts_with("http://") {
        issue("warning", format!("{field} uses http, not https"));
        return;
    }

    issue("error", format!("{field} must use http or https"));
}

fn valid_min_os(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();

    (parts.len() == 2 || parts.len() == 3)
        && parts.iter().all(|part| {
            !part.is_empty() && part.chars().all(|character| character.is_ascii_digit())
        })
}

fn verify(path: &Path, key_path: &Path) -> Result<()> {
    let signed = manifest::read_signed_manifest(path)?;
    let key = manifest::read_verifying_key(key_path)?;
    signed.verify(&key)?;
    println!(
        "ok: {} apps, schema version {}",
        signed.manifest.apps.len(),
        signed.manifest.schema_version
    );
    println!("digest: {}", signed.manifest.digest()?);
    println!("short digest: {}", signed.manifest.short_digest()?);
    match &signed.generated_at {
        Some(generated_at) => println!("generated_at: {generated_at}"),
        None => println!("generated_at: not recorded"),
    }
    Ok(())
}

#[cfg(unix)]
fn write_private_key(path: &Path, contents: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(contents.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()).into())
}

#[cfg(not(unix))]
fn write_private_key(path: &Path, contents: &str) -> Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(contents.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(toml: &str) -> catalog::App {
        toml::from_str(toml).expect("valid toml")
    }

    #[test]
    fn a_clean_entry_has_no_issues() {
        let apps = vec![app(r#"
            id = "slack"
            name = "Slack"
            bundle_id = "com.tinyspeck.slackmacgap"
            install_path = "/Applications/Slack.app"
            installer_type = "pkg"
            expected_team_id = "BQR82RBBHL"
            sha256 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            blocking_processes = ["Slack"]
            min_os = "13.0"

            [download_url]
            universal = "https://downloads.example.test/slack.pkg"

            [version_source]
            type = "vendor_json"
            url = "https://downloads.example.test/version.json"
            json_pointer = "/version"
            "#)];

        assert!(lint_apps(&apps).is_empty());
    }

    #[test]
    fn bad_entries_report_errors_and_warnings() {
        let apps = vec![app(r#"
            id = "broken"
            name = "Broken"
            bundle_id = "broken"
            install_path = "/tmp/Broken.app"
            expected_team_id = "SHORT"
            blocking_processes = [""]

            [download_url]
            universal = "http://downloads.example.test/broken.dmg"

            [version_source]
            type = "fixed_url"
            url = "https://downloads.example.test/broken-1.2.3.dmg"
            "#)];

        let issues = lint_apps(&apps);

        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("expected_team_id")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "error" && issue.message.contains("bundle_id")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warning" && issue.message.contains("install_path")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warning" && issue.message.contains("http")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warning" && issue.message.contains("sha256")));
        assert!(issues
            .iter()
            .any(|issue| issue.level == "warning" && issue.message.contains("blocking_processes")));
    }

    #[test]
    fn min_os_validation() {
        assert!(valid_min_os("13.0"));
        assert!(valid_min_os("13.0.1"));
        assert!(!valid_min_os("13"));
        assert!(!valid_min_os("13."));
        assert!(!valid_min_os("13.0 beta"));
    }
}
