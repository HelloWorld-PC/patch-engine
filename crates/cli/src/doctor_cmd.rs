//! `doctor`: first-day diagnostics for the engine, helper, catalog and profile.

use std::path::{Path, PathBuf};

use patch_engine_core::{manifest, Result};
use patch_engine_protocol::{CatalogStatus, ScheduleStatus};

#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "macos")]
use patch_engine_core::{policy, State};

#[cfg(target_os = "macos")]
use crate::schedule::Schedule;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Ok,
    Warn,
    Fail,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Fail => "fail",
        }
    }
}

#[derive(Debug, Clone)]
struct Check {
    name: &'static str,
    level: Level,
    detail: String,
}

impl Check {
    fn ok(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            level: Level::Ok,
            detail: detail.into(),
        }
    }

    fn warn(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            level: Level::Warn,
            detail: detail.into(),
        }
    }

    fn fail(name: &'static str, detail: impl Into<String>) -> Self {
        Self {
            name,
            level: Level::Fail,
            detail: detail.into(),
        }
    }
}

/// Run the checks, print them, and return whether the machine is healthy
/// enough for a normal install path.
pub async fn run(
    catalog: Option<&str>,
    user_mode: bool,
    catalog_key: Option<&Path>,
    json: bool,
) -> Result<bool> {
    let (catalog_result, catalog_status) = catalog_check(catalog, catalog_key).await;
    let (schedule_result, schedule_status) = schedule_check();
    let checks = vec![
        platform_check(),
        catalog_key_check(catalog_key),
        catalog_result,
        dialog_check(),
        console_check(),
        helper_check(user_mode),
        state_check(),
        profile_check(),
        schedule_result,
        home_check(),
        signature_check(),
    ];

    let counts = summary(&checks);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report(
                &checks,
                catalog_status.as_ref(),
                schedule_status.as_ref()
            ))?
        );
    } else {
        print_human(&checks);
    }
    Ok(counts.2 == 0)
}

fn summary(checks: &[Check]) -> (usize, usize, usize) {
    let count = |level: Level| checks.iter().filter(|check| check.level == level).count();
    (count(Level::Ok), count(Level::Warn), count(Level::Fail))
}

fn report(
    checks: &[Check],
    catalog: Option<&CatalogStatus>,
    schedule: Option<&ScheduleStatus>,
) -> serde_json::Value {
    let (ok, warn, fail) = summary(checks);
    serde_json::json!({
        "engine_version": env!("CARGO_PKG_VERSION"),
        "checks": checks
            .iter()
            .map(|check| serde_json::json!({
                "name": check.name,
                "status": check.level.as_str(),
                "detail": check.detail,
            }))
            .collect::<Vec<_>>(),
        "catalog": catalog,
        "schedule": schedule,
        "summary": { "ok": ok, "warn": warn, "fail": fail },
    })
}

fn print_human(checks: &[Check]) {
    println!(
        "patch-engine doctor {} ({})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    );
    for check in checks {
        println!(
            "  {:<4} {:<12} {}",
            check.level.as_str(),
            check.name,
            check.detail
        );
    }
    let (ok, warn, fail) = summary(checks);
    println!();
    println!("summary: {ok} ok, {warn} warn, {fail} fail");
}

#[cfg(target_os = "macos")]
fn platform_check() -> Check {
    match Command::new("sw_vers").arg("-productVersion").output() {
        Ok(output) if output.status.success() => Check::ok(
            "platform",
            format!(
                "macOS {} {}",
                String::from_utf8_lossy(&output.stdout).trim(),
                std::env::consts::ARCH
            ),
        ),
        Ok(output) => Check::fail(
            "platform",
            format!(
                "sw_vers failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ),
        Err(error) => Check::fail("platform", format!("sw_vers: {error}")),
    }
}

#[cfg(not(target_os = "macos"))]
fn platform_check() -> Check {
    Check::fail(
        "platform",
        format!(
            "{} {} (macOS is required for the macOS adapter)",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
    )
}

fn catalog_key_check(override_key: Option<&Path>) -> Check {
    if let Some(path) = override_key {
        let embedded = manifest::embedded_public_keys().unwrap_or_default();
        if !crate::catalog_load::allow_override(embedded.len(), cfg!(debug_assertions)) {
            return Check::fail(
                "catalog key",
                "--catalog-key is not allowed when this build embeds a key",
            );
        }
        return match manifest::read_verifying_key(path) {
            Ok(_) => Check::ok("catalog key", format!("--catalog-key {}", path.display())),
            Err(error) => Check::fail("catalog key", format!("{}: {error}", path.display())),
        };
    }
    match manifest::embedded_public_keys() {
        Ok(keys) if !keys.is_empty() => Check::ok(
            "catalog key",
            format!("{} embedded public key(s)", keys.len()),
        ),
        Ok(_) if cfg!(debug_assertions) => Check::warn(
            "catalog key",
            "no embedded key; pass --catalog-key for a signed manifest",
        ),
        Ok(_) => Check::fail(
            "catalog key",
            "no embedded key; pass --catalog-key or rebuild with PATCH_ENGINE_CATALOG_PUBKEY",
        ),
        Err(error) => Check::fail("catalog key", error.to_string()),
    }
}

async fn catalog_check(
    catalog: Option<&str>,
    catalog_key: Option<&Path>,
) -> (Check, Option<CatalogStatus>) {
    let source = match configured_catalog(catalog) {
        Some(source) => source,
        None => {
            return (
                Check::warn(
                    "catalog",
                    "no catalog configured; pass --catalog or set catalog_url in the profile",
                ),
                None,
            );
        }
    };
    #[cfg(target_os = "macos")]
    let profile_key = crate::profile::Profile::load()
        .ok()
        .and_then(|profile| profile.catalog_public_key);
    #[cfg(not(target_os = "macos"))]
    let profile_key: Option<String> = None;

    match crate::catalog_load::load(&source, catalog_key, profile_key.as_deref()).await {
        Ok(loaded) => {
            let short = manifest::short_digest(&loaded.digest);
            let generated_at = loaded
                .generated_at
                .clone()
                .unwrap_or_else(|| "not recorded".into());
            let age = loaded
                .generated_at
                .as_deref()
                .and_then(age_of)
                .map(|age| format!(", {age} old"))
                .unwrap_or_default();
            let status = CatalogStatus {
                source: loaded.source.clone(),
                digest: loaded.digest.clone(),
                generated_at: loaded.generated_at.clone(),
                schema_version: loaded.manifest.schema_version,
                loaded_at: patch_engine_core::clock::now().timestamp().as_second(),
            };
            (
                Check::ok(
                    "catalog",
                    format!(
                        "{} app(s) from {}; {short}{age}; generated_at={generated_at}",
                        loaded.manifest.apps.len(),
                        loaded.source
                    ),
                ),
                Some(status),
            )
        }
        Err(error) => (Check::fail("catalog", format!("{source}: {error}")), None),
    }
}

/// Human-readable age of a `generated_at` timestamp.
fn age_of(generated_at: &str) -> Option<String> {
    let generated = generated_at.parse::<jiff::Timestamp>().ok()?;
    let seconds = jiff::Timestamp::now().as_second() - generated.as_second();
    Some(format_age(seconds))
}

fn format_age(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

#[cfg(target_os = "macos")]
fn configured_catalog(cli: Option<&str>) -> Option<String> {
    cli.map(str::to_string).or_else(|| {
        crate::profile::Profile::load()
            .ok()
            .and_then(|profile| profile.catalog_url)
    })
}

#[cfg(not(target_os = "macos"))]
fn configured_catalog(cli: Option<&str>) -> Option<String> {
    cli.map(str::to_string)
}

#[cfg(target_os = "macos")]
fn dialog_check() -> Check {
    if cfg!(debug_assertions) {
        if let Some(path) = std::env::var_os("PATCH_ENGINE_DIALOG") {
            return if Path::new(&path).is_file() {
                Check::ok(
                    "swiftDialog",
                    format!("PATCH_ENGINE_DIALOG={}", path.to_string_lossy()),
                )
            } else {
                Check::fail(
                    "swiftDialog",
                    format!(
                        "PATCH_ENGINE_DIALOG={} is not a file",
                        path.to_string_lossy()
                    ),
                )
            };
        }
    }
    for candidate in [
        "/usr/local/bin/dialog",
        "/Library/Application Support/Dialog/Dialog.app/Contents/MacOS/Dialog",
    ] {
        if Path::new(candidate).is_file() {
            return Check::ok("swiftDialog", candidate);
        }
    }
    Check::warn(
        "swiftDialog",
        "not found; `run` prompts will fail, while check/plan/install still work",
    )
}

#[cfg(not(target_os = "macos"))]
fn dialog_check() -> Check {
    Check::warn("swiftDialog", "macOS only")
}

#[cfg(target_os = "macos")]
fn console_check() -> Check {
    match patch_engine_macos::console_user() {
        Ok(Some(user)) => Check::ok("console user", format!("{} (uid {})", user.name, user.uid)),
        Ok(None) => Check::warn(
            "console user",
            "nobody is logged in; `run` installs silently at the login window",
        ),
        Err(error) => Check::fail("console user", error.to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
fn console_check() -> Check {
    Check::warn("console user", "macOS only")
}

#[cfg(target_os = "macos")]
fn helper_check(user_mode: bool) -> Check {
    const HELPER_LABEL: &str = "com.helloworldpc.patch-engine.helper";
    const HELPER_SOCKET: &str = "/var/run/patch-engine/helper.sock";
    let socket = std::env::var_os("PATCH_ENGINE_HELPER_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(HELPER_SOCKET));
    let socket_ok = socket.exists();
    let daemon_ok = Command::new("launchctl")
        .args(["print", &format!("system/{HELPER_LABEL}")])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);

    if user_mode {
        return if socket_ok || daemon_ok {
            Check::ok("helper", "running; not needed with --user-mode")
        } else {
            Check::ok("helper", "not running; not needed with --user-mode")
        };
    }

    match (socket_ok, daemon_ok) {
        (true, true) => Check::ok("helper", format!("{HELPER_LABEL} on {}", socket.display())),
        (false, true) => Check::warn(
            "helper",
            format!(
                "{HELPER_LABEL} is loaded but {} is missing",
                socket.display()
            ),
        ),
        (true, false) => Check::warn(
            "helper",
            format!(
                "{} exists but {HELPER_LABEL} is not loaded",
                socket.display()
            ),
        ),
        (false, false) => Check::warn(
            "helper",
            "not running; root installs need the helper pkg, or use --user-mode",
        ),
    }
}

#[cfg(not(target_os = "macos"))]
fn helper_check(_user_mode: bool) -> Check {
    Check::warn("helper", "macOS only")
}

#[cfg(target_os = "macos")]
fn state_check() -> Check {
    match patch_engine_macos::state_path() {
        Ok(path) => {
            if !path.exists() {
                return Check::ok(
                    "state",
                    format!("{} (will be created on first run)", path.display()),
                );
            }
            match State::load(&path) {
                Ok(_) => Check::ok("state", path.display().to_string()),
                Err(error) => Check::fail("state", format!("{}: {error}", path.display())),
            }
        }
        Err(error) => Check::fail("state", error.to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
fn state_check() -> Check {
    match std::env::var_os("HOME") {
        Some(home) => {
            let path =
                PathBuf::from(home).join("Library/Application Support/patch-engine/state.json");
            Check::ok("state", path.display().to_string())
        }
        None => Check::fail("state", "HOME is not set"),
    }
}

#[cfg(target_os = "macos")]
fn profile_check() -> Check {
    let path = PathBuf::from("/Library/Managed Preferences")
        .join(format!("{}.plist", crate::profile::DOMAIN));
    if !path.exists() {
        return Check::ok("profile", "not installed; defaults apply");
    }
    match crate::profile::Profile::load() {
        Ok(profile) => {
            let apps = profile
                .allowed_apps
                .as_ref()
                .map(|apps| format!("{} allowed app(s)", apps.len()))
                .unwrap_or_else(|| "all apps".into());
            Check::ok(
                "profile",
                format!(
                    "{} deferrals, {} day deadline, quiet {}:00-{}:00, {apps}",
                    profile.policy.max_deferrals,
                    profile.policy.deadline_days,
                    profile.policy.quiet_start_hour,
                    profile.policy.quiet_end_hour
                ),
            )
        }
        Err(error) => Check::fail("profile", format!("{}: {error}", path.display())),
    }
}

#[cfg(not(target_os = "macos"))]
fn profile_check() -> Check {
    Check::ok("profile", "not installed; defaults apply")
}

#[cfg(target_os = "macos")]
fn schedule_check() -> (Check, Option<ScheduleStatus>) {
    let profile = match crate::profile::Profile::load() {
        Ok(profile) => profile,
        Err(error) => return (Check::fail("schedule", error.to_string()), None),
    };
    let state = match patch_engine_macos::state_path().and_then(|path| State::load(&path)) {
        Ok(state) => state,
        Err(error) => return (Check::fail("schedule", error.to_string()), None),
    };
    let now = patch_engine_core::clock::now().timestamp().as_second();
    let schedule = Schedule::current(&profile, &state, now);
    let last = schedule
        .last_check
        .map(policy::display_time)
        .unwrap_or_else(|| "never".into());
    let next = schedule
        .next_check
        .map(policy::display_time)
        .unwrap_or_else(|| "due now".into());
    (
        Check::ok(
            "schedule",
            format!(
                "every {}h; last check {}; next check {}",
                schedule.effective_interval_hours, last, next
            ),
        ),
        Some(schedule.status()),
    )
}

#[cfg(not(target_os = "macos"))]
fn schedule_check() -> (Check, Option<ScheduleStatus>) {
    (Check::warn("schedule", "macOS only"), None)
}

fn home_check() -> Check {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => Check::ok("HOME", home),
        _ => Check::fail("HOME", "not set; user mode and the state path need it"),
    }
}

#[cfg(target_os = "macos")]
fn signature_check() -> Check {
    const ENGINE_IDENTIFIER: &str = "com.helloworldpc.patch-engine";
    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => return Check::warn("signature", format!("current_exe: {error}")),
    };
    let output = match Command::new("codesign")
        .args(["-dv", "--verbose=2"])
        .arg(&executable)
        .output()
    {
        Ok(output) => output,
        Err(error) => return Check::warn("signature", format!("codesign: {error}")),
    };
    if !output.status.success() {
        return Check::warn(
            "signature",
            "no code signature; sign the engine for helper installs",
        );
    }
    match codesign_identifier(&String::from_utf8_lossy(&output.stderr)) {
        Some(ENGINE_IDENTIFIER) => Check::ok("signature", ENGINE_IDENTIFIER),
        Some(other) => Check::warn(
            "signature",
            format!("identifier {other}; the helper expects {ENGINE_IDENTIFIER}"),
        ),
        None => Check::warn("signature", "codesign did not report an identifier"),
    }
}

/// Extract the `Identifier=` value from `codesign -dv --verbose=2` output.
#[cfg(target_os = "macos")]
fn codesign_identifier(output: &str) -> Option<&str> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix("Identifier="))
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

#[cfg(not(target_os = "macos"))]
fn signature_check() -> Check {
    Check::warn("signature", "macOS only")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_each_level() {
        let checks = vec![
            Check::ok("a", ""),
            Check::ok("b", ""),
            Check::warn("c", ""),
            Check::fail("d", ""),
        ];
        assert_eq!(summary(&checks), (2, 1, 1));
    }

    #[test]
    fn report_has_the_expected_shape() {
        let checks = vec![Check::ok("platform", "macOS")];
        let value = report(&checks, None, None);
        assert_eq!(value["summary"]["ok"], 1);
        assert_eq!(value["checks"][0]["status"], "ok");
        assert_eq!(value["engine_version"], env!("CARGO_PKG_VERSION"));
        assert!(value["catalog"].is_null());
        assert!(value["schedule"].is_null());
    }

    #[test]
    fn report_carries_the_catalog_identity() {
        let checks = vec![Check::ok("catalog", "1 app")];
        let catalog = CatalogStatus {
            source: "catalog/catalog.json".into(),
            digest: "sha256:0123456789abcdef".into(),
            generated_at: Some("2026-12-11T12:00:00Z".into()),
            schema_version: 1,
            loaded_at: 1_700_000_000,
        };
        let value = report(&checks, Some(&catalog), None);
        assert_eq!(value["catalog"]["digest"], catalog.digest);
        assert_eq!(
            value["catalog"]["generated_at"],
            catalog.generated_at.unwrap()
        );
        assert_eq!(value["catalog"]["schema_version"], 1);
    }

    #[test]
    fn report_carries_the_schedule() {
        let checks = vec![Check::ok("schedule", "every 4h")];
        let schedule = ScheduleStatus {
            effective_interval_hours: 4,
            last_check: Some(1_000),
            next_check: Some(15_400),
        };
        let value = report(&checks, None, Some(&schedule));
        assert_eq!(value["schedule"]["effective_interval_hours"], 4);
        assert_eq!(value["schedule"]["last_check"], 1_000);
        assert_eq!(value["schedule"]["next_check"], 15_400);
    }

    #[test]
    fn formats_ages() {
        assert_eq!(format_age(0), "0m");
        assert_eq!(format_age(3_600), "1h 0m");
        assert_eq!(format_age(90_000), "1d 1h");
        assert_eq!(format_age(-5), "0m");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn parses_codesign_identifier() {
        let output = "Executable=/usr/local/bin/patch-engine\nIdentifier=com.helloworldpc.patch-engine\nTeamIdentifier=not set\n";
        assert_eq!(
            codesign_identifier(output),
            Some("com.helloworldpc.patch-engine")
        );
        assert_eq!(codesign_identifier("TeamIdentifier=not set\n"), None);
    }
}
