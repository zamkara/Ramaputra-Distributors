// A download is saved as a copy, where the user says (`desktop/src/download.rs`): the file comes down to a temporary place first,
// and when it is complete the system's save panel asks where to keep it, then the file manager shows it.
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { app, dialog, shell } = require('electron')

// The save panel's title, in the page's language (the page hands it over: `native.js`, "strings").
let title = ''
const setTitle = (text) => {
  title = typeof text === 'string' ? text : ''
}

function watch(session, window) {
  session.on('will-download', (_event, item) => {
    const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'distributor-download-'))
    const name = path.basename(item.getFilename())
    const file = path.join(temp, name)
    item.setSavePath(file)
    item.once('done', async (_done, state) => {
      try {
        if (state !== 'completed') return
        const chosen = await dialog.showSaveDialog(window(), {
          ...(title && { title }),
          defaultPath: path.join(app.getPath('downloads'), name),
        })
        if (chosen.canceled || !chosen.filePath) return
        fs.copyFileSync(file, chosen.filePath)
        shell.showItemInFolder(chosen.filePath)
      } finally {
        fs.rmSync(temp, { recursive: true, force: true })
      }
    })
  })
}

module.exports = { setTitle, watch }
