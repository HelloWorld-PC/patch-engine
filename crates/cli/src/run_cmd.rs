//! `run` and `plan`: check, prompt, defer or install a full catalog cycle.

use std::path::Path;

use patch_engine_core::check::{check_apps, CheckRow, CheckStatus};
use patch_engine_core::{clock, policy, Result, State};

#[cfg(target_os = "macos")]
use chrono::{DateTime, Local};
#[cfg(target_os = "macos")]
use patch_engine_core::{App, AppState, DeferChoice, PolicyConfig};
#[cfg(target_os = "macos")]
use patch_engine_macos::{DialogSession, PromptApp, PromptChoice};

#[cfg(target_os = "macos")]
use crate::{catalog_load, install_cmd};

pub async fn run(
    source: &str,
    user_mode: bool,
    dry_run: bool,
    catalog_key: Option<&Path>,
) -> Result<()> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (source, user_mode, dry_run, catalog_key);
        Err("run and plan are macOS-only".into())
    }

    #[cfg(target_os = "macos")]
    {
        run_macos(source, user_mode, dry_run, catalog_key).await
    }
}

pub async fn plan(source: &str, user_mode: bool, catalog_key: Option<&Path>) -> Result<()> {
    run(source, user_mode, true, catalog_key).await
}

#[cfg(target_os = "macos")]
async fn run_macos(
    source: &str,
    user_mode: bool,
    dry_run: bool,
    catalog_key: Option<&Path>,
) -> Result<()> {
    let (manifest, fetcher) = catalog_load::load(source, catalog_key).await?;
    let now = clock::now();
    let config = PolicyConfig::from_env();
    let state_path = patch_engine_macos::state_path()?;
    let mut state = State::load(&state_path)?;
    let rows = check_apps(&manifest.apps, &fetcher, |app| {
        patch_engine_macos::installed_version(app, user_mode)
    })
    .await;

    if dry_run {
        return print_plan(&manifest.apps, &rows, &state, now, &config, &state_path);
    }

    state.last_run = Some(now.timestamp());
    state.last_error = None;
    prune_state(&mut state, &rows);

    let pending: Vec<&CheckRow> = rows.iter().filter(|row| row.needs_update()).collect();
    if pending.is_empty() {
        state.save(&state_path)?;
        println!("nothing to update");
        return Ok(());
    }

    let console = patch_engine_macos::console_user()?;
    if console.is_none() {
        println!(
            "no console user; installing {} update(s) silently",
            pending.len()
        );
        let apps = apps_for_rows(&manifest.apps, &pending)?;
        let (installed, failed) =
            install_apps(&mut state, &fetcher, &apps, user_mode, &state_path, None).await?;
        println!("{installed} installed, {failed} failed");
        state.save(&state_path)?;
        return Ok(());
    }

    let mut due_ids = Vec::new();
    for row in &pending {
        let app_state = state.app_mut(&row.app_id);
        if policy::is_due(app_state, now.timestamp()) {
            due_ids.push(row.app_id.clone());
        }
    }

    if due_ids.is_empty() {
        state.save(&state_path)?;
        println!("all pending updates are deferred until later");
        return Ok(());
    }

    let prompt_apps = prompt_apps(&rows, &due_ids);
    let apps = apps_for_ids(&manifest.apps, &due_ids)?;
    let mut running_any = false;
    for app in &apps {
        if !patch_engine_macos::blocking_running(app)?.is_empty() {
            running_any = true;
            break;
        }
    }

    if !running_any {
        println!("no blocking apps are running; installing silently");
        let (installed, failed) =
            install_apps(&mut state, &fetcher, &apps, user_mode, &state_path, None).await?;
        if installed > 0 {
            let _ = patch_engine_macos::banner(
                "Updates installed",
                &format!("{installed} app(s) updated, {failed} failed"),
            );
        }
        state.save(&state_path)?;
        return Ok(());
    }

    if policy::is_quiet_hours(now, &config) {
        println!(
            "quiet hours active ({}:00-{}:00); skipping this run",
            config.quiet_start_hour, config.quiet_end_hour
        );
        state.save(&state_path)?;
        return Ok(());
    }

    if let Some(reason) = patch_engine_macos::prompt_suppression()? {
        println!("prompt skipped during {reason}; trying again next run");
        state.save(&state_path)?;
        return Ok(());
    }

    let mut countdown = false;
    for id in &due_ids {
        let app_state = state.app_mut(id);
        policy::record_first_prompt(app_state, now.timestamp());
        if policy::countdown_due(app_state, now.timestamp(), &config) {
            countdown = true;
        }
    }
    state.save(&state_path)?;

    if countdown {
        println!("countdown for {} update(s)", due_ids.len());
        if let Err(error) = patch_engine_macos::countdown(&prompt_apps, config.countdown_seconds) {
            state.fail(error.to_string());
            state.save(&state_path)?;
            return Err(error);
        }
    } else {
        let remaining = due_ids
            .iter()
            .filter_map(|id| state.apps.get(id))
            .map(|app| policy::remaining_deferrals(app, &config))
            .min()
            .unwrap_or(0);
        match patch_engine_macos::prompt(&prompt_apps, remaining)? {
            PromptChoice::UpdateNow => {}
            PromptChoice::Defer => {
                if let Some(choice) = patch_engine_macos::defer_prompt()? {
                    defer_due(&mut state, &due_ids, now, choice, &config)?;
                    state.save(&state_path)?;
                }
                return Ok(());
            }
            PromptChoice::DeferHour => {
                defer_due(&mut state, &due_ids, now, DeferChoice::Hour, &config)?;
                state.save(&state_path)?;
                return Ok(());
            }
            PromptChoice::Cancelled => {
                println!("update prompt was cancelled");
                state.save(&state_path)?;
                return Ok(());
            }
        }
    }

    let progress = patch_engine_macos::progress(
        "Updating apps",
        &format!("Installing {} update(s)...", apps.len()),
    )
    .map_err(|error| {
        tracing::warn!("could not show progress dialog: {error}");
        error
    })
    .ok();
    let (installed, failed) = install_apps(
        &mut state,
        &fetcher,
        &apps,
        user_mode,
        &state_path,
        progress,
    )
    .await?;
    println!("{installed} installed, {failed} failed");
    state.save(&state_path)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn prune_state(state: &mut State, rows: &[CheckRow]) {
    let known: std::collections::HashSet<&str> =
        rows.iter().map(|row| row.app_id.as_str()).collect();
    state.apps.retain(|id, _| known.contains(id.as_str()));
    for row in rows
        .iter()
        .filter(|row| row.status == CheckStatus::UpToDate)
    {
        state.completed(&row.app_id);
    }
}

#[cfg(target_os = "macos")]
fn apps_for_rows<'a>(apps: &'a [App], rows: &[&CheckRow]) -> Result<Vec<&'a App>> {
    rows.iter()
        .map(|row| {
            apps.iter()
                .find(|app| app.id == row.app_id)
                .ok_or_else(|| format!("{}: app is missing from the catalog", row.app_id).into())
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn apps_for_ids<'a>(apps: &'a [App], ids: &[String]) -> Result<Vec<&'a App>> {
    ids.iter()
        .map(|id| {
            apps.iter()
                .find(|app| &app.id == id)
                .ok_or_else(|| format!("{id}: app is missing from the catalog").into())
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn prompt_apps(rows: &[CheckRow], ids: &[String]) -> Vec<PromptApp> {
    ids.iter()
        .filter_map(|id| rows.iter().find(|row| &row.app_id == id))
        .map(|row| PromptApp {
            name: row.app_name.clone(),
            installed: row.installed.clone(),
            latest: row.latest.clone(),
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn defer_due(
    state: &mut State,
    ids: &[String],
    now: DateTime<Local>,
    choice: DeferChoice,
    config: &PolicyConfig,
) -> Result<()> {
    for id in ids {
        let app = state.app_mut(id);
        if !policy::record_deferral(app, now, choice, config) {
            return Err(format!("{id}: no deferrals left").into());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
async fn install_apps(
    state: &mut State,
    fetcher: &patch_engine_core::Fetcher,
    apps: &[&App],
    user_mode: bool,
    state_path: &Path,
    progress: Option<DialogSession>,
) -> Result<(usize, usize)> {
    let total = apps.len().max(1);
    let mut installed = 0;
    let mut failed = 0;

    for (index, app) in apps.iter().enumerate() {
        if let Some(progress) = &progress {
            let percent = ((index * 100) / total).min(100) as u8;
            let _ = progress.progress(percent, &format!("Installing {}...", app.name));
        }

        let running = patch_engine_macos::blocking_running(app)?;
        if !running.is_empty() {
            println!(
                "{} is running ({}); asking it to quit",
                app.name,
                running.join(", ")
            );
            let still_running = patch_engine_macos::stop_blocking_processes(app)?;
            if !still_running.is_empty() {
                let message = format!(
                    "{} is still running: {}",
                    app.name,
                    still_running.join(", ")
                );
                state.app_mut(&app.id).last_error = Some(message.clone());
                state.save(state_path)?;
                println!("{message}");
                failed += 1;
                continue;
            }
        }

        match install_cmd::install_app(fetcher, app, user_mode).await {
            Ok(summary) if summary.installed => {
                state.completed(&app.id);
                installed += 1;
                println!("{}", summary.message);
            }
            Ok(summary) => {
                state.app_mut(&app.id).last_error = Some(summary.message.clone());
                failed += 1;
                println!("{}", summary.message);
            }
            Err(error) => {
                let message = format!("{}: {error}", app.name);
                state.app_mut(&app.id).last_error = Some(message.clone());
                failed += 1;
                println!("error: {message}");
            }
        }
        state.save(state_path)?;
    }

    if let Some(progress) = progress {
        let _ = progress.progress(100, "Done");
        let _ = progress.finish();
    }

    if failed > 0 {
        state.fail(format!("{failed} update(s) failed"));
    }
    Ok((installed, failed))
}

#[cfg(target_os = "macos")]
fn print_plan(
    apps: &[App],
    rows: &[CheckRow],
    state: &State,
    now: DateTime<Local>,
    config: &PolicyConfig,
    state_path: &Path,
) -> Result<()> {
    let console = patch_engine_macos::console_user()?;
    let suppression = patch_engine_macos::prompt_suppression()?;
    println!("state: {}", state_path.display());
    println!(
        "policy: {} deferrals, {} day deadline, {}s countdown, quiet {}:00-{}:00",
        config.max_deferrals,
        config.deadline_days,
        config.countdown_seconds,
        config.quiet_start_hour,
        config.quiet_end_hour
    );
    println!(
        "console: {}",
        console
            .as_ref()
            .map(|user| user.name.as_str())
            .unwrap_or("none")
    );
    if let Some(reason) = suppression {
        println!("prompt suppression: {reason}");
    }
    if policy::is_quiet_hours(now, config) {
        println!("quiet hours: active");
    }
    println!();

    let pending: Vec<&CheckRow> = rows.iter().filter(|row| row.needs_update()).collect();
    if pending.is_empty() {
        println!("nothing to update");
        return Ok(());
    }

    let name_width = pending
        .iter()
        .map(|row| row.app_name.chars().count())
        .max()
        .unwrap_or(0)
        .max("APP".len());
    for row in pending {
        let running = match apps.iter().find(|app| app.id == row.app_id) {
            Some(app) => !patch_engine_macos::blocking_running(app)?.is_empty(),
            None => false,
        };
        let action = plan_action(
            state.apps.get(&row.app_id),
            now,
            config,
            console.is_some(),
            suppression.is_some(),
            running,
        );
        println!(
            "{:<name_width$}  {} -> {}  {}",
            row.app_name,
            row.installed.as_deref().unwrap_or("not installed"),
            row.latest.as_deref().unwrap_or("unknown"),
            action,
            name_width = name_width
        );
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn plan_action(
    app: Option<&AppState>,
    now: DateTime<Local>,
    config: &PolicyConfig,
    has_console: bool,
    suppressed: bool,
    running: bool,
) -> String {
    if !has_console {
        return "install silently (no console user)".into();
    }
    if !running {
        return "install silently (not running)".into();
    }
    if policy::is_quiet_hours(now, config) {
        return "skip: quiet hours".into();
    }
    if suppressed {
        return "skip: Focus or presentation".into();
    }
    let Some(app) = app else {
        return format!("prompt ({} deferrals left)", config.max_deferrals);
    };
    if !policy::is_due(app, now.timestamp()) {
        let until = app.defer_until.unwrap_or(0);
        return format!("deferred until {}", policy::display_time(until));
    }
    if policy::countdown_due(app, now.timestamp(), config) {
        return "countdown".into();
    }
    let remaining = policy::remaining_deferrals(app, config);
    let deadline = app
        .first_prompt_at
        .map(|first| policy::display_time(policy::deadline_at(first, config)))
        .unwrap_or_else(|| "not started".into());
    format!("prompt ({remaining} deferrals left, deadline {deadline})")
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn at(hour: u32, minute: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 12, 9, hour, minute, 0)
            .single()
            .unwrap()
    }

    #[test]
    fn no_console_user_means_a_silent_install() {
        let action = plan_action(
            None,
            at(12, 0),
            &PolicyConfig::default(),
            false,
            false,
            false,
        );
        assert!(action.contains("no console user"));
    }

    #[test]
    fn a_closed_app_is_updated_silently() {
        let action = plan_action(
            None,
            at(12, 0),
            &PolicyConfig::default(),
            true,
            false,
            false,
        );
        assert!(action.contains("not running"));
    }

    #[test]
    fn quiet_hours_and_focus_skip_the_prompt() {
        let quiet = plan_action(None, at(20, 0), &PolicyConfig::default(), true, false, true);
        assert_eq!(quiet, "skip: quiet hours");
        let focused = plan_action(None, at(12, 0), &PolicyConfig::default(), true, true, true);
        assert_eq!(focused, "skip: Focus or presentation");
    }

    #[test]
    fn three_deferrals_trigger_the_countdown() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp()),
            deferrals: 3,
            ..AppState::default()
        };
        assert_eq!(
            plan_action(Some(&app), now, &PolicyConfig::default(), true, false, true),
            "countdown"
        );
    }

    #[test]
    fn the_deadline_triggers_the_countdown() {
        let now = at(12, 0);
        let config = PolicyConfig::default();
        let app = AppState {
            first_prompt_at: Some(now.timestamp() - 5 * 86_400),
            ..AppState::default()
        };
        assert_eq!(
            plan_action(Some(&app), now, &config, true, false, true),
            "countdown"
        );
    }

    #[test]
    fn a_deferred_update_reports_the_next_attempt() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp()),
            deferrals: 1,
            defer_until: Some(now.timestamp() + 3_600),
            ..AppState::default()
        };
        let action = plan_action(Some(&app), now, &PolicyConfig::default(), true, false, true);
        assert!(action.starts_with("deferred until"));
    }

    #[test]
    fn a_prompt_reports_the_remaining_deferrals_and_deadline() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp()),
            ..AppState::default()
        };
        let action = plan_action(Some(&app), now, &PolicyConfig::default(), true, false, true);
        assert!(action.contains("3 deferrals left"));
        assert!(action.contains("deadline"));
    }
}
