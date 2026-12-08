//! Compiled catalog manifest and its Ed25519 signature.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::catalog::{self, App};
use crate::version_source::Fetcher;
use crate::Result;

/// Bumped when the manifest shape changes incompatibly.
pub const SCHEMA_VERSION: u32 = 1;

/// Unsigned TOML directories are a development convenience, never a release
/// fallback. This is the single policy switch, tested in both directions.
pub const ALLOW_UNSIGNED_DIRS: bool = cfg!(debug_assertions);

/// All catalog entries in one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    pub apps: Vec<App>,
}

impl Manifest {
    /// Build a deterministic manifest, sorted by app id.
    pub fn from_apps(mut apps: Vec<App>) -> Self {
        apps.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            schema_version: SCHEMA_VERSION,
            apps,
        }
    }

    /// The canonical bytes that the signature covers.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(self)?)
    }

    pub fn to_pretty_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Reject a manifest written for a different schema version.
    pub fn check_schema_version(&self) -> Result<()> {
        match self.schema_version.cmp(&SCHEMA_VERSION) {
            Ordering::Equal => Ok(()),
            Ordering::Greater => Err(format!(
                "catalog schema version {} is newer than this build supports ({}); upgrade patch-engine",
                self.schema_version, SCHEMA_VERSION
            )
            .into()),
            Ordering::Less => Err(format!(
                "catalog schema version {} is no longer supported (expected {})",
                self.schema_version, SCHEMA_VERSION
            )
            .into()),
        }
    }

    /// Run the same entry checks as the directory loader.
    pub fn validate(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for app in &self.apps {
            app.validate()?;
            if !ids.insert(app.id.as_str()) {
                return Err(format!("duplicate app id {:?}", app.id).into());
            }
        }
        Ok(())
    }
}

/// A manifest plus its detached Ed25519 signature, both in one JSON file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedManifest {
    pub manifest: Manifest,
    pub signature: String,
}

impl SignedManifest {
    /// Verify the signature over the canonical manifest bytes.
    pub fn verify(&self, key: &VerifyingKey) -> Result<()> {
        let bytes = self.manifest.to_bytes()?;
        let signature = decode_signature(&self.signature)?;
        key.verify(&bytes, &signature)
            .map_err(|_| "catalog signature does not match")?;
        self.manifest.check_schema_version()?;
        self.manifest.validate()
    }

    pub fn to_pretty_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Sign a manifest with a private key.
pub fn sign(manifest: &Manifest, key: &SigningKey) -> Result<SignedManifest> {
    let bytes = manifest.to_bytes()?;
    let signature = key.sign(&bytes);
    Ok(SignedManifest {
        manifest: manifest.clone(),
        signature: hex_encode(&signature.to_bytes()),
    })
}

/// Generate a fresh Ed25519 key pair.
pub fn generate_keypair() -> (SigningKey, VerifyingKey) {
    let signing = SigningKey::generate(&mut OsRng);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

pub fn encode_signing_key(key: &SigningKey) -> String {
    hex_encode(&key.to_bytes())
}

pub fn decode_signing_key(text: &str) -> Result<SigningKey> {
    let bytes = hex_decode(text)?;
    let array: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "private key must be 32 bytes")?;
    Ok(SigningKey::from_bytes(&array))
}

pub fn encode_verifying_key(key: &VerifyingKey) -> String {
    hex_encode(key.as_bytes())
}

pub fn decode_verifying_key(text: &str) -> Result<VerifyingKey> {
    let bytes = hex_decode(text)?;
    let array: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "public key must be 32 bytes")?;
    VerifyingKey::from_bytes(&array).map_err(|e| format!("invalid public key: {e}").into())
}

pub fn read_signing_key(path: &Path) -> Result<SigningKey> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_signing_key(text.trim()).map_err(|e| format!("{}: {e}", path.display()).into())
}

pub fn read_verifying_key(path: &Path) -> Result<VerifyingKey> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_verifying_key(text.trim()).map_err(|e| format!("{}: {e}", path.display()).into())
}

pub fn read_signed_manifest(path: &Path) -> Result<SignedManifest> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let signed = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(signed)
}

/// The public key baked into this build, if any.
///
/// Set `PATCH_ENGINE_CATALOG_PUBKEY` to the hex-encoded public key when
/// building a release. `--catalog-key` in debug builds overrides this.
pub fn embedded_public_key() -> Result<Option<VerifyingKey>> {
    match option_env!("PATCH_ENGINE_CATALOG_PUBKEY") {
        Some(value) if !value.trim().is_empty() => {
            let key = decode_verifying_key(value.trim())
                .map_err(|e| format!("PATCH_ENGINE_CATALOG_PUBKEY: {e}"))?;
            Ok(Some(key))
        }
        _ => Ok(None),
    }
}

/// Load a catalog from a directory, a signed manifest file, or a URL.
///
/// The boolean is `true` for a verified signed manifest and `false` for an
/// unsigned development directory.
pub async fn load_catalog(
    source: &str,
    key: Option<&VerifyingKey>,
    fetcher: &Fetcher,
) -> Result<(Manifest, bool)> {
    load_catalog_with(source, key, fetcher, ALLOW_UNSIGNED_DIRS).await
}

async fn load_catalog_with(
    source: &str,
    key: Option<&VerifyingKey>,
    fetcher: &Fetcher,
    allow_unsigned_dirs: bool,
) -> Result<(Manifest, bool)> {
    if source.starts_with("http://") || source.starts_with("https://") {
        let key = key.ok_or("signed catalog requires a public key")?;
        let body = fetcher.text(source).await?;
        let signed: SignedManifest =
            serde_json::from_str(&body).map_err(|e| format!("{source}: {e}"))?;
        signed.verify(key)?;
        return Ok((signed.manifest, true));
    }

    let path = Path::new(source);
    if path.is_dir() {
        if !allow_unsigned_dirs {
            return Err(
                "release builds require a signed catalog manifest; an unsigned TOML directory is only accepted in debug builds"
                    .into(),
            );
        }
        let apps = catalog::load_dir(path)?;
        let manifest = Manifest::from_apps(apps);
        manifest.validate()?;
        return Ok((manifest, false));
    }
    if path.is_file() {
        let key = key.ok_or("signed catalog requires a public key")?;
        let signed = read_signed_manifest(path)?;
        signed.verify(key)?;
        return Ok((signed.manifest, true));
    }

    Err(format!("catalog not found: {source}").into())
}

/// A [`CatalogSource`](crate::traits::CatalogSource) backed by a manifest.
#[derive(Debug, Clone)]
pub struct ManifestCatalog {
    pub manifest: Manifest,
}

impl crate::traits::CatalogSource for ManifestCatalog {
    fn apps(&self) -> Result<Vec<App>> {
        Ok(self.manifest.apps.clone())
    }
}

fn decode_signature(text: &str) -> Result<Signature> {
    let bytes = hex_decode(text)?;
    let array: [u8; 64] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "signature must be 64 bytes")?;
    Ok(Signature::from_bytes(&array))
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return Err("hex value has an odd number of characters".into());
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().as_chunks::<2>().0 {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(format!("invalid hex character {:?}", byte as char).into()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::catalog::{DownloadUrls, InstallerType, VersionSource};

    const VALID_TOML: &str = r#"
        id = "slack"
        name = "Slack"
        bundle_id = "com.tinyspeck.slackmacgap"
        install_path = "/Applications/Slack.app"
        installer_type = "pkg"
        expected_team_id = "BQR82RBBHL"

        [download_url]
        universal = "https://example.com/Slack-1.2.3.pkg"

        [version_source]
        type = "fixed_url"
        url = "https://example.com/Slack-1.2.3.pkg"
    "#;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "patch-engine-manifest-{name}-{}-{stamp}",
            std::process::id()
        ))
    }

    fn app(id: &str) -> App {
        App {
            id: id.into(),
            name: format!("App {id}"),
            bundle_id: format!("com.example.{id}"),
            install_path: format!("/Applications/App {id}.app"),
            version_source: VersionSource::FixedUrl {
                url: "https://example.com/App-1.2.3.dmg".into(),
            },
            download_url: DownloadUrls {
                universal: Some("https://example.com/App-1.2.3.dmg".into()),
                ..DownloadUrls::default()
            },
            installer_type: InstallerType::Dmg,
            expected_team_id: "BQR82RBBHL".into(),
            sha256: None,
            blocking_processes: Vec::new(),
            min_os: None,
        }
    }

    #[test]
    fn signs_and_verifies() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, verifying) = generate_keypair();
        let signed = sign(&manifest, &signing).unwrap();
        signed.verify(&verifying).unwrap();
        assert_eq!(signed.signature.len(), 128);
    }

    #[test]
    fn refuses_a_tampered_manifest() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, verifying) = generate_keypair();
        let mut signed = sign(&manifest, &signing).unwrap();
        signed.manifest.apps[0].name = "Not Slack".into();
        assert!(signed.verify(&verifying).is_err());
    }

    #[test]
    fn refuses_the_wrong_key() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, _) = generate_keypair();
        let (_, other_verifying) = generate_keypair();
        let signed = sign(&manifest, &signing).unwrap();
        assert!(signed.verify(&other_verifying).is_err());
    }

    #[test]
    fn key_encoding_round_trips() {
        let (signing, verifying) = generate_keypair();
        let signing_text = encode_signing_key(&signing);
        let verifying_text = encode_verifying_key(&verifying);
        assert_eq!(decode_signing_key(&signing_text).unwrap(), signing);
        assert_eq!(decode_verifying_key(&verifying_text).unwrap(), verifying);
    }

    #[test]
    fn hex_round_trips() {
        let bytes = [0x00, 0x0f, 0xa0, 0xff];
        let text = hex_encode(&bytes);
        assert_eq!(text, "000fa0ff");
        assert_eq!(hex_decode(&text).unwrap(), bytes);
        assert!(hex_decode("0").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn manifest_is_sorted_by_id() {
        let manifest = Manifest::from_apps(vec![app("zeta"), app("alpha")]);
        assert_eq!(
            manifest
                .apps
                .iter()
                .map(|app| app.id.as_str())
                .collect::<Vec<_>>(),
            ["alpha", "zeta"]
        );
    }

    #[test]
    fn canonical_bytes_are_stable() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        assert_eq!(manifest.to_bytes().unwrap(), manifest.to_bytes().unwrap());
    }

    #[test]
    fn a_manifest_without_a_signature_is_not_a_signed_manifest() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let json = manifest.to_pretty_json().unwrap();
        assert!(serde_json::from_str::<SignedManifest>(&json).is_err());
    }

    #[test]
    fn refuses_a_newer_schema_version() {
        let (signing, verifying) = generate_keypair();
        let mut manifest = Manifest::from_apps(vec![app("slack")]);
        manifest.schema_version = SCHEMA_VERSION + 1;
        let signed = sign(&manifest, &signing).unwrap();
        let error = signed.verify(&verifying).unwrap_err().to_string();
        assert!(error.contains("newer"));
    }

    #[test]
    fn refuses_an_older_schema_version() {
        let (signing, verifying) = generate_keypair();
        let mut manifest = Manifest::from_apps(vec![app("slack")]);
        manifest.schema_version = 0;
        let signed = sign(&manifest, &signing).unwrap();
        let error = signed.verify(&verifying).unwrap_err().to_string();
        assert!(error.contains("no longer supported"));
    }

    #[test]
    fn refuses_invalid_apps_in_a_signed_manifest() {
        let (signing, verifying) = generate_keypair();
        let mut invalid = app("slack");
        invalid.install_path = "relative".into();
        let signed = sign(&Manifest::from_apps(vec![invalid]), &signing).unwrap();
        assert!(signed.verify(&verifying).is_err());
    }

    #[test]
    fn refuses_duplicate_ids_in_a_signed_manifest() {
        let (signing, verifying) = generate_keypair();
        let signed = sign(
            &Manifest::from_apps(vec![app("slack"), app("slack")]),
            &signing,
        )
        .unwrap();
        let error = signed.verify(&verifying).unwrap_err().to_string();
        assert!(error.contains("duplicate"));
    }

    #[test]
    fn pinned_manifest_vector() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let json = String::from_utf8(manifest.to_bytes().unwrap()).unwrap();
        assert_eq!(
            json,
            r#"{"schema_version":1,"apps":[{"id":"slack","name":"App slack","bundle_id":"com.example.slack","install_path":"/Applications/App slack.app","version_source":{"type":"fixed_url","url":"https://example.com/App-1.2.3.dmg"},"download_url":{"universal":"https://example.com/App-1.2.3.dmg"},"installer_type":"dmg","expected_team_id":"BQR82RBBHL","blocking_processes":[]}]}"#
        );
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let verifying = signing.verifying_key();
        let signed = sign(&manifest, &signing).unwrap();
        assert_eq!(
            signed.signature,
            "0714f7a8c9540db5e5940e555b5822de05c5d9d374238386fc0a29af475079301c9afb230e728ffcbe2c79e81c8e7be8a05d892e5050c5d86b67f851809e7407"
        );
        signed.verify(&verifying).unwrap();
    }

    #[tokio::test]
    async fn load_catalog_accepts_a_directory_only_when_allowed() {
        let dir = temp_dir("dir");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("slack.toml"), VALID_TOML).unwrap();
        let fetcher = Fetcher::new().unwrap();
        let source = dir.to_str().unwrap();

        let (manifest, signed) = load_catalog_with(source, None, &fetcher, true)
            .await
            .unwrap();
        assert!(!signed);
        assert_eq!(manifest.apps.len(), 1);

        let error = load_catalog_with(source, None, &fetcher, false)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("signed catalog"));

        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn load_catalog_accepts_a_signed_manifest() {
        let dir = temp_dir("signed");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.json");
        let (signing, verifying) = generate_keypair();
        let signed = sign(&Manifest::from_apps(vec![app("slack")]), &signing).unwrap();
        fs::write(&path, signed.to_pretty_json().unwrap()).unwrap();
        let fetcher = Fetcher::new().unwrap();

        let (manifest, is_signed) =
            load_catalog_with(path.to_str().unwrap(), Some(&verifying), &fetcher, false)
                .await
                .unwrap();
        assert!(is_signed);
        assert_eq!(manifest.apps.len(), 1);

        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn load_catalog_rejects_a_tampered_manifest() {
        let dir = temp_dir("tampered");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.json");
        let (signing, verifying) = generate_keypair();
        let mut signed = sign(&Manifest::from_apps(vec![app("slack")]), &signing).unwrap();
        signed.manifest.apps[0].name = "Tampered".into();
        fs::write(&path, signed.to_pretty_json().unwrap()).unwrap();
        let fetcher = Fetcher::new().unwrap();

        let error = load_catalog_with(path.to_str().unwrap(), Some(&verifying), &fetcher, false)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("signature"));

        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn load_catalog_rejects_the_wrong_key() {
        let dir = temp_dir("wrong-key");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.json");
        let (signing, _) = generate_keypair();
        let (_, other_verifying) = generate_keypair();
        let signed = sign(&Manifest::from_apps(vec![app("slack")]), &signing).unwrap();
        fs::write(&path, signed.to_pretty_json().unwrap()).unwrap();
        let fetcher = Fetcher::new().unwrap();

        let error = load_catalog_with(
            path.to_str().unwrap(),
            Some(&other_verifying),
            &fetcher,
            false,
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(error.contains("signature"));

        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn load_catalog_rejects_a_missing_key() {
        let dir = temp_dir("missing-key");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.json");
        let (signing, _) = generate_keypair();
        let signed = sign(&Manifest::from_apps(vec![app("slack")]), &signing).unwrap();
        fs::write(&path, signed.to_pretty_json().unwrap()).unwrap();
        let fetcher = Fetcher::new().unwrap();

        let error = load_catalog_with(path.to_str().unwrap(), None, &fetcher, false)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("requires a public key"));

        fs::remove_dir_all(dir).unwrap();
    }
}
