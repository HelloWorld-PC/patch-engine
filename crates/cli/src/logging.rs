//! Console and file logging.
//!
//! Console output stays on stderr at warn (debug with `--verbose`). On macOS a
//! second layer appends to `~/Library/Logs/patch-engine/` with daily rotation
//! and keeps seven files. `PATCH_ENGINE_LOG_DIR` overrides the directory.

use tracing::Level;
#[cfg(target_os = "macos")]
use tracing_subscriber::filter::LevelFilter;
#[cfg(target_os = "macos")]
use tracing_subscriber::layer::SubscriberExt;
#[cfg(target_os = "macos")]
use tracing_subscriber::util::SubscriberInitExt;
#[cfg(target_os = "macos")]
use tracing_subscriber::Layer;

pub fn init(verbose: bool) {
    let console_level = if verbose { Level::DEBUG } else { Level::WARN };
    #[cfg(target_os = "macos")]
    {
        let file_level = if verbose { Level::DEBUG } else { Level::INFO };
        let console = tracing_subscriber::fmt::layer()
            .with_target(false)
            .with_ansi(false)
            .with_writer(std::io::stderr)
            .with_filter(LevelFilter::from_level(console_level));
        match file_writer() {
            Some(writer) => {
                let file = tracing_subscriber::fmt::layer()
                    .with_target(false)
                    .with_ansi(false)
                    .with_writer(writer)
                    .with_filter(LevelFilter::from_level(file_level));
                let _ = tracing_subscriber::registry()
                    .with(console)
                    .with(file)
                    .try_init();
            }
            None => {
                let _ = tracing_subscriber::registry().with(console).try_init();
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = tracing_subscriber::fmt()
            .with_max_level(console_level)
            .with_target(false)
            .with_ansi(false)
            .with_writer(std::io::stderr)
            .try_init();
    }
}

#[cfg(target_os = "macos")]
fn file_writer() -> Option<tracing_appender::rolling::RollingFileAppender> {
    use std::path::PathBuf;
    use tracing_appender::rolling::{RollingFileAppender, Rotation};

    let dir = match std::env::var_os("PATCH_ENGINE_LOG_DIR") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(std::env::var_os("HOME")?).join("Library/Logs/patch-engine"),
    };
    std::fs::create_dir_all(&dir).ok()?;
    RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("patch-engine.log")
        .max_log_files(7)
        .build(&dir)
        .ok()
}
