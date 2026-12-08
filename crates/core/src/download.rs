//! Download an installer artifact and hash it while writing.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio::fs::File;
use tokio::io::AsyncWriteExt;

use crate::hex;
use crate::version_source::Fetcher;
use crate::Result;

/// Refuse to write more than this, so a bad URL cannot fill the disk.
pub const MAX_DOWNLOAD: u64 = 4 * 1024 * 1024 * 1024;

/// A completed download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub path: PathBuf,
    pub sha256: String,
    pub bytes: u64,
}

impl Fetcher {
    /// Download `url` to `dest`, hashing while writing.
    ///
    /// Data goes to a hidden `.part` file first and is renamed only after a
    /// complete download, so `dest` is never a partial artifact.
    pub async fn download(&self, url: &str, dest: &Path) -> Result<Download> {
        if let Some(parent) = dest
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("{}: {e}", parent.display()))?;
        }

        let file_name = dest
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download");
        let part = dest.with_file_name(format!(".{file_name}.part"));
        let result = self.download_inner(url, dest, &part).await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        result
    }

    async fn download_inner(&self, url: &str, dest: &Path, part: &Path) -> Result<Download> {
        let mut response = self
            .client()
            .get(url)
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("{url}: HTTP {status}").into());
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_DOWNLOAD)
        {
            return Err(format!("{url}: download larger than {MAX_DOWNLOAD} bytes").into());
        }

        let mut file = File::create(part)
            .await
            .map_err(|e| format!("{}: {e}", part.display()))?;
        let mut hasher = Sha256::new();
        let mut bytes = 0u64;

        while let Some(chunk) = response.chunk().await.map_err(|e| format!("{url}: {e}"))? {
            bytes += chunk.len() as u64;
            if bytes > MAX_DOWNLOAD {
                return Err(format!("{url}: download larger than {MAX_DOWNLOAD} bytes").into());
            }
            hasher.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("{}: {e}", part.display()))?;
        }

        file.flush()
            .await
            .map_err(|e| format!("{}: {e}", part.display()))?;
        drop(file);
        tokio::fs::rename(part, dest)
            .await
            .map_err(|e| format!("{}: {e}", dest.display()))?;

        Ok(Download {
            path: dest.to_path_buf(),
            sha256: hex::encode(hasher.finalize().as_slice()),
            bytes,
        })
    }
}

/// SHA-256 of a byte slice, as lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize().as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_known_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
