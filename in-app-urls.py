"""Read RPD_IN_APP_URLS: the HTTPS addresses the app opens itself instead of sending to the browser.

Comma- or newline-separated URL prefixes, such as the HRMS sign-in (https://hrm-dev.ramaputra.co.id/idp). Optional:
empty means none. A prefix matches its own path and what is below it (/idp, /idp/..., not /idpx).

Usage: in-app-urls.py check | java | json | manifest <AndroidManifest.xml>
"""
import json
import os
import re
import sys
from urllib.parse import urlsplit

HOST = re.compile(r"[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)+")
MARK = "            <!-- RPD_IN_APP_URLS: build-android.sh puts the app-link filter here (in-app-urls.py) -->"
PATH = re.compile(r"(?:/[A-Za-z0-9._~-]+)*")


def prefixes():
    raw = os.environ.get("RPD_IN_APP_URLS", "")
    out = []
    for item in filter(None, (part.strip() for part in re.split(r"[,\n]", raw))):
        url = urlsplit(item)
        path = url.path.rstrip("/")
        try:
            port = url.port
        except ValueError:
            port = -1
        if (url.scheme != "https" or not url.hostname or not HOST.fullmatch(url.hostname) or url.hostname != url.netloc
                or url.query or url.fragment or not PATH.fullmatch(path) or port is not None):
            raise SystemExit(f"RPD_IN_APP_URLS: {item!r} must be an https URL without port, credentials, query or fragment.")
        entry = {"host": url.hostname, "path": path}
        if entry not in out:
            out.append(entry)
    return out


def urls():
    """The prefixes as URLs (iOS's RPDInAppURLs)."""
    return [f"https://{e['host']}{e['path']}" for e in prefixes()]


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    entries = prefixes()
    if mode == "check":
        print(f"{len(entries)} in-app URL prefix(es).")
    elif mode == "java":
        # BuildConfig's IN_APP: "host/path" pairs, path empty for a whole host.
        print(", ".join(json.dumps(f"{e['host']}{e['path']}") for e in entries))
    elif mode == "manifest":
        # The manifest given, its mark replaced by the app-link filters (none without prefixes).
        text = open(sys.argv[2]).read()
        if MARK not in text:
            raise SystemExit("AndroidManifest.xml lost its RPD_IN_APP_URLS mark.")
        # One filter per prefix: Android combines the <data> of one filter, so a path would bind every host.
        filters = "\n".join(
            '            <intent-filter android:autoVerify="true">\n'
            '                <action android:name="android.intent.action.VIEW" />\n'
            '                <category android:name="android.intent.category.DEFAULT" />\n'
            '                <category android:name="android.intent.category.BROWSABLE" />\n'
            f'                <data android:scheme="https" android:host="{e["host"]}"'
            + (f' android:pathPrefix="{e["path"]}"' if e["path"] else "") + " />\n"
            "            </intent-filter>"
            for e in entries)
        sys.stdout.write(text.replace(MARK, filters))
    elif mode == "json":
        print(json.dumps(urls()))
    else:
        raise SystemExit(f"Unknown mode {mode!r}.")


if __name__ == "__main__":
    main()
