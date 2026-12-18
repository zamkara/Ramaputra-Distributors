//! What the shell tells the website about itself, and who may use what.

use url::Url;

/// Names the shell to the website (`desktopAgent`, `materialAgent` in the web repo's `app/utils/push.ts`), which renders per
/// shell: `DistributorMaterial` says the window is see-through, so the page leaves its base colours to the system.
pub fn user_agent(version: &str, material: bool) -> String {
    // The system's own, as its web view says it: claiming another system's would make the page assume its keys and ways.
    #[cfg(target_os = "macos")]
    let system = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15".to_owned();
    #[cfg(target_os = "windows")]
    let system = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0".to_owned();
    #[cfg(target_os = "linux")]
    let system = format!(
        "Mozilla/5.0 (X11; Linux {}) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        std::env::consts::ARCH
    );
    let material = if material { " DistributorMaterial" } else { "" };
    format!("{system} DistributorDesktop/{version}{material}")
}

/// Whether the system paints behind the page: only on macOS, where the window is see-through with the sidebar material.
/// Windows and Linux keep the page's own colours, which suit their windows.
pub fn material() -> bool {
    cfg!(target_os = "macos")
}

/// The page may use the camera, the microphone and the location, as the app's own, only while it is the website this app is
/// made for (`here` is the address it shows).
pub fn trusted(here: Option<&Url>) -> bool {
    let site = crate::UPSTREAM.parse::<Url>().ok();
    matches!((site, here), (Some(site), Some(here)) if site.origin() == here.origin())
}
