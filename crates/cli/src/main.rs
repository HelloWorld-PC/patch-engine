use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the apps in the catalog
    List {
        /// Directory with one TOML file per app
        #[arg(long, default_value = "catalog")]
        catalog: PathBuf,
    },
}

fn main() -> patch_engine_core::Result<()> {
    match Cli::parse().command {
        Command::List { catalog } => {
            for app in patch_engine_core::catalog::load_dir(&catalog)? {
                println!("{}\t{}\t{}", app.name, app.bundle_id, app.team_id);
            }
        }
    }
    Ok(())
}
