"""Tests for RPD_IN_APP_URLS (in-app-urls.py): parsing, refusals and the Android app-link filters."""
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]


def run(value, *args):
    env = {**os.environ, "RPD_IN_APP_URLS": value}
    return subprocess.run([sys.executable, str(ROOT / "in-app-urls.py"), *args], env=env, capture_output=True, text=True)


class InAppUrlTests(unittest.TestCase):
    def test_comma_and_newline_separated(self):
        result = run(" https://hrm-dev.ramaputra.co.id/idp/ ,\nhttps://hrm.ramaputra.co.id/idp,https://hrm.ramaputra.co.id/idp", "json")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), ["https://hrm-dev.ramaputra.co.id/idp", "https://hrm.ramaputra.co.id/idp"])

    def test_empty_is_none(self):
        self.assertEqual(json.loads(run("", "json").stdout), [])

    def test_refuses_unsafe_entries(self):
        for value in ("http://hrm.ramaputra.co.id", "https://user@hrm.ramaputra.co.id", "https://hrm.ramaputra.co.id:8443",
                      "https://hrm.ramaputra.co.id/idp?x=1", "https://hrm.ramaputra.co.id/a b", "https://localhost", 'https://a.b/"x'):
            self.assertNotEqual(run(value, "check").returncode, 0, value)

    def test_manifest_one_filter_per_prefix(self):
        result = run("https://a.ramaputra.co.id/idp,https://b.ramaputra.co.id", "manifest", str(ROOT / "AndroidManifest.xml"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.count('<intent-filter android:autoVerify="true">'), 2)
        self.assertIn('android:host="a.ramaputra.co.id" android:pathPrefix="/idp" />', result.stdout)
        self.assertIn('android:host="b.ramaputra.co.id" />', result.stdout)
        self.assertNotIn("RPD_IN_APP_URLS", result.stdout)

    def test_manifest_without_prefixes(self):
        result = run("", "manifest", str(ROOT / "AndroidManifest.xml"))
        self.assertNotIn("android.intent.action.VIEW", result.stdout)
        self.assertNotIn("RPD_IN_APP_URLS", result.stdout)


if __name__ == "__main__":
    unittest.main()
