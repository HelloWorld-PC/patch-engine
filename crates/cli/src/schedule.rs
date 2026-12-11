//! Fleet check scheduling: managed interval, last check and deterministic jitter.
//!
//! The LaunchAgent ticks once an hour. `run` exits before any catalog or vendor
//! request when the last successful check is newer than the managed interval.

use patch_engine_core::State;
use patch_engine_protocol::ScheduleStatus;

use crate::profile::Profile;

/// How far the deterministic jitter can move a check, in seconds.
pub const MAX_JITTER_SECONDS: i64 = 300;

/// The effective schedule for this Mac.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub effective_interval_hours: u32,
    pub last_check: Option<i64>,
    pub next_check: Option<i64>,
}

impl Schedule {
    /// Build the schedule from the managed profile and the persisted state.
    pub fn current(profile: &Profile, state: &State, now: i64) -> Self {
        Self::with_jitter(profile, state, now, machine_jitter_seconds())
    }

    fn with_jitter(profile: &Profile, state: &State, now: i64, jitter: i64) -> Self {
        let interval = profile.check_interval_hours;
        let last_check = state.last_check.filter(|last| *last <= now);
        let next_check = last_check
            .map(|last| last + i64::from(interval) * 3_600 + jitter.clamp(0, MAX_JITTER_SECONDS));
        Self {
            effective_interval_hours: interval,
            last_check,
            next_check,
        }
    }

    /// Whether a `run` should perform the catalog check now.
    pub fn is_due(&self, now: i64) -> bool {
        self.next_check.is_none_or(|next| now >= next)
    }

    /// Convert to the protocol shape used by `status --json` and `doctor`.
    pub fn status(&self) -> ScheduleStatus {
        ScheduleStatus {
            effective_interval_hours: self.effective_interval_hours,
            last_check: self.last_check,
            next_check: self.next_check,
        }
    }
}

/// A stable per-Mac offset so a fleet does not hit the catalog on the same second.
fn machine_jitter_seconds() -> i64 {
    let seed = patch_engine_macos::machine_identity()
        .map(|identity| {
            format!(
                "{}:{}",
                identity.hostname,
                identity.serial.unwrap_or_default()
            )
        })
        .unwrap_or_else(|_| "patch-engine".into());
    jitter_seconds_for(&seed)
}

fn jitter_seconds_for(seed: &str) -> i64 {
    let digest = patch_engine_core::download::sha256_hex(seed.as_bytes());
    let value = u32::from_str_radix(&digest[..8], 16).unwrap_or(0);
    i64::from(value % MAX_JITTER_SECONDS as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(hours: u32) -> Profile {
        Profile {
            check_interval_hours: hours,
            ..Profile::default()
        }
    }

    fn state(last_check: Option<i64>) -> State {
        State {
            last_check,
            ..State::default()
        }
    }

    #[test]
    fn a_missing_last_check_is_due() {
        let schedule = Schedule::with_jitter(&profile(4), &state(None), 1_000, 0);
        assert_eq!(schedule.last_check, None);
        assert_eq!(schedule.next_check, None);
        assert!(schedule.is_due(1_000));
    }

    #[test]
    fn waits_for_the_interval_and_jitter() {
        let schedule = Schedule::with_jitter(&profile(4), &state(Some(1_000)), 1_000, 90);
        assert_eq!(schedule.next_check, Some(1_000 + 4 * 3_600 + 90));
        assert!(!schedule.is_due(1_000));
        assert!(!schedule.is_due(1_000 + 4 * 3_600 + 89));
        assert!(schedule.is_due(1_000 + 4 * 3_600 + 90));
    }

    #[test]
    fn one_hour_and_one_day_intervals_work() {
        let hourly = Schedule::with_jitter(&profile(1), &state(Some(1_000)), 1_000, 0);
        let daily = Schedule::with_jitter(&profile(24), &state(Some(1_000)), 1_000, 0);
        assert_eq!(hourly.next_check, Some(1_000 + 3_600));
        assert_eq!(daily.next_check, Some(1_000 + 86_400));
    }

    #[test]
    fn a_future_last_check_is_ignored() {
        let schedule = Schedule::with_jitter(&profile(4), &state(Some(2_000)), 1_000, 0);
        assert_eq!(schedule.last_check, None);
        assert!(schedule.is_due(1_000));
    }

    #[test]
    fn jitter_is_stable_and_bounded() {
        let first = jitter_seconds_for("mac-01:H52DT2XGHL");
        let second = jitter_seconds_for("mac-01:H52DT2XGHL");
        let other = jitter_seconds_for("mac-02:H52DT2XGHL");
        assert_eq!(first, second);
        assert!((0..MAX_JITTER_SECONDS).contains(&first));
        assert!((0..MAX_JITTER_SECONDS).contains(&other));
    }

    #[test]
    fn exposes_the_protocol_shape() {
        let schedule = Schedule::with_jitter(&profile(1), &state(Some(1_000)), 1_000, 0);
        let status: ScheduleStatus = schedule.status();
        assert_eq!(status.effective_interval_hours, 1);
        assert_eq!(status.last_check, Some(1_000));
        assert_eq!(status.next_check, Some(4_600));
    }
}
