//! Compiled catalog manifest and its Ed25519 signature.

use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::catalog::{self, App};
use crate::version_source::Fetcher;
use crate::Result;

/// Bumped when the manifest shape changes incompatibly.
pub const SCHEMA_VERSION: u32 = 1;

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
            .map_err(|_| "catalog signature does not match".into())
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
        let apps = catalog::load_dir(path)?;
        return Ok((Manifest::from_apps(apps), false));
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
    use super::*;
    use crate::catalog::{DownloadUrls, InstallerType, VersionSource};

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
}
