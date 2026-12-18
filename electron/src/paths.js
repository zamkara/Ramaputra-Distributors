// Where the app keeps its state: the folders the Tauri build uses too (`desktop/src/push.rs`), so the notification token and
// the device's id survive a change of engine. Electron's own `appData` differs on Linux, so it is spelled out here.
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')

const APP_DIR = 'id.co.ramaputra.dms'

function dataDir() {
  const home = os.homedir()
  const base =
    process.platform === 'darwin'
      ? path.join(home, 'Library', 'Application Support')
      : process.platform === 'win32'
        ? process.env.APPDATA || path.join(home, 'AppData', 'Roaming')
        : process.env.XDG_DATA_HOME || path.join(home, '.local', 'share')
  const dir = path.join(base, APP_DIR)
  fs.mkdirSync(dir, { recursive: true })
  return dir
}

module.exports = { APP_DIR, dataDir }
