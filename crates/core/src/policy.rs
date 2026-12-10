//! Deferral, deadline and quiet-hours policy for `run`.
//!
//! The defaults match the PoC spec. The dialog and installer stay in the macOS
//! adapter; this module only decides whether a prompt is due and what a
//! deferral means.

use jiff::{tz::TimeZone, ZonedDateTime};

use crate::state::AppState;

/// How long the user may defer one update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeferChoice {
    Hour,
    FourHours,
    Tomorrow,
}

/// Admin policy. Phase 6 reads the same values from the configuration profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyConfig {
    pub max_deferrals: u32,
    pub deadline_days: i64,
    pub countdown_seconds: u64,
    pub quiet_start_hour: u32,
    pub quiet_end_hour: u32,
}

/// Optional per-app policy values layered on top of [`PolicyConfig`].
///
/// Missing fields fall back to the global policy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolicyOverride {
    pub max_deferrals: Option<u32>,
    pub deadline_days: Option<i64>,
    pub countdown_seconds: Option<u64>,
    pub quiet_start_hour: Option<u32>,
    pub quiet_end_hour: Option<u32>,
}

impl PolicyOverride {
    /// Merge this override with the global policy.
    pub fn apply_to(&self, base: &PolicyConfig) -> PolicyConfig {
        let mut config = *base;
        if let Some(value) = self.max_deferrals {
            config.max_deferrals = value;
        }
        if let Some(value) = self.deadline_days {
            config.deadline_days = value;
        }
        if let Some(value) = self.countdown_seconds {
            config.countdown_seconds = value;
        }
        if let Some(value) = self.quiet_start_hour {
            config.quiet_start_hour = value;
        }
        if let Some(value) = self.quiet_end_hour {
            config.quiet_end_hour = value;
        }
        config
    }
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            max_deferrals: 3,
            deadline_days: 5,
            countdown_seconds: 300,
            quiet_start_hour: 19,
            quiet_end_hour: 8,
        }
    }
}

impl PolicyConfig {
    /// Apply the debug-only countdown override on top of this policy.
    ///
    /// `PATCH_ENGINE_COUNTDOWN_SECONDS` is intended for manual deadline tests;
    /// it is compiled out of release builds and does not change the other
    /// policy values.
    pub fn with_env_overrides(mut self) -> Self {
        #[cfg(debug_assertions)]
        if let Ok(raw) = std::env::var("PATCH_ENGINE_COUNTDOWN_SECONDS") {
            if let Ok(seconds) = raw.trim().parse::<u64>() {
                self.countdown_seconds = seconds.max(1);
            }
        }
        self
    }
}

/// How many deferrals the user still has for this update.
pub fn remaining_deferrals(app: &AppState, config: &PolicyConfig) -> u32 {
    config.max_deferrals.saturating_sub(app.deferrals)
}

/// Unix time when this update becomes mandatory.
pub fn deadline_at(first_prompt_at: i64, config: &PolicyConfig) -> i64 {
    first_prompt_at.saturating_add(config.deadline_days.saturating_mul(86_400))
}

/// Whether the deadline has passed.
pub fn deadline_reached(app: &AppState, now_unix: i64, config: &PolicyConfig) -> bool {
    app.first_prompt_at
        .is_some_and(|first| now_unix >= deadline_at(first, config))
}

/// Whether this update must use the countdown dialog.
///
/// The countdown starts after all deferrals are used or after the deadline.
pub fn countdown_due(app: &AppState, now_unix: i64, config: &PolicyConfig) -> bool {
    app.first_prompt_at.is_some()
        && (remaining_deferrals(app, config) == 0 || deadline_reached(app, now_unix, config))
}

/// Whether a deferred update is due again.
///
/// A pending deferral cannot push an update past its deadline.
pub fn is_due(app: &AppState, now_unix: i64, config: &PolicyConfig) -> bool {
    deadline_reached(app, now_unix, config) || app.defer_until.is_none_or(|until| now_unix >= until)
}

/// Record the first prompt for the current update.
pub fn record_first_prompt(app: &mut AppState, now_unix: i64) {
    if app.first_prompt_at.is_none() {
        app.first_prompt_at = Some(now_unix);
    }
}

/// Apply a deferral. Returns false when no deferrals are left.
pub fn record_deferral(
    app: &mut AppState,
    now: &ZonedDateTime,
    choice: DeferChoice,
    config: &PolicyConfig,
) -> bool {
    if remaining_deferrals(app, config) == 0 {
        return false;
    }
    app.deferrals = app.deferrals.saturating_add(1);
    app.defer_until = Some(defer_until(now, choice, config));
    true
}

/// Unix time a deferral lasts until.
pub fn defer_until(now: &ZonedDateTime, choice: DeferChoice, config: &PolicyConfig) -> i64 {
    match choice {
        DeferChoice::Hour => now.timestamp().as_second().saturating_add(3_600),
        DeferChoice::FourHours => now.timestamp().as_second().saturating_add(4 * 3_600),
        DeferChoice::Tomorrow => tomorrow_morning(now, config),
    }
}

fn tomorrow_morning(now: &ZonedDateTime, config: &PolicyConfig) -> i64 {
    let hour = config.quiet_end_hour.min(23) as i8;
    let fallback = now.timestamp().as_second().saturating_add(86_400);
    let Ok(date) = now.date().tomorrow() else {
        return fallback;
    };
    TimeZone::system()
        .to_zoned_datetime(date.at(hour, 0, 0, 0))
        .map(|time| time.timestamp().as_second())
        .unwrap_or(fallback)
}

/// Whether the local clock is inside quiet hours.
///
/// The window wraps midnight when the start hour is later than the end hour.
/// Quiet hours are disabled when both values are equal.
pub fn is_quiet_hours(now: &ZonedDateTime, config: &PolicyConfig) -> bool {
    let hour = now.hour() as u32;
    let start = config.quiet_start_hour.min(23);
    let end = config.quiet_end_hour.min(23);
    match start.cmp(&end) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Less => hour >= start && hour < end,
        std::cmp::Ordering::Greater => hour >= start || hour < end,
    }
}

/// Format a Unix timestamp for a human-readable log line.
pub fn display_time(timestamp: i64) -> String {
    jiff::Timestamp::from_second(timestamp)
        .ok()
        .map(|time| {
            time.to_zoned_datetime(TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| timestamp.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::Date;

    fn at(hour: u32, minute: u32) -> ZonedDateTime {
        TimeZone::system()
            .to_zoned_datetime(Date::constant(2026, 12, 9).at(hour as i8, minute as i8, 0, 0))
            .unwrap()
    }

    fn config() -> PolicyConfig {
        PolicyConfig::default()
    }

    #[test]
    fn quiet_hours_wrap_midnight() {
        assert!(!is_quiet_hours(&at(18, 59), &config()));
        assert!(is_quiet_hours(&at(19, 0), &config()));
        assert!(is_quiet_hours(&at(7, 59), &config()));
        assert!(!is_quiet_hours(&at(8, 0), &config()));
    }

    #[test]
    fn equal_quiet_hours_disable_the_window() {
        let config = PolicyConfig {
            quiet_start_hour: 8,
            quiet_end_hour: 8,
            ..PolicyConfig::default()
        };
        assert!(!is_quiet_hours(&at(8, 0), &config));
    }

    #[test]
    fn deadline_is_five_days_after_the_first_prompt() {
        let first = 1_700_000_000;
        assert_eq!(deadline_at(first, &config()), first + 5 * 86_400);
        let mut app = AppState {
            first_prompt_at: Some(first),
            ..AppState::default()
        };
        assert!(!deadline_reached(&app, first + 5 * 86_400 - 1, &config()));
        assert!(deadline_reached(&app, first + 5 * 86_400, &config()));
        app.first_prompt_at = None;
        assert!(!deadline_reached(&app, first, &config()));
    }

    #[test]
    fn countdown_starts_after_all_deferrals_or_the_deadline() {
        let mut app = AppState {
            first_prompt_at: Some(1_700_000_000),
            ..AppState::default()
        };
        assert!(!countdown_due(&app, 1_700_000_000, &config()));

        app.deferrals = 3;
        assert!(countdown_due(&app, 1_700_000_000, &config()));

        app.deferrals = 0;
        assert!(countdown_due(&app, 1_700_000_000 + 5 * 86_400, &config()));
    }

    #[test]
    fn a_deferral_moves_the_next_attempt_and_uses_one_slot() {
        let now = at(12, 0);
        let mut app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            ..AppState::default()
        };
        assert_eq!(remaining_deferrals(&app, &config()), 3);
        assert!(record_deferral(
            &mut app,
            &now,
            DeferChoice::Hour,
            &config()
        ));
        assert_eq!(app.deferrals, 1);
        assert_eq!(app.defer_until, Some(now.timestamp().as_second() + 3_600));
        assert!(!is_due(
            &app,
            now.timestamp().as_second() + 3_599,
            &config()
        ));
        assert!(is_due(&app, now.timestamp().as_second() + 3_600, &config()));
    }

    #[test]
    fn the_deadline_overrides_a_pending_deferral() {
        let now = at(12, 0);
        let mut app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            deferrals: 1,
            defer_until: Some(now.timestamp().as_second() + 86_400),
            ..AppState::default()
        };
        assert!(!is_due(&app, now.timestamp().as_second(), &config()));
        assert!(is_due(
            &app,
            now.timestamp().as_second() + 5 * 86_400,
            &config()
        ));
        app.first_prompt_at = None;
        assert!(!is_due(&app, now.timestamp().as_second(), &config()));
    }

    #[test]
    fn tomorrow_deferral_lands_at_eight_local() {
        let now = at(20, 0);
        let until = defer_until(&now, DeferChoice::Tomorrow, &config());
        let time = jiff::Timestamp::from_second(until)
            .unwrap()
            .to_zoned_datetime(TimeZone::system());
        assert_eq!(time.hour(), 8);
        assert_eq!(time.date(), now.date().tomorrow().unwrap());
    }

    #[test]
    fn deferrals_stop_at_the_cap() {
        let now = at(12, 0);
        let mut app = AppState::default();
        for _ in 0..3 {
            assert!(record_deferral(
                &mut app,
                &now,
                DeferChoice::FourHours,
                &config()
            ));
        }
        assert!(!record_deferral(
            &mut app,
            &now,
            DeferChoice::FourHours,
            &config()
        ));
        assert_eq!(app.deferrals, 3);
    }

    #[test]
    fn display_time_is_stable() {
        assert!(display_time(0).contains("1970") || display_time(0) == "0");
    }
}
