use std::path::Path;

use patch_engine_core::{manifest, Fetcher, Manifest, Result};

/// A verified catalog plus the identity metadata computed from it.
pub struct LoadedCatalog {
    pub manifest: Manifest,
    pub fetcher: Fetcher,
    pub source: String,
    pub digest: String,
    pub generated_at: Option<String>,
}

impl LoadedCatalog {
    /// Snapshot the identity for the persistent state file.
    #[cfg(target_os = "macos")]
    pub fn state(&self, loaded_at: i64) -> patch_engine_core::CatalogState {
        patch_engine_core::CatalogState {
            source: self.source.clone(),
            digest: self.digest.clone(),
            generated_at: self.generated_at.clone(),
            schema_version: self.manifest.schema_version,
            loaded_at,
        }
    }
}

/// Load and, when signed, verify the catalog used by the CLI commands.
pub async fn load(
    source: &str,
    catalog_key: Option<&Path>,
    profile_key: Option<&str>,
) -> Result<LoadedCatalog> {
    let fetcher = Fetcher::new()?;
    let embedded = manifest::embedded_public_keys()?;
    let mut keys = match catalog_key {
        Some(path) => {
            if !allow_override(embedded.len(), cfg!(debug_assertions)) {
                return Err(
                    "this build embeds a catalog key; --catalog-key is only allowed when the build has no embedded key".into(),
                );
            }
            tracing::debug!("using catalog key {}", path.display());
            vec![manifest::read_verifying_key(path)?]
        }
        None => embedded,
    };

    // A key delivered by the managed profile is trusted the same way the
    // embedded release key is: the profile is root-owned and managed by Jamf.
    if let Some(text) = profile_key {
        let key = manifest::decode_verifying_key(text.trim())?;

        if !keys.iter().any(|existing| existing == &key) {
            keys.push(key);
        }
    }

    if keys.is_empty() {
        return Err(
            "this build has no catalog public key; pass --catalog-key <public-key> or rebuild with PATCH_ENGINE_CATALOG_PUBKEY".into(),
        );
    }

    let (manifest, signed, generated_at) =
        manifest::load_catalog_keys_meta(source, &keys, &fetcher).await?;
    if !signed {
        tracing::warn!("unsigned catalog directory; release builds only accept a signed manifest");
    }
    let digest = manifest.digest()?;
    let loaded = LoadedCatalog {
        manifest,
        fetcher,
        source: source.to_string(),
        digest,
        generated_at,
    };
    if let Err(error) = crate::snapshots::record(
        &loaded.manifest,
        &loaded.digest,
        loaded.generated_at.as_deref(),
    ) {
        tracing::warn!("could not write a catalog snapshot: {error}");
    }
    Ok(loaded)
}

/// A runtime key may override only a build with no embedded key.
///
/// Debug builds are allowed to override an embedded key for development. A
/// release binary that embeds a key (the GitHub release) is locked to it, so a
/// user cannot be redirected to another trust root. A release binary with no
/// embedded key (for example `cargo install`) can be given the published key.
pub(crate) fn allow_override(embedded_keys: usize, debug_build: bool) -> bool {
    debug_build || embedded_keys == 0
}

#[cfg(test)]
mod tests {
    use super::allow_override;

    #[test]
    fn debug_builds_may_override_an_embedded_key() {
        assert!(allow_override(1, true));
    }

    #[test]
    fn a_release_with_an_embedded_key_cannot_be_redirected() {
        assert!(!allow_override(1, false));
    }

    #[test]
    fn a_release_without_an_embedded_key_may_use_a_path() {
        assert!(allow_override(0, false));
    }
}
