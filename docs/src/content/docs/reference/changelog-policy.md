---
title: Catalog changelog and deprecation policy
description: "What gets a changelog line and how catalog entries are retired."
---

# Catalog changelog and deprecation policy

## Changelog

Every catalog change that affects what the fleet installs gets a line in the
release notes:

- new app
- removed app
- URL or version-source change
- Team ID or bundle ID change
- installer type or install path change
- minimum OS change
- blocked or managed status change

## Deprecation

1. Mark the entry with `install_mode = "unsupported"` and add a changelog note.
2. Keep the entry for two minor releases so existing state and reports still resolve.
3. Remove the TOML file and add the removal to the changelog.
4. Keep the control-plane alias until the next major release.

## Versioning

- patch: metadata, URL or version-source fixes
- minor: new apps, new version sources, new catalog fields
- major: schema changes that older agents cannot read
