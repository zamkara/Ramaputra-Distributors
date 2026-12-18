// A download is saved as a copy where the user says, as the Tauri app does (`desktop/src/download.rs`), as far as Electrobun lets:
// the web view saves into the Downloads folder by itself (there is no hook to choose the destination first, and no save panel in
// `Utils`), so once the file is complete a folder chooser asks where to keep it, the file moves there, and the file manager
// shows it. Cancelling keeps it in Downloads. The chooser has no title, so the page's "Save a copy" words (`strings`) are not used.

import { copyFileSync, existsSync, renameSync, rmSync } from "node:fs";
import { basename, dirname, extname, join, resolve } from "node:path";
import { Utils } from "electrobun/main";

/** `name (1).ext` when `name.ext` is taken, as the web view numbers its own downloads. */
function free(path: string): string {
	const stem = join(dirname(path), basename(path, extname(path)));
	let candidate = path;
	for (let count = 1; existsSync(candidate); count++) candidate = `${stem} (${count})${extname(path)}`;
	return candidate;
}

function move(from: string, to: string) {
	try {
		renameSync(from, to);
	} catch {
		// Another volume.
		copyFileSync(from, to);
		rmSync(from, { force: true });
	}
}

/** `download-completed`: its detail says where the web view put the file (`path` on macOS, `destinationPath` on the others). */
export async function saveCopy(detail: unknown) {
	const info = (detail ?? {}) as { path?: string; destinationPath?: string };
	const file = info.path || info.destinationPath;
	// Only what the web view itself put in Downloads is ever moved.
	if (!file || dirname(resolve(file)) !== resolve(Utils.paths.downloads) || !existsSync(file)) return;
	const [folder] = await Utils.openFileDialog({
		startingFolder: Utils.paths.downloads,
		canChooseFiles: false,
		canChooseDirectory: true,
		allowsMultipleSelection: false,
	});
	let shown = file;
	if (folder && resolve(folder) !== dirname(resolve(file))) {
		shown = free(join(folder, basename(file)));
		move(file, shown);
	}
	Utils.showItemInFolder(shown);
}
