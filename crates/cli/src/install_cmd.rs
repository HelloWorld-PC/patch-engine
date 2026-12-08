use std::path::Path;

use patch_engine_core::Result;

#[cfg(target_os = "macos")]
use patch_engine_core::{App, InstallerType};
#[cfg(target_os = "macos")]
use patch_engine_macos::InstallSpec;
#[cfg(target_os = "macos")]
use patch_engine_protocol::helper::InstallRequest;

#[cfg(target_os = "macos")]
use crate::catalog_load;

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
    let (manifest, fetcher) = catalog_load::load(source, catalog_key).await?;
    let app = find_app(&manifest.apps, query)?;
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
    };

    if user_mode {
        let outcome = patch_engine_macos::install(app, &download.path, user_mode)?;
        match outcome {
            patch_engine_macos::InstallOutcome::Installed { path, version } => {
                match version {
                    Some(version) => {
                        println!("installed {} {} at {}", app.name, version, path.display())
                    }
                    None => println!("installed {} at {}", app.name, path.display()),
                }
                cleanup(&staging, &download.path);
            }
            patch_engine_macos::InstallOutcome::RequiresHelper { reason } => {
                // The artifact is user-owned. Phase 3 re-downloads into the
                // helper's root-owned staging path and re-verifies it there.
                println!("not installed: {reason}");
                cleanup(&staging, &download.path);
            }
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
            expected_team_id: app.expected_team_id.clone(),
            artifact_path: download.path.display().to_string(),
        };
        let response = patch_engine_macos::install_via_helper(&request)?;
        if !response.ok {
            return Err(format!("helper refused: {}", response.message).into());
        }
        println!("{}", response.message);
        cleanup(&staging, &download.path);
    }
    Ok(())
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
