"""Validate a distribution profile and its imported signing identity before archiving."""
import datetime
import hashlib
import os
from pathlib import Path
import plistlib
import re
import sys
import uuid


def validate(profile, team, bundle, method, identities, now=None):
    def require(condition, message):
        if not condition:
            raise ValueError(message)

    now = now or datetime.datetime.now(datetime.timezone.utc)
    require(re.fullmatch(r"[A-Z0-9]{10}", team), "Invalid Apple Team ID")
    require(team in profile.get("TeamIdentifier", []), "Profile team mismatch")
    require("iOS" in profile.get("Platform", []), "Expected an iOS profile")
    expiration = profile.get("ExpirationDate")
    require(isinstance(expiration, datetime.datetime), "Profile expiration is missing")
    if expiration.tzinfo is None:
        expiration = expiration.replace(tzinfo=datetime.timezone.utc)
    require(expiration > now, "Provisioning profile has expired")
    entitlements = profile.get("Entitlements", {})
    # Transferred apps can retain an App ID prefix different from their current Team ID.
    identifier = entitlements.get("application-identifier", "")
    prefix, separator, app_id = identifier.partition(".")
    require(separator and prefix in profile.get("ApplicationIdentifierPrefix", []) and app_id == bundle,
            "Profile must match the explicit bundle ID")
    require(entitlements.get("com.apple.developer.team-identifier") == team, "Entitlement team mismatch")
    require(not entitlements.get("get-task-allow", False), "Development profiles are forbidden")
    if method == "app-store-connect":
        require(not profile.get("ProvisionedDevices") and not profile.get("ProvisionsAllDevices"),
                "Expected an App Store distribution profile")
    elif method == "release-testing":
        require(bool(profile.get("ProvisionedDevices")) and not profile.get("ProvisionsAllDevices"),
                "Expected an Ad Hoc distribution profile")
    elif method == "enterprise":
        require(profile.get("ProvisionsAllDevices") is True, "Expected an Enterprise distribution profile")
    else:
        raise ValueError("Unsupported export method")
    certificates = {hashlib.sha1(cert).hexdigest().upper() for cert in profile.get("DeveloperCertificates", [])}
    valid_identities = set(re.findall(r"\b[0-9A-Fa-f]{40}\b", identities.upper()))
    require(bool(certificates & valid_identities), "No valid imported signing identity matches the profile")
    name = profile.get("Name", "")
    require(isinstance(name, str) and bool(name.strip()) and "\n" not in name and "\r" not in name,
            "Invalid profile name")
    return str(uuid.UUID(profile["UUID"])), name


if __name__ == "__main__":
    try:
        with open(sys.argv[1], "rb") as stream:
            profile = plistlib.load(stream)
        identifier, name = validate(
            profile, os.environ["RPD_IOS_TEAM_ID"], os.environ["RPD_IOS_BUNDLE_ID"],
            os.environ["RPD_IOS_EXPORT_METHOD"], Path(sys.argv[3]).read_text()
        )
        Path(sys.argv[2], "uuid").write_text(identifier)
        Path(sys.argv[2], "name").write_text(name)
    except (ValueError, KeyError, TypeError) as error:
        raise SystemExit(str(error))
