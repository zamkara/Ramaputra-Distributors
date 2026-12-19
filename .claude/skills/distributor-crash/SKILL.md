---
name: distributor-crash
description: Diagnose a crash or unexpected exit of the Distributor desktop app (Tauri or Rust build) from the report it leaves on the user's machine. Use when someone says Distributor crashed, closed by itself, froze, or shows a "closed unexpectedly" notification.
---

# Diagnosing a Distributor crash

The app writes its own reports; nothing is sent anywhere. Read them, never ask for them to be uploaded.

1. Run `distributor --diagnose` (or open the files named below). It prints the newest report, then where the rest are.
   - Reports: `~/.local/share/id.co.ramaputra.dms/crashes/crash-<seconds>.txt` (Windows: `%LOCALAPPDATA%\id.co.ramaputra.dms\crashes`, macOS: `~/Library/Application Support`... the data-local folder).
   - Log: `.../logs/distributor.log` (`distributor.log.1` is the older half).
2. Read the `kind:` line.
   - `panic`: the Rust backtrace is in the report; find the first frame in `distributor`/`distributor_core` code and read that file in `core/src` or `rust/src`/`desktop/src`.
   - `the last run did not end normally`: the process was killed or crashed without a panic. Look at the last lines of the log, then on Linux `coredumpctl list distributor` and `coredumpctl info distributor` for a native crash (WebKitGTK, the GPU driver); on Wayland with NVIDIA see the README's "If the window lags or shows artefacts on Linux".
3. Report the cause, the file and line if there is one, and a fix or a workaround. Do not paste the person's data: reports hold the version, the system, and the app's own log lines only.
