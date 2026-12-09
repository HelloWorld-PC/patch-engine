---
title: Catalog refresh
description: "The daily job that updates moving vendor targets, signs the catalog and opens a review PR."
---

The catalog is not static. Python, Node and Cursor publish moving targets whose version and installer URL change without a patch-engine release.

The `catalog refresh` workflow checks them daily and opens or updates a PR. It never merges.

## Schedule

- **Cron:** every day at `06:17 UTC`.
- **Manual:** `gh workflow run catalog-refresh.yml`.

## What it does

1. Checks out the repo with a token that can push and open PRs.
2. Runs `scripts/refresh-catalog.py`, which updates the Python, Node and Cursor entries from their vendor endpoints.
3. Detects whether `catalog/` changed.
4. Signs the refreshed catalog with `CATALOG_SIGNING_KEY` and verifies it against `catalog/catalog.pub`.
5. Runs a live `check` against the signed manifest and fails on any error row.
6. Force-pushes the `catalog-refresh` branch and opens or updates the PR.
7. Dispatches `ci.yml` on the branch, because a `GITHUB_TOKEN` push does not trigger `pull_request` workflows.

The PR body asks the reviewer to check the download URLs and Team IDs before merging.

## The signing secret

`CATALOG_SIGNING_KEY` holds the private catalog key. The workflow writes it to a temp file with mode `0600`, signs, verifies and removes the file.

The public half is `catalog/catalog.pub`, the development key committed to the repo. A production deployment should move this job to the protected release key after the ceremony described in [Catalog trust](/patch-engine/concepts/catalog-trust/).

:::caution[Do not rotate the key by accident]
Rotating the committed key strands clients that embed the old public key. Follow the overlap sequence in [Catalog trust](/patch-engine/concepts/catalog-trust/#rotation), and never replace `catalog/catalog.pub` in a PR that only means to refresh versions.
:::

## What is pinned

The refresh script updates only entries with a moving vendor target. Claude and Grok remain pinned and need manual review when their feeds change. Everything else is left alone.

## Running it locally

```sh
python3 scripts/refresh-catalog.py
git diff -- catalog
scripts/resign-catalog.sh
patch-engine catalog verify catalog/catalog.json --key catalog/catalog.pub
```

`scripts/resign-catalog.sh` uses `PATCH_ENGINE_CATALOG_KEY` or the default development key path.

## Next

- [Catalog signing](/patch-engine/guides/signing/) for the key commands.
- [Catalog trust](/patch-engine/concepts/catalog-trust/) for the trust model.
- [Catalog format](/patch-engine/reference/catalog-format/) for the fields the script edits.
