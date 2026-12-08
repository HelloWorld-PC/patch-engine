//! macOS adapter. Everything here is a stub for now and only builds the real
//! functions on macOS.

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;

    use patch_engine_core::{App, Result};

    /// Check that the app at `path` is signed by the Team ID in the catalog.
    pub fn verify_signature(_path: &Path, _app: &App) -> Result<bool> {
        Err("not implemented".into())
    }

    /// Show the swiftDialog prompt. Returns the dialog's exit code.
    pub fn show_dialog(_json_file: &Path) -> Result<i32> {
        Err("not implemented".into())
    }
}

#[cfg(target_os = "macos")]
pub use imp::*;
