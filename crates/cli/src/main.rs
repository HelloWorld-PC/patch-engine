mod catalog_cmd;
mod catalog_load;
mod catalog_report;
mod check_cmd;
mod doctor_cmd;
mod install_cmd;
mod logging;
mod os;
#[cfg(target_os = "macos")]
mod profile;
mod run_cmd;
#[cfg(target_os = "macos")]
mod schedule;
mod snapshots;
#[cfg(target_os = "macos")]
mod status_cmd;

use clap::{Parser, Subcommand};
use patch_engine_core::Result;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Catalog directory, signed manifest file, or URL
    #[arg(long, global = true, value_name = "PATH|URL")]
    catalog: Option<String>,

    /// Look for apps under ~/Applications instead of /Applications
    #[arg(long, global = true)]
    user_mode: bool,

    /// Show what would happen without changing anything
    #[arg(long, global = true)]
    dry_run: bool,

    /// Verbose logging
    #[arg(long, global = true)]
    verbose: bool,

    /// Public key for signed catalogs when the build has no embedded key
    #[arg(long, global = true, value_name = "PATH")]
    catalog_key: Option<std::path::PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check installed apps against the latest catalog versions
    Check {
        /// Print the rows as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show what run would do without prompting or installing
    Plan {
        /// Only consider this app id or name; repeatable
        #[arg(long = "app", value_name = "ID")]
        app: Vec<String>,
        /// Print the plan as JSON
        #[arg(long)]
        json: bool,
    },
    /// Prompt for and install all pending updates
    Run {
        /// Ignore the managed check interval and check now
        #[arg(long)]
        force: bool,
        /// Only consider this app id or name; repeatable
        #[arg(long = "app", value_name = "ID")]
        app: Vec<String>,
    },
    /// Report the last run as JSON for Jamf Extension Attributes
    Status {
        /// Print the protocol JSON
        #[arg(long)]
        json: bool,
    },
    /// Diagnose the engine, helper, catalog, dialog and profile
    Doctor {
        /// Print the diagnostics as JSON
        #[arg(long)]
        json: bool,
    },
    /// Install one app from the catalog
    Install {
        /// App id or name
        app: String,
    },
    /// Catalog maintenance: keys, build, verify
    Catalog {
        #[command(subcommand)]
        command: catalog_cmd::CatalogCommand,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    logging::init(cli.verbose);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "patch-engine starting");

    if let Err(error) = run(cli).await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<()> {
    let catalog_key = cli.catalog_key.as_deref();
    match cli.command {
        Command::Check { json } => {
            if cli.dry_run {
                tracing::debug!("dry run: check is read-only");
            }

            check_cmd::run(
                cli.catalog.as_deref().unwrap_or("catalog"),
                cli.user_mode,
                catalog_key,
                json,
            )
            .await
        }
        Command::Install { app } => {
            install_cmd::run(
                cli.catalog.as_deref().unwrap_or("catalog"),
                &app,
                cli.user_mode,
                cli.dry_run,
                catalog_key,
            )
            .await
        }
        Command::Plan { app, json } => {
            run_cmd::plan(
                cli.catalog.as_deref(),
                cli.user_mode,
                catalog_key,
                &app,
                json,
            )
            .await
        }
        Command::Run { force, app } => {
            run_cmd::run(
                cli.catalog.as_deref(),
                cli.user_mode,
                cli.dry_run,
                force,
                catalog_key,
                &app,
                false,
            )
            .await
        }
        Command::Status { json } => {
            #[cfg(target_os = "macos")]
            {
                status_cmd::run(json)
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = json;
                Err("status is macOS-only".into())
            }
        }
        Command::Catalog { command } => {
            catalog_cmd::run(command, cli.catalog.as_deref(), catalog_key).await
        }
        Command::Doctor { json } => {
            let healthy =
                doctor_cmd::run(cli.catalog.as_deref(), cli.user_mode, catalog_key, json).await?;
            if !healthy {
                std::process::exit(1);
            }
            Ok(())
        }
    }
}
