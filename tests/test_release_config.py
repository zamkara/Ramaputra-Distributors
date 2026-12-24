"""Tests for production signing decisions; no real credentials or network access."""
import copy
import datetime
import hashlib
import importlib.util
import json
import runpy
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("profile_validation", ROOT / "ios/validate-profile.py")
validation = importlib.util.module_from_spec(spec)
spec.loader.exec_module(validation)


class DistributionProfileTests(unittest.TestCase):
    def setUp(self):
        self.now = datetime.datetime(2026, 11, 30, tzinfo=datetime.timezone.utc)
        self.certificate = b"fixture-distribution-certificate"
        self.identities = hashlib.sha1(self.certificate).hexdigest().upper()
        self.profile = {
            "UUID": "12345678-1234-1234-1234-123456789ABC",
            "Name": "Production distribution",
            "TeamIdentifier": ["ABCDE12345"],
            "ApplicationIdentifierPrefix": ["ABCDE12345"],
            "Platform": ["iOS"],
            "ExpirationDate": datetime.datetime(2027, 11, 30),
            "DeveloperCertificates": [self.certificate],
            "Entitlements": {
                "application-identifier": "ABCDE12345.id.co.ramaputra.dms",
                "com.apple.developer.team-identifier": "ABCDE12345",
                "get-task-allow": False,
            },
        }

    def validate(self, profile=None, method="app-store-connect", identities=None):
        return validation.validate(
            self.profile if profile is None else profile, "ABCDE12345", "id.co.ramaputra.dms",
            method, self.identities if identities is None else identities, self.now
        )

    def test_accepts_matching_distribution_identity(self):
        self.assertEqual(self.validate()[1], "Production distribution")

    def test_rejects_expired_wrong_team_wrong_platform_and_development_profiles(self):
        changes = [
            ("ExpirationDate", datetime.datetime(2025, 1, 1)),
            ("TeamIdentifier", ["OTHER12345"]),
            ("Platform", ["OSX"]),
        ]
        for key, value in changes:
            with self.subTest(key=key):
                profile = copy.deepcopy(self.profile)
                profile[key] = value
                with self.assertRaises(ValueError):
                    self.validate(profile)
        self.profile["Entitlements"]["get-task-allow"] = True
        with self.assertRaises(ValueError):
            self.validate()

    def test_rejects_wrong_app_wildcard_or_entitlement_team(self):
        for key, value in [
            ("application-identifier", "ABCDE12345.other.app"),
            ("application-identifier", "ABCDE12345.*"),
            ("com.apple.developer.team-identifier", "OTHER12345"),
        ]:
            with self.subTest(value=value):
                profile = copy.deepcopy(self.profile)
                profile["Entitlements"][key] = value
                with self.assertRaises(ValueError):
                    self.validate(profile)

    def test_allows_transferred_app_prefix(self):
        self.profile["ApplicationIdentifierPrefix"] = ["OLDAPP1234"]
        self.profile["Entitlements"]["application-identifier"] = "OLDAPP1234.id.co.ramaputra.dms"
        self.validate()

    def test_rejects_missing_or_unrelated_identity(self):
        for identities in ["", "F" * 40]:
            with self.subTest(identities=identities):
                with self.assertRaises(ValueError):
                    self.validate(identities=identities)

    def test_distribution_methods_cannot_be_mixed(self):
        self.profile["ProvisionedDevices"] = ["registered-device"]
        self.validate(method="release-testing")
        with self.assertRaises(ValueError):
            self.validate()
        self.profile.pop("ProvisionedDevices")
        with self.assertRaises(ValueError):
            self.validate(method="release-testing")
        self.profile["ProvisionsAllDevices"] = True
        self.validate(method="enterprise")
        with self.assertRaises(ValueError):
            self.validate()
        with self.assertRaises(ValueError):
            self.validate(method="development")

    def test_profile_name_cannot_inject_lines(self):
        self.profile["Name"] = "Distribution\nOTHER=value"
        with self.assertRaises(ValueError):
            self.validate()


class ExportOptionsTests(unittest.TestCase):
    def test_manual_export_preserves_version_and_never_uploads(self):
        for method in ["app-store-connect", "release-testing", "enterprise"]:
            with self.subTest(method=method), tempfile.TemporaryDirectory() as folder:
                target = Path(folder) / "ExportOptions.plist"
                env = dict(os.environ, RPD_IOS_EXPORT_METHOD=method, RPD_IOS_TEAM_ID="ABCDE12345",
                           RPD_IOS_BUNDLE_ID="id.co.ramaputra.dms", RPD_IOS_PROFILE_NAME="Distribution")
                subprocess.run([sys.executable, str(ROOT / "ios/export-options.py"), str(target)],
                               env=env, check=True)
                options = plistlib.loads(target.read_bytes())
                self.assertEqual(options["method"], method)
                self.assertEqual(options["destination"], "export")
                self.assertEqual(options["signingStyle"], "manual")
                self.assertFalse(options["manageAppVersionAndBuildNumber"])
                self.assertEqual(options["provisioningProfiles"], {"id.co.ramaputra.dms": "Distribution"})


class LaunchResourceTests(unittest.TestCase):
    def test_launch_background_and_mark_are_connected_to_repository_assets(self):
        env = dict(RPD_UPSTREAM_URL="https://example.com", RPD_IOS_BUNDLE_ID="id.co.ramaputra.dms",
                   RPD_VERSION_NAME="1.2.3", RPD_VERSION_CODE="12")
        with tempfile.TemporaryDirectory() as folder:
            with mock.patch.dict(os.environ, env), mock.patch.object(
                sys, "argv", ["prepare.py", str(ROOT), folder]
            ), mock.patch("subprocess.run"):
                runpy.run_path(str(ROOT / "ios/prepare.py"))
            output = Path(folder)
            info = plistlib.loads((output / "Info.plist").read_bytes())
            launch = info["UILaunchScreen"]
            self.assertEqual(launch["UIColorName"], "LaunchBackground")
            self.assertEqual(launch["UIImageName"], "LaunchMark")
            self.assertTrue(launch["UIImageRespectsSafeAreaInsets"])
            color = json.loads((output / "Assets.xcassets/LaunchBackground.colorset/Contents.json").read_text())
            expected = ET.parse(ROOT / "res/values/values.xml").find("./color[@name='launch_background']").text
            foreground = ET.parse(ROOT / "res/drawable/ic_launcher_foreground.xml").find(".//path").attrib[
                "{http://schemas.android.com/apk/res/android}fillColor"
            ]
            self.assertEqual(len(color["colors"]), 2)
            light, dark = color["colors"]
            self.assertNotIn("appearances", light)
            self.assertEqual(dark["appearances"], [{"appearance": "luminosity", "value": "dark"}])
            for entry, expected_color in [(light, foreground), (dark, expected)]:
                components = entry["color"]["components"]
                for channel, offset in zip(("red", "green", "blue"), (1, 3, 5)):
                    self.assertAlmostEqual(float(components[channel]), int(expected_color[offset:offset + 2], 16) / 255)
            mark = json.loads((output / "Assets.xcassets/LaunchMark.imageset/Contents.json").read_text())
            self.assertEqual(mark["images"][0]["filename"], "LaunchMarkLight.png")
            self.assertEqual(mark["images"][1]["filename"], "LaunchMarkDark.png")
            self.assertEqual(mark["images"][1]["appearances"], [{"appearance": "luminosity", "value": "dark"}])
            self.assertEqual(mark["images"][0]["scale"], "3x")
            self.assertIn("CommandLine.arguments[2]", (output / "icon.swift").read_text())


class WindowsDesktopIconTests(unittest.TestCase):
    def test_application_and_installer_icons_are_kept_separate(self):
        config = json.loads((ROOT / "desktop/tauri.conf.json").read_text())
        self.assertIn("icons/icon.ico", config["bundle"]["icon"])
        self.assertEqual(config["bundle"]["windows"]["nsis"]["installerIcon"], "icons/package.ico")

        installer = (ROOT / "rust/installer.nsi").read_text()
        build = (ROOT / "rust/build.sh").read_text()
        source = (ROOT / "rust/src/main.rs").read_text()
        self.assertIn('File "/oname=icon.ico" "${APPICON}"', installer)
        self.assertIn('-DICON=$(win "$PWD/../desktop/icons/package.ico")', build)
        self.assertIn('-DAPPICON=$(win "$PWD/../desktop/icons/icon.ico")', build)
        self.assertIn(".with_window_icon(", source)


class PushBuildTests(unittest.TestCase):
    def prepare(self, folder, **extra):
        env = dict(RPD_UPSTREAM_URL="https://example.com", RPD_IOS_BUNDLE_ID="id.co.ramaputra.dms",
                   RPD_VERSION_NAME="1.2.3", RPD_VERSION_CODE="12", **extra)
        with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(
            sys, "argv", ["prepare.py", str(ROOT), folder]
        ), mock.patch("subprocess.run"):
            runpy.run_path(str(ROOT / "ios/prepare.py"))
        output = Path(folder)
        info = plistlib.loads((output / "Info.plist").read_bytes())
        project = (output / "RPD.xcodeproj/project.pbxproj").read_bytes()
        return output, info, project

    def test_push_is_off_unless_asked_for(self):
        with tempfile.TemporaryDirectory() as folder:
            output, info, project = self.prepare(folder)
            self.assertNotIn("RPDPushEnvironment", info)
            self.assertFalse((output / "RPD.entitlements").exists())
            self.assertNotIn(b"CODE_SIGN_ENTITLEMENTS", project)

    def test_push_build_carries_the_matching_environment(self):
        for development, environment, entitlement in [("0", "production", "production"), ("1", "sandbox", "development")]:
            with self.subTest(development=development), tempfile.TemporaryDirectory() as folder:
                output, info, project = self.prepare(folder, RPD_IOS_PUSH="1", RPD_IOS_DEVELOPMENT_PROJECT=development)
                self.assertEqual(info["RPDPushEnvironment"], environment)
                self.assertEqual(plistlib.loads((output / "RPD.entitlements").read_bytes()), {"aps-environment": entitlement})
                self.assertIn(b"CODE_SIGN_ENTITLEMENTS", project)

    def test_android_notification_permissions_are_declared(self):
        manifest = ET.parse(ROOT / "AndroidManifest.xml").getroot()
        name = "{http://schemas.android.com/apk/res/android}name"
        declared = {entry.get(name) for entry in manifest.findall("uses-permission")}
        for permission in ["POST_NOTIFICATIONS", "ACCESS_NETWORK_STATE", "RECEIVE_BOOT_COMPLETED"]:
            self.assertIn("android.permission." + permission, declared)

    def test_apps_beside_the_website_stay_in_the_app_and_only_the_website_is_trusted(self):
        # The rule that decides what stays in the app (src/MainActivity.java), checked as a table.
        android = (ROOT / "src/MainActivity.java").read_text()
        rule = android.split("// family:begin", 1)[1].split("// family:end", 1)[0]
        rule = rule.split("\n", 1)[1]  # the marker's own line
        with tempfile.TemporaryDirectory() as out:
            (Path(out) / "FamilyCheck.java").write_text((ROOT / "tests/FamilyCheck.java").read_text().replace("//METHODS//", rule))
            subprocess.run(["javac", "-d", out, str(Path(out) / "FamilyCheck.java")], check=True)
            result = subprocess.run(["java", "-cp", out, "FamilyCheck"], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("family checks passed", result.stdout)
        # Every native bridge still answers only the website's exact host, and a sibling is let through navigation only.
        self.assertEqual(android.count("if (!onWebsite()) return;"), 4)
        self.assertIn("if (!isFirstParty(Uri.parse(origin)))", android)
        ios = (ROOT / "ios/App.swift").read_text()
        self.assertIn("isFirstParty(url) || isSibling(url) || trustedBlob", ios)
        self.assertEqual(ios.count("isFirstParty(message.frameInfo.securityOrigin)"), 2)


if __name__ == "__main__":
    unittest.main()
