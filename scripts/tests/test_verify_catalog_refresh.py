"""Unit tests for the catalog refresh gate."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import verify_catalog_refresh as gate  # noqa: E402


def catalog(*apps: dict, signature: str | None = "c2lnbmF0dXJl") -> dict:
    document = {
        "manifest": {"schema_version": 1, "apps": list(apps)},
    }
    if signature is not None:
        document["signature"] = signature
    return document


def app(app_id: str = "cursor", **overrides: object) -> dict:
    base = {
        "id": app_id,
        "name": app_id.title(),
        "bundle_id": f"com.example.{app_id}",
        "install_path": f"/Applications/{app_id}.app",
        "version_source": {
            "type": "vendor_json",
            "url": "https://vendor.example/api/download",
        },
        "download_url": {"universal": "https://vendor.example/build.dmg"},
        "installer_type": "dmg",
        "expected_team_id": "TEAM123456",
        "blocking_processes": [],
    }
    base.update(overrides)
    return base


def fixed_app(version: str) -> dict:
    url = f"https://www.python.org/ftp/python/{version}/python-{version}-macos11.pkg"
    return app(
        "python",
        version_source={"type": "fixed_url", "url": url},
        download_url={"universal": url},
        installer_type="pkg",
    )


class GateTests(unittest.TestCase):
    def assert_ok(self, result: gate.Result) -> None:
        self.assertTrue(result.ok, [v.as_dict() for v in result.violations])

    def assert_refused(self, result: gate.Result, code: str) -> None:
        self.assertFalse(result.ok)
        self.assertIn(code, [v.code for v in result.violations])

    def test_no_change_is_ok(self) -> None:
        document = catalog(app())
        self.assert_ok(gate.verify(document, document, url_checker=lambda _url: None))

    def test_url_only_change_is_allowed(self) -> None:
        before = catalog(app())
        after = catalog(
            app(download_url={"universal": "https://vendor.example/build-2.dmg"})
        )
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_ok(result)
        self.assertEqual(result.changes["cursor"], ["download_url.universal"])

    def test_team_id_change_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(app(expected_team_id="EVIL000000"))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "team_id_changed")

    def test_app_added_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(app(), app("node-lts"))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "app_added")

    def test_app_removed_is_refused(self) -> None:
        before = catalog(app(), app("node-lts"))
        after = catalog(app())
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "app_removed")

    def test_install_mode_change_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(app(install_mode="update_only"))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "field_changed")

    def test_blocking_processes_change_is_refused(self) -> None:
        before = catalog(app(blocking_processes=["Cursor"]))
        after = catalog(app(blocking_processes=["Cursor", "Grok"]))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "field_changed")

    def test_version_source_type_change_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(
            app(version_source={"type": "sparkle_feed", "url": "https://vendor.example/feed"})
        )
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "version_source_type_changed")

    def test_version_regression_is_refused(self) -> None:
        before = catalog(fixed_app("3.14.2"))
        after = catalog(fixed_app("3.14.1"))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "version_regression")

    def test_version_bump_is_allowed(self) -> None:
        before = catalog(fixed_app("3.14.1"))
        after = catalog(fixed_app("3.14.2"))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_ok(result)
        self.assertIn("python", result.changes)

    def test_host_change_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(
            app(download_url={"universal": "https://mirror.example/build.dmg"})
        )
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "host_changed")

    def test_insecure_url_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(
            app(download_url={"universal": "http://vendor.example/build.dmg"})
        )
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "insecure_url")

    def test_live_check_failure_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(
            app(download_url={"universal": "https://vendor.example/build-2.dmg"})
        )
        result = gate.verify(
            before, after, url_checker=lambda _url: "served an HTML page"
        )
        self.assert_refused(result, "live_check_failed")

    def test_missing_signature_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(app(), signature=None)
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "missing_signature")

    def test_schema_version_change_is_refused(self) -> None:
        before = catalog(app())
        after = catalog(app())
        after["manifest"]["schema_version"] = 2
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_refused(result, "schema_version_changed")

    def test_sha256_change_is_allowed(self) -> None:
        before = catalog(app(sha256="a" * 64))
        after = catalog(app(sha256="b" * 64))
        result = gate.verify(before, after, url_checker=lambda _url: None)
        self.assert_ok(result)
        self.assertEqual(result.changes["cursor"], ["sha256"])

    def test_json_output_shape(self) -> None:
        before = catalog(app())
        after = catalog(app(expected_team_id="EVIL000000"))
        payload = gate.verify(
            before, after, url_checker=lambda _url: None
        ).as_dict()
        self.assertFalse(payload["ok"])
        self.assertEqual(payload["violations"][0]["code"], "team_id_changed")


if __name__ == "__main__":
    unittest.main()
