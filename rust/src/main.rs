//! Distributor desktop app, Rust build: a window (`tao`) around the website (`RPD_UPSTREAM_URL`) drawn by the system's web
//! view (`wry`), with nothing between them: no application framework, no permission system, no second process. What the shells
//! share (the bridge, notifications, updates, links, downloads) is in `distributor-core`; this makes the window and answers its
//! `Host`. Beside the Tauri build in `desktop/`, to compare; the same website, the same bridge, the same user agent tokens
//! (`DistributorDesktop/`; the macOS see-through window is the Tauri build's alone).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use distributor_core::instance::Command;
use distributor_core::{
    agent, crash, download, instance, journal, links, native, offline, push, trace, tray, window_state, Host, SHELL_JS, UPSTREAM,
};
use serde_json::Value;
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use url::Url;
use wry::{NewWindowResponse, PermissionKind, PermissionResponse, WebViewBuilder};

const VERSION: &str = env!("RPD_VERSION_NAME");
/// What `shell.js` needs of its shell (`window.__RPD_SHELL__`).
const WRY_SHELL: &str = include_str!("shell.js");

/// What the window's own thread is asked to do.
enum Message {
    /// An answer for the page: the request's id and what the bridge said (`null` for none).
    Answer(u64, Option<Value>),
    Navigate(String),
    Print,
    Run(fn()),
    Exit,
    Restart,
    /// A second copy was opened: this window comes forward.
    Show,
    /// The window is on screen now: it and the page take the keyboard (`show`).
    Focus,
    /// The web process ended (crashed, or the system took its memory back): the page is loaded again.
    /// Only where the engine says so (WebKitGTK, WKWebView): wry gives WebView2 no such hook.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Reload,
    /// A page of the website, asked for by a clicked notification: the window goes there.
    Open(Url),
    /// The tray menu's item (by its id).
    Tray(tray_icon::menu::MenuId),
    /// The website cannot be reached: the offline page stands in (`offline.rs`).
    Offline,
    /// The tray menu's words in the page's language.
    Labels(String, String),
}

/// What the shared bridge asks of this window; the web view lives on the event loop's thread, so it is asked there.
struct WryHost(Mutex<EventLoopProxy<Message>>);

impl WryHost {
    fn send(&self, message: Message) {
        if let Ok(proxy) = self.0.lock() {
            let _ = proxy.send_event(message);
        }
    }
}

impl Host for WryHost {
    fn version(&self) -> String {
        VERSION.to_owned()
    }
    fn engine(&self) -> &'static str {
        "rust"
    }
    fn print(&self) {
        self.send(Message::Print);
    }
    fn on_main_thread(&self, job: fn()) {
        self.send(Message::Run(job));
    }
    fn exit(&self) {
        self.send(Message::Exit);
    }
    fn restart(&self) {
        self.send(Message::Restart);
    }
    fn labels(&self, open: &str, quit: &str) {
        self.send(Message::Labels(open.to_owned(), quit.to_owned()));
    }
}

/// The tray icon and its two items, where the system has a tray.
fn make_tray() -> Option<(tray_icon::TrayIcon, tray_icon::menu::MenuItem, tray_icon::menu::MenuItem)> {
    use tray_icon::menu::{Menu, MenuItem};
    if !tray::available() {
        return None;
    }
    let (pixels, width, height) = tray::icon()?;
    let open = MenuItem::new(tray::OPEN, true, None);
    let quit = MenuItem::new(tray::QUIT, true, None);
    let menu = Menu::new();
    menu.append_items(&[&open, &quit]).ok()?;
    let icon = tray_icon::TrayIconBuilder::new()
        .with_icon(tray_icon::Icon::from_rgba(pixels, width, height).ok()?)
        .with_tooltip("Distributor")
        .with_menu(Box::new(menu))
        .build()
        .ok()?;
    Some((icon, open, quit))
}

/// The save panel, off the window's thread (answering waits for the user), then the copy is made (`download.rs` in the core).
fn save_copy(temp: PathBuf) {
    std::thread::spawn(move || {
        let name = temp
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut dialog = rfd::AsyncFileDialog::new().set_file_name(name);
        if let Some(title) = download::title() {
            dialog = dialog.set_title(title);
        }
        if let Some(folder) = distributor_core::download_dir() {
            dialog = dialog.set_directory(folder);
        }
        let chosen = pollster::block_on(dialog.save_file()).map(|handle| handle.path().to_path_buf());
        download::keep(&temp, chosen);
    });
}

fn main() -> wry::Result<()> {
    #[cfg(target_os = "linux")]
    distributor_core::graphics::prepare();
    trace::begin();
    let has = |flag: &str| std::env::args().any(|argument| argument == flag);
    if has("--diagnose") {
        crash::diagnose();
        return Ok(());
    }
    if has("--worker") {
        push::run()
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
        return Ok(());
    }
    // At login with no tray to live in, only the notifications run, as `--worker` does.
    if background && !tray::available() {
        push::run()
    }
    journal::note("start");
    let crashed = crash::start(VERSION);
    distributor_core::warm();
    trace::step("main");

    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let host = Arc::new(WryHost(Mutex::new(event_loop.create_proxy())));
    instance::serve({
        let host = host.clone();
        move |command| match command {
            Command::Show => host.send(Message::Show),
            Command::Open(url) => host.send(Message::Open(url)),
        }
    });
    let tray = make_tray();
    if tray.is_some() {
        let proxy = Mutex::new(event_loop.create_proxy());
        tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: tray_icon::menu::MenuEvent| {
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(Message::Tray(event.id));
            }
        })));
        // A left click on the icon opens the window, as the menu's Open does.
        let proxy = Mutex::new(event_loop.create_proxy());
        tray_icon::TrayIconEvent::set_event_handler(Some(move |event: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = event
            {
                if let Ok(proxy) = proxy.lock() {
                    let _ = proxy.send_event(Message::Show);
                }
            }
        }));
    }
    // The window as it was left, when a screen still shows it.
    let saved = window_state::load();
    let screens: Vec<_> = event_loop
        .available_monitors()
        .map(|monitor| {
            let (position, size, factor) = (monitor.position(), monitor.size(), monitor.scale_factor());
            (position.x as f64 / factor, position.y as f64 / factor, size.width as f64 / factor, size.height as f64 / factor)
        })
        .collect();
    let mut builder = WindowBuilder::new()
        .with_title("Distributor")
        .with_window_icon(tray::icon().and_then(|(pixels, width, height)| {
            tao::window::Icon::from_rgba(pixels, width, height).ok()
        }))
        .with_visible(!background)
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(800.0, 600.0));
    if let Some(state) = saved {
        builder = builder.with_inner_size(LogicalSize::new(state.width, state.height)).with_maximized(state.maximized);
        if window_state::on_a_screen(&state, &screens) {
            builder = builder.with_position(LogicalPosition::new(state.x, state.y));
        }
    }
        let window = builder.build(&event_loop).expect("window");
    #[cfg(target_os = "linux")]
    distributor_core::theme::follow_system();
    trace::step("window");
    // The notifications worker while the app is open; the window starts first, and the fetch waits its turn.
    std::thread::spawn(|| push::run_after(Duration::from_secs(5)));

    // Where the page is now: the camera, the microphone and the location are the website's alone (`agent::trusted`).
    let here: Arc<Mutex<Option<Url>>> = Arc::new(Mutex::new(UPSTREAM.parse().ok()));
    let permission_here = here.clone();
    let answer_host = host.clone();
    let window_host = host.clone();
    let script = format!(
        "window.__DISTRIBUTOR_OS__ = '{}';\n{WRY_SHELL}\n{SHELL_JS}",
        // The macOS window keeps its title bar here: `shell.js` makes room for the Tauri build's overlay only.
        if cfg!(target_os = "macos") { "macos-framed" } else { std::env::consts::OS }
    );
    // Without a folder of its own, the web view forgets everything when the app closes (the login too).
    let mut context = wry::WebContext::new(distributor_core::web_data_dir());
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(opened.or_else(window_state::page).map_or_else(|| UPSTREAM.to_owned(), |url| url.to_string()))
        .with_user_agent(agent::user_agent(VERSION, false))
        .with_initialization_script(script)
        .with_devtools(true)
        .with_hotkeys_zoom(false)
        .with_ipc_handler(move |request| {
            let Ok(body) = serde_json::from_str::<Value>(request.body()) else {
                return;
            };
            // Only the website's own page may ask.
            let trusted = request.uri().to_string().parse::<Url>().ok();
            if !agent::trusted(trusted.as_ref()) {
                return;
            }
            let id = body["id"].as_u64().unwrap_or(0);
            let host = answer_host.clone();
            // Off the window's thread: answering may wait for the user at a system dialog.
            std::thread::spawn(move || {
                let answer = native::handle(&*host, &body["message"]);
                host.send(Message::Answer(id, answer));
            });
        })
        // Whole pages only: what is not a web page (mailto:, tel:) goes to the system; the window itself may go to other hosts
        // (single sign-on and the apps beside the website), which get none of the bridges or permissions.
        .with_navigation_handler(move |address| {
            let Ok(url) = address.parse::<Url>() else {
                return false;
            };
            if matches!(url.scheme(), "http" | "https") {
                if let Ok(mut current) = here.lock() {
                    *current = Some(url);
                }
                return true;
            }
            // The offline page (`offline.rs`) is loaded as HTML of this window's own.
            if address == "about:blank" {
                return true;
            }
            if matches!(url.scheme(), "mailto" | "tel") {
                native::open(&address);
            }
            false
        })
        // window.open and target="_blank" go to the default browser; the website's other apps and the single sign-on open in
        // this window instead (`links.rs`).
        .with_new_window_req_handler(move |address, _| {
            match address.parse::<Url>() {
                Ok(url) if links::in_app(&url) => window_host.send(Message::Navigate(address)),
                _ => native::open(&address),
            }
            NewWindowResponse::Deny
        })
        .with_download_started_handler(|_, destination| {
            let name = destination.file_name().unwrap_or_default().to_owned();
            match download::temporary(&name) {
                Some(path) => {
                    *destination = path;
                    true
                }
                None => false,
            }
        })
        .with_download_completed_handler(|_, path, success| match path {
            Some(temp) if success => save_copy(temp),
            Some(temp) => download::discard(&temp),
            None => {}
        })
        .with_permission_handler(move |kind| match kind {
            PermissionKind::Camera | PermissionKind::Microphone | PermissionKind::Geolocation
                if agent::trusted(permission_here.lock().ok().and_then(|url| url.clone()).as_ref()) =>
            {
                PermissionResponse::Allow
            }
            _ => PermissionResponse::Default,
        });

    // A web process that crashed, or that the system ended for its memory, leaves a white or frozen page: it is loaded again
    // (Apple: `webViewWebContentProcessDidTerminate`). WebView2 has no such hook in wry.
    #[cfg(target_os = "macos")]
    let builder = {
        use wry::WebViewBuilderExtDarwin;
        let host = host.clone();
        builder.with_on_web_content_process_terminate_handler(move || host.send(Message::Reload))
    };
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = builder.build(&window)?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let webview = builder.build_gtk(window.default_vbox().expect("window box"))?;
        lock_zoom(&webview);
        reload_when_web_process_ends(&webview, host.clone());
        webview
    };
    trace::step("web view");
    // No way to the website: the offline page, which goes there by itself when there is one.
    std::thread::spawn({
        let host = host.clone();
        move || {
            if !offline::reachable() {
                journal::note("the website cannot be reached");
                // After the web view's own load has failed: a page loaded before that is replaced by its error page.
                std::thread::sleep(Duration::from_millis(1500));
                host.send(Message::Offline);
            }
        }
    });
    if let Some(report) = crashed {
        std::thread::spawn(move || {
            push::show("Distributor closed unexpectedly", &format!("A report was saved: {}", report.display()));
        });
    }

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Message::Answer(id, answer)) => {
                let json = answer.map_or("null".to_owned(), |value| value.to_string());
                let _ = webview.evaluate_script(&format!("window.__rpd_answer({id}, {json})"));
            }
            Event::UserEvent(Message::Navigate(address)) => {
                let _ = webview.load_url(&address);
            }
            Event::UserEvent(Message::Print) => {
                let _ = webview.print();
            }
            Event::UserEvent(Message::Run(job)) => job(),
            Event::UserEvent(Message::Show) => show(&window, &host),
            Event::UserEvent(Message::Open(url)) => {
                let _ = webview.load_url(url.as_str());
                show(&window, &host);
            }
            Event::UserEvent(Message::Focus) => {
                window.set_focus();
                let _ = webview.focus();
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Event::UserEvent(Message::Reload) => {
                journal::note("web process ended: reload");
                let _ = webview.reload();
            }
            Event::UserEvent(Message::Offline) => {
                let _ = webview.load_html(&offline::html());
            }
            Event::UserEvent(Message::Labels(open, quit)) => {
                if let Some((_, open_item, quit_item)) = &tray {
                    if !open.is_empty() {
                        open_item.set_text(open);
                    }
                    if !quit.is_empty() {
                        quit_item.set_text(quit);
                    }
                }
            }
            Event::UserEvent(Message::Tray(id)) => {
                if let Some((_, open_item, quit_item)) = &tray {
                    if id == *open_item.id() {
                        show(&window, &host);
                    } else if id == *quit_item.id() {
                        keep(&window, &webview);
                        crash::finish();
                        *flow = ControlFlow::Exit;
                    }
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                keep(&window, &webview);
                if tray.is_some() {
                    // Left in the tray: it opens again at once, and the notifications go on.
                    window.set_visible(false);
                } else {
                    crash::finish();
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(Message::Restart) => {
                journal::note("restart");
                keep(&window, &webview);
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                crash::finish();
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Message::Exit) => {
                keep(&window, &webview);
                crash::finish();
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

/// The page does not zoom with a pinch on the touchpad: WebKitGTK takes it before the page sees it, so it is stopped here.
/// The size of things is the person's choice in Appearance (the web repo's `useZoomLock` does the same for the other systems).
#[cfg(target_os = "linux")]
fn lock_zoom(webview: &wry::WebView) {
    use gtk::prelude::WidgetExt;
    use wry::WebViewExtUnix;
    webview.webview().connect_event(|_, event| {
        if event.event_type() == gtk::gdk::EventType::TouchpadPinch {
            gtk::glib::Propagation::Stop
        } else {
            gtk::glib::Propagation::Proceed
        }
    });
}

/// A web process that ended (crashed, or taken for its memory) leaves a white or frozen page: it is loaded again.
#[cfg(target_os = "linux")]
fn reload_when_web_process_ends(webview: &wry::WebView, host: Arc<WryHost>) {
    use webkit2gtk::WebViewExt;
    use wry::WebViewExtUnix;
    webview.webview().connect_web_process_terminated(move |_, reason| {
        journal::note(&format!("web process ended: {reason:?}"));
        host.send(Message::Reload);
    });
}

/// Keeps the window's size, place and maximized state for the next start (`window_state.rs`).
fn remember(window: &tao::window::Window) {
    let factor = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(factor);
    let position = window.outer_position().map(|at| at.to_logical::<f64>(factor)).unwrap_or_default();
    let now = window_state::Saved {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized(),
    };
    window_state::save(&window_state::next(window_state::load(), now));
}

/// The window's size, place and page, kept for the next start: on every way out, not only on close.
fn keep(window: &tao::window::Window, webview: &wry::WebView) {
    if window.is_visible() && !window.is_minimized() {
        remember(window);
    }
    if let Ok(url) = webview.url() {
        window_state::save_page(&url);
    }
}

/// The window, shown and in front. On Linux tao queues `set_visible` for GTK and `set_focus` asks only of a window
/// already on screen, so asking both at once lost the focus (and the keyboard) of a window brought back from the tray:
/// the focus is asked a moment later, by its own message.
fn show(window: &tao::window::Window, host: &Arc<WryHost>) {
    window.set_minimized(false);
    window.set_visible(true);
    let host = host.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        host.send(Message::Focus);
    });
}
