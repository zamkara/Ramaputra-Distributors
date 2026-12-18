// Notifications without a push service, as the Tauri build does them (`desktop/src/push.rs`) and the Android app does: the
// signed-in page hands over a read-only device token, and a worker asks the website for that account's unread notifications
// every few minutes and shows them with the system's own notifications. Contract: the backend's FE_GUIDE_PUSH.md (`android_pull`).
// It runs inside the app while it is open; on Windows and Linux a login entry also starts it with no window
// (`distributor --worker`), so notifications still arrive with the app closed.
const { execFile } = require('node:child_process')
const crypto = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { Notification } = require('electron')
const { dataDir } = require('./paths')
const config = require('../config.json')

const PERIOD = 5 * 60 * 1000
const PAGES_PER_RUN = 3
const TIMEOUT = 15 * 1000
const STALE_LOCK = 2 * 60 * 1000

const file = (name) => path.join(dataDir(), name)

function readState() {
  try {
    return JSON.parse(fs.readFileSync(file('push.json'), 'utf8'))
  } catch {
    return null
  }
}

// Readable by the user alone: the token is theirs.
function writeState(state) {
  fs.writeFileSync(file('push.json'), JSON.stringify(state), { mode: 0o600 })
}

/** What the website registers this device under, kept for good. */
function installationId() {
  try {
    const known = fs.readFileSync(file('installation'), 'utf8').trim()
    if (known) return known
  } catch {}
  const id = crypto.randomUUID()
  fs.writeFileSync(file('installation'), id)
  return id
}

/** The page registered this device. The same account keeps its place; another starts from its own latest. */
function save(account, token, latestId) {
  if (!account || typeof token !== 'string' || !token.startsWith('dpt_') || token.length > 100) return
  const kept = readState()
  writeState({ account, token, cursor: kept?.account === account ? kept.cursor : latestId })
  autostart(true)
}

/** Signed out, switched off, or refused by the server: nothing of the account stays. */
function clear() {
  fs.rmSync(file('push.json'), { force: true })
  autostart(false)
}

function show(title, body) {
  if (Notification.isSupported()) new Notification({ title, body }).show()
}

// One run takes a lock file so that workers (the app's and the login one) do not show a notification twice.
function lock() {
  const path = file('worker.lock')
  try {
    if (Date.now() - fs.statSync(path).mtimeMs > STALE_LOCK) fs.rmSync(path, { force: true })
  } catch {}
  try {
    fs.closeSync(fs.openSync(path, 'wx'))
    return () => fs.rmSync(path, { force: true })
  } catch {
    return null
  }
}

/** `true` when the server has more for this run. Failures wait for the next period. */
async function page() {
  const state = readState()
  if (!state) return false
  let answer
  try {
    const response = await fetch(`${config.url}/api/backend/device/notifications?limit=20&after_id=${state.cursor}`, {
      headers: { 'X-Device-Token': state.token },
      // The token goes to the website only.
      redirect: 'error',
      signal: AbortSignal.timeout(TIMEOUT),
    })
    if (response.status === 401) return clear(), false
    if (response.status !== 200) return false
    answer = await response.json()
  } catch {
    return false
  }
  const data = answer?.data
  // Signed out, or another account, while the answer was on its way: show nothing of it.
  if (!Array.isArray(data?.items) || readState()?.token !== state.token) return false
  for (const item of data.items) show(String(item.title ?? ''), String(item.body ?? ''))
  if (!Number.isInteger(data.latest_id)) return false
  writeState({ ...state, cursor: data.latest_id })
  return data.has_more === true && data.latest_id > state.cursor
}

async function poll() {
  const unlock = lock()
  if (!unlock) return
  try {
    for (let run = 0; run < PAGES_PER_RUN && (await page()); run++);
  } finally {
    unlock()
  }
}

/** For ever: what the app does while it is open, and `distributor --worker` does alone. */
function run() {
  const tick = () => poll().catch(() => {})
  tick()
  setInterval(tick, PERIOD)
}

// Starts the worker at login, so notifications arrive with the app closed. macOS has no such entry yet.
function autostart(enable) {
  if (process.platform === 'linux') {
    const folder = process.env.XDG_CONFIG_HOME || path.join(os.homedir(), '.config')
    const entry = path.join(folder, 'autostart', 'distributor-worker.desktop')
    if (!enable) return fs.rmSync(entry, { force: true })
    // The launcher script carries the flags this system needs (`build.sh`); the binary is the fallback.
    const exe = process.env.DISTRIBUTOR_LAUNCHER || process.execPath
    fs.mkdirSync(path.dirname(entry), { recursive: true })
    fs.writeFileSync(
      entry,
      `[Desktop Entry]\nType=Application\nName=Distributor notifications\nExec="${exe}" --worker\nNoDisplay=true\n`,
    )
  } else if (process.platform === 'win32') {
    const key = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
    const args = enable
      ? ['add', key, '/v', 'DistributorNotifications', '/t', 'REG_SZ', '/d', `"${process.execPath}" --worker`, '/f']
      : ['delete', key, '/v', 'DistributorNotifications', '/f']
    execFile('reg', args, { windowsHide: true }, () => {})
  }
}

module.exports = { clear, installationId, run, save, show }
