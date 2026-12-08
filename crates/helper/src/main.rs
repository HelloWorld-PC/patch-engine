//! Root helper, run as a LaunchDaemon. Installs only verified artifacts on
//! request from the signed engine.

#[cfg(target_os = "macos")]
mod peer;
#[cfg(target_os = "macos")]
mod server;

#[cfg(target_os = "macos")]
#[tokio::main]
async fn main() {
    if let Err(error) = server::run().await {
        eprintln!("patch-engine-helper: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("patch-engine-helper is macOS-only");
    std::process::exit(1);
}
