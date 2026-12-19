//! How WebKitGTK draws, chosen once before it starts.

/// WebKitGTK's DMABUF renderer froze the picture on this app's Wayland and hybrid Intel/NVIDIA setup (clicks still heard, the
/// page never redrawn, resizing did not help). Turned off, the page is drawn on the same GPU by the older path. A value the
/// person has already set (`WEBKIT_DISABLE_DMABUF_RENDERER=0` to try the renderer again) is kept. Call it first in `main`,
/// before any thread starts and before GTK or WebKit are touched.
pub fn prepare() {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
}
