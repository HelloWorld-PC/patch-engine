//! Helper socket server: peer auth, staged copy, root install.

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use patch_engine_core::{InstalledVersionKey, InstallerType, Result};
use patch_engine_macos::{install_root, InstallOutcome, InstallSpec};
use patch_engine_protocol::helper::{InstallRequest, InstallResponse};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::time::timeout;

use crate::peer;

const DEFAULT_SOCKET: &str = "/var/run/patch-engine/helper.sock";
const DEFAULT_STAGING: &str = "/var/run/patch-engine/staging";
const DEFAULT_LOG: &str = "/var/log/patch-engine-helper.log";
const MAX_REQUEST: u64 = 64 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(30);

pub async fn run() -> Result<()> {
    if unsafe { libc::geteuid() } != 0 {
        return Err("patch-engine-helper must run as root".into());
    }
    if cfg!(not(debug_assertions)) && peer::ENGINE_TEAM_ID.is_none() {
        return Err("release helper built without PATCH_ENGINE_TEAM_ID".into());
    }

    let socket = socket_path();
    let staging = staging_dir();
    if let Some(parent) = socket.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        set_mode(parent, 0o755)?;
    }
    std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    set_mode(&staging, 0o700)?;
    let cache = staging.join("cache");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    set_mode(&cache, 0o700)?;

    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    set_mode(&socket, 0o666)?;
    log(&format!("listening on {}", socket.display()));

    loop {
        let (stream, _) = listener
            .accept()
            .await
            .map_err(|e| format!("accept: {e}"))?;
        if let Err(error) = handle_connection(stream, &staging, &cache).await {
            log(&format!("request rejected: {error}"));
        }
    }
}

async fn handle_connection(stream: UnixStream, staging: &Path, cache: &Path) -> Result<()> {
    let fd = stream.as_raw_fd();
    let peer = peer::verify_peer(fd)?;

    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half.take(MAX_REQUEST));
    let mut line = String::new();
    match timeout(READ_TIMEOUT, reader.read_line(&mut line)).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => return Err(format!("request read: {error}").into()),
        Err(_) => return Err("request read timed out".into()),
    }
    if line.trim().is_empty() {
        return Err("empty request".into());
    }
    if line.len() as u64 >= MAX_REQUEST {
        return Err("request too large".into());
    }

    let request: InstallRequest = serde_json::from_str(&line)?;
    request.validate()?;

    // Re-check after reading, so an exec between accept and request is caught.
    peer::verify_peer(fd)?;

    log(&format!(
        "request={} app={} uid={} pid={}",
        request.request_id, request.app_id, peer.uid, peer.pid
    ));

    let response = match process_request(&request, staging, cache) {
        Ok((message, installed_path)) => {
            InstallResponse::success(&request.request_id, message, installed_path)
        }
        Err(error) => InstallResponse::failure(&request.request_id, error.to_string()),
    };

    let mut bytes = serde_json::to_vec(&response)?;
    bytes.push(b'\n');
    write_half
        .write_all(&bytes)
        .await
        .map_err(|e| format!("response write: {e}"))?;
    write_half
        .flush()
        .await
        .map_err(|e| format!("response flush: {e}"))?;
    log(&format!(
        "request={} ok={} message={}",
        response.request_id, response.ok, response.message
    ));
    Ok(())
}

fn process_request(
    request: &InstallRequest,
    staging: &Path,
    cache: &Path,
) -> Result<(String, Option<String>)> {
    let installer_type = parse_installer_type(&request.installer_type)?;
    let installed_version_key = InstalledVersionKey::parse(&request.installed_version_key)
        .ok_or_else(|| {
            format!(
                "unsupported installed_version_key {:?}",
                request.installed_version_key
            )
        })?;
    let spec = InstallSpec {
        app_id: request.app_id.clone(),
        app_name: request.app_name.clone(),
        bundle_id: request.bundle_id.clone(),
        install_path: request.install_path.clone(),
        expected_team_id: request.expected_team_id.clone(),
        installer_type,
        installed_version_key,
    };
    spec.validate()?;

    let request_dir = staging.join(&request.request_id);
    let _ = std::fs::remove_dir_all(&request_dir);
    std::fs::create_dir_all(&request_dir).map_err(|e| format!("{}: {e}", request_dir.display()))?;
    set_mode(&request_dir, 0o700)?;
    let staged = request_dir.join(staged_name(installer_type));

    let result = (|| -> Result<(String, Option<String>)> {
        copy_nofollow(Path::new(&request.artifact_path), &staged)?;
        match install_root(&spec, &staged, cache)? {
            InstallOutcome::Installed { path, version } => {
                let message = match version {
                    Some(version) => format!(
                        "installed {} {} at {}",
                        spec.app_name,
                        version,
                        path.display()
                    ),
                    None => format!("installed {} at {}", spec.app_name, path.display()),
                };
                Ok((message, Some(path.display().to_string())))
            }
            InstallOutcome::RequiresHelper { reason } => Err(reason.into()),
        }
    })();

    let _ = std::fs::remove_dir_all(&request_dir);
    result
}

fn staged_name(installer_type: InstallerType) -> &'static str {
    match installer_type {
        InstallerType::Pkg => "artifact.pkg",
        InstallerType::Dmg | InstallerType::PkgInDmg => "artifact.dmg",
        InstallerType::Zip => "artifact.zip",
    }
}

fn parse_installer_type(value: &str) -> Result<InstallerType> {
    match value {
        "dmg" => Ok(InstallerType::Dmg),
        "pkg" => Ok(InstallerType::Pkg),
        "zip" => Ok(InstallerType::Zip),
        "pkg_in_dmg" => Ok(InstallerType::PkgInDmg),
        other => Err(format!("unsupported installer_type {other:?}").into()),
    }
}

fn copy_nofollow(source: &Path, dest: &Path) -> Result<()> {
    let mut source_file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(source)
        .map_err(|e| format!("{}: {e}", source.display()))?;
    if !source_file
        .metadata()
        .map_err(|e| format!("{}: {e}", source.display()))?
        .file_type()
        .is_file()
    {
        return Err(format!("{}: artifact is not a regular file", source.display()).into());
    }

    let mut dest_file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dest)
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    std::io::copy(&mut source_file, &mut dest_file)
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    dest_file
        .sync_all()
        .map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(())
}

fn set_mode(path: &Path, mode: u32) -> Result<()> {
    let mut permissions = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .permissions();
    permissions.set_mode(mode);
    std::fs::set_permissions(path, permissions)
        .map_err(|e| format!("{}: {e}", path.display()).into())
}

fn socket_path() -> PathBuf {
    std::env::var_os("PATCH_ENGINE_HELPER_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET))
}

fn staging_dir() -> PathBuf {
    std::env::var_os("PATCH_ENGINE_HELPER_STAGING")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STAGING))
}

fn log_path() -> PathBuf {
    std::env::var_os("PATCH_ENGINE_HELPER_LOG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_LOG))
}

fn log(message: &str) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = format!("{stamp} {message}\n");
    eprint!("{line}");
    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = file.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-helper-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn copies_a_regular_file() {
        let root = temp_dir("copy");
        fs::create_dir_all(&root).unwrap();
        let source = root.join("source");
        let dest = root.join("dest");
        fs::write(&source, b"artifact").unwrap();

        copy_nofollow(&source, &dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"artifact");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn refuses_a_symlink() {
        let root = temp_dir("symlink");
        fs::create_dir_all(&root).unwrap();
        let source = root.join("source");
        let link = root.join("link");
        let dest = root.join("dest");
        fs::write(&source, b"artifact").unwrap();
        symlink(&source, &link).unwrap();

        assert!(copy_nofollow(&link, &dest).is_err());
        assert!(!dest.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn staging_name_preserves_the_installer_extension() {
        assert_eq!(staged_name(InstallerType::Pkg), "artifact.pkg");
        assert_eq!(staged_name(InstallerType::Dmg), "artifact.dmg");
        assert_eq!(staged_name(InstallerType::PkgInDmg), "artifact.dmg");
        assert_eq!(staged_name(InstallerType::Zip), "artifact.zip");
    }

    #[test]
    fn parses_installer_types() {
        assert_eq!(parse_installer_type("dmg").unwrap(), InstallerType::Dmg);
        assert_eq!(parse_installer_type("pkg").unwrap(), InstallerType::Pkg);
        assert_eq!(parse_installer_type("zip").unwrap(), InstallerType::Zip);
        assert_eq!(
            parse_installer_type("pkg_in_dmg").unwrap(),
            InstallerType::PkgInDmg
        );
        assert!(parse_installer_type("tar").is_err());
    }
}
