//! Compiled catalog manifest and its Ed25519 signature.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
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

    /// SHA-256 of the canonical manifest bytes, prefixed with `sha256:`.
    ///
    /// Canonicalisation comes from `to_bytes`, so whitespace or key order in
    /// the file does not change the digest.
    pub fn digest(&self) -> Result<String> {
        Ok(format!(
            "sha256:{}",
            crate::download::sha256_hex(&self.to_bytes()?)
        ))
    }

    /// The first 12 hex characters of [`Self::digest`], for display.
    pub fn short_digest(&self) -> Result<String> {
        Ok(short_digest(&self.digest()?))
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
    /// When `catalog build` produced this envelope. Informational only: the
    /// signature covers the canonical manifest bytes, never this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
}

/// Shorten a `sha256:<hex>` digest to `sha256:<first 12 hex>`.
pub fn short_digest(digest: &str) -> String {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    format!("sha256:{}", &hex[..hex.len().min(12)])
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

    /// Verify against any of the trusted keys.
    ///
    /// A release can embed an old and a new key during rotation; the catalog
    /// only needs to be signed by one of them.
    pub fn verify_any(&self, keys: &[VerifyingKey]) -> Result<()> {
        if keys.is_empty() {
            return Err("signed catalog requires a public key".into());
        }
        let bytes = self.manifest.to_bytes()?;
        let signature = decode_signature(&self.signature)?;
        if !keys
            .iter()
            .any(|key| key.verify(&bytes, &signature).is_ok())
        {
            return Err("catalog signature does not match any trusted key".into());
        }
        self.manifest.check_schema_version()?;
        self.manifest.validate()
    }

    pub fn to_pretty_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Sign a manifest with a private key.
pub fn sign(manifest: &Manifest, key: &SigningKey) -> Result<SignedManifest> {
    sign_at(manifest, key, None)
}

/// Sign a manifest and record when the envelope was produced.
pub fn sign_at(
    manifest: &Manifest,
    key: &SigningKey,
    generated_at: Option<String>,
) -> Result<SignedManifest> {
    let bytes = manifest.to_bytes()?;
    let signature = key.sign(&bytes);
    Ok(SignedManifest {
        manifest: manifest.clone(),
        signature: crate::hex::encode(&signature.to_bytes()),
        generated_at,
    })
}

/// Generate a fresh Ed25519 key pair.
pub fn generate_keypair() -> (SigningKey, VerifyingKey) {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).expect("operating system randomness");
    let signing = SigningKey::from_bytes(&seed);
    let verifying = signing.verifying_key();
    (signing, verifying)
}

pub fn encode_signing_key(key: &SigningKey) -> String {
    crate::hex::encode(&key.to_bytes())
}

pub fn decode_signing_key(text: &str) -> Result<SigningKey> {
    let bytes = crate::hex::decode(text)?;
    let array: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "private key must be 32 bytes")?;
    Ok(SigningKey::from_bytes(&array))
}

pub fn encode_verifying_key(key: &VerifyingKey) -> String {
    crate::hex::encode(key.as_bytes())
}

pub fn decode_verifying_key(text: &str) -> Result<VerifyingKey> {
    let bytes = crate::hex::decode(text)?;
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

/// The public keys baked into this build.
///
/// Set `PATCH_ENGINE_CATALOG_PUBKEY` to one or more hex-encoded public keys,
/// separated by commas, newlines or whitespace, when building a release.
/// `--catalog-key` in debug builds overrides this.
pub fn embedded_public_keys() -> Result<Vec<VerifyingKey>> {
    match option_env!("PATCH_ENGINE_CATALOG_PUBKEY") {
        Some(value) => parse_public_keys(value),
        None => Ok(Vec::new()),
    }
}

/// Parse a comma, newline or whitespace separated list of public keys.
pub fn parse_public_keys(value: &str) -> Result<Vec<VerifyingKey>> {
    let mut keys = Vec::new();
    for part in value.split([',', '\n']) {
        for part in part.split_whitespace() {
            let key = decode_verifying_key(part)
                .map_err(|e| format!("PATCH_ENGINE_CATALOG_PUBKEY: {e}"))?;
            keys.push(key);
        }
    }
    Ok(keys)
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

/// Load a catalog and verify it against any of `keys`.
pub async fn load_catalog_keys(
    source: &str,
    keys: &[VerifyingKey],
    fetcher: &Fetcher,
) -> Result<(Manifest, bool)> {
    let (manifest, signed, _) =
        load_catalog_keys_with(source, keys, fetcher, ALLOW_UNSIGNED_DIRS).await?;
    Ok((manifest, signed))
}

/// Load a catalog and also return the optional `generated_at` envelope field.
pub async fn load_catalog_keys_meta(
    source: &str,
    keys: &[VerifyingKey],
    fetcher: &Fetcher,
) -> Result<(Manifest, bool, Option<String>)> {
    load_catalog_keys_with(source, keys, fetcher, ALLOW_UNSIGNED_DIRS).await
}

async fn load_catalog_with(
    source: &str,
    key: Option<&VerifyingKey>,
    fetcher: &Fetcher,
    allow_unsigned_dirs: bool,
) -> Result<(Manifest, bool)> {
    let keys: Vec<VerifyingKey> = key.into_iter().copied().collect();
    let (manifest, signed, _) =
        load_catalog_keys_with(source, &keys, fetcher, allow_unsigned_dirs).await?;
    Ok((manifest, signed))
}

async fn load_catalog_keys_with(
    source: &str,
    keys: &[VerifyingKey],
    fetcher: &Fetcher,
    allow_unsigned_dirs: bool,
) -> Result<(Manifest, bool, Option<String>)> {
    if source.starts_with("http://") || source.starts_with("https://") {
        if keys.is_empty() {
            return Err("signed catalog requires a public key".into());
        }
        let body = fetcher.text(source).await?;
        let signed: SignedManifest =
            serde_json::from_str(&body).map_err(|e| format!("{source}: {e}"))?;
        signed.verify_any(keys)?;
        return Ok((signed.manifest, true, signed.generated_at));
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
        return Ok((manifest, false, None));
    }
    if path.is_file() {
        if keys.is_empty() {
            return Err("signed catalog requires a public key".into());
        }
        let signed = read_signed_manifest(path)?;
        signed.verify_any(keys)?;
        return Ok((signed.manifest, true, signed.generated_at));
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
    let bytes = crate::hex::decode(text)?;
    let array: [u8; 64] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "signature must be 64 bytes")?;
    Ok(Signature::from_bytes(&array))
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
            version_source: Some(VersionSource::FixedUrl {
                url: "https://example.com/App-1.2.3.dmg".into(),
            }),
            download_url: DownloadUrls {
                universal: Some("https://example.com/App-1.2.3.dmg".into()),
                ..DownloadUrls::default()
            },
            installer_type: InstallerType::Dmg,
            install_mode: Default::default(),
            managed_by: None,
            expected_team_id: "BQR82RBBHL".into(),
            installed_version_key: Default::default(),
            version_command: None,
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
    fn accepts_either_trusted_key_during_rotation() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, verifying_a) = generate_keypair();
        let (_signing_b, verifying_b) = generate_keypair();
        let signed = sign(&manifest, &signing).unwrap();

        signed.verify_any(&[verifying_a, verifying_b]).unwrap();
        assert!(signed.verify_any(&[verifying_b]).is_err());
        assert!(signed.verify_any(&[]).is_err());
    }

    #[test]
    fn parses_key_lists_with_commas_newlines_and_whitespace() {
        let (_signing_a, verifying_a) = generate_keypair();
        let (_signing_b, verifying_b) = generate_keypair();
        let a = encode_verifying_key(&verifying_a);
        let b = encode_verifying_key(&verifying_b);

        assert_eq!(parse_public_keys(&format!("{a},{b}")).unwrap().len(), 2);
        assert_eq!(parse_public_keys(&format!("{a}\n{b}")).unwrap().len(), 2);
        assert_eq!(parse_public_keys(&format!("{a} {b}")).unwrap().len(), 2);
        assert_eq!(parse_public_keys(&format!(" {a} , {b} ")).unwrap().len(), 2);
        assert!(parse_public_keys("").unwrap().is_empty());
        assert!(parse_public_keys("not-hex").is_err());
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
        let text = crate::hex::encode(&bytes);
        assert_eq!(text, "000fa0ff");
        assert_eq!(crate::hex::decode(&text).unwrap(), bytes);
        assert!(crate::hex::decode("0").is_err());
        assert!(crate::hex::decode("zz").is_err());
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
    fn digest_ignores_formatting_and_tracks_content() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let reformatted =
            serde_json::from_str::<Manifest>(&manifest.to_pretty_json().unwrap()).unwrap();
        assert_eq!(manifest.digest().unwrap(), reformatted.digest().unwrap());

        let mut changed = manifest.clone();
        changed.apps[0].name = "Not Slack".into();
        assert_ne!(manifest.digest().unwrap(), changed.digest().unwrap());
        assert!(manifest.short_digest().unwrap().starts_with("sha256:"));
        assert_eq!(manifest.short_digest().unwrap().len(), "sha256:".len() + 12);
    }

    #[test]
    fn generated_at_is_outside_the_signature() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, verifying) = generate_keypair();
        let signed = sign_at(&manifest, &signing, Some("2026-12-11T12:00:00Z".into())).unwrap();
        assert_eq!(signed.generated_at.as_deref(), Some("2026-12-11T12:00:00Z"));
        signed.verify(&verifying).unwrap();

        let mut tampered = signed.clone();
        tampered.generated_at = Some("2030-01-01T00:00:00Z".into());
        tampered.verify(&verifying).unwrap();
    }

    #[test]
    fn old_envelopes_without_generated_at_still_load() {
        let manifest = Manifest::from_apps(vec![app("slack")]);
        let (signing, verifying) = generate_keypair();
        let signed = sign(&manifest, &signing).unwrap();
        let mut value = serde_json::to_value(&signed).unwrap();
        value.as_object_mut().unwrap().remove("generated_at");
        let loaded: SignedManifest = serde_json::from_value(value).unwrap();
        assert_eq!(loaded.generated_at, None);
        loaded.verify(&verifying).unwrap();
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
