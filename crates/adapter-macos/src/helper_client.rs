//! Client for the root helper Unix socket.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use patch_engine_core::Result;
use patch_engine_protocol::helper::{InstallRequest, InstallResponse};

pub const SOCKET_PATH: &str = "/var/run/patch-engine/helper.sock";
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_RESPONSE: u64 = 64 * 1024;

/// Ask the root helper to install one verified artifact.
pub fn install_via_helper(request: &InstallRequest) -> Result<InstallResponse> {
    request.validate()?;

    let socket = std::env::var_os("PATCH_ENGINE_HELPER_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(SOCKET_PATH));
    let mut stream =
        UnixStream::connect(&socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    stream
        .set_write_timeout(Some(WRITE_TIMEOUT))
        .map_err(|e| format!("helper socket write timeout: {e}"))?;
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|e| format!("helper socket read timeout: {e}"))?;

    let mut line = serde_json::to_vec(request)?;
    line.push(b'\n');
    stream
        .write_all(&line)
        .map_err(|e| format!("helper request: {e}"))?;
    stream.flush().map_err(|e| format!("helper request: {e}"))?;

    let mut reply = String::new();
    let mut reader = BufReader::new(stream.take(MAX_RESPONSE));
    reader
        .read_line(&mut reply)
        .map_err(|e| format!("helper response: {e}"))?;
    if reply.trim().is_empty() {
        return Err("helper closed the connection without a response".into());
    }
    serde_json::from_str(&reply).map_err(|e| format!("helper response: {e}").into())
}
