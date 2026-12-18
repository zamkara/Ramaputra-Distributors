// The bridge the page sees: `window.NativePush.postMessage(json)`, answered with an `rpd-push` event, as in the other shells.
// The page's world gets nothing else of Electron.
const { contextBridge, ipcRenderer, webFrame } = require('electron')

contextBridge.exposeInMainWorld('NativePush', {
  postMessage: (raw) => ipcRenderer.send('native', String(raw)),
})

// The event is made in the page's own world, so that its `detail` arrives intact.
ipcRenderer.on('native-answer', (_event, answer) => {
  const event = answer.refresh
    ? "new Event('focus')" // the permission may have changed: the page re-reads on focus
    : `new CustomEvent('rpd-push', { detail: ${JSON.stringify(answer)} })`
  webFrame.executeJavaScript(`window.dispatchEvent(${event})`)
})
