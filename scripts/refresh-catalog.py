#!/usr/bin/env python3
"""Refresh the catalog entries whose vendors publish moving targets."""

from __future__ import annotations

import json
import re
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "catalog"
USER_AGENT = "patch-engine-catalog-refresh/1.0"


def fetch(url: str) -> str:
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode("utf-8")


def fetch_json(url: str):
    return json.loads(fetch(url))


def set_value(text: str, section: str, key: str, value: str) -> str:
    lines = text.splitlines()
    current = None
    escaped = value.replace("\\", "\\\\").replace('"', '\\"')
    pattern = re.compile(rf'^(\s*{re.escape(key)}\s*=\s*").*("\s*)$')

    for index, line in enumerate(lines):
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            current = stripped[1:-1]
            continue
        if current != section:
            continue
        match = pattern.match(line)
        if match:
            lines[index] = f"{match.group(1)}{escaped}{match.group(2)}"
            return "\n".join(lines) + "\n"

    raise SystemExit(f"could not find [{section}] {key} in catalog entry")


def update(path: Path, section: str, key: str, value: str) -> bool:
    text = path.read_text()
    updated = set_value(text, section, key, value)
    if updated == text:
        return False
    path.write_text(updated)
    return True


def exists(url: str) -> bool:
    request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status == 200
    except Exception:
        return False


def refresh_python() -> int:
    index = fetch("https://www.python.org/ftp/python/")
    versions = sorted(
        set(re.findall(r'href="(3\.(?:14|15)\.\d+)/"', index)),
        key=lambda value: tuple(int(part) for part in value.split(".")),
        reverse=True,
    )
    latest: dict[str, tuple[str, str]] = {}
    for version in versions:
        minor = version.split(".")[1]
        if minor in latest:
            continue
        url = f"https://www.python.org/ftp/python/{version}/python-{version}-macos11.pkg"
        if not exists(url):
            continue
        latest[minor] = (version, url)

    if not latest:
        raise SystemExit("no python 3.14/3.15 release with a macos11 pkg found")

    changed = 0
    for minor, (version, url) in sorted(latest.items(), key=lambda item: int(item[0])):
        path = CATALOG / f"python-3.{minor}.toml"
        if not path.exists():
            continue
        # fixed_url entries pin both the artifact and the version source.
        changed += update(path, "download_url", "universal", url)
        changed += update(path, "version_source", "url", url)
        print(f"python 3.{minor}: {version}")
    return changed


def refresh_node() -> int:
    index = fetch_json("https://nodejs.org/dist/index.json")
    lts = next((entry for entry in index if entry.get("lts")), None)
    if not lts:
        raise SystemExit("node index has no LTS entry")
    version = lts["version"].lstrip("v")
    url = f"https://nodejs.org/dist/v{version}/node-v{version}.pkg"
    if not exists(url):
        raise SystemExit(f"latest node LTS has no pkg: {url}")
    # fixed_url entries pin both the artifact and the version source.
    changed = update(CATALOG / "node-lts.toml", "download_url", "universal", url)
    changed += update(CATALOG / "node-lts.toml", "version_source", "url", url)
    print(f"node: {version}")
    return changed


def refresh_cursor() -> int:
    data = fetch_json(
        "https://cursor.com/api/download?platform=darwin-universal&releaseTrack=latest"
    )
    version = data.get("version")
    url = data.get("downloadUrl")
    if not version or not url:
        raise SystemExit("cursor API did not return version/downloadUrl")
    changed = update(CATALOG / "cursor.toml", "download_url", "universal", url)
    print(f"cursor: {version}")
    return changed


def refresh_sublime() -> int:
    data = fetch_json("https://www.sublimetext.com/updates/4/stable_update_check")
    build = data.get("latest_version")
    if not build:
        raise SystemExit("sublime update check has no latest_version")
    url = f"https://download.sublimetext.com/sublime_text_build_{build}_mac.zip"
    if not exists(url):
        raise SystemExit(f"sublime build has no mac zip: {url}")
    print(f"sublime: {build}")
    return update(CATALOG / "sublime-text.toml", "download_url", "universal", url)


def refresh_drawio() -> int:
    data = fetch_json("https://api.github.com/repos/jgraph/drawio-desktop/releases/latest")
    version = str(data.get("tag_name") or "").removeprefix("v")
    if not version:
        raise SystemExit("draw.io release has no tag")
    url = (
        "https://github.com/jgraph/drawio-desktop/releases/download/"
        f"v{version}/draw.io-universal-{version}.dmg"
    )
    if not exists(url):
        raise SystemExit(f"draw.io release has no universal dmg: {url}")
    print(f"draw.io: {version}")
    return update(CATALOG / "draw.io.toml", "download_url", "universal", url)


def update_download_url(path: Path, url: str) -> int:
    text = path.read_text()
    for key in ("universal", "arm64", "x86_64"):
        if re.search(rf"^\s*{key}\s*=", text, re.M):
            return update(path, "download_url", key, url)
    return 0


def refresh_homebrew() -> int:
    mapping = json.loads((ROOT / "scripts" / "homebrew-casks.json").read_text())
    changed = 0
    for app_id, token in sorted(mapping.items()):
        path = CATALOG / f"{app_id}.toml"
        if not path.exists():
            continue
        data = fetch_json(f"https://formulae.brew.sh/api/cask/{token}.json")
        url = data.get("url")
        if isinstance(url, dict):
            url = url.get("arm64") or url.get("universal") or next(iter(url.values()), None)
        if not isinstance(url, str) or not url:
            continue
        changed += update_download_url(path, url)
        print(f"homebrew {app_id}: {data.get('version')}")
    return changed


def main() -> int:
    changed = (
        refresh_python()
        + refresh_node()
        + refresh_cursor()
        + refresh_sublime()
        + refresh_drawio()
        + refresh_homebrew()
    )
    print("claude/grok: pinned vendor feeds stay manual")
    if changed:
        print("catalog entries changed; re-sign before merging")
    else:
        print("catalog is current")
    return 0


if __name__ == "__main__":
    sys.exit(main())
