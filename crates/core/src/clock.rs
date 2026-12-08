//! Clock used by policy decisions.
//!
//! Tests and manual deadline checks can set `PATCH_ENGINE_NOW_UNIX` to a Unix
//! timestamp. Production runs use the real local clock.

use chrono::{DateTime, Local};

/// Optional Unix-seconds override for tests and shortened deadline runs.
pub const NOW_OVERRIDE_ENV: &str = "PATCH_ENGINE_NOW_UNIX";

/// Current local time.
///
/// The override is compiled out of release builds.
pub fn now() -> DateTime<Local> {
    #[cfg(debug_assertions)]
    if let Ok(raw) = std::env::var(NOW_OVERRIDE_ENV) {
        if let Ok(seconds) = raw.trim().parse::<i64>() {
            if let Some(time) = DateTime::from_timestamp(seconds, 0) {
                return time.with_timezone(&Local);
            }
        }
    }
    Local::now()
}
