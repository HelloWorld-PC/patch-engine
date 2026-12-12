//! Bounded local snapshots of catalogs the engine has loaded.
//!
//! Snapshots power `catalog diff --since` for urgent refreshes and keep the
//! last 30 catalogs or seven days, whichever is tighter.

use std::path::{Path, PathBuf};

use patch_engine_core::{Manifest, Result};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 30;
const MAX_AGE_SECONDS: i64 = 7 * 86_400;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub captured_at: i64,
    pub digest: String,
    pub generated_at: Option<String>,
    pub manifest: Manifest,
}

/// Record a successful catalog load. Failures are logged by the caller, never
/// allowed to break the command.
pub fn record(manifest: &Manifest, digest: &str, generated_at: Option<&str>) -> Result<()> {
    record_in(&dir()?, manifest, digest, generated_at)
}

/// Find the newest snapshot captured at or before a Unix timestamp.
pub fn find_at_or_before(at: i64) -> Result<Option<Snapshot>> {
    find_in(&dir()?, at)
}

/// Snapshot directory, honouring `PATCH_ENGINE_CACHE_DIR`.
pub fn dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("PATCH_ENGINE_CACHE_DIR") {
        return Ok(PathBuf::from(dir).join("catalog"));
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .ok_or("HOME is not set; cannot resolve the snapshot directory")?;
        Ok(PathBuf::from(home).join("Library/Caches/patch-engine/catalog"))
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(cache) = std::env::var_os("XDG_CACHE_HOME").filter(|value| !value.is_empty()) {
            return Ok(PathBuf::from(cache).join("patch-engine/catalog"));
        }
        let home = std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .ok_or("HOME is not set; cannot resolve the snapshot directory")?;
        Ok(PathBuf::from(home).join(".cache/patch-engine/catalog"))
    }
}

fn record_in(
    dir: &Path,
    manifest: &Manifest,
    digest: &str,
    generated_at: Option<&str>,
) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    if let Some(latest) = snapshots_in(dir)?.first() {
        if latest.digest == digest && latest.generated_at.as_deref() == generated_at {
            return Ok(());
        }
    }

    let captured_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let short = digest.strip_prefix("sha256:").unwrap_or(digest);
    let short = &short[..short.len().min(12)];
    let path = dir.join(format!("{captured_at}-{short}.json"));
    let snapshot = Snapshot {
        captured_at,
        digest: digest.to_string(),
        generated_at: generated_at.map(str::to_string),
        manifest: manifest.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&snapshot)?;
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;

    prune(dir, captured_at)?;
    Ok(())
}

fn find_in(dir: &Path, at: i64) -> Result<Option<Snapshot>> {
    Ok(snapshots_in(dir)?
        .into_iter()
        .find(|snapshot| snapshot.captured_at <= at))
}

fn snapshots_in(dir: &Path) -> Result<Vec<Snapshot>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{}: {error}", dir.display()).into()),
    };

    let mut snapshots = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            continue;
        }
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let bytes =
            std::fs::read(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
        let snapshot: Snapshot = match serde_json::from_slice(&bytes) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                tracing::warn!(
                    "ignoring malformed catalog snapshot {}: {error}",
                    entry.path().display()
                );
                continue;
            }
        };
        snapshots.push(snapshot);
    }

    snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.captured_at));
    Ok(snapshots)
}

fn prune(dir: &Path, now: i64) -> Result<()> {
    let snapshots = snapshots_in(dir)?;
    for (index, snapshot) in snapshots.into_iter().enumerate() {
        if index < LIMIT && snapshot.captured_at >= now - MAX_AGE_SECONDS {
            continue;
        }
        let short = snapshot
            .digest
            .strip_prefix("sha256:")
            .unwrap_or(&snapshot.digest);
        let short = &short[..short.len().min(12)];
        let path = dir.join(format!("{}-{short}.json", snapshot.captured_at));
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use patch_engine_core::catalog::{App, DownloadUrls, InstallerType, VersionSource};

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-snapshots-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

    fn manifest(id: &str) -> Manifest {
        Manifest::from_apps(vec![App {
            id: id.into(),
            name: id.into(),
            bundle_id: format!("com.example.{id}"),
            install_path: "/Applications/Test.app".into(),
            version_source: Some(VersionSource::FixedUrl {
                url: "https://example.com/Test-1.0.0.pkg".into(),
            }),
            download_url: DownloadUrls {
                universal: Some("https://example.com/Test-1.0.0.pkg".into()),
                ..DownloadUrls::default()
            },
            installer_type: InstallerType::Pkg,
            install_mode: Default::default(),
            managed_by: None,
            expected_team_id: "TEAMID".into(),
            installed_version_key: Default::default(),
            version_command: None,
            sha256: None,
            blocking_processes: Vec::new(),
            min_os: None,
        }])
    }

    #[test]
    fn records_and_finds_snapshots() {
        let dir = temp_dir("find");
        let first = manifest("one");
        record_in(&dir, &first, "sha256:aaaa", None).unwrap();

        let found = find_in(&dir, i64::MAX).unwrap().unwrap();
        assert_eq!(found.digest, "sha256:aaaa");
        assert_eq!(found.manifest.apps[0].id, "one");

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_catalogs_do_not_add_files() {
        let dir = temp_dir("duplicate");
        let catalog = manifest("one");
        record_in(&dir, &catalog, "sha256:aaaa", Some("2026-12-11T19:38:14Z")).unwrap();
        record_in(&dir, &catalog, "sha256:aaaa", Some("2026-12-11T19:38:14Z")).unwrap();
        assert_eq!(snapshots_in(&dir).unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_the_newest_snapshot_before_a_time() {
        let dir = temp_dir("at");
        let catalog = manifest("one");
        record_in(&dir, &catalog, "sha256:aaaa", None).unwrap();

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        assert!(find_in(&dir, now - 60).unwrap().is_none());
        assert!(find_in(&dir, now + 60).unwrap().is_some());

        std::fs::remove_dir_all(dir).unwrap();
    }
}
