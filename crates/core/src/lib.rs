//! OS-agnostic core of patch-engine.

pub mod catalog;
pub mod check;
pub mod clock;
pub mod deferral;
pub mod download;
mod hex;
pub mod manifest;
pub mod policy;
pub mod reporting;
pub mod state;
pub mod traits;
pub mod version;
pub mod version_source;

pub use catalog::{
    App, DownloadUrls, InstallMode, InstalledVersionKey, InstallerType, ManagedBy, VersionSource,
};
pub use check::{CheckRow, CheckStatus};
pub use download::Download;
pub use manifest::{Manifest, SignedManifest};
pub use policy::{DeferChoice, PolicyConfig, PolicyOverride};
pub use reporting::{
    hash_machine_id, AssetIdentity, FleetReport, FleetReporter, NoopFleetReporter, ReportContext,
};
pub use state::{
    AppHistoryEntry, AppOutcome, AppState, CatalogState, RunOutcome, RunRecord, State,
    APP_HISTORY_LIMIT,
};
pub use traits::{CatalogSource, LicenceCheck, PolicyRule, Reporter};
pub use version_source::Fetcher;

/// Result type used across the engine.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
