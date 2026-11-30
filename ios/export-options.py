"""Generate explicit, manual-signing export options; never upload implicitly."""
import os
import plistlib
import sys

with open(sys.argv[1], "wb") as stream:
    plistlib.dump({
        "method": os.environ["RPD_IOS_EXPORT_METHOD"],
        "destination": "export",
        "signingStyle": "manual",
        "signingCertificate": "Apple Distribution",
        "teamID": os.environ["RPD_IOS_TEAM_ID"],
        "provisioningProfiles": {
            os.environ["RPD_IOS_BUNDLE_ID"]: os.environ["RPD_IOS_PROFILE_NAME"]
        },
        "manageAppVersionAndBuildNumber": False,
    }, stream)
