# Catalog format

The catalog is a directory with one TOML file per app, for example
`catalog/slack.toml`:

```toml
name = "Slack"
bundle_id = "com.tinyspeck.slackmacgap"
team_id = "BQR82RBBHL"
download_url = "https://example.com/slack.dmg"
```

| Field | Meaning |
| --- | --- |
| `name` | Display name |
| `bundle_id` | The app's bundle identifier |
| `team_id` | Apple Team ID the app must be signed with |
| `download_url` | Where to download the update |

List the catalog with `patch-engine list`.
