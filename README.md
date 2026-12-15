# Distributor Ramaputra

Small Android and iOS shells for the DMS website. Android uses the platform WebView; iOS uses UIKit and WKWebView (iOS 16+, iPhone and iPad). There are no third-party app dependencies. iOS displays **Distributors** on the Home Screen. Both platforms reuse the repository's icon mark, background color, and page color algorithm.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/preview_dark.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/preview_light.png">
  <img src="assets/preview_light.png" alt="Distributor Ramaputra app preview" width="320">
</picture>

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

Only the website's own host gets the native bridges (push, share, system bars, saving files) and the location. The apps beside it, which the backend lists on the website's Home, live under the website's domain, one label up from its host (a host `a.b.c.d` has `b.c.d`), and **open inside the app** with none of those bridges. Every other link opens in the system browser, as before. A host with fewer than four labels has no such domain, as dropping its first label could leave a public suffix. The domain is worked out from `RPD_UPSTREAM_URL` at run time, never written in the code: `familyOf` and `inFamily` in `src/MainActivity.java` on Android, `family` in `ios/App.swift` on iOS, checked as a table by `tests/FamilyCheck.java`.

## Production release

A push to `main`, or **Actions → Build & release → Run workflow** on `main`, runs the complete release:

1. Validate Android signing configuration, shared version, scripts, and signing tests. Reject an existing release tag before building.
2. Build and verify the signed Android APK and unsigned device iOS IPA in parallel.
3. Verify the downloaded artifacts and name the packages `distributor-ramaputra.apk` and `distributor-ramaputra.ipa`.
4. Publish only these two packages in **one GitHub Release**, tagged `v<VERSION_NAME>`, targeting the exact triggering commit. GitHub CLI uploads the assets to a draft before publishing. Debug symbols and checksums remain internal CI artifacts.

If either platform fails, the publish job does not run. Existing published releases are never overwritten. Workflows are serialized; increase both version values for each new release. Release notes list commits since the previous published release, including changes from earlier unsuccessful pushes.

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
