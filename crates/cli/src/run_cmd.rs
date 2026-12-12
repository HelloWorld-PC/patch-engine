//! `run` and `plan`: check, prompt, defer or install a full catalog cycle.

use std::path::Path;

use patch_engine_core::Result;

#[cfg(target_os = "macos")]
use patch_engine_core::Manifest;

#[cfg(target_os = "macos")]
use jiff::ZonedDateTime;
#[cfg(target_os = "macos")]
use patch_engine_core::check::{check_apps, CheckRow, CheckStatus};
#[cfg(target_os = "macos")]
use patch_engine_core::{clock, policy, State};
#[cfg(target_os = "macos")]
use patch_engine_core::{
    App, AppHistoryEntry, AppOutcome, AppState, DeferChoice, InstallMode, PolicyConfig, RunOutcome,
    RunRecord,
};
#[cfg(target_os = "macos")]
use patch_engine_macos::{DialogSession, PromptApp, PromptChoice};

#[cfg(target_os = "macos")]
use crate::profile::Profile;
#[cfg(target_os = "macos")]
use crate::schedule::Schedule;
#[cfg(target_os = "macos")]
use crate::{catalog_load, install_cmd};

pub async fn run(
    source: Option<&str>,
    user_mode: bool,
    dry_run: bool,
    force: bool,
    catalog_key: Option<&Path>,
    apps: &[String],
    json: bool,
) -> Result<()> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (source, user_mode, dry_run, force, catalog_key, apps, json);
        Err("run and plan are macOS-only".into())
    }

    #[cfg(target_os = "macos")]
    {
        run_macos(source, user_mode, dry_run, force, catalog_key, apps, json).await
    }
}

pub async fn plan(
    source: Option<&str>,
    user_mode: bool,
    catalog_key: Option<&Path>,
    apps: &[String],
    json: bool,
) -> Result<()> {
    run(source, user_mode, true, false, catalog_key, apps, json).await
}

/// Keep only the requested apps, matched by id or display name.
///
/// The profile `allowed_apps` filter runs first, so a requested app that the
/// profile excludes is reported rather than silently ignored.
#[cfg(target_os = "macos")]
fn retain_apps(manifest: &mut Manifest, apps: &[String]) -> Result<()> {
    if apps.is_empty() {
        return Ok(());
    }
    for wanted in apps {
        if !manifest.apps.iter().any(|app| matches_app(app, wanted)) {
            return Err(
                format!("{wanted}: not in the catalog or not allowed by the profile").into(),
            );
        }
    }
    manifest
        .apps
        .retain(|app| apps.iter().any(|wanted| matches_app(app, wanted)));
    Ok(())
}

#[cfg(target_os = "macos")]
fn matches_app(app: &patch_engine_core::App, wanted: &str) -> bool {
    app.id.eq_ignore_ascii_case(wanted) || app.name.eq_ignore_ascii_case(wanted)
}

#[cfg(target_os = "macos")]
async fn run_macos(
    source: Option<&str>,
    user_mode: bool,
    dry_run: bool,
    force: bool,
    catalog_key: Option<&Path>,
    apps: &[String],
    json: bool,
) -> Result<()> {
    let profile = crate::profile::Profile::load()?;
    let now = clock::now();
    let now_secs = now.timestamp().as_second();
    let state_path = patch_engine_macos::state_path()?;
    let mut state = State::load(&state_path)?;
    let schedule = Schedule::current(&profile, &state, now_secs);

    // `plan` and an app-scoped manual run always check. The hourly LaunchAgent
    // wake does nothing when the managed interval has not elapsed, so it makes
    // no catalog or vendor request.
    if !dry_run && !force && apps.is_empty() && !schedule.is_due(now_secs) {
        tracing::info!(
            interval_hours = schedule.effective_interval_hours,
            last_check = schedule.last_check,
            next_check = schedule.next_check,
            "check is not due; skipping"
        );
        return Ok(());
    }

    let source = match source {
        Some(source) => source,
        None => profile.catalog_url.as_deref().unwrap_or("catalog"),
    };
    let catalog =
        catalog_load::load(source, catalog_key, profile.catalog_public_key.as_deref()).await?;
    let mut manifest = catalog.manifest.clone();
    if profile.allowed_apps.is_some() {
        manifest.apps.retain(|app| profile.allows(app));
    }
    retain_apps(&mut manifest, apps)?;
    let config = profile.policy.with_env_overrides();
    state.catalog = Some(catalog.state(now_secs));
    let fetcher = catalog.fetcher;
    let mut rows = check_apps(
        &manifest.apps,
        &fetcher,
        |app| patch_engine_macos::installed_version(app, user_mode),
        crate::os::version().as_deref(),
    )
    .await;
    profile.mark_blocked(&mut rows);
    if !dry_run {
        state.last_check = Some(clock::now().timestamp().as_second());
    }

    if dry_run {
        let report = build_plan(
            &manifest.apps,
            &rows,
            &state,
            &now,
            &profile,
            &config,
            &state_path,
            user_mode,
        )?;
        if json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            print_plan_human(&report);
        }
        return Ok(());
    }

    state.last_run = Some(now.timestamp().as_second());
    state.last_error = None;
    prune_state(&mut state, &rows);

    for row in blocked_skips(&rows) {
        println!("{}: blocked by the managed profile; skipping", row.app_name);
        record_app_outcome(
            &mut state,
            &row.app_id,
            &row.app_name,
            now.timestamp().as_second(),
            AppOutcome::Skipped,
            available_version(row),
            "blocked by profile",
        );
    }

    for row in unsupported_skips(&rows) {
        let reason = row.error.as_deref().unwrap_or("unsupported OS");
        println!("{}: {reason}; skipping", row.app_name);
        record_app_outcome(
            &mut state,
            &row.app_id,
            &row.app_name,
            now.timestamp().as_second(),
            AppOutcome::Skipped,
            available_version(row),
            reason,
        );
    }

    for row in managed_skips(&rows) {
        let manager = row
            .managed_by
            .map(|manager| manager.as_str())
            .unwrap_or("another manager");
        println!("{}: managed by {}; skipping", row.app_name, manager);
        let app_state = state.app_mut(&row.app_id);
        app_state.app_name = Some(row.app_name.clone());
        app_state.installed_version = row.installed.clone();
        app_state.latest_version = None;
        app_state.managed_by = Some(manager.to_string());
        record_app_outcome(
            &mut state,
            &row.app_id,
            &row.app_name,
            now.timestamp().as_second(),
            AppOutcome::Skipped,
            available_version(row),
            &format!("managed by {manager}"),
        );
    }

    for row in update_only_skips(&rows) {
        println!("{}: update-only and not installed; skipping", row.app_name);
        record_app_outcome(
            &mut state,
            &row.app_id,
            &row.app_name,
            now.timestamp().as_second(),
            AppOutcome::Skipped,
            available_version(row),
            "update-only and not installed",
        );
    }

    let now_unix = now.timestamp().as_second();
    let pending: Vec<&CheckRow> = rows.iter().filter(|row| row.needs_update()).collect();
    if pending.is_empty() {
        state.record_run(run_record(now_unix, RunOutcome::UpToDate, 0, 0, None));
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
        let outcome = if failed > 0 {
            RunOutcome::Failed
        } else {
            RunOutcome::Installed
        };
        state.record_run(run_record(
            now_unix,
            outcome,
            installed,
            failed,
            Some("no console user".into()),
        ));
        println!("{installed} installed, {failed} failed");
        state.save(&state_path)?;
        return Ok(());
    }

    let mut due_ids = Vec::new();
    for row in &pending {
        let app_state = state.app_mut(&row.app_id);
        app_state.app_name = Some(row.app_name.clone());
        app_state.installed_version = row.installed.clone();
        app_state.latest_version = row.latest.clone();
        let app_config = profile.policy_for_id_name(&row.app_id, &row.app_name, &config);
        if policy::is_due(app_state, now.timestamp().as_second(), &app_config) {
            due_ids.push(row.app_id.clone());
        }
    }

    if due_ids.is_empty() {
        state.record_run(run_record(
            now_unix,
            RunOutcome::Deferred,
            0,
            0,
            Some("all pending updates deferred".into()),
        ));
        state.save(&state_path)?;
        println!("all pending updates are deferred until later");
        return Ok(());
    }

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
        let outcome = if failed > 0 {
            RunOutcome::Failed
        } else {
            RunOutcome::Installed
        };
        state.record_run(run_record(
            now_unix,
            outcome,
            installed,
            failed,
            Some("installed silently".into()),
        ));
        state.save(&state_path)?;
        return Ok(());
    }

    let (quiet_ids, active_ids) = split_quiet(&due_ids, &rows, &now, &profile, &config);
    for id in &quiet_ids {
        if let Some(row) = rows.iter().find(|row| &row.app_id == id) {
            println!("{}: quiet hours; skipping", row.app_name);
            record_app_outcome(
                &mut state,
                &row.app_id,
                &row.app_name,
                now.timestamp().as_second(),
                AppOutcome::Skipped,
                row.latest.clone(),
                "quiet hours",
            );
        }
    }
    if active_ids.is_empty() {
        state.record_run(run_record(
            now_unix,
            RunOutcome::Skipped,
            0,
            0,
            Some("quiet hours".into()),
        ));
        state.save(&state_path)?;
        return Ok(());
    }

    if let Some(reason) = patch_engine_macos::prompt_suppression()? {
        println!("prompt skipped during {reason}; trying again next run");
        state.record_run(run_record(
            now_unix,
            RunOutcome::Skipped,
            0,
            0,
            Some(reason.to_string()),
        ));
        state.save(&state_path)?;
        return Ok(());
    }

    let (countdown_ids, prompt_ids) = split_countdown(
        &active_ids,
        &rows,
        &state,
        now.timestamp().as_second(),
        &profile,
        &config,
    );

    let mut installed = 0;
    let mut failed = 0;
    if !countdown_ids.is_empty() {
        let (done, errors) = prompt_and_install(
            &mut state,
            &fetcher,
            &manifest.apps,
            &rows,
            &countdown_ids,
            true,
            &now,
            &profile,
            &config,
            user_mode,
            &state_path,
        )
        .await?;
        installed += done;
        failed += errors;
    }
    if !prompt_ids.is_empty() {
        let (done, errors) = prompt_and_install(
            &mut state,
            &fetcher,
            &manifest.apps,
            &rows,
            &prompt_ids,
            false,
            &now,
            &profile,
            &config,
            user_mode,
            &state_path,
        )
        .await?;
        installed += done;
        failed += errors;
    }

    let (outcome, detail) = if failed > 0 {
        (RunOutcome::Failed, Some("some updates failed".into()))
    } else if installed > 0 {
        (RunOutcome::Installed, Some("prompted".into()))
    } else {
        (RunOutcome::Deferred, Some("deferred or cancelled".into()))
    };
    state.record_run(run_record(now_unix, outcome, installed, failed, detail));
    state.save(&state_path)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_record(
    at: i64,
    outcome: RunOutcome,
    installed: usize,
    failed: usize,
    detail: Option<String>,
) -> RunRecord {
    RunRecord {
        at,
        outcome,
        installed: installed as u32,
        failed: failed as u32,
        detail,
    }
}

#[cfg(target_os = "macos")]
fn effective_config(
    profile: &Profile,
    rows: &[CheckRow],
    id: &str,
    base: &PolicyConfig,
) -> PolicyConfig {
    let name = rows
        .iter()
        .find(|row| row.app_id == id)
        .map(|row| row.app_name.as_str())
        .unwrap_or("");
    profile.policy_for_id_name(id, name, base)
}

#[cfg(target_os = "macos")]
fn shortest_countdown(
    ids: &[String],
    rows: &[CheckRow],
    profile: &Profile,
    base: &PolicyConfig,
) -> u64 {
    ids.iter()
        .map(|id| effective_config(profile, rows, id, base).countdown_seconds)
        .min()
        .unwrap_or(base.countdown_seconds)
}

#[cfg(target_os = "macos")]
fn split_quiet(
    due_ids: &[String],
    rows: &[CheckRow],
    now: &ZonedDateTime,
    profile: &Profile,
    base: &PolicyConfig,
) -> (Vec<String>, Vec<String>) {
    let mut quiet = Vec::new();
    let mut active = Vec::new();
    for id in due_ids {
        let config = effective_config(profile, rows, id, base);
        if policy::is_quiet_hours(now, &config) {
            quiet.push(id.clone());
        } else {
            active.push(id.clone());
        }
    }
    (quiet, active)
}

#[cfg(target_os = "macos")]
fn split_countdown(
    due_ids: &[String],
    rows: &[CheckRow],
    state: &State,
    now_unix: i64,
    profile: &Profile,
    base: &PolicyConfig,
) -> (Vec<String>, Vec<String>) {
    let mut countdown = Vec::new();
    let mut prompt = Vec::new();
    for id in due_ids {
        let config = effective_config(profile, rows, id, base);
        let due_for_countdown = state
            .apps
            .get(id)
            .is_some_and(|app| policy::countdown_due(app, now_unix, &config));
        if due_for_countdown {
            countdown.push(id.clone());
        } else {
            prompt.push(id.clone());
        }
    }
    (countdown, prompt)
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
fn update_only_skips(rows: &[CheckRow]) -> impl Iterator<Item = &CheckRow> {
    rows.iter().filter(|row| row.is_update_only_absent())
}

#[cfg(target_os = "macos")]
fn blocked_skips(rows: &[CheckRow]) -> impl Iterator<Item = &CheckRow> {
    rows.iter().filter(|row| row.status == CheckStatus::Blocked)
}

#[cfg(target_os = "macos")]
fn managed_skips(rows: &[CheckRow]) -> impl Iterator<Item = &CheckRow> {
    rows.iter().filter(|row| row.is_managed_elsewhere())
}

#[cfg(target_os = "macos")]
fn unsupported_skips(rows: &[CheckRow]) -> impl Iterator<Item = &CheckRow> {
    rows.iter()
        .filter(|row| row.status == CheckStatus::UnsupportedOs)
}

#[cfg(target_os = "macos")]
fn available_version(row: &CheckRow) -> Option<String> {
    row.latest.clone().or_else(|| row.installed.clone())
}

#[cfg(target_os = "macos")]
fn record_app_outcome(
    state: &mut State,
    id: &str,
    name: &str,
    at: i64,
    outcome: AppOutcome,
    version: Option<String>,
    detail: &str,
) {
    state.record_app_outcome(
        id,
        AppHistoryEntry {
            at,
            app_name: Some(name.to_string()),
            outcome,
            version,
            detail: Some(detail.to_string()),
        },
    );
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
    rows: &[CheckRow],
    now: &ZonedDateTime,
    choice: DeferChoice,
    profile: &Profile,
    base: &PolicyConfig,
) -> Result<()> {
    for id in ids {
        let config = effective_config(profile, rows, id, base);
        if policy::remaining_deferrals(state.app_mut(id), &config) == 0 {
            return Err(format!("{id}: no deferrals left").into());
        }
    }
    for id in ids {
        let config = effective_config(profile, rows, id, base);
        let recorded = policy::record_deferral(state.app_mut(id), now, choice, &config);
        if recorded {
            let name = rows
                .iter()
                .find(|row| &row.app_id == id)
                .map(|row| row.app_name.as_str())
                .unwrap_or(id);
            let version = state
                .apps
                .get(id)
                .and_then(|app| app.latest_version.clone());
            record_app_outcome(
                state,
                id,
                name,
                now.timestamp().as_second(),
                AppOutcome::Deferred,
                version,
                defer_detail(choice),
            );
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn defer_detail(choice: DeferChoice) -> &'static str {
    match choice {
        DeferChoice::Hour => "deferred one hour",
        DeferChoice::FourHours => "deferred four hours",
        DeferChoice::Tomorrow => "deferred until tomorrow",
    }
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
async fn prompt_and_install(
    state: &mut State,
    fetcher: &patch_engine_core::Fetcher,
    apps: &[App],
    rows: &[CheckRow],
    ids: &[String],
    countdown: bool,
    now: &ZonedDateTime,
    profile: &Profile,
    base_config: &PolicyConfig,
    user_mode: bool,
    state_path: &Path,
) -> Result<(usize, usize)> {
    let prompt_apps = prompt_apps(rows, ids);
    let selected = apps_for_ids(apps, ids)?;

    if countdown {
        let countdown_seconds = shortest_countdown(ids, rows, profile, base_config);
        println!("countdown for {} update(s)", ids.len());
        if let Err(error) = patch_engine_macos::countdown(&prompt_apps, countdown_seconds) {
            state.fail(error.to_string());
            state.save(state_path)?;
            return Err(error);
        }
    } else {
        for id in ids {
            policy::record_first_prompt(state.app_mut(id), now.timestamp().as_second());
        }
        state.save(state_path)?;

        let remaining = ids
            .iter()
            .filter_map(|id| {
                state.apps.get(id).map(|app| {
                    let config = effective_config(profile, rows, id, base_config);
                    policy::remaining_deferrals(app, &config)
                })
            })
            .min()
            .unwrap_or(0);
        match patch_engine_macos::prompt(&prompt_apps, remaining)? {
            PromptChoice::UpdateNow => {}
            PromptChoice::Defer => {
                if let Some(choice) = patch_engine_macos::defer_prompt()? {
                    defer_due(state, ids, rows, now, choice, profile, base_config)?;
                    state.save(state_path)?;
                }
                return Ok((0, 0));
            }
            PromptChoice::DeferHour => {
                defer_due(
                    state,
                    ids,
                    rows,
                    now,
                    DeferChoice::Hour,
                    profile,
                    base_config,
                )?;
                state.save(state_path)?;
                return Ok((0, 0));
            }
            PromptChoice::Cancelled => {
                println!("update prompt was cancelled");
                for id in ids {
                    let name = rows
                        .iter()
                        .find(|row| &row.app_id == id)
                        .map(|row| row.app_name.as_str())
                        .unwrap_or(id);
                    let version = state
                        .apps
                        .get(id)
                        .and_then(|app| app.latest_version.clone());
                    record_app_outcome(
                        state,
                        id,
                        name,
                        now.timestamp().as_second(),
                        AppOutcome::Skipped,
                        version,
                        "prompt cancelled",
                    );
                }
                state.save(state_path)?;
                return Ok((0, 0));
            }
        }
    }

    let progress = patch_engine_macos::progress(
        "Updating apps",
        &format!("Installing {} update(s)...", selected.len()),
    )
    .map_err(|error| {
        tracing::warn!("could not show progress dialog: {error}");
        error
    })
    .ok();
    let (installed, failed) =
        install_apps(state, fetcher, &selected, user_mode, state_path, progress).await?;
    println!("{installed} installed, {failed} failed");
    state.save(state_path)?;
    Ok((installed, failed))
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
                let latest = state
                    .apps
                    .get(&app.id)
                    .and_then(|app| app.latest_version.clone());
                {
                    let app_state = state.app_mut(&app.id);
                    app_state.app_name = Some(app.name.clone());
                    app_state.last_error = Some(message.clone());
                }
                record_app_outcome(
                    state,
                    &app.id,
                    &app.name,
                    clock::now().timestamp().as_second(),
                    AppOutcome::Failed,
                    latest,
                    &message,
                );
                state.save(state_path)?;
                println!("{message}");
                failed += 1;
                continue;
            }
        }

        match install_cmd::install_app(fetcher, app, user_mode).await {
            Ok(summary) if summary.installed => {
                let latest = state
                    .apps
                    .get(&app.id)
                    .and_then(|app| app.latest_version.clone());
                state.completed(&app.id);
                record_app_outcome(
                    state,
                    &app.id,
                    &app.name,
                    clock::now().timestamp().as_second(),
                    AppOutcome::Installed,
                    latest,
                    &summary.message,
                );
                installed += 1;
                println!("{}", summary.message);
            }
            Ok(summary) => {
                let latest = state
                    .apps
                    .get(&app.id)
                    .and_then(|app| app.latest_version.clone());
                {
                    let app_state = state.app_mut(&app.id);
                    app_state.app_name = Some(app.name.clone());
                    app_state.last_error = Some(summary.message.clone());
                }
                record_app_outcome(
                    state,
                    &app.id,
                    &app.name,
                    clock::now().timestamp().as_second(),
                    AppOutcome::Failed,
                    latest,
                    &summary.message,
                );
                failed += 1;
                println!("{}", summary.message);
            }
            Err(error) => {
                let message = format!("{}: {error}", app.name);
                let latest = state
                    .apps
                    .get(&app.id)
                    .and_then(|app| app.latest_version.clone());
                {
                    let app_state = state.app_mut(&app.id);
                    app_state.app_name = Some(app.name.clone());
                    app_state.last_error = Some(message.clone());
                }
                record_app_outcome(
                    state,
                    &app.id,
                    &app.name,
                    clock::now().timestamp().as_second(),
                    AppOutcome::Failed,
                    latest,
                    &message,
                );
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
#[derive(serde::Serialize)]
struct PlanReport {
    state: String,
    user_mode: bool,
    policy: PlanPolicy,
    console: Option<String>,
    prompt_suppression: Option<String>,
    quiet_hours: bool,
    apps: Vec<PlanApp>,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, serde::Serialize)]
struct PlanPolicy {
    deferrals: u32,
    deadline_days: i64,
    countdown_seconds: u64,
    quiet_start_hour: u32,
    quiet_end_hour: u32,
}

#[cfg(target_os = "macos")]
fn plan_policy(config: &PolicyConfig) -> PlanPolicy {
    PlanPolicy {
        deferrals: config.max_deferrals,
        deadline_days: config.deadline_days,
        countdown_seconds: config.countdown_seconds,
        quiet_start_hour: config.quiet_start_hour,
        quiet_end_hour: config.quiet_end_hour,
    }
}

#[cfg(target_os = "macos")]
#[derive(serde::Serialize)]
struct PlanApp {
    app_id: String,
    app_name: String,
    installed: Option<String>,
    latest: Option<String>,
    install_mode: InstallMode,
    policy: PlanPolicy,
    action: PlanAction,
    detail: String,
    defer_until: Option<i64>,
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum PlanAction {
    InstallSilently,
    SkipQuietHours,
    SkipFocus,
    SkipUpdateOnly,
    Blocked,
    UnsupportedOs,
    ManagedElsewhere,
    Deferred,
    Countdown,
    Prompt,
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
fn plan_entries(
    apps: &[App],
    rows: &[CheckRow],
    state: &State,
    now: &ZonedDateTime,
    profile: &Profile,
    config: &PolicyConfig,
    has_console: bool,
    suppressed: bool,
) -> Result<Vec<PlanApp>> {
    let mut entries = Vec::new();
    for row in rows.iter().filter(|row| {
        row.needs_update()
            || row.is_update_only_absent()
            || row.status == CheckStatus::Blocked
            || row.status == CheckStatus::UnsupportedOs
            || row.is_managed_elsewhere()
    }) {
        let app_state = state.apps.get(&row.app_id);
        let app_config = apps
            .iter()
            .find(|app| app.id == row.app_id)
            .map(|app| profile.policy_for(app, config))
            .unwrap_or_else(|| profile.policy_for_id_name(&row.app_id, &row.app_name, config));
        let blocked = row.status == CheckStatus::Blocked;
        let unsupported = row.status == CheckStatus::UnsupportedOs;
        let managed = row.is_managed_elsewhere();
        let update_only_absent = row.is_update_only_absent();
        let running = if update_only_absent || blocked || unsupported || managed {
            false
        } else {
            match apps.iter().find(|app| app.id == row.app_id) {
                Some(app) => !patch_engine_macos::blocking_running(app)?.is_empty(),
                None => false,
            }
        };
        let (action, detail) = if blocked {
            (PlanAction::Blocked, "managed profile deny list".into())
        } else if unsupported {
            (
                PlanAction::UnsupportedOs,
                row.error.clone().unwrap_or_else(|| "unsupported OS".into()),
            )
        } else if managed {
            (
                PlanAction::ManagedElsewhere,
                row.managed_by
                    .map(|manager| manager.as_str().to_string())
                    .unwrap_or_else(|| "another manager".into()),
            )
        } else if update_only_absent {
            (PlanAction::SkipUpdateOnly, "not installed".into())
        } else {
            plan_action(
                app_state,
                now,
                &app_config,
                has_console,
                suppressed,
                running,
            )
        };
        entries.push(PlanApp {
            app_id: row.app_id.clone(),
            app_name: row.app_name.clone(),
            installed: row.installed.clone(),
            latest: row.latest.clone(),
            install_mode: row.install_mode,
            policy: plan_policy(&app_config),
            action,
            detail,
            defer_until: app_state.and_then(|app| app.defer_until),
        });
    }
    Ok(entries)
}

#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
fn build_plan(
    apps: &[App],
    rows: &[CheckRow],
    state: &State,
    now: &ZonedDateTime,
    profile: &Profile,
    config: &PolicyConfig,
    state_path: &Path,
    user_mode: bool,
) -> Result<PlanReport> {
    let console = patch_engine_macos::console_user()?;
    let suppression = patch_engine_macos::prompt_suppression()?;
    let entries = plan_entries(
        apps,
        rows,
        state,
        now,
        profile,
        config,
        console.is_some(),
        suppression.is_some(),
    )?;
    Ok(PlanReport {
        state: state_path.display().to_string(),
        user_mode,
        policy: plan_policy(config),
        console: console.map(|user| user.name),
        prompt_suppression: suppression.map(str::to_string),
        quiet_hours: policy::is_quiet_hours(now, config),
        apps: entries,
    })
}

#[cfg(target_os = "macos")]
fn print_plan_human(report: &PlanReport) {
    println!("state: {}", report.state);
    println!(
        "policy: {} deferrals, {} day deadline, {}s countdown, quiet {}:00-{}:00",
        report.policy.deferrals,
        report.policy.deadline_days,
        report.policy.countdown_seconds,
        report.policy.quiet_start_hour,
        report.policy.quiet_end_hour
    );
    println!("console: {}", report.console.as_deref().unwrap_or("none"));
    if let Some(reason) = &report.prompt_suppression {
        println!("prompt suppression: {reason}");
    }
    if report.quiet_hours {
        println!("quiet hours: active");
    }
    println!();

    if report.apps.is_empty() {
        println!("nothing to update");
        return;
    }

    let name_width = report
        .apps
        .iter()
        .map(|app| app.app_name.chars().count())
        .max()
        .unwrap_or(0)
        .max("APP".len());
    for app in &report.apps {
        println!(
            "{:<name_width$}  {} -> {}  {}",
            app.app_name,
            app.installed.as_deref().unwrap_or("not installed"),
            app.latest.as_deref().unwrap_or("unknown"),
            human_action(app),
            name_width = name_width
        );
    }
}

#[cfg(target_os = "macos")]
fn human_action(app: &PlanApp) -> String {
    match app.action {
        PlanAction::InstallSilently => format!("install silently ({})", app.detail),
        PlanAction::SkipQuietHours | PlanAction::SkipFocus => format!("skip: {}", app.detail),
        PlanAction::SkipUpdateOnly => "skip: update only, not installed".into(),
        PlanAction::Blocked => "blocked: managed profile deny list".into(),
        PlanAction::UnsupportedOs => format!("skip: {}", app.detail),
        PlanAction::ManagedElsewhere => format!("managed elsewhere: {}", app.detail),
        PlanAction::Deferred => format!("deferred {}", app.detail),
        PlanAction::Countdown => "countdown".into(),
        PlanAction::Prompt => format!("prompt ({})", app.detail),
    }
}

#[cfg(target_os = "macos")]
fn plan_action(
    app: Option<&AppState>,
    now: &ZonedDateTime,
    config: &PolicyConfig,
    has_console: bool,
    suppressed: bool,
    running: bool,
) -> (PlanAction, String) {
    if !has_console {
        return (PlanAction::InstallSilently, "no console user".into());
    }
    if let Some(app) = app {
        if !policy::is_due(app, now.timestamp().as_second(), config) {
            let until = app.defer_until.unwrap_or(0);
            return (
                PlanAction::Deferred,
                format!("until {}", policy::display_time(until)),
            );
        }
    }
    if !running {
        return (PlanAction::InstallSilently, "not running".into());
    }
    if policy::is_quiet_hours(now, config) {
        return (PlanAction::SkipQuietHours, "quiet hours".into());
    }
    if suppressed {
        return (PlanAction::SkipFocus, "Focus or presentation".into());
    }
    let Some(app) = app else {
        return (
            PlanAction::Prompt,
            format!("{} deferrals left", config.max_deferrals),
        );
    };
    if policy::countdown_due(app, now.timestamp().as_second(), config) {
        return (PlanAction::Countdown, String::new());
    }
    let remaining = policy::remaining_deferrals(app, config);
    let deadline = app
        .first_prompt_at
        .map(|first| policy::display_time(policy::deadline_at(first, config)))
        .unwrap_or_else(|| "not started".into());
    (
        PlanAction::Prompt,
        format!("{remaining} deferrals left, deadline {deadline}"),
    )
}

#[cfg(all(test, target_os = "macos"))]
mod app_filter_tests {
    use super::*;

    fn manifest() -> Manifest {
        serde_json::from_str(
            r#"{
              "schema_version": 1,
              "apps": [
                {
                  "id": "slack",
                  "name": "Slack",
                  "bundle_id": "com.tinyspeck.slackmacgap",
                  "install_path": "/Applications/Slack.app",
                  "installer_type": "pkg",
                  "expected_team_id": "BQR82RBBHL",
                  "download_url": { "universal": "https://example.com/slack.pkg" },
                  "version_source": { "type": "fixed_url", "url": "https://example.com/slack-1.pkg" }
                },
                {
                  "id": "chrome",
                  "name": "Google Chrome",
                  "bundle_id": "com.google.Chrome",
                  "install_path": "/Applications/Google Chrome.app",
                  "installer_type": "dmg",
                  "expected_team_id": "EQHXZ8M8AV",
                  "download_url": { "universal": "https://example.com/chrome.dmg" },
                  "version_source": { "type": "fixed_url", "url": "https://example.com/chrome-1.dmg" }
                }
              ]
            }"#,
        )
        .unwrap()
    }

    fn ids(manifest: &Manifest) -> Vec<&str> {
        manifest.apps.iter().map(|app| app.id.as_str()).collect()
    }

    #[test]
    fn keeps_only_the_requested_apps() {
        let mut manifest = manifest();
        retain_apps(&mut manifest, &["chrome".into()]).unwrap();
        assert_eq!(ids(&manifest), vec!["chrome"]);
    }

    #[test]
    fn matches_ids_and_names_case_insensitively() {
        let mut manifest = manifest();
        retain_apps(&mut manifest, &["GOOGLE CHROME".into()]).unwrap();
        assert_eq!(ids(&manifest), vec!["chrome"]);
    }

    #[test]
    fn rejects_an_unknown_or_profile_filtered_app() {
        let mut manifest = manifest();
        let error = retain_apps(&mut manifest, &["firefox".into()]).unwrap_err();
        assert!(error.to_string().contains("not in the catalog"));
        assert_eq!(ids(&manifest), vec!["slack", "chrome"]);
    }

    #[test]
    fn an_empty_filter_keeps_everything() {
        let mut manifest = manifest();
        retain_apps(&mut manifest, &[]).unwrap();
        assert_eq!(ids(&manifest), vec!["slack", "chrome"]);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn at(hour: u32, minute: u32) -> ZonedDateTime {
        jiff::tz::TimeZone::system()
            .to_zoned_datetime(jiff::civil::Date::constant(2026, 12, 9).at(
                hour as i8,
                minute as i8,
                0,
                0,
            ))
            .unwrap()
    }

    #[test]
    fn no_console_user_means_a_silent_install() {
        let (action, detail) = plan_action(
            None,
            &at(12, 0),
            &PolicyConfig::default(),
            false,
            false,
            false,
        );
        assert_eq!(action, PlanAction::InstallSilently);
        assert_eq!(detail, "no console user");
    }

    #[test]
    fn a_closed_app_is_updated_silently() {
        let (action, detail) = plan_action(
            None,
            &at(12, 0),
            &PolicyConfig::default(),
            true,
            false,
            false,
        );
        assert_eq!(action, PlanAction::InstallSilently);
        assert_eq!(detail, "not running");
    }

    #[test]
    fn quiet_hours_and_focus_skip_the_prompt() {
        let (quiet, quiet_detail) = plan_action(
            None,
            &at(20, 0),
            &PolicyConfig::default(),
            true,
            false,
            true,
        );
        assert_eq!(quiet, PlanAction::SkipQuietHours);
        assert_eq!(quiet_detail, "quiet hours");
        let (focused, focus_detail) =
            plan_action(None, &at(12, 0), &PolicyConfig::default(), true, true, true);
        assert_eq!(focused, PlanAction::SkipFocus);
        assert_eq!(focus_detail, "Focus or presentation");
    }

    #[test]
    fn three_deferrals_trigger_the_countdown() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            deferrals: 3,
            ..AppState::default()
        };
        let (action, _) = plan_action(
            Some(&app),
            &now,
            &PolicyConfig::default(),
            true,
            false,
            true,
        );
        assert_eq!(action, PlanAction::Countdown);
    }

    #[test]
    fn the_deadline_triggers_the_countdown() {
        let now = at(12, 0);
        let config = PolicyConfig::default();
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second() - 5 * 86_400),
            ..AppState::default()
        };
        let (action, _) = plan_action(Some(&app), &now, &config, true, false, true);
        assert_eq!(action, PlanAction::Countdown);
    }

    #[test]
    fn a_deferred_update_reports_the_next_attempt() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            deferrals: 1,
            defer_until: Some(now.timestamp().as_second() + 3_600),
            ..AppState::default()
        };
        let (action, detail) = plan_action(
            Some(&app),
            &now,
            &PolicyConfig::default(),
            true,
            false,
            true,
        );
        assert_eq!(action, PlanAction::Deferred);
        assert!(detail.starts_with("until "));
    }

    #[test]
    fn a_closed_but_deferred_app_is_not_reported_as_silent() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            deferrals: 1,
            defer_until: Some(now.timestamp().as_second() + 3_600),
            ..AppState::default()
        };
        let (action, detail) = plan_action(
            Some(&app),
            &now,
            &PolicyConfig::default(),
            true,
            false,
            false,
        );
        assert_eq!(action, PlanAction::Deferred);
        assert!(detail.starts_with("until "));
    }

    #[test]
    fn the_deadline_overrides_a_pending_deferral() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second() - 5 * 86_400),
            deferrals: 1,
            defer_until: Some(now.timestamp().as_second() + 86_400),
            ..AppState::default()
        };
        let (action, _) = plan_action(
            Some(&app),
            &now,
            &PolicyConfig::default(),
            true,
            false,
            true,
        );
        assert_eq!(action, PlanAction::Countdown);
    }

    #[test]
    fn countdown_is_decided_per_app() {
        let now = at(12, 0);
        let mut state = State::default();
        state.apps.insert(
            "cap".into(),
            AppState {
                first_prompt_at: Some(now.timestamp().as_second()),
                deferrals: 3,
                ..AppState::default()
            },
        );
        state.apps.insert(
            "new".into(),
            AppState {
                first_prompt_at: Some(now.timestamp().as_second()),
                ..AppState::default()
            },
        );
        let (countdown, prompt) = split_countdown(
            &["cap".to_string(), "new".to_string()],
            &[],
            &state,
            now.timestamp().as_second(),
            &Profile::default(),
            &PolicyConfig::default(),
        );
        assert_eq!(countdown, vec!["cap".to_string()]);
        assert_eq!(prompt, vec!["new".to_string()]);
    }

    #[test]
    fn quiet_hours_are_evaluated_per_app() {
        let now = at(12, 0);
        let profile = Profile {
            app_overrides: Some(std::collections::BTreeMap::from([(
                "quiet".into(),
                patch_engine_core::PolicyOverride {
                    quiet_start_hour: Some(11),
                    quiet_end_hour: Some(13),
                    ..patch_engine_core::PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let rows = vec![
            row("quiet", CheckStatus::Update, InstallMode::Install),
            row("active", CheckStatus::Update, InstallMode::Install),
        ];
        let (quiet, active) = split_quiet(
            &["quiet".to_string(), "active".to_string()],
            &rows,
            &now,
            &profile,
            &PolicyConfig::default(),
        );
        assert_eq!(quiet, vec!["quiet".to_string()]);
        assert_eq!(active, vec!["active".to_string()]);
    }

    #[test]
    fn split_countdown_uses_each_apps_override() {
        let now = at(12, 0);
        let mut state = State::default();
        for id in ["strict", "relaxed"] {
            state.apps.insert(
                id.into(),
                AppState {
                    first_prompt_at: Some(now.timestamp().as_second()),
                    ..AppState::default()
                },
            );
        }
        let profile = Profile {
            app_overrides: Some(std::collections::BTreeMap::from([(
                "strict".into(),
                patch_engine_core::PolicyOverride {
                    max_deferrals: Some(0),
                    ..patch_engine_core::PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let rows = vec![
            row("strict", CheckStatus::Update, InstallMode::Install),
            row("relaxed", CheckStatus::Update, InstallMode::Install),
        ];
        let (countdown, prompt) = split_countdown(
            &["strict".to_string(), "relaxed".to_string()],
            &rows,
            &state,
            now.timestamp().as_second(),
            &profile,
            &PolicyConfig::default(),
        );
        assert_eq!(countdown, vec!["strict".to_string()]);
        assert_eq!(prompt, vec!["relaxed".to_string()]);
    }

    #[test]
    fn defer_due_uses_each_apps_override() {
        let now = at(12, 0);
        let profile = Profile {
            app_overrides: Some(std::collections::BTreeMap::from([
                (
                    "strict".into(),
                    patch_engine_core::PolicyOverride {
                        max_deferrals: Some(0),
                        ..patch_engine_core::PolicyOverride::default()
                    },
                ),
                (
                    "relaxed".into(),
                    patch_engine_core::PolicyOverride {
                        max_deferrals: Some(2),
                        ..patch_engine_core::PolicyOverride::default()
                    },
                ),
            ])),
            ..Profile::default()
        };
        let rows = vec![
            row("strict", CheckStatus::Update, InstallMode::Install),
            row("relaxed", CheckStatus::Update, InstallMode::Install),
        ];
        let mut state = State::default();
        let error = defer_due(
            &mut state,
            &["strict".to_string()],
            &rows,
            &now,
            DeferChoice::Hour,
            &profile,
            &PolicyConfig::default(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("no deferrals left"));

        defer_due(
            &mut state,
            &["relaxed".to_string()],
            &rows,
            &now,
            DeferChoice::Hour,
            &profile,
            &PolicyConfig::default(),
        )
        .unwrap();
        assert_eq!(state.apps.get("relaxed").unwrap().deferrals, 1);
    }

    #[test]
    fn a_deferral_is_recorded_in_app_history() {
        let now = at(12, 0);
        let rows = vec![row("slack", CheckStatus::Update, InstallMode::Install)];
        let mut state = State::default();
        state.app_mut("slack").latest_version = Some("2.0".into());
        defer_due(
            &mut state,
            &["slack".to_string()],
            &rows,
            &now,
            DeferChoice::Hour,
            &Profile::default(),
            &PolicyConfig::default(),
        )
        .unwrap();
        let entry = state.app_history.get("slack").unwrap().last().unwrap();
        assert_eq!(entry.outcome, AppOutcome::Deferred);
        assert_eq!(entry.version.as_deref(), Some("2.0"));
        assert_eq!(entry.detail.as_deref(), Some("deferred one hour"));
    }

    #[test]
    fn the_shortest_countdown_wins_for_a_shared_prompt() {
        let profile = Profile {
            app_overrides: Some(std::collections::BTreeMap::from([
                (
                    "slow".into(),
                    patch_engine_core::PolicyOverride {
                        countdown_seconds: Some(120),
                        ..patch_engine_core::PolicyOverride::default()
                    },
                ),
                (
                    "fast".into(),
                    patch_engine_core::PolicyOverride {
                        countdown_seconds: Some(15),
                        ..patch_engine_core::PolicyOverride::default()
                    },
                ),
            ])),
            ..Profile::default()
        };
        let rows = vec![
            row("slow", CheckStatus::Update, InstallMode::Install),
            row("fast", CheckStatus::Update, InstallMode::Install),
        ];
        assert_eq!(
            shortest_countdown(
                &["slow".to_string(), "fast".to_string()],
                &rows,
                &profile,
                &PolicyConfig::default(),
            ),
            15
        );
    }

    #[test]
    fn pruning_drops_current_and_unknown_apps() {
        let mut state = State::default();
        state.apps.insert("current".into(), AppState::default());
        state.apps.insert("pending".into(), AppState::default());
        state.apps.insert("removed".into(), AppState::default());

        let rows = vec![
            CheckRow {
                app_id: "current".into(),
                app_name: "Current".into(),
                installed: Some("1.0".into()),
                latest: Some("1.0".into()),
                status: CheckStatus::UpToDate,
                install_mode: InstallMode::Install,
                managed_by: None,
                error: None,
            },
            CheckRow {
                app_id: "pending".into(),
                app_name: "Pending".into(),
                installed: Some("1.0".into()),
                latest: Some("2.0".into()),
                status: CheckStatus::Update,
                install_mode: InstallMode::Install,
                managed_by: None,
                error: None,
            },
        ];
        prune_state(&mut state, &rows);
        assert!(!state.apps.contains_key("current"));
        assert!(state.apps.contains_key("pending"));
        assert!(!state.apps.contains_key("removed"));
    }

    #[test]
    fn a_scoped_run_keeps_the_pruned_apps_history() {
        let mut state = State::default();
        state.apps.insert("current".into(), AppState::default());
        state.apps.insert("removed".into(), AppState::default());
        state.record_app_outcome(
            "removed",
            AppHistoryEntry {
                at: 1,
                app_name: Some("Removed".into()),
                outcome: AppOutcome::Installed,
                version: Some("1.0".into()),
                detail: None,
            },
        );

        let rows = vec![row("current", CheckStatus::Update, InstallMode::Install)];
        prune_state(&mut state, &rows);

        assert!(!state.apps.contains_key("removed"));
        assert_eq!(state.app_history["removed"].len(), 1);
    }

    #[test]
    fn skipped_apps_record_an_available_version() {
        let mut blocked = row("brave", CheckStatus::Blocked, InstallMode::Install);
        blocked.installed = Some("1.0".into());
        blocked.latest = Some("2.0".into());
        assert_eq!(available_version(&blocked).as_deref(), Some("2.0"));

        let mut managed = row("pages", CheckStatus::ManagedElsewhere, InstallMode::Install);
        managed.installed = Some("14.0".into());
        managed.latest = None;
        assert_eq!(available_version(&managed).as_deref(), Some("14.0"));
    }

    #[test]
    fn a_prompt_reports_the_remaining_deferrals_and_deadline() {
        let now = at(12, 0);
        let app = AppState {
            first_prompt_at: Some(now.timestamp().as_second()),
            ..AppState::default()
        };
        let (action, detail) = plan_action(
            Some(&app),
            &now,
            &PolicyConfig::default(),
            true,
            false,
            true,
        );
        assert_eq!(action, PlanAction::Prompt);
        assert!(detail.contains("3 deferrals left"));
        assert!(detail.contains("deadline"));
    }

    fn row(id: &str, status: CheckStatus, install_mode: InstallMode) -> CheckRow {
        CheckRow {
            app_id: id.into(),
            app_name: id.into(),
            installed: None,
            latest: Some("2.0".into()),
            status,
            install_mode,
            managed_by: None,
            error: None,
        }
    }

    #[test]
    fn an_absent_update_only_app_is_skipped_in_the_plan() {
        let now = at(12, 0);
        let rows = vec![
            row("office", CheckStatus::NotInstalled, InstallMode::UpdateOnly),
            row("slack", CheckStatus::UpToDate, InstallMode::Install),
        ];
        let entries = plan_entries(
            &[],
            &rows,
            &State::default(),
            &now,
            &Profile::default(),
            &PolicyConfig::default(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].app_id, "office");
        assert_eq!(entries[0].action, PlanAction::SkipUpdateOnly);
    }

    #[test]
    fn run_skips_only_absent_update_only_rows() {
        let rows = vec![
            row("office", CheckStatus::NotInstalled, InstallMode::UpdateOnly),
            row("slack", CheckStatus::NotInstalled, InstallMode::Install),
            row("docker", CheckStatus::Update, InstallMode::UpdateOnly),
        ];
        let skipped: Vec<&str> = update_only_skips(&rows)
            .map(|row| row.app_id.as_str())
            .collect();
        assert_eq!(skipped, vec!["office"]);
    }

    #[test]
    fn an_app_override_changes_only_that_app_in_plan_json() {
        let now = at(12, 0);
        let profile = Profile {
            app_overrides: Some(std::collections::BTreeMap::from([(
                "slack".into(),
                patch_engine_core::PolicyOverride {
                    max_deferrals: Some(1),
                    deadline_days: Some(2),
                    ..patch_engine_core::PolicyOverride::default()
                },
            )])),
            ..Profile::default()
        };
        let rows = vec![
            row("slack", CheckStatus::Update, InstallMode::Install),
            row("chrome", CheckStatus::Update, InstallMode::Install),
        ];
        let entries = plan_entries(
            &[],
            &rows,
            &State::default(),
            &now,
            &profile,
            &PolicyConfig::default(),
            true,
            false,
        )
        .unwrap();
        let slack = entries
            .iter()
            .find(|entry| entry.app_id == "slack")
            .unwrap();
        let chrome = entries
            .iter()
            .find(|entry| entry.app_id == "chrome")
            .unwrap();
        assert_eq!(slack.policy.deferrals, 1);
        assert_eq!(slack.policy.deadline_days, 2);
        assert_eq!(chrome.policy.deferrals, 3);
        assert_eq!(chrome.policy.deadline_days, 5);
    }

    #[test]
    fn a_blocked_app_is_visible_in_the_plan_but_never_scheduled() {
        let now = at(12, 0);
        let rows = vec![
            row("brave", CheckStatus::Blocked, InstallMode::Install),
            row("slack", CheckStatus::UpToDate, InstallMode::Install),
        ];
        assert!(!rows[0].needs_update());
        let entries = plan_entries(
            &[],
            &rows,
            &State::default(),
            &now,
            &Profile::default(),
            &PolicyConfig::default(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].app_id, "brave");
        assert_eq!(entries[0].action, PlanAction::Blocked);
    }

    #[test]
    fn a_managed_app_is_visible_in_the_plan_and_skipped() {
        let now = at(12, 0);
        let mut managed = row("pages", CheckStatus::ManagedElsewhere, InstallMode::Install);
        managed.managed_by = Some(patch_engine_core::ManagedBy::AppStore);
        let rows = vec![
            managed,
            row("slack", CheckStatus::UpToDate, InstallMode::Install),
        ];
        assert!(!rows[0].needs_update());
        let entries = plan_entries(
            &[],
            &rows,
            &State::default(),
            &now,
            &Profile::default(),
            &PolicyConfig::default(),
            true,
            false,
        )
        .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].app_id, "pages");
        assert_eq!(entries[0].action, PlanAction::ManagedElsewhere);
        assert_eq!(entries[0].detail, "app_store");

        let skipped: Vec<&str> = managed_skips(&rows)
            .map(|row| row.app_id.as_str())
            .collect();
        assert_eq!(skipped, vec!["pages"]);
    }

    #[test]
    fn blocked_rows_are_reported_as_skips() {
        let rows = vec![
            row("brave", CheckStatus::Blocked, InstallMode::Install),
            row("office", CheckStatus::NotInstalled, InstallMode::UpdateOnly),
        ];
        let blocked: Vec<&str> = blocked_skips(&rows)
            .map(|row| row.app_id.as_str())
            .collect();
        assert_eq!(blocked, vec!["brave"]);
    }
}
