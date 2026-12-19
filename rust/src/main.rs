//! Distributor desktop app, Rust build: a window (`tao`) around the website (`RPD_UPSTREAM_URL`) drawn by the system's web
//! view (`wry`), with nothing between them: no application framework, no permission system, no second process. What the shells
//! share (the bridge, notifications, updates, links, downloads) is in `distributor-core`; this makes the window and answers its
//! `Host`. Beside the Tauri build in `desktop/`, to compare; the same website, the same bridge, the same user agent tokens
//! (`DistributorDesktop/`; the macOS see-through window is the Tauri build's alone).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use distributor_core::{agent, download, instance, links, native, push, trace, window_state, Host, SHELL_JS, UPSTREAM};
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
    trace::begin();
    if std::env::args().any(|argument| argument == "--worker") {
        push::run()
    }
    // One copy at a time: a second one only brings the open window forward.
    if !instance::acquire() {
        return Ok(());
    }
    distributor_core::warm();
    trace::step("main");

    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let host = Arc::new(WryHost(Mutex::new(event_loop.create_proxy())));
    instance::serve({
        let host = host.clone();
        move || host.send(Message::Show)
    });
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
        .with_inner_size(LogicalSize::new(1440.0, 900.0))
        .with_min_inner_size(LogicalSize::new(800.0, 600.0));
    if let Some(state) = saved {
        builder = builder.with_inner_size(LogicalSize::new(state.width, state.height)).with_maximized(state.maximized);
        if window_state::on_a_screen(&state, &screens) {
            builder = builder.with_position(LogicalPosition::new(state.x, state.y));
        }
    }
        let window = builder.build(&event_loop).expect("window");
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
        .with_url(window_state::page().map_or_else(|| UPSTREAM.to_owned(), |url| url.to_string()))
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

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = builder.build(&window)?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let webview = builder.build_gtk(window.default_vbox().expect("window box"))?;
        lock_zoom(&webview);
        webview
    };
    trace::step("web view");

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
            Event::UserEvent(Message::Show) => {
                window.set_minimized(false);
                window.set_visible(true);
                window.set_focus();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                remember(&window);
                if let Ok(url) = webview.url() {
                    window_state::save_page(&url);
                }
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Message::Restart) => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = std::process::Command::new(exe).spawn();
                }
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(Message::Exit) => *flow = ControlFlow::Exit,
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
