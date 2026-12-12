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
            "adobe-acrobat-reader",
            "alt-tab",
            "anydesk",
            "appcleaner",
            "arc",
            "audacity",
            "aws-cli",
            "brave",
            "browserosaurus",
            "bruno",
            "chrome",
            "citrix-workspace",
            "claude",
            "cleanshot-x",
            "coconutbattery",
            "cursor",
            "cyberduck",
            "dbeaver",
            "dbvisualizer",
            "displaylink",
            "docker-desktop",
            "draw.io",
            "duo-desktop",
            "eclipse",
            "figma",
            "firefox",
            "google-drive",
            "google-gemini",
            "gpg-suite",
            "grammarly-desktop",
            "grok-bot",
            "intellij-idea",
            "iterm2",
            "java-21",
            "java-25",
            "java-8",
            "keka",
            "libreoffice",
            "maccy",
            "microsoft-edge",
            "microsoft-teams",
            "node-lts",
            "nudge",
            "obsidian",
            "onedrive",
            "postman",
            "privileges",
            "pycharm",
            "python-3.14",
            "python-3.15",
            "rectangle",
            "scenebuilder",
            "slack",
            "sourcetree",
            "sublime-text",
            "swiftdialog",
            "tableau",
            "typora",
            "utm",
            "virtualbox",
            "vs-code",
            "webex",
            "webstorm",
            "windows-app",
            "wireshark",
            "xmind",
            "zoom",
        ]
    );

    let expected = [
        ("1password", "2BUA8C4S2C", InstallerType::Pkg),
        (
            "adobe-acrobat-reader",
            "JQ525L2MZD",
            InstallerType::PkgInDmg,
        ),
        ("alt-tab", "QXD7GW8FHY", InstallerType::Zip),
        ("anydesk", "KHRWM533LU", InstallerType::Dmg),
        ("appcleaner", "X85ZX835W9", InstallerType::Zip),
        ("arc", "S6N382Y83G", InstallerType::Dmg),
        ("audacity", "6EPAF2X3PR", InstallerType::Dmg),
        ("aws-cli", "94KV3E626L", InstallerType::Pkg),
        ("brave", "KL8N8XSYF4", InstallerType::Dmg),
        ("browserosaurus", "Z89KPMLTFR", InstallerType::Zip),
        ("bruno", "W7LPPWA48L", InstallerType::Dmg),
        ("chrome", "EQHXZ8M8AV", InstallerType::Dmg),
        ("citrix-workspace", "S272Y5R93J", InstallerType::Pkg),
        ("claude", "Q6L2SF6YDW", InstallerType::Zip),
        ("cleanshot-x", "AFJU4P8ZV4", InstallerType::Dmg),
        ("coconutbattery", "R5SC3K86L5", InstallerType::Zip),
        ("cursor", "VDXQ22DGB9", InstallerType::Dmg),
        ("cyberduck", "G69SCX94XU", InstallerType::Zip),
        ("dbeaver", "42B6MDKMW8", InstallerType::Dmg),
        ("dbvisualizer", "U9TP5KYV49", InstallerType::Dmg),
        ("displaylink", "73YQY62QM3", InstallerType::Pkg),
        ("docker-desktop", "9BNSXJN65R", InstallerType::Dmg),
        ("draw.io", "UZEUFB4N53", InstallerType::Dmg),
        ("duo-desktop", "FNN8Z5JMFP", InstallerType::Pkg),
        ("eclipse", "JCDTMS22B4", InstallerType::Dmg),
        ("figma", "T8RA8NE3B7", InstallerType::Zip),
        ("firefox", "43AQ936H96", InstallerType::Pkg),
        ("google-drive", "EQHXZ8M8AV", InstallerType::PkgInDmg),
        ("google-gemini", "EQHXZ8M8AV", InstallerType::Dmg),
        ("gpg-suite", "PKV8ZPD836", InstallerType::PkgInDmg),
        ("grammarly-desktop", "W8F64X92K3", InstallerType::Dmg),
        ("grok-bot", "DCNK4UB866", InstallerType::Zip),
        ("intellij-idea", "2ZEFAR8TH3", InstallerType::Dmg),
        ("iterm2", "H7V7XYVQ7D", InstallerType::Zip),
        ("java-21", "JCDTMS22B4", InstallerType::Pkg),
        ("java-25", "JCDTMS22B4", InstallerType::Pkg),
        ("java-8", "JCDTMS22B4", InstallerType::Pkg),
        ("keka", "4FG648TM2A", InstallerType::Dmg),
        ("libreoffice", "7P5S3ZLCN7", InstallerType::Dmg),
        ("maccy", "MN3X4648SC", InstallerType::Zip),
        ("microsoft-edge", "UBF8T346G9", InstallerType::Pkg),
        ("microsoft-teams", "UBF8T346G9", InstallerType::Pkg),
        ("node-lts", "HX7739G8FX", InstallerType::Pkg),
        ("nudge", "T4SK8ZXCXG", InstallerType::Pkg),
        ("obsidian", "6JSW4SJWN9", InstallerType::Dmg),
        ("onedrive", "UBF8T346G9", InstallerType::Pkg),
        ("postman", "H7H8Q7M5CK", InstallerType::Zip),
        ("privileges", "7R5ZEU67FQ", InstallerType::Pkg),
        ("pycharm", "2ZEFAR8TH3", InstallerType::Dmg),
        ("python-3.14", "BMM5U3QVKW", InstallerType::Pkg),
        ("python-3.15", "BMM5U3QVKW", InstallerType::Pkg),
        ("rectangle", "XSYZ3E4B7D", InstallerType::Dmg),
        ("scenebuilder", "S7ZR395D8U", InstallerType::Dmg),
        ("slack", "BQR82RBBHL", InstallerType::Pkg),
        ("sourcetree", "UPXU4CQZ5P", InstallerType::Zip),
        ("sublime-text", "Z6D26JE4Y4", InstallerType::Zip),
        ("swiftdialog", "PWA5E9TQ59", InstallerType::Pkg),
        ("tableau", "QJ4XPRK37C", InstallerType::PkgInDmg),
        ("typora", "9HWK5273G4", InstallerType::Dmg),
        ("utm", "WDNLXAD4W8", InstallerType::Dmg),
        ("virtualbox", "VB5E2TV963", InstallerType::PkgInDmg),
        ("vs-code", "UBF8T346G9", InstallerType::Zip),
        ("webex", "DE8Y96K9QP", InstallerType::Dmg),
        ("webstorm", "2ZEFAR8TH3", InstallerType::Dmg),
        ("windows-app", "UBF8T346G9", InstallerType::Pkg),
        ("wireshark", "7Z6EMTD2C6", InstallerType::Dmg),
        ("xmind", "4WV38P2X5K", InstallerType::Dmg),
        ("zoom", "BJ4HAAB9B3", InstallerType::Pkg),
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
