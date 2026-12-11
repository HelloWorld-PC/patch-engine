//! `status --json` for Jamf Extension Attributes.

use patch_engine_core::{manifest, policy, PolicyConfig, Result, State};
use patch_engine_protocol::{
    AppHistory, AppHistoryEntry as ProtocolAppHistoryEntry, CatalogStatus, ManagedApp,
    PendingUpdate, RunSummary, ScheduleStatus, StatusReport,
};

#[cfg(target_os = "macos")]
use crate::profile;
#[cfg(target_os = "macos")]
use crate::schedule::Schedule;

pub fn run(json: bool) -> Result<()> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = json;
        Err("status is macOS-only".into())
    }

    #[cfg(target_os = "macos")]
    {
        run_macos(json)
    }
}

#[cfg(target_os = "macos")]
fn run_macos(json: bool) -> Result<()> {
    let state_path = match patch_engine_macos::console_user()? {
        Some(user) => {
            let home = patch_engine_macos::home_dir(&user.name)?
                .ok_or_else(|| format!("cannot resolve home for {}", user.name))?;
            patch_engine_macos::state_path_for_home(&home)
        }
        None => patch_engine_macos::state_path()?,
    };
    let state = State::load(&state_path)?;
    let profile = profile::Profile::load()?;
    let schedule = Schedule::current(
        &profile,
        &state,
        patch_engine_core::clock::now().timestamp().as_second(),
    );
    let report = build_report(
        &state,
        &profile.policy,
        env!("CARGO_PKG_VERSION"),
        schedule.status(),
    );

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("engine: {}", report.engine_version);
        if let Some(catalog) = &report.catalog {
            println!(
                "catalog: {} ({})",
                manifest::short_digest(&catalog.digest),
                catalog.source
            );
            if let Some(generated_at) = &catalog.generated_at {
                println!("catalog generated: {generated_at}");
            }
        }
        println!("check interval: {}h", report.effective_interval_hours);
        match report.last_check {
            Some(last_check) => println!("last check: {}", policy::display_time(last_check)),
            None => println!("last check: never"),
        }
        match report.next_check {
            Some(next_check) => println!("next check: {}", policy::display_time(next_check)),
            None => println!("next check: due now"),
        }
        println!(
            "last run: {}",
            report
                .last_run
                .map(policy::display_time)
                .unwrap_or_else(|| "never".into())
        );
        println!("pending updates: {}", report.pending_updates.len());
        for update in &report.pending_updates {
            println!(
                "  {}: {} -> {} ({} deferrals left)",
                update.app,
                update
                    .installed_version
                    .as_deref()
                    .unwrap_or("not installed"),
                update.latest_version.as_deref().unwrap_or("unknown"),
                update.deferrals_left
            );
        }
        if !report.managed_apps.is_empty() {
            println!("managed elsewhere: {}", report.managed_apps.len());
            for managed in &report.managed_apps {
                println!(
                    "  {}: managed by {}{}",
                    managed.app,
                    managed.manager,
                    managed
                        .installed_version
                        .as_deref()
                        .map(|version| format!(" ({version})"))
                        .unwrap_or_default()
                );
            }
        }
        if !report.app_history.is_empty() {
            println!("recent app outcomes:");
            for history in &report.app_history {
                println!("  {}:", history.app);
                for entry in history.entries.iter().rev().take(3) {
                    println!(
                        "    {} {}{}",
                        policy::display_time(entry.at),
                        entry.outcome,
                        entry
                            .version
                            .as_deref()
                            .map(|version| format!(" {version}"))
                            .unwrap_or_default()
                    );
                }
            }
        }
        println!("deferrals left: {}", report.deferrals_left);
        println!(
            "last error: {}",
            report.last_error.as_deref().unwrap_or("none")
        );
        if !report.recent_runs.is_empty() {
            println!("recent runs:");
            for run in &report.recent_runs {
                println!(
                    "  {} {} ({} installed, {} failed)",
                    policy::display_time(run.at),
                    run.outcome,
                    run.installed,
                    run.failed
                );
            }
        }
    }
    Ok(())
}

/// Build the report from persisted state. No catalog or network access.
pub fn build_report(
    state: &State,
    config: &PolicyConfig,
    version: &str,
    schedule: ScheduleStatus,
) -> StatusReport {
    let mut pending = Vec::with_capacity(state.apps.len());
    let mut managed_apps = Vec::new();
    for (id, app) in &state.apps {
        if let Some(manager) = &app.managed_by {
            managed_apps.push(ManagedApp {
                app: app.app_name.clone().unwrap_or_else(|| id.clone()),
                app_id: id.clone(),
                manager: manager.clone(),
                installed_version: app.installed_version.clone(),
            });
            continue;
        }
        pending.push(PendingUpdate {
            app: app.app_name.clone().unwrap_or_else(|| id.clone()),
            app_id: id.clone(),
            installed_version: app.installed_version.clone(),
            latest_version: app.latest_version.clone(),
            deferrals_left: policy::remaining_deferrals(app, config),
            defer_until: app.defer_until,
        });
    }
    pending.sort_by(|a, b| a.app.cmp(&b.app).then_with(|| a.app_id.cmp(&b.app_id)));
    managed_apps.sort_by(|a, b| a.app.cmp(&b.app).then_with(|| a.app_id.cmp(&b.app_id)));
    let mut app_history: Vec<AppHistory> = state
        .app_history
        .iter()
        .map(|(id, entries)| {
            let app = entries
                .last()
                .and_then(|entry| entry.app_name.clone())
                .or_else(|| state.apps.get(id).and_then(|app| app.app_name.clone()))
                .unwrap_or_else(|| id.clone());
            AppHistory {
                app,
                app_id: id.clone(),
                entries: entries
                    .iter()
                    .map(|entry| ProtocolAppHistoryEntry {
                        at: entry.at,
                        outcome: entry.outcome.as_str().to_string(),
                        version: entry.version.clone(),
                        detail: entry.detail.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    app_history.sort_by(|a, b| a.app.cmp(&b.app).then_with(|| a.app_id.cmp(&b.app_id)));
    let deferrals_left = pending
        .iter()
        .map(|update| update.deferrals_left)
        .min()
        .unwrap_or(0);

    let recent_runs = state
        .history
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(|run| RunSummary {
            at: run.at,
            outcome: run.outcome.as_str().to_string(),
            installed: run.installed,
            failed: run.failed,
            detail: run.detail.clone(),
        })
        .collect();

    let catalog = state.catalog.as_ref().map(|catalog| CatalogStatus {
        source: catalog.source.clone(),
        digest: catalog.digest.clone(),
        generated_at: catalog.generated_at.clone(),
        schema_version: catalog.schema_version,
        loaded_at: catalog.loaded_at,
    });

    StatusReport {
        engine_version: version.to_string(),
        last_run: state.last_run,
        pending_count: pending.len() as u32,
        pending_updates: pending,
        deferrals_left,
        last_error: state.last_error.clone(),
        catalog,
        effective_interval_hours: schedule.effective_interval_hours,
        last_check: schedule.last_check,
        next_check: schedule.next_check,
        managed_apps,
        app_history,
        recent_runs,
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use patch_engine_core::{AppHistoryEntry, AppOutcome, AppState};

    fn schedule() -> ScheduleStatus {
        ScheduleStatus {
            effective_interval_hours: 4,
            last_check: None,
            next_check: None,
        }
    }

    #[test]
    fn reports_pending_and_deferrals() {
        let mut state = State {
            last_run: Some(1_700_000_000),
            ..State::default()
        };
        state.apps.insert(
            "slack".into(),
            AppState {
                app_name: Some("Slack".into()),
                installed_version: Some("4.0.0".into()),
                latest_version: Some("4.1.0".into()),
                deferrals: 1,
                ..AppState::default()
            },
        );
        state.apps.insert(
            "chrome".into(),
            AppState {
                app_name: Some("Google Chrome".into()),
                deferrals: 2,
                ..AppState::default()
            },
        );

        let report = build_report(&state, &PolicyConfig::default(), "0.1.0", schedule());
        assert_eq!(report.engine_version, "0.1.0");
        assert_eq!(report.pending_updates.len(), 2);
        assert_eq!(report.pending_count, 2);
        assert_eq!(report.deferrals_left, 1);
        assert_eq!(report.pending_updates[0].app, "Google Chrome");
        assert_eq!(report.pending_updates[1].app, "Slack");
    }

    #[test]
    fn managed_apps_are_separate_from_pending_updates() {
        let mut state = State::default();
        state.apps.insert(
            "pages".into(),
            AppState {
                app_name: Some("Pages".into()),
                installed_version: Some("14.0".into()),
                managed_by: Some("app_store".into()),
                ..AppState::default()
            },
        );
        let report = build_report(&state, &PolicyConfig::default(), "0.1.0", schedule());
        assert!(report.pending_updates.is_empty());
        assert_eq!(report.pending_count, 0);
        assert_eq!(report.managed_apps.len(), 1);
        assert_eq!(report.managed_apps[0].app, "Pages");
        assert_eq!(report.managed_apps[0].manager, "app_store");
    }

    #[test]
    fn per_app_history_is_reported() {
        let mut state = State::default();
        state.record_app_outcome(
            "slack",
            AppHistoryEntry {
                at: 1_700_000_000,
                app_name: Some("Slack".into()),
                outcome: AppOutcome::Installed,
                version: Some("4.1.0".into()),
                detail: None,
            },
        );
        let report = build_report(&state, &PolicyConfig::default(), "0.1.0", schedule());
        assert_eq!(report.app_history.len(), 1);
        assert_eq!(report.app_history[0].app, "Slack");
        assert_eq!(report.app_history[0].entries[0].outcome, "installed");
        assert_eq!(
            report.app_history[0].entries[0].version.as_deref(),
            Some("4.1.0")
        );
    }

    #[test]
    fn reports_the_last_loaded_catalog() {
        let state = State {
            catalog: Some(patch_engine_core::CatalogState {
                source: "catalog/catalog.json".into(),
                digest: "sha256:0123456789abcdef".into(),
                generated_at: Some("2026-12-11T12:00:00Z".into()),
                schema_version: 1,
                loaded_at: 1_700_000_000,
            }),
            ..State::default()
        };
        let report = build_report(&state, &PolicyConfig::default(), "0.2.3", schedule());
        let catalog = report.catalog.expect("catalog identity");
        assert_eq!(catalog.source, "catalog/catalog.json");
        assert_eq!(catalog.digest, "sha256:0123456789abcdef");
        assert_eq!(
            catalog.generated_at.as_deref(),
            Some("2026-12-11T12:00:00Z")
        );
        assert_eq!(catalog.schema_version, 1);
    }

    #[test]
    fn an_empty_state_reports_nothing() {
        let report = build_report(
            &State::default(),
            &PolicyConfig::default(),
            "0.1.0",
            schedule(),
        );
        assert!(report.pending_updates.is_empty());
        assert_eq!(report.pending_count, 0);
        assert_eq!(report.deferrals_left, 0);
        assert!(report.last_run.is_none());
        assert!(report.catalog.is_none());
        assert_eq!(report.effective_interval_hours, 4);
        assert!(report.last_check.is_none());
        assert!(report.next_check.is_none());
    }

    #[test]
    fn reports_the_check_schedule() {
        let state = State {
            last_check: Some(1_000),
            ..State::default()
        };
        let schedule = ScheduleStatus {
            effective_interval_hours: 1,
            last_check: Some(1_000),
            next_check: Some(4_600),
        };
        let report = build_report(&state, &PolicyConfig::default(), "0.2.3", schedule);
        assert_eq!(report.effective_interval_hours, 1);
        assert_eq!(report.last_check, Some(1_000));
        assert_eq!(report.next_check, Some(4_600));
    }
}
