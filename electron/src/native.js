// What the web app asks of its shell through `window.NativePush` (the same bridge the Android and iOS apps give it:
// `app/utils/push.ts` in the web repo, and `desktop/src/native.rs` for the Tauri build), answered by the system.
// `handle` returns what goes back to the page as the `rpd-push` event; nothing, or `{ refresh: true }` to re-read permissions.
const { execFile } = require('node:child_process')
const { shell } = require('electron')
const download = require('./download')
const push = require('./push')
const update = require('./update')

/** The system's page for a setting the page cannot change. Best effort: where there is none, nothing opens. */
function settings(location) {
  if (process.platform === 'darwin') {
    shell.openExternal(
      location
        ? 'x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices'
        : 'x-apple.systempreferences:com.apple.preference.notifications',
    )
  } else if (process.platform === 'win32') {
    // The documented Settings URIs (Microsoft: "Launch the Windows Settings app").
    shell.openExternal(location ? 'ms-settings:privacy-location' : 'ms-settings:notifications')
  } else if ((process.env.XDG_CURRENT_DESKTOP ?? '').includes('KDE')) {
    // Plasma has no location setting.
    if (!location) execFile('systemsettings', ['kcm_notifications'], () => {})
  } else {
    execFile('gnome-control-center', [location ? 'privacy' : 'notifications'], () => {})
  }
}

// A desktop has no permission gate for notifications: they are allowed, and the website may register the device
// (`installationId`) for the notifications it fetches itself (`push.js`).
const answer = (request) => ({ request, permission: 'granted', tools: true, installationId: push.installationId() })

async function handle(message) {
  const request = Number.isInteger(message.request) ? message.request : 0
  const text = (key) => (typeof message[key] === 'string' ? message[key] : '')
  switch (message.action) {
    case 'status':
    case 'connect':
      return answer(request)
    case 'test':
      push.show(text('title'), text('body'))
      return null
    case 'save':
      push.save(Number(message.account) || 0, text('token'), Number(message.latestId) || 0)
      return null
    case 'disconnect':
      push.clear()
      return null
    case 'strings':
      download.setTitle(message.saveCopy)
      return null
    case 'update-check':
      return { request, update: await update.check() }
    case 'update-install':
      return { request, update: await update.install() }
    case 'settings':
    case 'app':
    case 'location':
      settings(message.action === 'location')
      return { refresh: true }
    default:
      return null
  }
}

module.exports = { handle }
