mod catalog_cmd;
mod catalog_load;
mod check_cmd;
mod doctor_cmd;
mod install_cmd;
#[cfg(target_os = "macos")]
mod profile;
mod run_cmd;
#[cfg(target_os = "macos")]
mod status_cmd;

use clap::{Parser, Subcommand};
use patch_engine_core::Result;
use tracing::Level;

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

    /// Public key for signed catalogs (debug builds only)
    #[cfg(debug_assertions)]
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
    init_tracing(cli.verbose);

    if let Err(error) = run(cli).await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Check { json } => {
            if cli.dry_run {
                tracing::debug!("dry run: check is read-only");
            }

            #[cfg(debug_assertions)]
            let catalog_key = cli.catalog_key.as_deref();
            #[cfg(not(debug_assertions))]
            let catalog_key: Option<&std::path::Path> = None;

            check_cmd::run(
                cli.catalog.as_deref().unwrap_or("catalog"),
                cli.user_mode,
                catalog_key,
                json,
            )
            .await
        }
        Command::Install { app } => {
            #[cfg(debug_assertions)]
            let catalog_key = cli.catalog_key.as_deref();
            #[cfg(not(debug_assertions))]
            let catalog_key: Option<&std::path::Path> = None;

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
            #[cfg(debug_assertions)]
            let catalog_key = cli.catalog_key.as_deref();
            #[cfg(not(debug_assertions))]
            let catalog_key: Option<&std::path::Path> = None;

            run_cmd::plan(
                cli.catalog.as_deref(),
                cli.user_mode,
                catalog_key,
                &app,
                json,
            )
            .await
        }
        Command::Run { app } => {
            #[cfg(debug_assertions)]
            let catalog_key = cli.catalog_key.as_deref();
            #[cfg(not(debug_assertions))]
            let catalog_key: Option<&std::path::Path> = None;

            run_cmd::run(
                cli.catalog.as_deref(),
                cli.user_mode,
                cli.dry_run,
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
        Command::Catalog { command } => catalog_cmd::run(command),
        Command::Doctor { json } => {
            #[cfg(debug_assertions)]
            let catalog_key = cli.catalog_key.as_deref();
            #[cfg(not(debug_assertions))]
            let catalog_key: Option<&std::path::Path> = None;

            let healthy =
                doctor_cmd::run(cli.catalog.as_deref(), cli.user_mode, catalog_key, json).await?;
            if !healthy {
                std::process::exit(1);
            }
            Ok(())
        }
    }
}

fn init_tracing(verbose: bool) {
    let level = if verbose { Level::DEBUG } else { Level::WARN };
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_target(false)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
}
