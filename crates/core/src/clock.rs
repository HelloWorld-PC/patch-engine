//! Clock used by policy decisions.
//!
//! Tests and manual deadline checks can set `PATCH_ENGINE_NOW_UNIX` to a Unix
//! timestamp. Production runs use the real local clock.

use jiff::{tz::TimeZone, Timestamp, ZonedDateTime};

/// Optional Unix-seconds override for tests and shortened deadline runs.
pub const NOW_OVERRIDE_ENV: &str = "PATCH_ENGINE_NOW_UNIX";

/// Current local time.
///
/// The override is compiled out of release builds.
pub fn now() -> ZonedDateTime {
    #[cfg(debug_assertions)]
    if let Ok(raw) = std::env::var(NOW_OVERRIDE_ENV) {
        if let Ok(seconds) = raw.trim().parse::<i64>() {
            if let Ok(timestamp) = Timestamp::from_second(seconds) {
                return timestamp.to_zoned_datetime(TimeZone::system());
            }
        }
    }
    ZonedDateTime::now()
}
