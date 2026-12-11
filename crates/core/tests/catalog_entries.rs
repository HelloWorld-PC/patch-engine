use std::path::PathBuf;

use patch_engine_core::catalog::{load_dir, InstallerType};
use patch_engine_core::manifest::{read_signed_manifest, read_verifying_key, Manifest};
use patch_engine_core::App;

fn catalog_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog")
}

fn entry<'a>(apps: &'a [App], id: &str) -> &'a App {
    apps.iter()
        .find(|app| app.id == id)
        .unwrap_or_else(|| panic!("missing catalog entry {id}"))
}

#[test]
fn all_poc_entries_are_valid_and_signed() {
    let dir = catalog_dir();
    let apps = load_dir(&dir).unwrap();

    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "1password",
            "appcleaner",
            "arc",
            "brave",
            "chrome",
            "claude",
            "cursor",
            "firefox",
            "google-drive",
            "google-gemini",
            "grok-bot",
            "iterm2",
            "java-25",
            "microsoft-edge",
            "node-lts",
            "nudge",
            "python-3.14",
            "python-3.15",
            "rectangle",
            "slack",
        ]
    );

    let expected = [
        ("1password", "2BUA8C4S2C", InstallerType::Pkg),
        ("appcleaner", "X85ZX835W9", InstallerType::Zip),
        ("arc", "S6N382Y83G", InstallerType::Dmg),
        ("brave", "KL8N8XSYF4", InstallerType::Dmg),
        ("chrome", "EQHXZ8M8AV", InstallerType::Dmg),
        ("claude", "Q6L2SF6YDW", InstallerType::Zip),
        ("cursor", "VDXQ22DGB9", InstallerType::Dmg),
        ("firefox", "43AQ936H96", InstallerType::Pkg),
        ("google-drive", "EQHXZ8M8AV", InstallerType::PkgInDmg),
        ("google-gemini", "EQHXZ8M8AV", InstallerType::Dmg),
        ("grok-bot", "DCNK4UB866", InstallerType::Zip),
        ("iterm2", "H7V7XYVQ7D", InstallerType::Zip),
        ("java-25", "JCDTMS22B4", InstallerType::Pkg),
        ("microsoft-edge", "UBF8T346G9", InstallerType::Pkg),
        ("node-lts", "HX7739G8FX", InstallerType::Pkg),
        ("nudge", "T4SK8ZXCXG", InstallerType::Pkg),
        ("python-3.14", "BMM5U3QVKW", InstallerType::Pkg),
        ("python-3.15", "BMM5U3QVKW", InstallerType::Pkg),
        ("rectangle", "XSYZ3E4B7D", InstallerType::Dmg),
        ("slack", "BQR82RBBHL", InstallerType::Pkg),
    ];

    for (id, team_id, installer_type) in expected {
        let app = entry(&apps, id);
        assert_eq!(app.expected_team_id, team_id, "{id}");
        assert_eq!(app.installer_type, installer_type, "{id}");
        assert!(app.install_path.starts_with('/'), "{id}");
        assert!(
            app.download_url.arm64.is_some()
                || app.download_url.x86_64.is_some()
                || app.download_url.universal.is_some(),
            "{id} has no download URL"
        );
    }

    let signed = read_signed_manifest(&dir.join("catalog.json")).unwrap();
    let key = read_verifying_key(&dir.join("catalog.pub")).unwrap();
    signed.verify(&key).unwrap();
    assert_eq!(signed.manifest, Manifest::from_apps(apps));
}
