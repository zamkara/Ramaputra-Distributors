// What the app knows of the system it runs on, with no Electrobun in it (so `push.ts` and `update.ts` can be tested alone).

import { spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import type { Os } from "./userAgent";

/** Also the Tauri app's folder name: either build finds the other's state (the token, the place in the notifications). */
export const APP_ID = "id.co.ramaputra.dms";

export const OS: Os =
	process.platform === "darwin" ? "macos" : process.platform === "win32" ? "windows" : "linux";
/** The CPU as the release names it; `null` for one it has no package for. */
export const CPU = process.arch === "arm64" ? "arm64" : process.arch === "x64" ? "x64" : null;

const home = () => process.env.HOME || homedir();

/** Where the Tauri app keeps its data (`dirs::data_dir()` + the identifier), created when asked for. */
export function dataDir(): string | null {
	const base =
		OS === "macos"
			? join(home(), "Library", "Application Support")
			: OS === "windows"
				? (process.env.APPDATA ?? join(home(), "AppData", "Roaming"))
				: (process.env.XDG_DATA_HOME || join(home(), ".local", "share"));
	const dir = join(base, APP_ID);
	try {
		mkdirSync(dir, { recursive: true });
		return dir;
	} catch {
		return null;
	}
}

/** The login entries of Linux (freedesktop autostart) live under the config folder. */
export const configDir = () => process.env.XDG_CONFIG_HOME || join(home(), ".config");

/** Written readable by the user alone: the token is theirs. (`mode` only counts for a new file, so it is set again.) */
export function writePrivate(path: string, text: string) {
	writeFileSync(path, text, { mode: 0o600 });
	if (OS !== "windows") chmodSync(path, 0o600);
}

/**
 * Whether the app was started as `distributor --worker` (the login entry of `push.ts`). Electrobun runs the app in a worker
 * thread, whose `process.argv` has none of the launcher's arguments, so the process's own command line is read: with `ps`, or
 * PowerShell on Windows.
 */
export function startedAsWorker(): boolean {
	const [command, args] =
		OS === "windows"
			? ["powershell", ["-NoProfile", "-Command", `(Get-CimInstance Win32_Process -Filter "ProcessId=${process.pid}").CommandLine`]]
			: ["ps", ["-o", "args=", "-p", String(process.pid)]];
	const line = spawnSync(command, args, { encoding: "utf8", windowsHide: true }).stdout ?? "";
	return line.split(/\s+/).includes("--worker");
}
