// What `core/src/shell.js` needs of its shell, with wry: a message out is one `ipc.postMessage`, and the answer comes back as
// a call to `__rpd_answer`.
{
  const pending = new Map()
  let next = 0
  const send = (message) => window.ipc.postMessage(JSON.stringify(message))
  window.__rpd_answer = (id, answer) => {
    pending.get(id)?.(answer)
    pending.delete(id)
  }
  window.__RPD_SHELL__ = {
    native: (message) =>
      new Promise((resolve) => {
        pending.set(++next, resolve)
        send({ id: next, message })
      }),
    // Only the macOS window with no title bar of the Tauri build drags and maximises from the page; this one keeps its own.
    drag: () => {},
    maximize: () => {},
  }
}
