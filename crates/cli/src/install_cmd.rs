use std::path::Path;

use patch_engine_core::Result;

#[cfg(target_os = "macos")]
use patch_engine_core::{App, Fetcher, InstallMode, InstallerType};
#[cfg(target_os = "macos")]
use patch_engine_macos::InstallSpec;
#[cfg(target_os = "macos")]
use patch_engine_protocol::helper::InstallRequest;

#[cfg(target_os = "macos")]
use crate::catalog_load;

/// Result of one app install, shared by `install`, `run` and `plan`.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallSummary {
    pub message: String,
    pub installed: bool,
}

pub async fn run(
    source: &str,
    query: &str,
    user_mode: bool,
    dry_run: bool,
    catalog_key: Option<&Path>,
) -> Result<()> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (source, query, user_mode, dry_run, catalog_key);
        Err("install is macOS-only".into())
    }

    #[cfg(target_os = "macos")]
    {
        run_macos(source, query, user_mode, dry_run, catalog_key).await
    }
}

#[cfg(target_os = "macos")]
async fn run_macos(
    source: &str,
    query: &str,
    user_mode: bool,
    dry_run: bool,
    catalog_key: Option<&Path>,
) -> Result<()> {
    let profile = crate::profile::Profile::load()?;
    let catalog =
        catalog_load::load(source, catalog_key, profile.catalog_public_key.as_deref()).await?;
    let manifest = &catalog.manifest;
    let fetcher = &catalog.fetcher;
    let app = find_app(&manifest.apps, query)?;
    refuse_managed(app)?;
    let profile = crate::profile::Profile::load()?;
    refuse_blocked(&profile, app)?;
    let installed = patch_engine_macos::installed_version(app, user_mode)?;
    refuse_update_only_absent(app, installed.as_deref())?;
    let arch = std::env::consts::ARCH;
    let url = app
        .download_url
        .for_arch(arch)
        .ok_or_else(|| format!("{}: no download URL for {arch}", app.id))?;

    let staging = patch_engine_macos::cache_dir()?.join(&app.id);
    let artifact = staging.join(format!("{}.{}", app.id, extension(app.installer_type)));

    if dry_run {
        print_plan(app, url, &artifact, user_mode)?;
        return Ok(());
    }

    let summary = install_app(fetcher, app, user_mode).await?;
    println!("{}", summary.message);
    Ok(())
}

/// Download, verify and install one app.
#[cfg(target_os = "macos")]
pub(crate) async fn install_app(
    fetcher: &Fetcher,
    app: &App,
    user_mode: bool,
) -> Result<InstallSummary> {
    let arch = std::env::consts::ARCH;
    let url = app
        .download_url
        .for_arch(arch)
        .ok_or_else(|| format!("{}: no download URL for {arch}", app.id))?;

    let staging = patch_engine_macos::cache_dir()?.join(&app.id);
    let artifact = staging.join(format!("{}.{}", app.id, extension(app.installer_type)));
    std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;

    println!("downloading {url}");
    let download = fetcher.download(url, &artifact).await?;

    if let Some(expected) = &app.sha256 {
        download.verify_sha256(expected)?;
        println!("sha256 ok: {}", download.sha256);
    } else {
        println!("sha256: {} (not pinned in catalog)", download.sha256);
    }
    println!(
        "downloaded {} bytes to {}",
        download.bytes,
        download.path.display()
    );

    let spec = InstallSpec {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        bundle_id: app.bundle_id.clone(),
        install_path: app.install_path.clone(),
        expected_team_id: app.expected_team_id.clone(),
        installer_type: app.installer_type,
        installed_version_key: app.installed_version_key,
    };

    let summary = if user_mode {
        let outcome = patch_engine_macos::install(app, &download.path, user_mode)?;
        match outcome {
            patch_engine_macos::InstallOutcome::Installed { path, version } => match version {
                Some(version) => InstallSummary {
                    message: format!("installed {} {} at {}", app.name, version, path.display()),
                    installed: true,
                },
                None => InstallSummary {
                    message: format!("installed {} at {}", app.name, path.display()),
                    installed: true,
                },
            },
            patch_engine_macos::InstallOutcome::RequiresHelper { reason } => InstallSummary {
                message: format!("not installed: {reason}"),
                installed: false,
            },
        }
    } else {
        // The engine verifies once; the helper re-verifies in its own
        // root-owned staging path before installing.
        patch_engine_macos::verify_artifact(&spec, &download.path)?;
        let request = InstallRequest {
            request_id: request_id(),
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            bundle_id: app.bundle_id.clone(),
            install_path: app.install_path.clone(),
            installer_type: app.installer_type.as_str().into(),
            installed_version_key: app.installed_version_key.as_str().into(),
            expected_team_id: app.expected_team_id.clone(),
            artifact_path: download.path.display().to_string(),
        };
        let response = patch_engine_macos::install_via_helper(&request)?;
        if !response.ok {
            return Err(format!("helper refused: {}", response.message).into());
        }
        InstallSummary {
            message: response.message,
            installed: true,
        }
    };

    cleanup(&staging, &download.path);
    Ok(summary)
}

#[cfg(target_os = "macos")]
fn request_id() -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{stamp}", std::process::id())
}

#[cfg(target_os = "macos")]
fn refuse_managed(app: &App) -> Result<()> {
    if let Some(manager) = app.managed_by {
        return Err(format!(
            "{} ({}): managed by {}; refusing to install",
            app.name,
            app.id,
            manager.as_str()
        )
        .into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn refuse_blocked(profile: &crate::profile::Profile, app: &App) -> Result<()> {
    if profile.blocks(app) {
        return Err(format!(
            "{} ({}): blocked by the managed profile; refusing to install",
            app.name, app.id
        )
        .into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn refuse_update_only_absent(app: &App, installed: Option<&str>) -> Result<()> {
    if app.install_mode == InstallMode::UpdateOnly && installed.is_none() {
        return Err(format!(
            "{} ({}): update-only app is not installed; refusing to install",
            app.name, app.id
        )
        .into());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn find_app<'a>(apps: &'a [App], query: &str) -> Result<&'a App> {
    let mut matches = apps
        .iter()
        .filter(|app| app.id.eq_ignore_ascii_case(query) || app.name.eq_ignore_ascii_case(query));
    let first = matches
        .next()
        .ok_or_else(|| format!("app not found: {query}"))?;
    if matches.next().is_some() {
        return Err(format!("app query is ambiguous: {query}").into());
    }
    Ok(first)
}

#[cfg(target_os = "macos")]
fn extension(installer: InstallerType) -> &'static str {
    match installer {
        InstallerType::Dmg | InstallerType::PkgInDmg => "dmg",
        InstallerType::Pkg => "pkg",
        InstallerType::Zip => "zip",
    }
}

#[cfg(target_os = "macos")]
fn print_plan(app: &App, url: &str, artifact: &Path, user_mode: bool) -> Result<()> {
    println!("app: {} ({})", app.name, app.id);
    println!("download: {url}");
    println!("installer: {:?}", app.installer_type);
    println!("team id: {}", app.expected_team_id);
    println!("sha256: {}", app.sha256.as_deref().unwrap_or("not pinned"));
    println!("staging: {}", artifact.display());
    println!("destination: {}", app.install_path(user_mode)?.display());
    if !user_mode {
        println!("mode: root install goes through the helper");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn cleanup(staging: &Path, artifact: &Path) {
    let _ = std::fs::remove_file(artifact);
    let _ = std::fs::remove_dir(staging);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn app(install_mode: &str) -> App {
        serde_json::from_str(&format!(
            r#"{{
              "id": "slack",
              "name": "Slack",
              "bundle_id": "com.tinyspeck.slackmacgap",
              "install_path": "/Applications/Slack.app",
              "installer_type": "pkg",
              "install_mode": "{install_mode}",
              "expected_team_id": "BQR82RBBHL",
              "download_url": {{ "universal": "https://example.com/slack.pkg" }},
              "version_source": {{ "type": "fixed_url", "url": "https://example.com/slack-1.pkg" }}
            }}"#
        ))
        .unwrap()
    }

    #[test]
    fn refuses_an_absent_update_only_app() {
        let error = refuse_update_only_absent(&app("update_only"), None).unwrap_err();
        assert!(error.to_string().contains("refusing to install"));
    }

    #[test]
    fn allows_a_present_update_only_app() {
        refuse_update_only_absent(&app("update_only"), Some("1.2.3")).unwrap();
    }

    #[test]
    fn allows_an_absent_normal_app() {
        refuse_update_only_absent(&app("install"), None).unwrap();
    }

    #[test]
    fn refuses_a_blocked_app_by_id_or_name() {
        let profile = crate::profile::Profile {
            blocked_apps: Some(vec!["slack".into()]),
            ..crate::profile::Profile::default()
        };
        let error = refuse_blocked(&profile, &app("install")).unwrap_err();
        assert!(error.to_string().contains("blocked by the managed profile"));

        let profile = crate::profile::Profile {
            blocked_apps: Some(vec!["SLACK".into()]),
            ..crate::profile::Profile::default()
        };
        assert!(refuse_blocked(&profile, &app("install")).is_err());
    }

    #[test]
    fn allows_an_unblocked_app() {
        let profile = crate::profile::Profile {
            blocked_apps: Some(vec!["brave".into()]),
            ..crate::profile::Profile::default()
        };
        refuse_blocked(&profile, &app("install")).unwrap();
    }

    #[test]
    fn refuses_a_managed_app() {
        let mut managed = app("install");
        managed.managed_by = Some(patch_engine_core::ManagedBy::AppStore);
        let error = refuse_managed(&managed).unwrap_err();
        assert!(error.to_string().contains("managed by app_store"));
    }

    #[test]
    fn allows_an_unmanaged_app() {
        refuse_managed(&app("install")).unwrap();
    }
}
