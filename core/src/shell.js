// The same bridge the Android and iOS apps give the web app (app/utils/push.ts): messages out, `rpd-push` events back.
window.NativePush = {
  postMessage(raw) {
    const message = JSON.parse(raw)
    window.__RPD_SHELL__
      .native(message)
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
      const shell = window.__RPD_SHELL__
      if (event.detail === 2) shell.maximize()
      else shell.drag()
    },
    true,
  )
}

// Two fingers swiping sideways on the touchpad go back and forward, as in a browser. A swipe that starts on something that
// scrolls sideways (a wide table) scrolls it instead; pinching (Ctrl) and the mouse wheel do nothing here.
{
  const REACH = 120 // pixels of swipe, in one go, that count
  const PAUSE = 250 // ms without a wheel event ends a swipe (and its momentum)
  let sum = 0
  let last = 0
  let done = false
  let blocked = false
  const scrolls = (element, toRight) => {
    for (let node = element; node && node !== document.documentElement; node = node.parentElement) {
      if (!/auto|scroll/.test(getComputedStyle(node).overflowX) || node.scrollWidth <= node.clientWidth) continue
      if (toRight ? node.scrollLeft < node.scrollWidth - node.clientWidth - 1 : node.scrollLeft > 1) return true
    }
    return false
  }
  window.addEventListener(
    'wheel',
    (event) => {
      if (event.ctrlKey || event.shiftKey || event.deltaMode !== 0) return
      if (Math.abs(event.deltaX) < Math.abs(event.deltaY) * 2) return
      if (event.timeStamp - last > PAUSE) {
        sum = 0
        done = false
        blocked = scrolls(event.target, event.deltaX > 0)
      }
      last = event.timeStamp
      if (done || blocked) return
      sum += event.deltaX
      if (Math.abs(sum) < REACH) return
      done = true
      if (sum < 0) history.back()
      else history.forward()
    },
    { passive: true },
  )
}
