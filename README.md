# Distributor Ramaputra

Small Android and iOS shells, and a desktop app, for the DMS website. Android uses the platform WebView; iOS uses UIKit and WKWebView (iOS 16+, iPhone and iPad). There are no third-party app dependencies. iOS displays **Distributors** on the Home Screen. Both platforms reuse the repository's icon mark, background color, and page color algorithm.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/preview_dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/preview_light.png">
  <img src="assets/preview_light.png" alt="Distributor Ramaputra app preview" width="320">
</picture>

## Install and uninstall the desktop app

One script, `install`, does both, on any system. It is a shell script and a PowerShell script at once, so the same file serves all three:

```sh
# macOS and Linux: install (or update)
curl -fsSL https://raw.githubusercontent.com/zamkara/Ramaputra-Distributors/main/install | sh
# macOS and Linux: remove completely
curl -fsSL https://raw.githubusercontent.com/zamkara/Ramaputra-Distributors/main/install | sh -s -- uninstall
```

```powershell
# Windows (PowerShell): install (or update)
irm https://raw.githubusercontent.com/zamkara/Ramaputra-Distributors/main/install | iex
# Windows: remove completely
$env:DISTRIBUTOR_ACTION='uninstall'; irm https://raw.githubusercontent.com/zamkara/Ramaputra-Distributors/main/install | iex
```

**Engines (experimental).** The same app is built on two shells so they can be compared: `webkit` (Tauri, on the system web view, about 9 MB; the default on macOS) and `rust` (a thin Rust shell on `wry` and `tao`, on the same system web view, about 4 MB; the default elsewhere). Run `install` in a terminal and press 1 (Rust) or 2 (WebKit), no Enter, to choose where a menu is shown; macOS installs WebKit by default. Set `DISTRIBUTOR_ENGINE=rust` to choose Rust on macOS, or `DISTRIBUTOR_ENGINE=webkit` to choose WebKit elsewhere, e.g. `curl -fsSL <link> | DISTRIBUTOR_ENGINE=webkit sh` or `$env:DISTRIBUTOR_ENGINE='webkit'` before `irm`. All builds have one name and one identity, so there is only ever one app: installing another engine replaces the first, and its login entry and data folders are the same ones. Installing again, of any build, first removes the old one with all that only served it (menu entry, command, caches, unfinished updates); the app's data stays. To start from nothing, uninstall first.

**Install.** It takes the package for the system and CPU (arm64 or x64) from the latest GitHub Release, and puts it in place: the `.app` in `/Applications` (or `~/Applications`) on macOS, the `.tar.gz` unpacked into `~/.local/distributor.app` on Linux, with a menu entry and a `distributor` command (no root, the same layout [Zed](https://zed.dev) uses; the WebKit build runs on the system's own WebKitGTK and GTK, and the installer says which libraries are missing), the installer run silently for the current user on Windows. A file fetched this way carries no "downloaded from the internet" mark, so macOS and SmartScreen have nothing to warn about, and it needs no signing certificate; the app is still ad-hoc signed, which Apple Silicon requires. Run it again to update.

**Uninstall.** It stops the app and its notification worker, then takes away the app, its menu and login entries, and its data (session, notification state, caches, logs), wherever `install` put it. A `.deb` or `.rpm` package needs root, so the script only says how to remove it.

Settings, as environment variables: `DISTRIBUTOR_ENGINE`, `DISTRIBUTOR_REPO` (`owner/name`), `DISTRIBUTOR_APP_DIR` (macOS, Linux), `DISTRIBUTOR_PACKAGE` (a package already on disk, in place of the download), `DISTRIBUTOR_KEEP_DATA=1` (uninstall: keep the data), `DISTRIBUTOR_DRY_RUN=1` (print the link, or list what would be removed, and stop).

## Notifications

One native way on both systems: the app asks the system for permission itself when it opens; turning notifications off is the phone's own setting. Once someone is signed in, the website (`app/composables/usePush.ts` in the web repo) connects through `window.NativePush` and registers the phone with the backend (`docs/notifications/FE_GUIDE_PUSH.md` there). No Firebase and no third-party dependency.

Through the same bridge the website's settings read whether notifications are allowed (`status`), open the system's notification settings where the tone is chosen (`settings`) and show a test notification (`test`). Android also reports its battery limit and unused-app pausing, and opens its settings page (`app`). Android also gives the website its share sheet (`window.NativeShare`), which the WebView lacks.

| | Android | iOS |
|---|---|---|
| Delivery | a `JobScheduler` job fetches `/api/backend/device/notifications` with a read-only device token | Apple Push Notification service, sent by the backend |
| Speed | every 15 minutes at the soonest; the system may delay it further | near immediate |
| Needs | nothing extra | `RPD_IOS_PUSH=1`, a paid Apple team, an App ID and profile with Push Notifications, and the backend's `APNS_*` |

The Android shell never uses the WebView's session for fetching. Signing out clears its token and notifications. The published unsigned IPA has no push: without `RPD_IOS_PUSH=1` the iOS app asks nothing and behaves as before.

## Links to other hosts

Only the website's own host gets the native bridges (push, share, system bars, saving files) and the location. The apps beside it, which the backend lists on the website's Home, live under the website's domain, one label up from its host (a host `a.b.c.d` has `b.c.d`), and **open inside the app** with none of those bridges. Every other link opens in the system browser, as before. The desktop apps (all engines) follow the same rule: a link or a `window.open` to the family or to a listed address loads in the app's window (the Tauri build `links.rs`, `electron/src/links.js`), and the others go to the system browser; `RPD_IN_APP_URLS` is given to their builds too. A host with fewer than four labels has no such domain, as dropping its first label could leave a public suffix. The domain is worked out from `RPD_UPSTREAM_URL` at run time, never written in the code: `familyOf` and `inFamily` in `src/MainActivity.java` on Android, `family` in `ios/App.swift` on iOS, checked as a table by `tests/FamilyCheck.java`.

## Updates

The Android and desktop apps update themselves, so nobody goes back to this repository. Each release carries `latest.json` (the version, the version code and each package's SHA-256, written by the release workflow). An app reads it from the latest release shortly after it opens and every six hours, and the website's dialog (its `useAppUpdate`) offers a newer version in the page's language; the person says Update (or Later), and the app does the rest:

| | How it installs |
|---|---|
| Android | downloads `distributor-ramaputra.apk`, checks the hash and gives it to the system's installer (`PackageInstaller`), which checks that it carries this app's signing key and asks once. The first time, the settings that let this app install packages open (`REQUEST_INSTALL_PACKAGES`) |
| macOS | mounts the `.dmg`, copies its app beside the old one and swaps them, then restarts |
| Linux | unpacks the `.tar.gz` over `~/.local/distributor.app` and restarts. A copy installed by `.deb` or `.rpm` says so and is left to the package manager |
| Windows | runs the installer silently once the app has quit, then opens the app again (untried) |
| iOS | cannot: Apple allows no app to install itself outside its stores, and the IPA is unsigned. It waits for a signed build, or AltStore |

The hash proves the file arrived whole, not who made it: it is read from the same release, over HTTPS. A signed update (a key kept in the repository's secrets) would prove that too; not yet. The first release with this is the first that can update itself: older apps are installed again once (the `install` script), and update from then on. `RELEASE_REPO` in `version.env` names the repository the apps look in.

## Production release

A push to `main`, or **Actions → Build & release → Run workflow** on `main`, runs the complete release:

1. Validate Android signing configuration, shared version, scripts, and signing tests. Reject an existing release tag before building.
2. Build and verify the signed Android APK and unsigned device iOS IPA in parallel, and (the **Desktop builds** workflow, called from here) the unsigned desktop app for macOS, Windows and Linux, each arm64 and x64.
3. Verify the downloaded artifacts and name the packages `distributor-ramaputra.apk`, `distributor-ramaputra.ipa` and `distributor-ramaputra-<system>-<cpu>.<dmg|exe|msi|tar.gz|deb|rpm>` (for example `distributor-ramaputra-macos-arm64.dmg`).
4. Publish these packages in **one GitHub Release**, tagged `v<VERSION_NAME>`, targeting the exact triggering commit. GitHub CLI uploads the assets to a draft before publishing. Debug symbols and checksums remain internal CI artifacts.

If Android or iOS fails, the publish job does not run. A desktop package that fails is left out of the release and never blocks it; look at the **Desktop packages** job. Existing published releases are never overwritten. Workflows are serialized; increase both version values for each new release. Release notes list commits since the previous published release, including changes from earlier unsuccessful pushes.

This publishes a GitHub Release. It does not upload to App Store Connect or Google Play.

### Shared version

Edit only `version.env`:

```sh
VERSION_NAME=1.0.7
VERSION_CODE=11
```

Both builds and the release tag use these values. The marketing version has three numeric components; the build number is 1–9999. Local builds may override them with `RPD_VERSION_NAME` and `RPD_VERSION_CODE`. CI passes the same validated version to both build jobs.

### Required GitHub repository secrets

Keep the five existing secrets for Android and the shared upstream:

| Secret | Value |
| --- | --- |
| `RPD_UPSTREAM_URL` | HTTPS origin of the website, the site's own address |
| `RPD_RELEASE_KEYSTORE_BASE64` | Existing production Android keystore, Base64 |
| `RPD_RELEASE_KEY_ALIAS` | Alias in that production keystore |
| `RPD_RELEASE_STORE_PASSWORD` | Production keystore password |
| `RPD_RELEASE_KEY_PASSWORD` | Production key password |
| `RPD_IN_APP_URLS` | Optional. HTTPS addresses the app opens itself instead of the browser, comma- or newline-separated, such as `https://hrm-dev.ramaputra.co.id/idp` (the HRMS sign-in). A path covers itself and what is below it. Android also registers them as app links; iOS keeps them in the app only (Universal Links need a signed build with Associated Domains). |

The workflow needs no iOS signing secrets. It publishes `distributor-ramaputra.ipa`, which requires signing before installation on an iPhone. Existing iOS secrets are ignored by this workflow.

### Optional signed iOS builds

The separate `ios/ci-release.sh` script supports signed builds with these **four iOS secrets**:

| Secret | Value |
| --- | --- |
| `RPD_IOS_CERTIFICATE_BASE64` | Exported Apple Distribution certificate **including its private key**, as a password-protected .p12 encoded in Base64 |
| `RPD_IOS_CERTIFICATE_PASSWORD` | Password used to export that .p12 |
| `RPD_IOS_PROFILE_BASE64` | Distribution .mobileprovision, Base64, matching the bundle ID and export method |
| `RPD_IOS_TEAM_ID` | The 10-character Apple Developer Team ID |

No separate keychain-password secret is needed: CI generates a temporary one. The profile name is read from the signed provisioning profile, so no `RPD_IOS_PROFILE_NAME` GitHub secret is needed. `GITHUB_TOKEN` is supplied by Actions. Apple API keys are not needed for this GitHub-only release.

On macOS, copy the Base64 value without printing it to Terminal:

```sh
base64 -i /path/to/distribution.p12 | tr -d '\n' | pbcopy
base64 -i /path/to/distribution.mobileprovision | tr -d '\n' | pbcopy
```

Run each command separately and paste into its matching repository secret. Preserve the existing Android production keystore: the generated local testing keystore in your local `.env` is not the production signing identity and must not replace the GitHub secret.

### GitHub repository variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `RPD_IOS_BUNDLE_ID` | `id.co.ramaputra.dms` | Explicit App ID matching the profile |
| `RPD_IOS_EXPORT_METHOD` | `app-store-connect` | Distribution method matching the profile |

Choose the iOS distribution method deliberately:

- `app-store-connect`: IPA for App Store Connect/TestFlight upload; the GitHub download is not directly installable.
- `release-testing`: Ad Hoc IPA for devices whose UDIDs are included in the profile.
- `enterprise`: In-house IPA requiring an eligible Apple enterprise account and profile.

The optional signed-build script rejects expired, development, wrong-team, wrong-platform, or wrong-App-ID profiles and requires a valid imported signing identity whose certificate is included in the profile. It verifies the exported IPA signature. Temporary certificates, keychains, provisioning profiles, and Android keystore files are cleaned up. Intermediate Actions artifacts expire after seven days; published release assets remain.

## Local builds

Copy `.env.example` to `.env`. This file is ignored by Git and sourced as shell code; use only a trusted file. CI ignores local `.env` and uses repository secrets.

### Android

Requires JDK 17+, Android SDK Platform 37, and Android Build-Tools. Set `ANDROID_HOME` and, if needed, `ANDROID_PLATFORM`.

```sh
bash build-android.sh
```

Set `RPD_UPSTREAM_URL`, `RPD_RELEASE_KEYSTORE`, `RPD_RELEASE_KEY_ALIAS`, `RPD_RELEASE_STORE_PASSWORD`, and `RPD_RELEASE_KEY_PASSWORD`. The signed APK is written to `/tmp/rpd-dms/app-release.apk`. Local builds retain the existing file.kiwi upload behavior; CI skips it.

### Unsigned iOS package

```sh
bash build-ios.sh unsigned
```

Builds an optimized Release archive for physical iOS devices without signing credentials, then packages it as `/tmp/rpd-dms/ios/app-unsigned.ipa`. Debug symbols and SHA256 checksums are separate. The IPA needs signing before installation; it is not a simulator app.

### iOS simulator

Requires macOS, full Xcode with the iOS platform installed, and Python 3. Select full Xcode in **Xcode Settings → Locations → Command Line Tools**, or set `DEVELOPER_DIR` for the command.

```sh
bash build-ios.sh simulator
```

No Apple signing credentials are required. `RPD_IOS_BUILD_MODE=simulator` in `.env` also makes the simulator the default for `bash build-ios.sh`. An explicit argument overrides this setting. Output: `/tmp/rpd-dms/ios/Distributor Ramaputra.app`.

### Physical iPhone development

```sh
bash build-ios.sh device
```

This opens a persistent development Xcode project under `RPD_IOS_OUTPUT_DIR` with automatic signing. If it cannot open automatically, open the printed project path using **File → Open** in Xcode.

Connect your iPhone and trust the Mac. Add your Apple Account in **Xcode Settings → Apple Accounts**. Select the RPD target, choose your team under **Signing & Capabilities**, select the iPhone as the run destination, enable Developer Mode when prompted, and Run. Use a unique bundle ID if Xcode requires one. Regenerate the development project after source changes and select your team again.

### Signed iOS release

Install your Apple Distribution certificate/private key and distribution profile locally. Set `RPD_UPSTREAM_URL`, `RPD_IOS_BUNDLE_ID`, `RPD_IOS_TEAM_ID`, `RPD_IOS_PROFILE_NAME` (the profile's Name), and `RPD_IOS_EXPORT_METHOD`, then run:

```sh
bash build-ios.sh release
```

Outputs: `app-release.ipa`, `dSYMs.zip`, and `SHA256SUMS` under `/tmp/rpd-dms/ios/`. Override that directory with `RPD_IOS_OUTPUT_DIR`. Signing credentials and generated projects are excluded from Git. Always check the build exit status before using existing output files.

## Desktop app

`desktop/` is the Distributor app for macOS, Windows and Linux (arm64 and x64): [Tauri](https://tauri.app), a native window on the website (`RPD_UPSTREAM_URL`, given at build time like the other shells; no secret and no server inside, about 5 MB). A website deploy updates it; a new package is only needed when `desktop/` changes. Its Rust crates are the one place this repository has third-party dependencies (`Cargo.lock` pins them).

It is not a browser, so the system answers what a browser would ask the user for, through the same `window.NativePush` bridge as Android and iOS (`desktop/src/shell.js`, `desktop/src/native.rs`):

| | macOS | Windows, Linux |
|---|---|---|
| `status`, `connect` | notification and location permission (`UNUserNotificationCenter`, `CLLocationManager`); the system dialog shows the first time | notifications are allowed (neither system gates them for a desktop app); the device's `installationId` for the notifications below |
| `settings`, `app`, `location` | the system dialog the first time, System Settings after | the system's page: `ms-settings:notifications` and `ms-settings:privacy-location` on Windows ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-settings)); GNOME's `gnome-control-center` or Plasma's `systemsettings` on Linux (Plasma has no location page) |
| `test` | a native notification | a native notification (Linux `libnotify` over D-Bus, a Windows toast) |
| `save`, `disconnect` | the account's token for the notifications below, or its removal | the same |

**Camera, microphone and location** are allowed for the website this app is made for, and only while the page is that site (`on_permission_request`): without it WebKitGTK refuses all three on Linux. The system still gates them where it has a gate: macOS asks the user (`Info.plist` has the reasons), and Windows has its own privacy settings.

**Notifications** use the `android_pull` channel the backend already has (`docs/notifications/FE_GUIDE_PUSH.md` there), as the Android app does: the signed-in page registers the device and hands over a read-only device token, and a worker (`desktop/src/push.rs`) asks the website for that account's unread notifications every 5 minutes and shows them with the system's own. It runs in the app while it is open. On Windows and Linux it also starts at login with no window (`distributor --worker`; the current user's `Run` key on Windows, a freedesktop autostart entry on Linux), so notifications arrive with the app closed. Workers share one state file in the app's data folder and take turns on a lock file, so a notification shows once. The token is kept there, readable by the user alone, and goes to the website only; signing out or switching notifications off removes it and the autostart entry. macOS has no login worker yet.

**Look.** Only on macOS is the window see-through, with the sidebar material, the page's base colours left to the system (the user agent says `DistributorMaterial`) and the content as an inset panel; the windows of Windows and Linux suit the page's own colours, so they keep them. The theme is the system's everywhere, and the page has no animations of its own.

Also native: a download comes down to a temporary place and then the system's save panel asks where to keep the copy, titled "Save a copy" in the page's language (the page hands over the words: the website's `desktop.saveCopy`); once saved, the file manager opens on it (`open -R` on macOS, `explorer /select,` on Windows, the freedesktop `FileManager1.ShowItems` call on Linux, else the folder). Printing opens the system's print panel (on macOS the app does it, the other web views have `window.print()`). `window.open` and `target="_blank"` open the default browser. On macOS the page runs under the title bar with the traffic lights over it, and the top edge drags the window. Only the `native` command and window dragging are open to the website, and only to its own origin (`desktop/build.rs` writes that from `RPD_UPSTREAM_URL`). The user agent ends with `DistributorDesktop/<version>`, which the website uses for its shell defaults.

**If the window lags or shows artefacts on Linux.** The page is drawn by WebKitGTK, and on some graphics drivers (most often NVIDIA, on Wayland) it and the driver disagree. [Tauri's own advice](https://v2.tauri.app/develop/debug/linux-graphics/), from the least to the most drastic: `__NV_DISABLE_EXPLICIT_SYNC=1` (fixes the Wayland "Error 71" crash at no cost), then `WEBKIT_DISABLE_DMABUF_RENDERER=1` (fixes the blank window and the DMABUF errors, but gives up the faster rendering path, so it can make lag worse), then `WEBKIT_DISABLE_COMPOSITING_MODE=1` (a last resort). Try one at a time, in front of the command (`WEBKIT_DISABLE_DMABUF_RENDERER=1 distributor`), and tell which one helps, with the graphics card and `echo $XDG_SESSION_TYPE`. The `.deb` and `.rpm` packages use the system's WebKitGTK too; and the `.tar.gz` needs no root.

### Build

Needs Rust, `cargo install tauri-cli --version '^2' --locked`, and on macOS Xcode and Python 3 (the disk image is made with [dmgbuild](https://github.com/dmgbuild/dmgbuild), which needs no Finder, so its layout, background and icon are the same in CI; `desktop/dmg-settings.py`).

```sh
RPD_UPSTREAM_URL=https://example.com bash build-desktop.sh   # or put it in .env
```

The version is `version.env`'s, shared with Android and iOS. Packages are written to `desktop/target/release/bundle/` (`dmg` on macOS, `nsis` and `msi` on Windows, `tarball`, `deb` and `rpm` on Linux); one system builds only its own. The **Desktop builds** workflow builds all six (macOS, Windows and Linux, each arm64 and x64). The release workflow calls it and attaches what succeeds to the release; run alone (**Actions → Desktop builds → Run workflow**, or a pull request touching `desktop/`) it keeps the packages as artifacts for seven days.

### Before publishing

- **macOS:** the build is signed ad hoc (enough on the Mac that built it). For other Macs it needs an Apple Developer ID Application certificate and notarization; the iOS Distribution certificate in the secrets above does not do. Without them Gatekeeper warns on opening. Add the certificate, its password and notarization credentials as secrets; the workflow does not sign or notarize yet.
- **Windows:** unsigned packages show SmartScreen's warning until a code-signing certificate is added.
- **Notifications** reach the desktop through the backend's `android_pull` channel, which registers the device as an Android one (`subscriptions/android`): the backend team should know, and may want a channel of its own.
- **Windows** builds in CI, but nobody has run it: the install script's download step, the notifications toast, the login worker and the save panel are untried there.

## Validation and size

Pull requests run signing-configuration tests, an unsigned device IPA build, and an iOS simulator build without secrets.

```sh
bash -n build-android.sh build-ios.sh ios/ci-release.sh version.env
python3 -m unittest discover -s tests -v
```

Release builds use Swift `-Osize`, whole-module optimization, dead-code stripping, and symbol stripping. dSYMs stay outside the app. The isolated, origin-checked WebKit bridge updates system bar colors when they change; it does not poll JavaScript periodically and holds its controller weakly.

The system launch screen and native loading view adapt to iOS Light/Dark Mode using the repository's neutral palette: a light background with a dark mark in Light Mode, and `launch_background` with a light mark in Dark Mode (including a night color override when present). The app icon keeps its existing brand colors. The native logo remains visible until the page finishes loading. The transparent WebView and overscroll background then follow the page colors.

Measure package size from the device IPA; signed export may change its size. Simulator bundles can include multiple architectures and are not a device download-size estimate. Website data, caches, and separate dSYMs are not part of the native app payload.

Before an App Store submission, confirm the website's privacy disclosures and permissions match its actual behavior. The included privacy manifest describes the native shell; GitHub publication does not imply App Store approval.

## Rust build

`rust/` is the thinnest shell: `tao` (window) and `wry` (system web view) directly, with no Tauri runtime, around the shared `core/` crate that also serves `desktop/` (bridge, notifications worker, updates, downloads, links). The packages end in `-rust` (`DISTRIBUTOR_ENGINE=rust` in `install`), update from the same `latest.json`, and are laid out as the WebKit build's. Build: `rust/build.sh` (Rust; Windows also NSIS; `RPD_UPSTREAM_URL`). `RPD_TRACE=1` prints the start-up steps in milliseconds. It uses the same system web view as the Tauri build, so the page loads no faster than the web view itself allows; its gain is size. Experimental: the macOS and Windows packages are built by CI only.

## When the app crashes

The app keeps a small log and, when it dies, a report (`crashes/` in its data folder: `~/.local/share/id.co.ramaputra.dms` on Linux). It is a text file with the version, the system and the last lines of the log; it never leaves the machine. `distributor --diagnose` prints the newest report to read or to hand to an agent; `.claude/skills/distributor-crash` tells an agent how to read it. The next start also shows a notification that a report was saved. Closing the window leaves the app in the tray (Windows, and Linux where the desktop shows tray icons) so it opens at once and notifications go on; *Quit* in the tray menu ends it, and a left click on the icon opens the window. The window brought back takes the keyboard a moment after it shows (tao on Linux asks focus only of a window already on screen). A web process that crashes, or that the system ends for its memory, is followed by a reload of the page instead of a white or frozen window (`web-process-terminated` on Linux, `webViewWebContentProcessDidTerminate` on macOS; WebView2 has no such hook in wry), noted in the log. The window's size, place and page are kept on every way out (close, Quit, Restart). On Linux the app turns off WebKitGTK's DMABUF renderer before it starts (`core/src/graphics.rs`): with it, on Wayland with a hybrid Intel/NVIDIA GPU, the picture froze while clicks were still heard. Drawing is a little less smooth; `WEBKIT_DISABLE_DMABUF_RENDERER=0` tries the renderer again. A second launch, or a click on a notification, brings the open window forward (to the page the notification is about).
