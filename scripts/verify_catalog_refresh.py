#!/usr/bin/env python3
"""Gate a catalog refresh before it can auto-merge.

The refresh job rebuilds and signs the catalog, then calls this script with the
pre-refresh commit as the base. Only routine version and URL updates pass; a
Team ID, app-set or policy change is refused and waits for a human.

The catalog signature is verified by ``catalog verify`` before this runs, so
this script checks structure and the safety of the change, not the signature.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field
from typing import Any, Callable

DEFAULT_BASE_REF = "HEAD"
DEFAULT_HEAD = "catalog/catalog.json"
USER_AGENT = "patch-engine-catalog-gate/1"
VERSION_RE = re.compile(r"(\d+\.\d+(?:\.\d+)*)")

# Fields that may change during a routine refresh.
ALLOWED_FIELDS = ("sha256",)

# Any change to these needs a human: they change what gets installed or where.
FORBIDDEN_FIELDS = (
    "id",
    "name",
    "bundle_id",
    "install_path",
    "installer_type",
    "install_mode",
    "managed_by",
    "installed_version_key",
    "min_os",
    "blocking_processes",
    "expected_team_id",
)


@dataclass
class Violation:
    code: str
    app: str | None
    detail: str

    def as_dict(self) -> dict[str, Any]:
        return {"code": self.code, "app": self.app, "detail": self.detail}


@dataclass
class Result:
    violations: list[Violation] = field(default_factory=list)
    changes: dict[str, list[str]] = field(default_factory=dict)

    @property
    def ok(self) -> bool:
        return not self.violations

    def as_dict(self) -> dict[str, Any]:
        return {
            "ok": self.ok,
            "violations": [violation.as_dict() for violation in self.violations],
            "changes": [
                {"app": app, "fields": fields}
                for app, fields in sorted(self.changes.items())
            ],
        }


def apps(document: dict[str, Any]) -> dict[str, dict[str, Any]]:
    """Return apps by id from a signed catalog or a bare manifest."""
    manifest = document.get("manifest", document)
    return {app["id"]: app for app in manifest.get("apps", [])}


def schema_version(document: dict[str, Any]) -> Any:
    manifest = document.get("manifest", document)
    return manifest.get("schema_version")


def version_of(app: dict[str, Any]) -> tuple[int, ...] | None:
    """Extract a dotted version from the URLs the catalog stores, if any."""
    candidates: list[str] = []
    source = app.get("version_source") or {}
    if source.get("type") == "fixed_url" and source.get("url"):
        candidates.append(source["url"])
    candidates.extend((app.get("download_url") or {}).values())
    for url in candidates:
        match = VERSION_RE.search(url)
        if match:
            return tuple(int(part) for part in match.group(1).split("."))
    return None


def format_version(version: tuple[int, ...]) -> str:
    return ".".join(str(part) for part in version)


def check_url_pair(
    before_url: str, after_url: str, app_id: str, result: Result
) -> None:
    before = urllib.parse.urlsplit(before_url)
    after = urllib.parse.urlsplit(after_url)
    if after.scheme != "https":
        result.violations.append(
            Violation("insecure_url", app_id, f"{after_url} is not https")
        )
    if before.hostname != after.hostname:
        result.violations.append(
            Violation(
                "host_changed",
                app_id,
                f"{before.hostname} -> {after.hostname} requires review",
            )
        )


def inspect_response(response: Any) -> str | None:
    status = getattr(response, "status", 200)
    if not 200 <= status < 400:
        return f"HTTP {status}"
    final = urllib.parse.urlsplit(response.geturl())
    if final.scheme != "https":
        return f"redirected to {final.scheme}"
    if response.headers.get_content_type() == "text/html":
        return "served an HTML page"
    length = response.headers.get("Content-Length")
    if length is not None and int(length) <= 0:
        return "empty body"
    return None


def check_url_get(url: str, timeout: float) -> str | None:
    request = urllib.request.Request(
        url,
        headers={"User-Agent": USER_AGENT, "Range": "bytes=0-0"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            response.read(1)
            return inspect_response(response)
    except urllib.error.HTTPError as error:
        return f"HTTP {error.code}"
    except Exception as error:  # noqa: BLE001 - report any network failure
        return str(error)


def check_url(url: str, timeout: float = 30.0) -> str | None:
    """Return an error string, or None when the URL serves a file."""
    request = urllib.request.Request(
        url, method="HEAD", headers={"User-Agent": USER_AGENT}
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return inspect_response(response)
    except urllib.error.HTTPError as error:
        if error.code in (403, 405, 501):
            return check_url_get(url, timeout)
        return f"HTTP {error.code}"
    except Exception as error:  # noqa: BLE001 - report any network failure
        return str(error)


def resolve_field(app: dict[str, Any], field_name: str) -> str | None:
    if field_name.startswith("download_url."):
        return (app.get("download_url") or {}).get(field_name.split(".", 1)[1])
    if field_name == "version_source.url":
        return (app.get("version_source") or {}).get("url")
    return None


def verify(
    base: dict[str, Any],
    head: dict[str, Any],
    url_checker: Callable[[str], str | None] = check_url,
) -> Result:
    result = Result()

    if schema_version(base) != schema_version(head):
        result.violations.append(
            Violation(
                "schema_version_changed",
                None,
                f"{schema_version(base)} -> {schema_version(head)}",
            )
        )
    if not head.get("signature"):
        result.violations.append(
            Violation("missing_signature", None, "the refreshed catalog is not signed")
        )

    base_apps = apps(base)
    head_apps = apps(head)

    for app_id in sorted(set(base_apps) - set(head_apps)):
        result.violations.append(
            Violation("app_removed", app_id, "app removed from the catalog")
        )
    for app_id in sorted(set(head_apps) - set(base_apps)):
        result.violations.append(
            Violation("app_added", app_id, "a new app requires review")
        )

    checked_urls: set[str] = set()
    for app_id in sorted(set(base_apps) & set(head_apps)):
        before = base_apps[app_id]
        after = head_apps[app_id]
        changed: list[str] = []

        for field_name in FORBIDDEN_FIELDS:
            if before.get(field_name) == after.get(field_name):
                continue
            code = (
                "team_id_changed"
                if field_name == "expected_team_id"
                else "field_changed"
            )
            result.violations.append(
                Violation(code, app_id, f"{field_name} changed")
            )

        for field_name in ALLOWED_FIELDS:
            if before.get(field_name) != after.get(field_name):
                changed.append(field_name)

        before_source = before.get("version_source")
        after_source = after.get("version_source")
        if (before_source is None) != (after_source is None):
            result.violations.append(
                Violation(
                    "version_source_changed",
                    app_id,
                    "version_source was added or removed",
                )
            )
        elif before_source is not None and after_source is not None:
            if before_source.get("type") != after_source.get("type"):
                result.violations.append(
                    Violation(
                        "version_source_type_changed",
                        app_id,
                        f"{before_source.get('type')} -> {after_source.get('type')}",
                    )
                )
            if before_source.get("url") != after_source.get("url"):
                changed.append("version_source.url")
                check_url_pair(
                    before_source.get("url", ""),
                    after_source.get("url", ""),
                    app_id,
                    result,
                )

        before_urls = before.get("download_url") or {}
        after_urls = after.get("download_url") or {}
        if set(before_urls) != set(after_urls):
            result.violations.append(
                Violation(
                    "download_url_keys_changed",
                    app_id,
                    f"{sorted(before_urls)} -> {sorted(after_urls)}",
                )
            )
        for key in sorted(set(before_urls) & set(after_urls)):
            if before_urls[key] == after_urls[key]:
                continue
            changed.append(f"download_url.{key}")
            check_url_pair(before_urls[key], after_urls[key], app_id, result)

        before_version = version_of(before)
        after_version = version_of(after)
        if (
            before_version is not None
            and after_version is not None
            and after_version < before_version
        ):
            result.violations.append(
                Violation(
                    "version_regression",
                    app_id,
                    f"{format_version(before_version)} -> {format_version(after_version)}",
                )
            )

        if changed:
            result.changes[app_id] = sorted(set(changed))

    for app_id, fields in result.changes.items():
        for field_name in fields:
            url = resolve_field(head_apps[app_id], field_name)
            if not url or url in checked_urls:
                continue
            checked_urls.add(url)
            error = url_checker(url)
            if error:
                result.violations.append(
                    Violation("live_check_failed", app_id, f"{url}: {error}")
                )

    return result


def load_git_catalog(ref: str) -> dict[str, Any]:
    output = subprocess.run(
        ["git", "show", f"{ref}:catalog/catalog.json"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(output)


def load_file(path: str) -> dict[str, Any]:
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Refuse catalog changes that are not safe to auto-merge."
    )
    parser.add_argument(
        "--base-ref",
        default=DEFAULT_BASE_REF,
        help=f"git ref holding the previous catalog (default: {DEFAULT_BASE_REF})",
    )
    parser.add_argument(
        "--base-file",
        help="read the previous catalog from a file instead of git",
    )
    parser.add_argument(
        "--head",
        default=DEFAULT_HEAD,
        help=f"refreshed catalog path (default: {DEFAULT_HEAD})",
    )
    parser.add_argument("--json", action="store_true", help="machine-readable output")
    parser.add_argument(
        "--no-live",
        action="store_true",
        help="skip the live URL check (offline use)",
    )
    args = parser.parse_args(argv)

    base = load_file(args.base_file) if args.base_file else load_git_catalog(args.base_ref)
    head = load_file(args.head)
    url_checker = (lambda _url: None) if args.no_live else check_url
    result = verify(base, head, url_checker=url_checker)

    if args.json:
        json.dump(result.as_dict(), sys.stdout, indent=2)
        sys.stdout.write("\n")
    elif result.ok:
        if result.changes:
            names = ", ".join(result.changes)
            print(f"catalog gate: OK ({len(result.changes)} app(s) changed: {names})")
        else:
            print("catalog gate: OK (no changes)")
    else:
        print(f"catalog gate: REFUSED ({len(result.violations)} violation(s))")
        for violation in result.violations:
            where = f" [{violation.app}]" if violation.app else ""
            print(f"- {violation.code}{where}: {violation.detail}")

    return 0 if result.ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
