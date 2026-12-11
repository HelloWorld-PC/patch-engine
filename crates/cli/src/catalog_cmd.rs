use std::path::{Path, PathBuf};

use clap::Subcommand;
use patch_engine_core::{catalog, manifest, Result};

use crate::catalog_report::{self, ReportFormat};

#[derive(Subcommand)]
pub enum CatalogCommand {
    /// Generate an Ed25519 signing key pair
    Keygen {
        /// Directory for catalog.key and catalog.pub
        #[arg(long, default_value = "keys")]
        out: PathBuf,
    },
    /// Compile TOML entries into a JSON manifest, optionally signed
    Build {
        /// Directory with one TOML file per app
        dir: PathBuf,
        /// Output manifest path
        #[arg(long, short)]
        out: PathBuf,
        /// Sign with this private key
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Verify a signed manifest
    Verify {
        /// Signed manifest JSON
        manifest: PathBuf,
        /// Public key file
        #[arg(long)]
        key: PathBuf,
    },
    /// Export the current catalog as Markdown or JSON
    Export {
        /// Output format
        #[arg(long, value_enum, default_value = "markdown")]
        format: ReportFormat,
        /// Write to this file instead of stdout
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Compare two catalogs, or the current catalog with an earlier point in time
    Diff {
        /// Earlier catalog path or URL
        #[arg(long)]
        from: Option<String>,
        /// Newer catalog path or URL; defaults to --catalog or the repo catalog
        #[arg(long)]
        to: Option<String>,
        /// Earlier point in time: date, yesterday, 24h or 7d
        #[arg(long)]
        since: Option<String>,
        /// Output format
        #[arg(long, value_enum, default_value = "markdown")]
        format: ReportFormat,
        /// Write to this file instead of stdout
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
}

pub async fn run(
    command: CatalogCommand,
    catalog: Option<&str>,
    catalog_key: Option<&Path>,
) -> Result<()> {
    match command {
        CatalogCommand::Keygen { out } => keygen(&out),
        CatalogCommand::Build { dir, out, key } => build(&dir, &out, key.as_deref()),
        CatalogCommand::Verify { manifest, key } => verify(&manifest, &key),
        CatalogCommand::Export { format, out } => {
            let source = catalog.unwrap_or("catalog");
            catalog_report::export(source, catalog_key, format, out.as_deref()).await
        }
        CatalogCommand::Diff {
            from,
            to,
            since,
            format,
            out,
        } => {
            let to = to.as_deref().or(catalog).unwrap_or("catalog");
            catalog_report::diff(
                to,
                catalog_key,
                from.as_deref(),
                since.as_deref(),
                format,
                out.as_deref(),
            )
            .await
        }
    }
}

fn keygen(out: &Path) -> Result<()> {
    let key_path = out.join("catalog.key");
    let pub_path = out.join("catalog.pub");
    if key_path.exists() || pub_path.exists() {
        return Err(format!("refusing to overwrite an existing key in {}", out.display()).into());
    }

    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let (signing, verifying) = manifest::generate_keypair();

    write_private_key(
        &key_path,
        &format!("{}\n", manifest::encode_signing_key(&signing)),
    )?;
    std::fs::write(
        &pub_path,
        format!("{}\n", manifest::encode_verifying_key(&verifying)),
    )
    .map_err(|e| format!("{}: {e}", pub_path.display()))?;

    println!("wrote {}", key_path.display());
    println!("wrote {}", pub_path.display());
    Ok(())
}

fn build(dir: &Path, out: &Path, key: Option<&Path>) -> Result<()> {
    let apps = catalog::load_dir(dir)?;
    let manifest = manifest::Manifest::from_apps(apps);

    let (json, signed) = if let Some(key_path) = key {
        let signing = manifest::read_signing_key(key_path)?;
        let generated_at = jiff::Timestamp::now().to_string();
        let signed = manifest::sign_at(&manifest, &signing, Some(generated_at))?;
        (signed.to_pretty_json()?, true)
    } else {
        (manifest.to_pretty_json()?, false)
    };

    if let Some(parent) = out.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(out, format!("{json}\n")).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "wrote {} ({} apps, {})",
        out.display(),
        manifest.apps.len(),
        if signed { "signed" } else { "unsigned" }
    );
    if !signed {
        eprintln!("warning: unsigned manifests are for development; release builds refuse them");
    }
    Ok(())
}

fn verify(path: &Path, key_path: &Path) -> Result<()> {
    let signed = manifest::read_signed_manifest(path)?;
    let key = manifest::read_verifying_key(key_path)?;
    signed.verify(&key)?;
    println!(
        "ok: {} apps, schema version {}",
        signed.manifest.apps.len(),
        signed.manifest.schema_version
    );
    println!("digest: {}", signed.manifest.digest()?);
    println!("short digest: {}", signed.manifest.short_digest()?);
    match &signed.generated_at {
        Some(generated_at) => println!("generated_at: {generated_at}"),
        None => println!("generated_at: not recorded"),
    }
    Ok(())
}

#[cfg(unix)]
fn write_private_key(path: &Path, contents: &str) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(contents.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()).into())
}

#[cfg(not(unix))]
fn write_private_key(path: &Path, contents: &str) -> Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(contents.as_bytes())
        .map_err(|e| format!("{}: {e}", path.display()).into())
}
