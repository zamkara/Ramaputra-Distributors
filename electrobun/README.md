# Distributor on Electrobun (experimental)

The desktop app again, on [Electrobun](https://docs.electrobun.dev) 2.0.8 (Bun main process, the system web view or bundled Chromium), to compare with the Tauri app in `desktop/`. Same website (`RPD_UPSTREAM_URL`, given at build time, never in the source), same name and identity (`Distributor`, `id.co.ramaputra.dms`), same `window.NativePush` bridge, same notifications worker, same update flow. Packages carry the engine's name: `distributor-ramaputra-<macos|windows|linux>-<arm64|x64>-electrobun.<dmg|-setup.zip|tar.gz>`, so `DISTRIBUTOR_ENGINE=electrobun` in `install` picks them (Windows: see below).

```sh
RPD_UPSTREAM_URL=https://example.com bash electrobun/build.sh   # output: electrobun/dist/
```

Needs [Hutch](https://docs.electrobun.dev/electrobun/guides/quick-start/) (`curl -fsSL https://hutch.blackboard.sh/hutch/install.sh | sh`, which also edits the shell profile), network on the first build (it downloads Electrobun's core and Bun), and on macOS Xcode's command line tools and Python 3 (dmgbuild). The version is `version.env`'s; `RPD_RELEASE_REPO` (default `version.env`'s) is where the app looks for `latest.json`. One system builds only its own; on Linux the build bundles CEF, so the tarball is large. `RPD_ELECTROBUN_CEF=1` bundles CEF on macOS and Windows too (the only way to put the user agent in the request header, see below). `cd electrobun && bun test` runs the tests of the worker and the updater.

## What works

Checked on macOS arm64 with the system web view: the build and the disk image; the window on the website; the bridge, driven by a test page (`status`, `connect`, `save`, `update-check` and `update-install` answered through `rpd-push`; `test` is accepted but see below); the user agent the page sees ends in ` DistributorDesktop/<version>` (no `DistributorMaterial`); `window.open` and links to other sites open the default browser; the notifications worker polls `android_pull` (state in the Tauri app's data folder, `push.json` mode 0600, a lock, a poll at start and every 5 minutes); `--worker` runs the worker alone with no window; the whole update cycle against a local fake release (manifest, SHA-256 check, the `.app` swapped, the app restarted). The updater's and the worker's logic also has tests (`src/bun/*.test.ts`).

## What is written but not tried

Windows and Linux builds and packages, the Linux tarball (`distributor.app/{bin/distributor,share/...}`, with CEF), the login worker on both (`Run` key, freedesktop autostart), the Windows updater, `disconnect` and the `settings`, `app` and `location` pages on every system, CEF with the user agent switch, WebView2's auto-granted permissions, the folder chooser for downloads, and whether a notification really shows (the macOS authorization call failed in the test run: `UNErrorDomain` 1, from a command line launch of an ad-hoc signed copy).

## Electrobun gaps

- **User agent.** `BrowserWindow` has no user agent option, and the system web views take none. The page is given the string by a preload script (`navigator.userAgent`), so client code sees `DistributorDesktop/`, but the server-rendered HTML does not (the website reads the request header there: `useDesktopApp`), which can mismatch on hydration. Only CEF (`chromiumFlags`) sets the real header: on by default on Linux, `RPD_ELECTROBUN_CEF=1` elsewhere.
- **Windows installer.** Electrobun's installer is a zip of `Setup.exe` and a hidden payload, with no silent switch (`/S`): there is no lone `-setup.exe`. `build.sh` writes `...-electrobun-setup.zip`; the updater unpacks it and runs `Setup.exe` (no window with `showProgress: false`; it installs per user and opens the app). `install` (PowerShell) still looks for a `-setup.exe` and runs it with `/S`, so it does not install this build yet.
- **Updater.** Electrobun's `Updater` reads its own `update.json` and `.tar.zst` from a static host, so it cannot honour `latest.json`; `src/bun/update.ts` is a port of `update.rs` instead. The release workflow must list the Electrobun packages in `latest.json` under the names above.
- **Notifications.** `Utils.showNotification` only; no way to read or ask the system's permission, so `status` and `connect` always answer `granted` and there is no `location` state (the Tauri app's macOS answers have both). A denied permission shows nothing, silently.
- **Permissions.** Camera, microphone and location cannot be allowed for the site only, in code, except WebView2's `autoGrantPermissions` (Windows, every origin the view loads, which the navigation rules confine to the site). On macOS and Linux Electrobun's own permission dialog asks once per site.
- **Downloads.** The web view saves into Downloads by itself and `Utils` has no save panel. After the download a folder chooser (no title: the page's "Save a copy" words are not used) moves the file; cancelling keeps it in Downloads. The file manager then shows it.
- **Window.** No minimum size, no print (macOS's web view has no `window.print()` and there is no print API; `print` is ignored), no overlay title bar (the default one is used, so none of `desktop/src/shell.js`'s macOS layout), no see-through window, and no touchpad pinch lock on Linux. A link to another site opens the browser instead of navigating in the window (the Tauri app navigates).
- **Worker.** Electrobun runs the app in a worker thread, so the launcher's `--worker` is not in `process.argv`; the process's command line is read (`ps`, PowerShell). The worker is a whole idle app process, not a small binary, and there is no `flock`: the lock file holds a process id, so a Tauri worker (a real `flock`) and this one do not see each other's lock.
- **Hutch.** Installing it adds `~/.hutch` and a line in the shell profile. `bundleMode: "expanded"` (an `.app` that `update.ts` can swap, as Tauri's) needs Hutch 0.31 or later.
- **Size.** The macOS app is about 92 MB (46 MB as a disk image), against about 5 MB for the Tauri app.
