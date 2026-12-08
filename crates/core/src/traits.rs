//! Extension points. The defaults do nothing, so the open build works on its
//! own and other crates can plug in their own behaviour.

use patch_engine_protocol::Report;

use crate::{App, Result};

/// Where catalog entries come from.
pub trait CatalogSource {
    fn apps(&self) -> Result<Vec<App>>;
}

/// Decides whether an app may be updated right now.
pub trait PolicyRule {
    fn allows_update(&self, app: &App) -> bool;
}

/// Receives the outcome of a patch run.
pub trait Reporter {
    fn report(&self, report: &Report) -> Result<()>;
}

/// Says whether a licence is valid.
pub trait LicenceCheck {
    fn is_licensed(&self) -> bool;
}

/// Empty catalog.
#[derive(Debug, Default)]
pub struct NoopCatalog;

impl CatalogSource for NoopCatalog {
    fn apps(&self) -> Result<Vec<App>> {
        Ok(Vec::new())
    }
}

/// Allows every update.
#[derive(Debug, Default)]
pub struct NoopPolicy;

impl PolicyRule for NoopPolicy {
    fn allows_update(&self, _app: &App) -> bool {
        true
    }
}

/// Discards reports.
#[derive(Debug, Default)]
pub struct NoopReporter;

impl Reporter for NoopReporter {
    fn report(&self, _report: &Report) -> Result<()> {
        Ok(())
    }
}

/// Treats every licence as valid.
#[derive(Debug, Default)]
pub struct NoopLicence;

impl LicenceCheck for NoopLicence {
    fn is_licensed(&self) -> bool {
        true
    }
}
