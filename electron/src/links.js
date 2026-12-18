// Which addresses open inside the app's own window and which go to the system's browser (`desktop/src/links.rs`; README,
// "Links to other hosts"): the apps beside the website, which live under its domain, and the addresses given as
// RPD_IN_APP_URLS at build time (such as the HRMS single sign-on). They get none of the bridges and permissions.
const config = require('../config.json')

/** The domain the website's apps live under: its host less the first label; none under four labels (a public suffix risk). */
function familyOf(host) {
  return host.split('.').length - 1 >= 3 ? host.slice(host.indexOf('.') + 1) : null
}

const family = familyOf(new URL(config.url).hostname.toLowerCase())

/** `https://host/path` entries: the host, and the path or one below it (`/idp` is `/idp` and `/idp/x`, not `/idpx`). */
const entries = String(config.inApp ?? '')
  .split(/[,\n]/)
  .map((item) => item.trim())
  .filter(Boolean)
  .flatMap((item) => {
    try {
      const url = new URL(item)
      return [{ host: url.hostname.toLowerCase(), path: url.pathname.replace(/\/+$/, '') }]
    } catch {
      return []
    }
  })

/** Whether this address opens in the app (https, the default port, and in the family or in the list). */
function inApp(address) {
  let url
  try {
    url = new URL(address)
  } catch {
    return false
  }
  if (url.protocol !== 'https:' || url.port) return false
  const host = url.hostname.toLowerCase()
  if (family && (host === family || host.endsWith(`.${family}`))) return true
  return entries.some((entry) => entry.host === host && (!entry.path || url.pathname === entry.path || url.pathname.startsWith(`${entry.path}/`)))
}

module.exports = { familyOf, inApp }
