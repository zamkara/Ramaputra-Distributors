//! What the shells share of the tray icon (the notification area): whether the system has one, the icon, and the words.
//! With a tray the app stays in the background when its window is closed (so it opens again at once, and notifications go on);
//! without one, closing the window quits, as an app with no way to get back to it should.

/// Whether closing the window may leave the app in a tray: Windows always; Linux when something shows tray icons (a
/// StatusNotifier host: KDE, most panels, GNOME with its extension); not macOS, whose Dock keeps an app that way already.
pub fn available() -> bool {
    #[cfg(target_os = "windows")]
    return true;
    #[cfg(target_os = "linux")]
    return std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--dest=org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.NameHasOwner",
            "string:org.kde.StatusNotifierWatcher",
        ])
        .output()
        .is_ok_and(|answer| String::from_utf8_lossy(&answer.stdout).contains("true"));
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    return false;
}

/// The icon as RGBA pixels, with its width and height.
pub fn icon() -> Option<(Vec<u8>, u32, u32)> {
    let decoder = png::Decoder::new(std::io::Cursor::new(include_bytes!("tray.png").as_slice()));
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    Some((pixels, info.width, info.height))
}

/// The tray menu's words, English until the page hands over its own (`Host::labels`).
pub const OPEN: &str = "Open Distributor";
pub const QUIT: &str = "Quit";
