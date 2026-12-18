// Distributor desktop app, Chromium build: a native window around the website (`config.json`, written at build time from
// RPD_UPSTREAM_URL like the other shells; no secret and no server inside). Beside the Tauri build in `desktop/`, to compare
// engines: same bridge, same notifications, same updates, same user agent tokens. Experimental.
try {
  require('node:module').enableCompileCache?.()
} catch {}
const path = require('node:path')
const { BrowserWindow, Menu, app, ipcMain, session, shell } = require('electron')
const config = require('../config.json')
const { inApp } = require('./links')
// Loaded when first needed, so the window does not wait for what it does not use yet.
const lazy = (name) => {
  let module
  return () => (module ??= require(name))
}
const download = lazy('./download')
const native = lazy('./native')
const push = lazy('./push')

const ORIGIN = new URL(config.url).origin
const PARTITION = 'persist:distributor'
const worker = process.argv.includes('--worker')

app.setName('Distributor')
app.setAppUserModelId('id.co.ramaputra.dms')

// The system's own, as its web view says it: claiming another system's would make the page assume its keys and ways.
function userAgent() {
  const system =
    process.platform === 'darwin'
      ? 'Macintosh; Intel Mac OS X 10_15_7'
      : process.platform === 'win32'
        ? 'Windows NT 10.0; Win64; x64'
        : `X11; Linux ${process.arch === 'arm64' ? 'aarch64' : 'x86_64'}`
  return `Mozilla/5.0 (${system}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${process.versions.chrome} Safari/537.36 DistributorDesktop/${app.getVersion()}`
}

const trusted = (url) => {
  try {
    return new URL(url).origin === ORIGIN
  } catch {
    return false
  }
}

// The page may use the camera, the microphone and the location, as the app's own, only while it is the website this app is
// made for.
const GRANTED = new Set(['media', 'geolocation', 'notifications', 'clipboard-sanitized-write', 'fullscreen'])

function secure(ses) {
  ses.setUserAgent(userAgent())
  ses.setPermissionRequestHandler((_contents, permission, callback, details) =>
    callback(GRANTED.has(permission) && trusted(details.requestingUrl)),
  )
  ses.setPermissionCheckHandler((_contents, permission, origin) => GRANTED.has(permission) && trusted(origin))
}

function open() {
  const ses = session.fromPartition(PARTITION)
  secure(ses)
  // The connection to the website starts before the window has finished being made.
  ses.preconnect({ url: config.url, numSockets: 2 })
  const window = new BrowserWindow({
    title: 'Distributor',
    width: 1440,
    height: 900,
    minWidth: 800,
    minHeight: 600,
    // Shown at once, in the page's own background, instead of waiting for the first paint.
    backgroundColor: require('electron').nativeTheme.shouldUseDarkColors ? '#171717' : '#ffffff',
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      partition: PARTITION,
      sandbox: true,
      spellcheck: false,
      v8CacheOptions: 'bypassHeatCheck',
    },
  })
  const contents = window.webContents
  download().watch(ses, () => window)
  // The size of things is the person's choice in Appearance: no pinch zoom, as in the Tauri build.
  contents.setVisualZoomLevelLimits(1, 1)
  // window.open and target="_blank" go to the default browser; the website's other apps and the single sign-on open in this
  // window instead (`links.js`), without the website's bridges.
  contents.setWindowOpenHandler(({ url }) => {
    if (inApp(url)) contents.loadURL(url)
    else if (/^https?:|^mailto:/.test(url)) shell.openExternal(url)
    return { action: 'deny' }
  })
  // The window itself may go to other hosts, as the Tauri build's does (the website's single sign-on and the apps beside it
  // live elsewhere and hand back here); they get none of the bridges or permissions (`trusted`). Only what is not a web page
  // (mailto:, tel:, other schemes) goes to the system.
  contents.on('will-navigate', (event, url) => {
    if (/^https?:/.test(url)) return
    event.preventDefault()
    if (/^(mailto|tel):/.test(url)) shell.openExternal(url)
  })
  // The web inspector, to find what a user cannot show: F12, Ctrl+Shift+I (Cmd+Option+I on macOS).
  contents.on('before-input-event', (_event, input) => {
    const key = input.key.toLowerCase()
    const inspector = input.key === 'F12' || (key === 'i' && (process.platform === 'darwin' ? input.meta && input.alt : input.control && input.shift))
    if (input.type === 'keyDown' && inspector) contents.toggleDevTools()
  })
  window.loadURL(config.url)
  return window
}

if (worker) {
  // Only the notifications worker, with no window, started at login.
  app.dock?.hide()
  app.whenReady().then(() => push().run())
  app.on('window-all-closed', () => {})
} else if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  let window
  app.on('second-instance', () => {
    if (!window) return
    if (window.isMinimized()) window.restore()
    window.focus()
  })
  app.whenReady().then(() => {
    // Windows and Linux windows have no menu bar; macOS keeps its menu (copy and paste live there).
    if (process.platform !== 'darwin') Menu.setApplicationMenu(null)
    ipcMain.on('native', async (event, raw) => {
      // Only the website's own page may ask.
      if (!trusted(event.senderFrame?.url ?? '')) return
      let message
      try {
        message = JSON.parse(raw)
      } catch {
        return
      }
      const answer = await native().handle(message).catch(() => null)
      if (answer && !event.sender.isDestroyed()) event.sender.send('native-answer', answer)
    })
    window = open()
    // Notifications can wait: the first seconds are the window's.
    setTimeout(() => push().run(), 5000)
  })
  app.on('window-all-closed', () => app.quit())
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) window = open()
  })
}
