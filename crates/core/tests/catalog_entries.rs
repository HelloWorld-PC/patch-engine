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
            "anydesk",
            "appcleaner",
            "arc",
            "brave",
            "chrome",
            "claude",
            "cursor",
            "docker-desktop",
            "draw.io",
            "firefox",
            "google-drive",
            "google-gemini",
            "grammarly-desktop",
            "grok-bot",
            "intellij-idea",
            "iterm2",
            "java-21",
            "java-25",
            "keka",
            "maccy",
            "microsoft-edge",
            "node-lts",
            "nudge",
            "obsidian",
            "postman",
            "pycharm",
            "python-3.14",
            "python-3.15",
            "rectangle",
            "slack",
            "sublime-text",
            "typora",
            "vs-code",
            "webstorm",
        ]
    );

    let expected = [
        ("1password", "2BUA8C4S2C", InstallerType::Pkg),
        ("anydesk", "KHRWM533LU", InstallerType::Dmg),
        ("appcleaner", "X85ZX835W9", InstallerType::Zip),
        ("arc", "S6N382Y83G", InstallerType::Dmg),
        ("brave", "KL8N8XSYF4", InstallerType::Dmg),
        ("chrome", "EQHXZ8M8AV", InstallerType::Dmg),
        ("claude", "Q6L2SF6YDW", InstallerType::Zip),
        ("cursor", "VDXQ22DGB9", InstallerType::Dmg),
        ("docker-desktop", "9BNSXJN65R", InstallerType::Dmg),
        ("draw.io", "UZEUFB4N53", InstallerType::Dmg),
        ("firefox", "43AQ936H96", InstallerType::Pkg),
        ("google-drive", "EQHXZ8M8AV", InstallerType::PkgInDmg),
        ("google-gemini", "EQHXZ8M8AV", InstallerType::Dmg),
        ("grammarly-desktop", "W8F64X92K3", InstallerType::Dmg),
        ("grok-bot", "DCNK4UB866", InstallerType::Zip),
        ("intellij-idea", "2ZEFAR8TH3", InstallerType::Dmg),
        ("iterm2", "H7V7XYVQ7D", InstallerType::Zip),
        ("java-21", "JCDTMS22B4", InstallerType::Pkg),
        ("java-25", "JCDTMS22B4", InstallerType::Pkg),
        ("keka", "4FG648TM2A", InstallerType::Dmg),
        ("maccy", "MN3X4648SC", InstallerType::Zip),
        ("microsoft-edge", "UBF8T346G9", InstallerType::Pkg),
        ("node-lts", "HX7739G8FX", InstallerType::Pkg),
        ("nudge", "T4SK8ZXCXG", InstallerType::Pkg),
        ("obsidian", "6JSW4SJWN9", InstallerType::Dmg),
        ("postman", "H7H8Q7M5CK", InstallerType::Zip),
        ("pycharm", "2ZEFAR8TH3", InstallerType::Dmg),
        ("python-3.14", "BMM5U3QVKW", InstallerType::Pkg),
        ("python-3.15", "BMM5U3QVKW", InstallerType::Pkg),
        ("rectangle", "XSYZ3E4B7D", InstallerType::Dmg),
        ("slack", "BQR82RBBHL", InstallerType::Pkg),
        ("sublime-text", "Z6D26JE4Y4", InstallerType::Zip),
        ("typora", "9HWK5273G4", InstallerType::Dmg),
        ("vs-code", "UBF8T346G9", InstallerType::Zip),
        ("webstorm", "2ZEFAR8TH3", InstallerType::Dmg),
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
