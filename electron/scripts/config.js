// Writes `config.json` (the website, the release repository, the version) from the build's environment, as `desktop/build.rs`
// does for the Tauri build: nothing of the server is in the source. Fails the build without a website.
const fs = require('node:fs')
const path = require('node:path')

const url = (process.env.RPD_UPSTREAM_URL ?? '').trim().replace(/\/+$/, '')
if (!/^https:\/\/[^/]+$/.test(url)) {
  console.error('Set RPD_UPSTREAM_URL to the website (https://host)')
  process.exit(1)
}
const repo = process.env.RPD_RELEASE_REPO ?? ''
if (!/^[\w.-]+\/[\w.-]+$/.test(repo)) {
  console.error('Set RPD_RELEASE_REPO (owner/name)')
  process.exit(1)
}
// The addresses that open in the app, not the browser (`src/links.js`); none is fine.
const inApp = process.env.RPD_IN_APP_URLS ?? ''
fs.writeFileSync(path.join(__dirname, '..', 'config.json'), JSON.stringify({ url, repo, inApp }))
