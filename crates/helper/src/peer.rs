//! Peer credentials and code-signature checks for helper connections.

use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use patch_engine_core::Result;

/// Identifier the engine binary must carry.
pub const ENGINE_IDENTIFIER: &str = "com.helloworldpc.patch-engine";
/// Team ID baked into a release helper build.
pub const ENGINE_TEAM_ID: Option<&str> = option_env!("PATCH_ENGINE_TEAM_ID");

const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    pub uid: libc::uid_t,
    pub pid: libc::pid_t,
    pub path: PathBuf,
}

#[link(name = "proc")]
extern "C" {
    fn proc_pidpath(pid: libc::c_int, buffer: *mut libc::c_void, buffersize: u32) -> libc::c_int;
}

/// Verify the connecting process is the signed engine.
pub fn verify_peer(fd: RawFd) -> Result<PeerInfo> {
    let uid = peer_uid(fd)?;
    if uid == 0 {
        return Err("refusing a root peer".into());
    }

    let pid = peer_pid(fd)?;
    let path = pid_path(pid)?;
    verify_code_signature(&path)?;
    Ok(PeerInfo { uid, pid, path })
}

fn peer_uid(fd: RawFd) -> Result<libc::uid_t> {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    let rc = unsafe { libc::getpeereid(fd, &mut uid, &mut gid) };
    if rc != 0 {
        return Err(format!("getpeereid: {}", std::io::Error::last_os_error()).into());
    }
    Ok(uid)
}

fn peer_pid(fd: RawFd) -> Result<libc::pid_t> {
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_LOCAL,
            libc::LOCAL_PEERPID,
            &mut pid as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        return Err(format!("LOCAL_PEERPID: {}", std::io::Error::last_os_error()).into());
    }
    if pid <= 0 {
        return Err("LOCAL_PEERPID returned an invalid pid".into());
    }
    Ok(pid)
}

fn pid_path(pid: libc::pid_t) -> Result<PathBuf> {
    let mut buffer = [0u8; PROC_PIDPATHINFO_MAXSIZE];
    let length = unsafe {
        proc_pidpath(
            pid,
            buffer.as_mut_ptr() as *mut libc::c_void,
            buffer.len() as u32,
        )
    };
    if length <= 0 {
        return Err(format!("proc_pidpath for pid {pid} failed").into());
    }
    Ok(PathBuf::from(
        String::from_utf8_lossy(&buffer[..length as usize]).into_owned(),
    ))
}

fn verify_code_signature(path: &Path) -> Result<()> {
    codesign(&["--verify", "--strict", "--verbose=2"], path)?;
    let details = codesign(&["-dv", "--verbose=4"], path)?;
    let mut text = String::from_utf8_lossy(&details.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&details.stderr));

    let identifier =
        parse_key(&text, "Identifier=").ok_or("engine has no code-signing identifier")?;
    if identifier != ENGINE_IDENTIFIER {
        return Err(format!(
            "engine identifier mismatch: expected {ENGINE_IDENTIFIER}, got {identifier}"
        )
        .into());
    }

    if let Some(expected) = ENGINE_TEAM_ID {
        let team = parse_key(&text, "TeamIdentifier=");
        if team.as_deref() != Some(expected) {
            return Err(format!(
                "engine Team ID mismatch: expected {expected}, got {}",
                team.unwrap_or_else(|| "not set".into())
            )
            .into());
        }
    }

    Ok(())
}

fn codesign(args: &[&str], path: &Path) -> Result<Output> {
    let output = Command::new("codesign")
        .args(args)
        .arg(path)
        .output()
        .map_err(|e| format!("codesign: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "codesign failed for {}: {}{}",
            path.display(),
            stderr,
            stdout
        )
        .into());
    }
    Ok(output)
}

fn parse_key(output: &str, key: &str) -> Option<String> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix(key))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_identifier_and_team_id() {
        let output = "Identifier=com.example\nTeamIdentifier=BQR82RBBHL\n";
        assert_eq!(parse_key(output, "Identifier="), Some("com.example".into()));
        assert_eq!(
            parse_key(output, "TeamIdentifier="),
            Some("BQR82RBBHL".into())
        );
    }

    #[test]
    fn resolves_the_current_process_path() {
        let path = pid_path(std::process::id() as libc::pid_t).unwrap();
        assert!(path.is_absolute());
        assert!(path.exists());
    }
}
