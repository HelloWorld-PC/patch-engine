//! macOS installer adapter: verification, dmg/zip extraction, user-mode copy.

use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use patch_engine_core::{App, InstalledVersionKey, InstallerType, Result};
use patch_engine_protocol::helper::is_managed_install_path;

use crate::installed_version;

/// Outcome of an install attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    Installed {
        path: PathBuf,
        version: Option<String>,
    },
    RequiresHelper {
        reason: String,
    },
}

/// The minimal, validated description the helper needs to install an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallSpec {
    pub app_id: String,
    pub app_name: String,
    pub bundle_id: String,
    pub install_path: String,
    pub expected_team_id: String,
    pub installer_type: InstallerType,
    pub installed_version_key: InstalledVersionKey,
}

impl InstallSpec {
    pub fn validate(&self) -> Result<()> {
        if self.app_id.trim().is_empty()
            || self.bundle_id.trim().is_empty()
            || self.expected_team_id.trim().is_empty()
        {
            return Err("install spec has an empty id, bundle id or Team ID".into());
        }
        if !is_managed_install_path(&self.install_path) {
            return Err(format!(
                "{}: install_path must be under /Applications, /Library/Java/JavaVirtualMachines, /Library/Frameworks/Python.framework/Versions or /usr/local",
                self.app_id
            )
            .into());
        }
        if Path::new(&self.install_path)
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(format!("{}: install_path must not contain '..'", self.app_id).into());
        }
        Ok(())
    }

    pub fn install_path(&self) -> PathBuf {
        PathBuf::from(&self.install_path)
    }
}

/// Download cache for the user-mode engine. Fails closed without `HOME`.
pub fn cache_dir() -> Result<PathBuf> {
    cache_dir_with(
        std::env::var_os("PATCH_ENGINE_CACHE_DIR").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn cache_dir_with(override_dir: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = override_dir {
        if !dir.as_os_str().is_empty() {
            return Ok(dir);
        }
    }
    cache_dir_with_home(home)
}

fn cache_dir_with_home(home: Option<PathBuf>) -> Result<PathBuf> {
    let home = home.ok_or("HOME is not set; cannot resolve ~/Library/Caches/patch-engine")?;
    Ok(home.join("Library/Caches/patch-engine/downloads"))
}

/// Install a downloaded artifact. Phase 2 supports user mode only.
pub fn install(app: &App, artifact: &Path, user_mode: bool) -> Result<InstallOutcome> {
    if !user_mode {
        return Ok(InstallOutcome::RequiresHelper {
            reason: format!(
                "{} needs the root helper to install into /Applications",
                app.name
            ),
        });
    }

    match app.installer_type {
        InstallerType::Dmg => install_dmg(app, artifact),
        InstallerType::Zip => install_zip(app, artifact),
        InstallerType::Pkg => install_pkg(app, artifact),
        InstallerType::PkgInDmg => install_pkg_in_dmg(app, artifact),
    }
}

fn install_dmg(app: &App, dmg: &Path) -> Result<InstallOutcome> {
    let mount = MountedDmg::attach(dmg)?;
    let source = find_app(mount.path(), &app.bundle_id)?;
    verify_app(&source, &app.expected_team_id)?;
    let dest = app.install_path(true)?;
    let new_path = copy_app(&source, &dest)?;
    if let Err(error) = verify_app(&new_path, &app.expected_team_id) {
        let _ = std::fs::remove_dir_all(&new_path);
        return Err(error);
    }
    swap_app(&new_path, &dest)?;
    let version = installed_version(app, true)?;
    Ok(InstallOutcome::Installed {
        path: dest,
        version,
    })
}

fn install_zip(app: &App, zip: &Path) -> Result<InstallOutcome> {
    let extract = extraction_dir(zip);
    let _ = std::fs::remove_dir_all(&extract);
    std::fs::create_dir_all(&extract).map_err(|e| format!("{}: {e}", extract.display()))?;
    run(
        Command::new("ditto")
            .args(["-x", "-k"])
            .arg(zip)
            .arg(&extract),
        "ditto -x",
    )?;
    let source = find_app(&extract, &app.bundle_id)?;
    verify_app(&source, &app.expected_team_id)?;
    let dest = app.install_path(true)?;
    let new_path = copy_app(&source, &dest)?;
    if let Err(error) = verify_app(&new_path, &app.expected_team_id) {
        let _ = std::fs::remove_dir_all(&new_path);
        return Err(error);
    }
    swap_app(&new_path, &dest)?;
    let version = installed_version(app, true)?;
    let _ = std::fs::remove_dir_all(&extract);
    Ok(InstallOutcome::Installed {
        path: dest,
        version,
    })
}

fn install_pkg(app: &App, pkg: &Path) -> Result<InstallOutcome> {
    verify_pkg(pkg, &app.expected_team_id)?;
    Ok(InstallOutcome::RequiresHelper {
        reason: format!(
            "{} is distributed as a pkg and user mode cannot install it; \
             run without --user-mode to use the root helper",
            app.name
        ),
    })
}

fn install_pkg_in_dmg(app: &App, dmg: &Path) -> Result<InstallOutcome> {
    let mount = MountedDmg::attach(dmg)?;
    let pkg = find_pkg(mount.path())?;
    verify_pkg(&pkg, &app.expected_team_id)?;
    Ok(InstallOutcome::RequiresHelper {
        reason: format!(
            "{} is distributed as a pkg inside a dmg and user mode cannot install it; \
             run without --user-mode to use the root helper",
            app.name
        ),
    })
}

/// Verify an artifact without installing it.
pub fn verify_artifact(spec: &InstallSpec, artifact: &Path) -> Result<()> {
    spec.validate()?;
    match spec.installer_type {
        InstallerType::Pkg => verify_pkg(artifact, &spec.expected_team_id),
        InstallerType::PkgInDmg => verify_pkg_in_dmg(spec, artifact),
        InstallerType::Dmg => verify_dmg(spec, artifact),
        InstallerType::Zip => verify_zip(spec, artifact),
    }
}

fn verify_dmg(spec: &InstallSpec, dmg: &Path) -> Result<()> {
    let mount = MountedDmg::attach(dmg)?;
    let source = find_app(mount.path(), &spec.bundle_id)?;
    verify_app(&source, &spec.expected_team_id)
}

fn verify_zip(spec: &InstallSpec, zip: &Path) -> Result<()> {
    let extract = extraction_dir(zip);
    let _ = std::fs::remove_dir_all(&extract);
    std::fs::create_dir_all(&extract).map_err(|e| format!("{}: {e}", extract.display()))?;
    run(
        Command::new("ditto")
            .args(["-x", "-k"])
            .arg(zip)
            .arg(&extract),
        "ditto -x",
    )?;
    let source = find_app(&extract, &spec.bundle_id)?;
    verify_app(&source, &spec.expected_team_id)?;
    let _ = std::fs::remove_dir_all(&extract);
    Ok(())
}

fn verify_pkg_in_dmg(spec: &InstallSpec, dmg: &Path) -> Result<()> {
    let mount = MountedDmg::attach(dmg)?;
    let pkg = find_pkg(mount.path())?;
    verify_pkg(&pkg, &spec.expected_team_id)
}

/// Install a verified artifact as root. The helper calls this.
pub fn install_root(spec: &InstallSpec, artifact: &Path, cache: &Path) -> Result<InstallOutcome> {
    spec.validate()?;
    match spec.installer_type {
        InstallerType::Pkg => install_pkg_root(spec, artifact),
        InstallerType::PkgInDmg => install_pkg_in_dmg_root(spec, artifact, cache),
        InstallerType::Dmg => install_dmg_root(spec, artifact, cache),
        InstallerType::Zip => install_zip_root(spec, artifact),
    }
}

fn install_dmg_root(spec: &InstallSpec, dmg: &Path, cache: &Path) -> Result<InstallOutcome> {
    let mount = MountedDmg::attach_in(dmg, cache)?;
    let source = find_app(mount.path(), &spec.bundle_id)?;
    verify_app(&source, &spec.expected_team_id)?;
    install_verified_app(spec, &source)
}

fn install_zip_root(spec: &InstallSpec, zip: &Path) -> Result<InstallOutcome> {
    let extract = extraction_dir(zip);
    let _ = std::fs::remove_dir_all(&extract);
    std::fs::create_dir_all(&extract).map_err(|e| format!("{}: {e}", extract.display()))?;
    run(
        Command::new("ditto")
            .args(["-x", "-k"])
            .arg(zip)
            .arg(&extract),
        "ditto -x",
    )?;
    let source = find_app(&extract, &spec.bundle_id)?;
    verify_app(&source, &spec.expected_team_id)?;
    let outcome = install_verified_app(spec, &source);
    let _ = std::fs::remove_dir_all(&extract);
    outcome
}

fn install_verified_app(spec: &InstallSpec, source: &Path) -> Result<InstallOutcome> {
    let dest = spec.install_path();
    let new_path = copy_app(source, &dest)?;
    if let Err(error) = verify_app(&new_path, &spec.expected_team_id) {
        let _ = std::fs::remove_dir_all(&new_path);
        return Err(error);
    }
    swap_app(&new_path, &dest)?;
    finish_install(spec, &dest)
}

fn install_pkg_root(spec: &InstallSpec, pkg: &Path) -> Result<InstallOutcome> {
    verify_pkg(pkg, &spec.expected_team_id)?;
    run(
        Command::new("installer")
            .args(["-pkg"])
            .arg(pkg)
            .args(["-target", "/"]),
        "installer",
    )?;
    let dest = spec.install_path();
    finish_install(spec, &dest)
}

fn install_pkg_in_dmg_root(spec: &InstallSpec, dmg: &Path, cache: &Path) -> Result<InstallOutcome> {
    let mount = MountedDmg::attach_in(dmg, cache)?;
    let pkg = find_pkg(mount.path())?;
    verify_pkg(&pkg, &spec.expected_team_id)?;
    run(
        Command::new("installer")
            .args(["-pkg"])
            .arg(&pkg)
            .args(["-target", "/"]),
        "installer",
    )?;
    let dest = spec.install_path();
    finish_install(spec, &dest)
}

fn finish_install(spec: &InstallSpec, dest: &Path) -> Result<InstallOutcome> {
    let pkg_install = matches!(
        spec.installer_type,
        InstallerType::Pkg | InstallerType::PkgInDmg
    );
    // A verified pkg may install outside /Applications (Java, Python, Node).
    // dmg/zip installs always verify the extracted app, wherever it lives.
    let verify_installed = spec.install_path.starts_with("/Applications/") || !pkg_install;
    if verify_installed {
        verify_app(dest, &spec.expected_team_id)?;
    } else if !dest.exists() {
        return Err(format!("{}: installed path missing", dest.display()).into());
    }

    // The helper runs as root. Never execute a catalog-managed Node/Python
    // binary from a possibly admin-writable path just to read its version.
    let version = if verify_installed {
        match spec.installed_version_key {
            InstalledVersionKey::Node
            | InstalledVersionKey::Python
            | InstalledVersionKey::Java8
            | InstalledVersionKey::Command => None,
            key => crate::imp::installed_version_at(dest, key)?,
        }
    } else {
        None
    };
    Ok(InstallOutcome::Installed {
        path: dest.to_path_buf(),
        version,
    })
}

fn extraction_dir(zip: &Path) -> PathBuf {
    zip.parent()
        .unwrap_or_else(|| Path::new("."))
        .join("extract")
}

struct MountedDmg {
    path: PathBuf,
}

impl MountedDmg {
    fn attach(dmg: &Path) -> Result<Self> {
        Self::attach_in(dmg, &cache_dir()?)
    }

    fn attach_in(dmg: &Path, cache: &Path) -> Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let mount = cache
            .join("mounts")
            .join(format!("{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&mount).map_err(|e| format!("{}: {e}", mount.display()))?;
        let mount_str = mount.to_str().ok_or("mount path is not valid UTF-8")?;
        let result = run(
            Command::new("hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-mountpoint", mount_str])
                .arg(dmg),
            "hdiutil attach",
        );
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&mount);
            return Err(error);
        }
        Ok(Self { path: mount })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for MountedDmg {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil")
            .args(["detach", "-force"])
            .arg(&self.path)
            .output();
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn find_app(root: &Path, bundle_id: &str) -> Result<PathBuf> {
    let mut apps = Vec::new();
    collect_paths(root, "app", 0, &mut apps)?;
    for app in &apps {
        if bundle_id_of(app).as_deref() == Some(bundle_id) {
            return Ok(app.clone());
        }
    }
    Err(format!("no app with bundle id {bundle_id} under {}", root.display()).into())
}

fn find_pkg(root: &Path) -> Result<PathBuf> {
    let mut packages = Vec::new();
    collect_paths(root, "pkg", 0, &mut packages)?;
    packages
        .into_iter()
        .next()
        .ok_or_else(|| format!("no pkg under {}", root.display()).into())
}

const MOUNT_METADATA: &[&str] = &[
    ".TemporaryItems",
    ".Trashes",
    ".fseventsd",
    ".Spotlight-V100",
    ".background",
];

fn is_mount_metadata(name: &std::ffi::OsStr) -> bool {
    MOUNT_METADATA
        .iter()
        .any(|metadata| name == std::ffi::OsStr::new(metadata))
}

fn collect_paths(dir: &Path, extension: &str, depth: usize, out: &mut Vec<PathBuf>) -> Result<()> {
    if depth > 3 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if is_mount_metadata(&entry.file_name()) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
                out.push(path);
            } else {
                collect_paths(&path, extension, depth + 1, out)?;
            }
        } else if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
            out.push(path);
        }
    }
    Ok(())
}

fn bundle_id_of(app: &Path) -> Option<String> {
    let info = app.join("Contents/Info.plist");
    let value = plist::Value::from_file(info).ok()?;
    value
        .as_dictionary()?
        .get("CFBundleIdentifier")?
        .as_string()
        .map(str::to_string)
}

pub(crate) fn verify_app(path: &Path, expected_team_id: &str) -> Result<()> {
    run(
        Command::new("codesign")
            .args(["--verify", "--deep", "--strict", "--verbose=2"])
            .arg(path),
        "codesign --verify",
    )?;
    let details = run(
        Command::new("codesign")
            .args(["-dv", "--verbose=4"])
            .arg(path),
        "codesign -dv",
    )?;
    let team = parse_team_id(&details.stderr)
        .or_else(|| parse_team_id(&details.stdout))
        .ok_or_else(|| format!("{}: no TeamIdentifier in codesign output", path.display()))?;
    if team != expected_team_id {
        return Err(format!(
            "{}: Team ID mismatch: expected {expected_team_id}, got {team}",
            path.display()
        )
        .into());
    }
    run(
        Command::new("spctl")
            .args(["-a", "-vv", "--type", "execute"])
            .arg(path),
        "spctl",
    )?;
    Ok(())
}

pub(crate) fn verify_pkg(path: &Path, expected_team_id: &str) -> Result<()> {
    let details = run(
        Command::new("pkgutil")
            .args(["--check-signature"])
            .arg(path),
        "pkgutil --check-signature",
    )?;
    let team = parse_pkg_team_id(&details.stdout)
        .or_else(|| parse_pkg_team_id(&details.stderr))
        .ok_or_else(|| {
            format!(
                "{}: no Developer ID Installer in pkgutil output",
                path.display()
            )
        })?;
    if team != expected_team_id {
        return Err(format!(
            "{}: Team ID mismatch: expected {expected_team_id}, got {team}",
            path.display()
        )
        .into());
    }
    run(
        Command::new("spctl")
            .args(["-a", "-vv", "-t", "install"])
            .arg(path),
        "spctl -t install",
    )?;
    Ok(())
}

fn parse_team_id(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .lines()
        .find_map(|line| line.trim().strip_prefix("TeamIdentifier="))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse_pkg_team_id(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .lines()
        .find(|line| line.contains("Developer ID Installer:"))
        .and_then(|line| {
            let start = line.rfind('(')?;
            let end = line.rfind(')')?;
            (end > start + 1).then(|| line[start + 1..end].to_string())
        })
}

fn copy_app(source: &Path, dest: &Path) -> Result<PathBuf> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("{} has no parent", dest.display()))?;
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{} has no file name", dest.display()))?;
    let new_path = parent.join(format!(".{name}.patch-engine-new"));
    let _ = std::fs::remove_dir_all(&new_path);

    let result = run(Command::new("ditto").arg(source).arg(&new_path), "ditto");
    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&new_path);
        return Err(error);
    }
    Ok(new_path)
}

fn swap_app(new_path: &Path, dest: &Path) -> Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("{} has no parent", dest.display()))?;
    let name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{} has no file name", dest.display()))?;
    let old_path = parent.join(format!(".{name}.patch-engine-old"));
    let _ = std::fs::remove_dir_all(&old_path);

    if dest.exists() {
        std::fs::rename(dest, &old_path).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    if let Err(error) = std::fs::rename(new_path, dest) {
        if old_path.exists() {
            let _ = std::fs::rename(&old_path, dest);
        }
        let _ = std::fs::remove_dir_all(new_path);
        return Err(format!("{}: {error}", dest.display()).into());
    }
    let _ = std::fs::remove_dir_all(&old_path);
    Ok(())
}

fn run(command: &mut Command, label: &str) -> Result<Output> {
    let output = command.output().map_err(|e| format!("{label}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("{label} failed ({}): {}{}", output.status, stderr, stdout).into());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    const INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>com.example.test</string>
</dict>
</plist>"#;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-installer-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn parses_a_team_id() {
        let output = b"Identifier=com.example\nTeamIdentifier=VDXQ22DGB9\n";
        assert_eq!(parse_team_id(output), Some("VDXQ22DGB9".into()));
    }

    #[test]
    fn parses_a_pkg_team_id() {
        let output =
            b"Certificate Chain:\n  1. Developer ID Installer: Example, Inc. (BQR82RBBHL)\n";
        assert_eq!(parse_pkg_team_id(output), Some("BQR82RBBHL".into()));
    }

    #[test]
    fn finds_an_app_by_bundle_id() {
        let root = temp_dir("find-app");
        let contents = root.join("Test.app/Contents");
        fs::create_dir_all(&contents).unwrap();
        fs::write(contents.join("Info.plist"), INFO_PLIST).unwrap();

        assert_eq!(
            find_app(&root, "com.example.test").unwrap(),
            root.join("Test.app")
        );
        assert!(find_app(&root, "com.example.missing").is_err());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_a_pkg() {
        let root = temp_dir("find-pkg");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Test.pkg"), b"pkg").unwrap();

        assert_eq!(find_pkg(&root).unwrap(), root.join("Test.pkg"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replaces_an_app_atomically() {
        let root = temp_dir("replace");
        let source = root.join("Source.app");
        let dest = root.join("Applications/Dest.app");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("new.txt"), b"new").unwrap();
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("old.txt"), b"old").unwrap();

        let new_path = copy_app(&source, &dest).unwrap();
        swap_app(&new_path, &dest).unwrap();

        assert!(dest.join("new.txt").exists());
        assert!(!dest.join("old.txt").exists());
        assert!(!root
            .join("Applications/.Dest.app.patch-engine-new")
            .exists());
        assert!(!root
            .join("Applications/.Dest.app.patch-engine-old")
            .exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn collect_paths_skips_hidden_mount_metadata() {
        let root = temp_dir("hidden");
        fs::create_dir_all(root.join("Good.app")).unwrap();
        fs::create_dir_all(root.join(".Hidden/Inside.app")).unwrap();
        let hidden = root.join(".TemporaryItems");
        fs::create_dir_all(&hidden).unwrap();
        fs::set_permissions(&hidden, PermissionsExt::from_mode(0o000)).unwrap();

        let mut apps = Vec::new();
        collect_paths(&root, "app", 0, &mut apps).unwrap();
        assert_eq!(apps.len(), 2);
        assert!(apps.iter().any(|app| app.ends_with("Good.app")));
        assert!(apps.iter().any(|app| app.ends_with(".Hidden/Inside.app")));

        fs::set_permissions(&hidden, PermissionsExt::from_mode(0o700)).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn copy_app_cleans_up_after_a_failed_copy() {
        let root = temp_dir("copy-failure");
        let dest = root.join("Applications/Dest.app");

        let error = copy_app(&root.join("Missing.app"), &dest).unwrap_err();
        assert!(error.to_string().contains("ditto"));
        assert!(!root
            .join("Applications/.Dest.app.patch-engine-new")
            .exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_an_unsigned_app() {
        let root = temp_dir("unsigned-app");
        let app = root.join("Test.app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        fs::write(app.join("Contents/Info.plist"), INFO_PLIST).unwrap();

        assert!(verify_app(&app, "BQR82RBBHL").is_err());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_an_unsigned_pkg() {
        let root = temp_dir("unsigned-pkg");
        fs::create_dir_all(&root).unwrap();
        let pkg = root.join("Test.pkg");
        fs::write(&pkg, b"not a pkg").unwrap();

        assert!(verify_pkg(&pkg, "BQR82RBBHL").is_err());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cache_dir_prefers_override_and_falls_back_to_home() {
        let override_dir = PathBuf::from("/tmp/patch-engine-cache");
        assert_eq!(
            cache_dir_with(Some(override_dir.clone()), None).unwrap(),
            override_dir
        );
        let home = PathBuf::from("/Users/example");
        assert_eq!(
            cache_dir_with(Some(PathBuf::new()), Some(home.clone())).unwrap(),
            home.join("Library/Caches/patch-engine/downloads")
        );
        assert!(cache_dir_with(None, None).is_err());
    }

    #[test]
    fn cache_dir_fails_without_home() {
        assert!(cache_dir_with_home(None).is_err());
        let home = PathBuf::from("/Users/example");
        assert_eq!(
            cache_dir_with_home(Some(home.clone())).unwrap(),
            home.join("Library/Caches/patch-engine/downloads")
        );
    }
}
