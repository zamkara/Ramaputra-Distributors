// The same bridge the Android and iOS apps give the web app (app/utils/push.ts): messages out, `rpd-push` events back.
window.NativePush = {
  postMessage(raw) {
    const message = JSON.parse(raw)
    window.__TAURI_INTERNALS__
      .invoke('native', { message })
      .then((answer) => {
        if (answer?.refresh) window.dispatchEvent(new Event('focus')) // the permission may have changed: the page re-reads on focus
        else if (answer) window.dispatchEvent(new CustomEvent('rpd-push', { detail: answer }))
      })
      .catch(() => {})
  },
}

// macOS only. No title bar: the page fills the window, the traffic lights float over its top-left corner and the top edge drags the window.
if (window.__DISTRIBUTOR_OS__ === 'macos') {
  const TITLEBAR = 40 // below the traffic lights
  const DRAG_ZONE = 40
  const INTERACTIVE = 'a,button,input,textarea,select,summary,label,[contenteditable=true],[role=button],[role=menuitem],[role=tab],[role=combobox],[role=link],[role=switch],[role=checkbox]'
  // The web view has no printing of its own on macOS: the system's print panel, through the app.
  window.print = () => window.NativePush.postMessage(JSON.stringify({ action: 'print' }))
  const invoke = (command) => window.__TAURI_INTERNALS__?.invoke(command).catch(() => {})
  document.addEventListener('DOMContentLoaded', () => {
    const style = document.createElement('style')
    // The first column (rail or sidebar) starts below the traffic lights; the content does, when it is the first column.
    // !important: the page's own stylesheets load after this one, when a route is opened after sign-in.
    style.textContent = `
      [data-slot="sidebar"] { padding-top: ${TITLEBAR}px !important; }
      /* The rail's first item (28px) centres on the sidebar header (48px), as without a title bar. */
      [data-slot="sidebar-rail"] { padding-top: ${TITLEBAR + 10}px !important; }
      [data-slot="desktop-shell"] > [data-slot="desktop-shell-content"]:first-child { padding-left: 76px !important; }
    `
    document.head.append(style)
  })
  document.addEventListener(
    'mousedown',
    (event) => {
      if (event.button !== 0 || event.clientY >= DRAG_ZONE || event.target.closest?.(INTERACTIVE)) return
      invoke(event.detail === 2 ? 'plugin:window|toggle_maximize' : 'plugin:window|start_dragging')
    },
    true,
  )
}
