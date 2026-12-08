//! OS-agnostic core of patch-engine.

pub mod catalog;
pub mod deferral;
pub mod traits;
pub mod version;

pub use catalog::App;
pub use traits::{CatalogSource, LicenceCheck, PolicyRule, Reporter};

/// Result type used across the engine.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
