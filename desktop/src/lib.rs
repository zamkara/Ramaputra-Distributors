//! Distributor desktop app, Tauri build: a native window around the website (`RPD_UPSTREAM_URL`, set at build time, as for
//! Android and iOS). What the shells share is in `distributor-core` (`core/`); this makes the window and answers its `Host`.

mod download;

use distributor_core::instance::Command;
use distributor_core::{
    agent, crash, instance, journal, links, native, offline, push, trace, tray, window_state, Host, SHELL_JS, UPSTREAM,
};
use serde_json::Value;
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// The tray menu's two items, kept to change their words; present only when the app has a tray (closing the window then hides it).
struct Tray(MenuItem<tauri::Wry>, MenuItem<tauri::Wry>);

/// Without this WebKitGTK refuses the camera, the microphone and the location on Linux; the system still asks the user where
/// it has such a gate (macOS), or has its privacy settings (Windows).
fn permission(webview: tauri::Webview, kind: PermissionKind) -> PermissionResponse {
    match kind {
        PermissionKind::Camera | PermissionKind::Microphone | PermissionKind::Geolocation
            if agent::trusted(webview.url().ok().as_ref()) =>
        {
            PermissionResponse::Allow
        }
        _ => PermissionResponse::Default,
    }
}

/// The page does not zoom with a pinch on the touchpad: WebKitGTK takes it before the page sees it, so it is stopped here.
/// The size of things is the person's choice in Appearance (the web repo's `useZoomLock` does the same for the other systems).
#[cfg(target_os = "linux")]
fn lock_zoom(window: &tauri::WebviewWindow) {
    use gtk::prelude::WidgetExt;
    let _ = window.with_webview(|webview| {
        webview.inner().connect_event(|_, event| {
            let pinch = event.event_type() == gtk::gdk::EventType::TouchpadPinch;
            if pinch {
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        });
    });
}

/// A web process that ended (crashed, or taken for its memory) leaves a white or frozen page: it is loaded again.
#[cfg(target_os = "linux")]
fn reload_when_web_process_ends(window: &tauri::WebviewWindow) {
    use webkit2gtk::WebViewExt;
    let _ = window.with_webview(|webview| {
        webview.inner().connect_web_process_terminated(|view, reason| {
            journal::note(&format!("web process ended: {reason:?}"));
            view.reload();
        });
    });
}

/// What the shared bridge asks of this window.
struct TauriHost(tauri::AppHandle);

impl Host for TauriHost {
    fn version(&self) -> String {
        self.0.package_info().version.to_string()
    }
    fn print(&self) {
        if let Some(window) = self.0.get_webview_window("main") {
            let _ = window.print();
        }
    }
    fn on_main_thread(&self, job: fn()) {
        let _ = self.0.run_on_main_thread(job);
    }
    fn exit(&self) {
        self.0.exit(0);
    }
    fn restart(&self) {
        self.0.restart();
    }
    fn labels(&self, open: &str, quit: &str) {
        if let Some(tray) = self.0.try_state::<Tray>() {
            if !open.is_empty() {
                let _ = tray.0.set_text(open);
            }
            if !quit.is_empty() {
                let _ = tray.1.set_text(quit);
            }
        }
    }
}

/// Brings the window forward. On Linux tao queues the showing for GTK and asks focus only of a window already on screen,
/// so a window brought back from the tray lost its focus (and the keyboard): the focus is asked a moment later.
fn show(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.set_focus();
                }
            });
        });
    }
}

/// The window's size, place and page, kept for the next start: on close and on Quit from the tray.
fn keep(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Ok(url) = window.url() {
        window_state::save_page(url.as_str());
    }
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false) {
        return;
    }
    if let (Ok(factor), Ok(size), Ok(at), Ok(maximized)) =
        (window.scale_factor(), window.inner_size(), window.outer_position(), window.is_maximized())
    {
        let (size, at) = (size.to_logical::<f64>(factor), at.to_logical::<f64>(factor));
        let now = window_state::Saved { x: at.x, y: at.y, width: size.width, height: size.height, maximized };
        window_state::save(&window_state::next(window_state::load(), now));
    }
}

/// The tray icon with its menu, where the system has a tray; the items are kept in the app's state.
fn make_tray(app: &tauri::App) -> tauri::Result<()> {
    if !tray::available() {
        return Ok(());
    }
    let Some((pixels, width, height)) = tray::icon() else {
        return Ok(());
    };
    let open = MenuItem::with_id(app, "open", tray::OPEN, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tray::QUIT, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    TrayIconBuilder::new()
        .icon(tauri::image::Image::new_owned(pixels, width, height))
        .tooltip("Distributor")
        .menu(&menu)
        // A left click on the icon opens the window, as the menu's Open does.
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        })
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "quit" => {
                keep(app);
                app.exit(0)
            }
            _ => {}
        })
        .build(app)?;
    app.manage(Tray(open, quit));
    Ok(())
}

/// Runs on a worker thread (async), because answering may wait for the user at a system dialog.
#[tauri::command]
async fn native(app: tauri::AppHandle, message: Value) -> Option<Value> {
    tauri::async_runtime::spawn_blocking(move || native::handle(&TauriHost(app), &message))
        .await
        .ok()
        .flatten()
}

/// The bridge this shell gives `shell.js` (`window.__RPD_SHELL__`): Tauri's own commands.
const TAURI_SHELL: &str = r#"window.__RPD_SHELL__ = {
  native: (message) => window.__TAURI_INTERNALS__.invoke('native', { message }),
  drag: () => window.__TAURI_INTERNALS__.invoke('plugin:window|start_dragging').catch(() => {}),
  maximize: () => window.__TAURI_INTERNALS__.invoke('plugin:window|toggle_maximize').catch(() => {}),
}"#;

/// `distributor --worker`: only the notifications worker, with no window, started at login (`push.rs`).
pub fn worker() -> ! {
    push::run()
}

pub fn run() {
    #[cfg(target_os = "linux")]
    distributor_core::graphics::prepare();
    let has = |flag: &str| std::env::args().any(|argument| argument == flag);
    if has("--diagnose") {
        crash::diagnose();
        return;
    }
    // One copy at a time: a second one only brings the open window forward (or to the page asked for).
    let background = has("--background");
    let opened = instance::open_argument();
    let message = match (&opened, background) {
        (Some(url), _) => format!("open {url}"),
        (None, true) => String::new(),
        (None, false) => "show".to_owned(),
    };
    if !instance::acquire(&message) {
        return;
    }
    // At login with no tray to live in, only the notifications run, as `--worker` does.
    if background && !tray::available() {
        push::run()
    }
    journal::note("start");
    let context = tauri::generate_context!();
    let version: &'static str = Box::leak(context.package_info().version.to_string().into_boxed_str());
    let crashed = crash::start(version);
    distributor_core::warm();
    trace::step("run");
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![native])
        .setup(move |app| {
            // The worker that fetches the account's notifications while the app is open (`push.rs`).
            std::thread::spawn(|| push::run_after(std::time::Duration::from_secs(5)));
            #[cfg(target_os = "macos")]
            distributor_core::macos::install_notification_delegate();
            trace::step("setup");
            let url = opened.clone().or_else(window_state::page).unwrap_or_else(|| UPSTREAM.parse().expect("RPD_UPSTREAM_URL"));
            let handle = app.handle().clone();
            instance::serve({
                let handle = handle.clone();
                move |command| match command {
                    Command::Show => show(&handle),
                    Command::Open(url) => {
                        if let Some(window) = handle.get_webview_window("main") {
                            let _ = window.navigate(url);
                        }
                        show(&handle);
                    }
                }
            });
            make_tray(app)?;
            let script = format!(
                "window.__DISTRIBUTOR_OS__ = '{}';\n{TAURI_SHELL}\n{SHELL_JS}",
                std::env::consts::OS
            );
            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Distributor")
                .visible(!background)
                .inner_size(1440.0, 900.0)
                .min_inner_size(800.0, 600.0)
                .user_agent(&agent::user_agent(&app.package_info().version.to_string(), agent::material()))
                .initialization_script(script)
                // window.open and target="_blank" go to the default browser, as in Safari's own links to other sites; the website's
                // other apps and the single sign-on open in this window instead (`links.rs`), without the website's bridges.
                .on_new_window(move |url, _| {
                    let window = links::in_app(&url)
                        .then(|| handle.get_webview_window("main"))
                        .flatten();
                    match window {
                        Some(window) => {
                            let _ = window.navigate(url);
                        }
                        None => native::open(url.as_str()),
                    }
                    NewWindowResponse::Deny
                })
                // A download is saved as a copy where the user says (`download.rs`).
                .on_download(download::handle)
                .on_permission_request(permission);
            // The window as it was left, when a screen still shows it.
            if let Some(state) = window_state::load() {
                let screens: Vec<_> = app
                    .available_monitors()
                    .unwrap_or_default()
                    .iter()
                    .map(|monitor| {
                        let (position, size, factor) = (monitor.position(), monitor.size(), monitor.scale_factor());
                        (position.x as f64 / factor, position.y as f64 / factor, size.width as f64 / factor, size.height as f64 / factor)
                    })
                    .collect();
                builder = builder.inner_size(state.width, state.height).maximized(state.maximized);
                if window_state::on_a_screen(&state, &screens) {
                    builder = builder.position(state.x, state.y);
                }
            }
            // No frame on macOS: the page runs under the title bar and the traffic lights float over it (`shell.js` makes room and drags).
            #[cfg(target_os = "macos")]
            let builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            // See-through, with macOS's sidebar material behind the page; the page leaves its base colours off (the web repo's
            // `desktop-material.css`).
            let builder = builder.transparent(agent::material());
            #[cfg(target_os = "macos")]
            let builder = builder.effects(
                tauri::window::EffectsBuilder::new()
                    .effect(tauri::window::Effect::Sidebar)
                    .state(tauri::window::EffectState::FollowsWindowActiveState)
                    .build(),
            );
            #[cfg(target_os = "linux")]
            {
                let window = builder.build()?;
                lock_zoom(&window);
                reload_when_web_process_ends(&window);
                distributor_core::theme::follow_system();
            }
            #[cfg(not(target_os = "linux"))]
            builder.build()?;
            trace::step("window built");
            // No way to the website: the offline page, which goes there by itself when there is one (`offline.rs`).
            let offline_handle = app.handle().clone();
            std::thread::spawn(move || {
                if !offline::reachable() {
                    journal::note("the website cannot be reached");
                    // After the web view's own load has failed.
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    if let (Some(window), Ok(page)) =
                        (offline_handle.get_webview_window("main"), serde_json::to_string(&offline::html()))
                    {
                        let _ = window.eval(format!("document.open();document.write({page});document.close()"));
                    }
                }
            });
            if let Some(report) = crashed {
                std::thread::spawn(move || {
                    push::show("Distributor closed unexpectedly", &format!("A report was saved: {}", report.display()));
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Kept before the window goes away, while its size and place are still its own.
                keep(window.app_handle());
                // Left in the tray: it opens again at once, and the notifications go on.
                if window.app_handle().try_state::<Tray>().is_some() {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(context)
        .expect("error while building Distributor")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                crash::finish();
            }
        });
}
