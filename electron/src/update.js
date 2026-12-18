// The app updates itself from the latest GitHub Release (`desktop/src/update.rs`, the same `latest.json`): the package of this
// system, CPU and engine, checked against the manifest's SHA-256 as it comes down, then put in place of the running app.
const { execFile, spawn } = require('node:child_process')
const crypto = require('node:crypto')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { Readable } = require('node:stream')
const { pipeline } = require('node:stream/promises')
const { promisify } = require('node:util')
const { app } = require('electron')
const config = require('../config.json')

const run = promisify(execFile)
const BASE = `https://github.com/${config.repo}/releases/latest/download`
const ENGINE = 'chromium'
const MAX_PACKAGE = 512 * 1024 * 1024

const SYSTEM = { darwin: ['macos', '.dmg'], win32: ['windows', '-setup.exe'], linux: ['linux', '.tar.gz'] }

/** The package of this system and CPU, as the release names it. */
function packageName() {
  const [system, extension] = SYSTEM[process.platform] ?? []
  const cpu = { arm64: 'arm64', x64: 'x64' }[process.arch]
  return system && cpu ? `distributor-ramaputra-${system}-${cpu}-${ENGINE}${extension}` : null
}

/** `1.0.25` is newer than `1.0.9`: the parts are numbers, not text. */
function newer(latest, current) {
  const parts = (version) => version.split('.').map((part) => Number.parseInt(part, 10) || 0)
  const [a, b] = [parts(latest), parts(current)]
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0)
  }
  return false
}

async function latest() {
  const name = packageName()
  if (!name) return null
  const response = await fetch(`${BASE}/latest.json`, { signal: AbortSignal.timeout(20_000) })
  if (!response.ok) return null
  const manifest = await response.json()
  const sha256 = manifest.assets?.[name]?.sha256
  return typeof manifest.version === 'string' && typeof sha256 === 'string' ? { version: manifest.version, name, sha256 } : null
}

/** `update-check`: `available` (with the version), `current`, or `error` (offline, or no manifest). */
async function check() {
  try {
    const release = await latest()
    if (!release) return { state: 'error' }
    return newer(release.version, app.getVersion()) ? { state: 'available', version: release.version } : { state: 'current' }
  } catch {
    return { state: 'error' }
  }
}

async function download(release, scratch) {
  const response = await fetch(`${BASE}/${release.name}`, { signal: AbortSignal.timeout(900_000) })
  if (!response.ok || !response.body) throw new Error('download failed')
  const target = path.join(scratch, release.name)
  const hash = crypto.createHash('sha256')
  let size = 0
  const counted = Readable.fromWeb(response.body)
  counted.on('data', (chunk) => {
    hash.update(chunk)
    size += chunk.length
    if (size > MAX_PACKAGE) counted.destroy(new Error('package too large'))
  })
  await pipeline(counted, fs.createWriteStream(target))
  if (hash.digest('hex') !== release.sha256.toLowerCase()) throw new Error('the package does not match its checksum')
  return target
}

// Linux: the tarball unpacked beside the app, then swapped for it. The running binary keeps its own file until it restarts.
async function replaceTree(tree, pack) {
  const prefix = path.dirname(tree)
  const staging = path.join(prefix, '.distributor-update')
  const old = path.join(prefix, '.distributor.app.old')
  fs.rmSync(staging, { recursive: true, force: true })
  fs.rmSync(old, { recursive: true, force: true })
  fs.mkdirSync(staging)
  await run('tar', ['-xzf', pack, '-C', staging])
  const fresh = path.join(staging, 'distributor.app')
  if (!fs.existsSync(path.join(fresh, 'bin', 'distributor'))) throw new Error('the package could not be unpacked')
  fs.renameSync(tree, old)
  try {
    fs.renameSync(fresh, tree)
  } catch (error) {
    fs.renameSync(old, tree)
    throw error
  }
  fs.rmSync(old, { recursive: true, force: true })
  fs.rmSync(staging, { recursive: true, force: true })
}

// macOS: the disk image mounted, its app copied beside the old one and swapped for it.
async function replaceBundle(bundle, pack, scratch) {
  const mount = path.join(scratch, 'volume')
  fs.mkdirSync(mount)
  await run('hdiutil', ['attach', '-nobrowse', '-noautoopen', '-readonly', '-mountpoint', mount, pack])
  try {
    const source = fs.readdirSync(mount).find((entry) => entry.endsWith('.app'))
    if (!source) throw new Error('no app in the disk image')
    const parent = path.dirname(bundle)
    const fresh = path.join(parent, '.Distributor.update.app')
    const old = path.join(parent, '.Distributor.old.app')
    fs.rmSync(fresh, { recursive: true, force: true })
    fs.rmSync(old, { recursive: true, force: true })
    await run('ditto', [path.join(mount, source), fresh])
    await run('xattr', ['-dr', 'com.apple.quarantine', fresh]).catch(() => {})
    fs.renameSync(bundle, old)
    try {
      fs.renameSync(fresh, bundle)
    } catch (error) {
      fs.renameSync(old, bundle)
      throw error
    }
    fs.rmSync(old, { recursive: true, force: true })
  } finally {
    await run('hdiutil', ['detach', mount, '-quiet']).catch(() => {})
  }
}

/** Where this copy of the app lives, which decides whether, and how, it can replace itself. */
function place() {
  const exe = process.execPath
  if (process.platform === 'darwin') {
    const bundle = path.resolve(exe, '../../..')
    return bundle.endsWith('.app') ? { kind: 'bundle', bundle } : null
  }
  if (process.platform === 'linux') {
    // distributor.app/lib/distributor, unpacked from the tarball by `install`.
    const tree = path.resolve(exe, '../..')
    return path.basename(tree) === 'distributor.app' ? { kind: 'tree', tree } : null
  }
  return { kind: 'installer' }
}

/** `update-install`: replaces the app and restarts it; `installing` is what the page sees if it is still there to see it. */
async function install() {
  let release
  try {
    release = await latest()
  } catch {
    return { state: 'error' }
  }
  if (!release || !newer(release.version, app.getVersion())) return { state: 'current' }
  const where = place()
  if (!where) return { state: 'managed' }
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'distributor-update-'))
  try {
    const pack = await download(release, scratch)
    if (where.kind === 'tree') await replaceTree(where.tree, pack)
    else if (where.kind === 'bundle') await replaceBundle(where.bundle, pack, scratch)
    else runInstaller(pack)
  } catch {
    fs.rmSync(scratch, { recursive: true, force: true })
    return { state: 'error' }
  }
  if (where.kind === 'installer') return app.exit(0), { state: 'installing' }
  fs.rmSync(scratch, { recursive: true, force: true })
  const launcher = process.env.DISTRIBUTOR_LAUNCHER
  app.relaunch(launcher ? { execPath: launcher } : undefined)
  app.exit(0)
  return { state: 'installing' }
}

// Windows: the installer needs the app closed, so a helper waits for it, runs the installer silently and opens the app again.
function runInstaller(pack) {
  const exe = process.execPath
  const script = `ping -n 3 127.0.0.1 >nul & "${pack}" /S & start "" "${exe}"`
  spawn('cmd.exe', ['/d', '/s', '/c', `"${script}"`], { detached: true, stdio: 'ignore', windowsHide: true, windowsVerbatimArguments: true }).unref()
}

module.exports = { check, install }
