# Contributing

Thanks for helping out. Keep changes small and focused.

1. Open an issue first for anything bigger than a fix.
2. Run these before opening a pull request:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   (cd docs && npm ci && npm run build)
   ```

3. Add or update an entry in `CHANGELOG.md` under `[Unreleased]`.
4. To add an app to the catalog, add one TOML file to `catalog/` (see [catalog format](docs/src/content/docs/reference/catalog-format.md)). The Team ID must come from the vendor's signed app.

## Reviewing

Review comments follow [`.github/REVIEW_TEMPLATE.md`](.github/REVIEW_TEMPLATE.md).
GitHub does not auto-fill review comments, so copy the summary or save it as a
saved reply. Use `blocking:`, `security:`, `question:`, `suggestion:`, `nit:`
and `praise:` for inline comments.

By contributing you agree that your work is licensed under `MIT OR Apache-2.0`, like the rest of the project.
