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

impl Download {
    /// Check the expected SHA-256, removing the artifact on a mismatch.
    pub fn verify_sha256(&self, expected: &str) -> Result<()> {
        if self.sha256.eq_ignore_ascii_case(expected) {
            return Ok(());
        }
        let _ = std::fs::remove_file(&self.path);
        Err(format!("sha256 mismatch: expected {expected}, got {}", self.sha256).into())
    }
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
            .download_client()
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
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-download-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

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

    #[test]
    fn removes_the_artifact_on_sha256_mismatch() {
        let path = temp_file("mismatch");
        std::fs::write(&path, b"x").unwrap();
        let download = Download {
            path: path.clone(),
            sha256: "aa".into(),
            bytes: 1,
        };

        let error = download.verify_sha256("bb").unwrap_err().to_string();
        assert!(error.contains("sha256 mismatch"));
        assert!(!path.exists());
    }

    #[test]
    fn accepts_a_matching_sha256() {
        let path = temp_file("match");
        std::fs::write(&path, b"x").unwrap();
        let download = Download {
            path: path.clone(),
            sha256: "aa".into(),
            bytes: 1,
        };

        download.verify_sha256("AA").unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_file(path);
    }
}
