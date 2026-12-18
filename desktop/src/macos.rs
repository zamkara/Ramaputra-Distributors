//! macOS answers for the bridge in `native.rs`: notification and location permission, and the pages of System Settings.

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread};
use objc2_core_location::{CLAuthorizationStatus, CLLocationManager};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationSettings,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use serde_json::{json, Value};

use crate::native::open;

const WAIT: Duration = Duration::from_secs(60);
const NOTIFICATIONS_PANE: &str =
    "x-apple.systempreferences:com.apple.Notifications-Settings.extension";
const LOCATION_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices";

/// `UNUserNotificationCenter` only exists for a bundled app (not for the bare binary of `cargo run`).
fn bundled() -> bool {
    std::env::current_exe().is_ok_and(|path| path.to_string_lossy().contains(".app/Contents/MacOS"))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "DmsxNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    // Without this macOS keeps the banner back while the app is in front, and the test notification would never show.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }
    }
);

/// Call once, on the main thread.
pub fn install_notification_delegate() {
    if !bundled() {
        return;
    }
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
    let center = UNUserNotificationCenter::currentNotificationCenter();
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    std::mem::forget(delegate); // the center holds its delegate weakly
}

fn notification_status() -> Option<UNAuthorizationStatus> {
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
        let _ = tx.send(unsafe { settings.as_ref() }.authorizationStatus());
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .getNotificationSettingsWithCompletionHandler(&handler);
    rx.recv_timeout(WAIT).ok()
}

/// Shows the system's own permission dialog the first time; afterwards only reports.
fn ask_notifications() -> Option<bool> {
    let (tx, rx) = mpsc::channel();
    let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        let _ = tx.send(granted.as_bool());
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert
                | UNAuthorizationOptions::Sound
                | UNAuthorizationOptions::Badge,
            &handler,
        );
    rx.recv_timeout(WAIT).ok()
}

fn location_state() -> &'static str {
    let status = unsafe { CLLocationManager::new().authorizationStatus() };
    if status == CLAuthorizationStatus::AuthorizedAlways
        || status == CLAuthorizationStatus::AuthorizedWhenInUse
    {
        "granted"
    } else if status == CLAuthorizationStatus::NotDetermined {
        "prompt"
    } else {
        "denied"
    }
}

/// The dialog belongs to a live `CLLocationManager` on the main thread, so the one made here is kept.
fn ask_location() {
    let manager = unsafe { CLLocationManager::new() };
    unsafe { manager.requestWhenInUseAuthorization() };
    std::mem::forget(manager);
}

fn notify(title: &str, body: &str) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str("distributor-test"),
        &content,
        None,
    );
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, None);
}

fn answer(request: u64, permission: bool) -> Value {
    json!({
        "request": request,
        "permission": if permission { "granted" } else { "denied" },
        "tools": true,
        "location": location_state(),
        "installationId": crate::push::installation_id(),
    })
}

fn allowed(status: UNAuthorizationStatus) -> bool {
    status == UNAuthorizationStatus::Authorized
        || status == UNAuthorizationStatus::Provisional
        || status == UNAuthorizationStatus::Ephemeral
}

pub fn status(request: u64) -> Option<Value> {
    bundled().then(|| answer(request, notification_status().is_some_and(allowed)))
}

pub fn connect(request: u64) -> Option<Value> {
    if !bundled() {
        return None;
    }
    let granted = match notification_status() {
        Some(UNAuthorizationStatus::NotDetermined) => ask_notifications().unwrap_or(false),
        other => other.is_some_and(allowed),
    };
    Some(answer(request, granted))
}

pub fn test(title: &str, body: &str) {
    if bundled() {
        notify(title, body);
    }
}

/// The notification toggle: the system's own dialog the first time (which also lists the app in System Settings),
/// its Settings page once the user has answered.
pub fn notifications_settings() {
    match if bundled() {
        notification_status()
    } else {
        None
    } {
        Some(UNAuthorizationStatus::NotDetermined) => {
            ask_notifications();
        }
        _ => open(NOTIFICATIONS_PANE),
    }
}

/// The location toggle, the same way.
pub fn location_settings(app: &tauri::AppHandle) {
    if location_state() == "prompt" {
        let _ = app.run_on_main_thread(ask_location);
    } else {
        open(LOCATION_PANE);
    }
}
