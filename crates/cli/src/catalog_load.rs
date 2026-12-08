use std::path::Path;

use patch_engine_core::{manifest, Fetcher, Manifest, Result};

/// Load and, when signed, verify the catalog used by the CLI commands.
pub async fn load(source: &str, catalog_key: Option<&Path>) -> Result<(Manifest, Fetcher)> {
    let fetcher = Fetcher::new()?;

    let keys = match catalog_key {
        Some(path) => {
            tracing::debug!("using catalog key {}", path.display());
            vec![manifest::read_verifying_key(path)?]
        }
        None => manifest::embedded_public_keys()?,
    };

    if cfg!(not(debug_assertions)) && keys.is_empty() {
        return Err(
            "release build has no catalog public key; rebuild with PATCH_ENGINE_CATALOG_PUBKEY"
                .into(),
        );
    }

    let (manifest, signed) = manifest::load_catalog_keys(source, &keys, &fetcher).await?;
    if !signed {
        tracing::warn!("unsigned catalog directory; release builds only accept a signed manifest");
    }
    Ok((manifest, fetcher))
}
