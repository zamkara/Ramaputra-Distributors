//! Linux only: the window follows the system's light or dark setting. GTK 3 draws the title bar and the window's frame, and it
//! does not read the setting the desktop keeps for it (the freedesktop `color-scheme`, which GNOME, KDE and others change when
//! "dark mode" is turned on): only a dark title bar when the app asks for one. So the app reads it from the desktop portal at start
//! and again whenever it changes, and sets GTK's dark preference to match. The page follows too, as WebKitGTK takes it from GTK.
//! Where the desktop has no portal, nothing is touched and GTK's own theme stays.

use gtk::gio::{self, prelude::*};
use gtk::glib;
use gtk::prelude::GtkSettingsExt;

/// `color-scheme`: 0 no preference, 1 dark, 2 light.
fn dark(value: &glib::Variant) -> Option<bool> {
    let mut value = value.clone();
    // The portal wraps the number in variants, one or two deep.
    while value.type_().is_variant() {
        value = value.as_variant()?;
    }
    match value.get::<u32>()? {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

fn apply(dark: Option<bool>) {
    if let (Some(settings), Some(dark)) = (gtk::Settings::default(), dark) {
        crate::journal::note(&format!("theme: the system is {}", if dark { "dark" } else { "light" }));
        settings.set_gtk_application_prefer_dark_theme(dark);
    }
}

/// Call once, on the thread that runs GTK, after GTK has started (the window exists).
pub fn follow_system() {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let asked = bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
        "Read",
        Some(&("org.freedesktop.appearance", "color-scheme").to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    );
    if let Ok(reply) = asked {
        apply(reply.try_child_value(0).and_then(|value| dark(&value)));
    }
    #[allow(deprecated)] // `subscribe_to_signal` is newer than the gtk-rs this builds with
    let id = bus.signal_subscribe(
        Some("org.freedesktop.portal.Desktop"),
        Some("org.freedesktop.portal.Settings"),
        Some("SettingChanged"),
        Some("/org/freedesktop/portal/desktop"),
        None,
        gio::DBusSignalFlags::NONE,
        |_, _, _, _, _, parameters| {
            let namespace = parameters.try_child_value(0).and_then(|value| value.get::<String>());
            let key = parameters.try_child_value(1).and_then(|value| value.get::<String>());
            if namespace.as_deref() == Some("org.freedesktop.appearance") && key.as_deref() == Some("color-scheme") {
                apply(parameters.try_child_value(2).and_then(|value| dark(&value)));
            }
        },
    );
    // The subscription lasts as long as the connection, which is kept for as long as the app runs (the id has no `Drop`).
    let _ = id;
    std::mem::forget(bus);
}
