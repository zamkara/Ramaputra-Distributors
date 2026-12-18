// Notifications without a push service, as the Android app and the Tauri app do them (`desktop/src/push.rs`): the signed-in page
// hands over a read-only device token, and a worker asks the website for that account's unread notifications every few minutes
// and shows them with the system's own notifications. The web view's session is never used here (its refresh token works once).
// Contract: the backend's docs/notifications/FE_GUIDE_PUSH.md (the `android_pull` channel).
//
// The worker runs inside the app while it is open. On Windows and Linux an autostart entry also starts it with no window
// (`--worker`) when the user logs in, so notifications still arrive with the app closed. Workers share one state file and take
// turns on a lock file, so a notification is shown once however many run.

import { spawnSync } from "node:child_process";
import { closeSync, mkdirSync, openSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { OS, configDir, dataDir, writePrivate } from "./system";

const PERIOD_MS = 5 * 60 * 1000;
const PAGES_PER_RUN = 3;
const TIMEOUT_MS = 15_000;
const MAX_ANSWER = 256 * 1024;

interface State {
	account: number;
	token: string;
	cursor: number;
}

const readState = (): State | null => {
	const dir = dataDir();
	if (!dir) return null;
	try {
		const state = JSON.parse(readFileSync(join(dir, "push.json"), "utf8"));
		return Number.isInteger(state.account) && typeof state.token === "string" && Number.isInteger(state.cursor)
			? state
			: null;
	} catch {
		return null;
	}
};

const writeState = (state: State) => {
	const dir = dataDir();
	if (dir) writePrivate(join(dir, "push.json"), JSON.stringify(state));
};

/** What the website registers this device under, kept for good. */
export function installationId(): string {
	const dir = dataDir();
	const path = dir && join(dir, "installation");
	try {
		const known = path && readFileSync(path, "utf8").trim();
		if (known) return known;
	} catch {}
	const id = crypto.randomUUID();
	if (path) writeFileSync(path, id);
	return id;
}

/** The page registered this device. The same account keeps its place; another starts from its own latest. */
export function save(account: number, token: string, latestId: number, launcher: string | null) {
	if (!Number.isInteger(account) || account <= 0 || !token.startsWith("dpt_") || token.length > 100) return;
	const kept = readState();
	writeState({ account, token, cursor: kept?.account === account ? kept.cursor : latestId });
	autostart(true, launcher);
}

/** Signed out, switched off, or refused by the server: nothing of the account stays. */
export function clear(launcher: string | null = null) {
	const dir = dataDir();
	if (dir) rmSync(join(dir, "push.json"), { force: true });
	autostart(false, launcher);
}

/** Whether a process is alive (signal 0 only asks). */
const alive = (pid: number) => {
	try {
		process.kill(pid, 0);
		return true;
	} catch (error) {
		return (error as NodeJS.ErrnoException).code === "EPERM";
	}
};

/**
 * The lock of the worker folder. Node has no `flock` (the Tauri app uses one), so the lock file holds its owner's process id:
 * taken when absent, or when its owner is gone. Returns how to let go, or `null` when another worker has it.
 */
function lock(): (() => void) | null {
	const dir = dataDir();
	if (!dir) return null;
	const path = join(dir, "worker.lock");
	for (let attempt = 0; attempt < 2; attempt++) {
		try {
			const file = openSync(path, "wx");
			writeFileSync(file, String(process.pid));
			closeSync(file);
			return () => rmSync(path, { force: true });
		} catch {
			const owner = Number.parseInt(readFileSync(path, "utf8"), 10);
			if (owner > 0 && owner !== process.pid && alive(owner)) return null;
			rmSync(path, { force: true });
		}
	}
	return null;
}

/** `true` when the server has more for this run. Failures wait for the next period. */
async function page(site: string, notify: (title: string, body: string) => void): Promise<boolean> {
	const state = readState();
	if (!state) return false;
	let answer: { data?: { items?: { title?: string; body?: string }[]; latest_id?: number; has_more?: boolean } };
	try {
		const response = await fetch(`${site}/api/backend/device/notifications?limit=20&after_id=${state.cursor}`, {
			headers: { "X-Device-Token": state.token },
			// The token goes to the website only.
			redirect: "manual",
			signal: AbortSignal.timeout(TIMEOUT_MS),
		});
		if (response.status === 401) {
			clear();
			return false;
		}
		if (response.status !== 200) return false;
		const text = await response.text();
		if (text.length > MAX_ANSWER) return false;
		answer = JSON.parse(text);
	} catch {
		return false;
	}
	const data = answer.data;
	const latest = data?.latest_id;
	if (!data?.items || !Number.isInteger(latest)) return false;
	// Signed out, or another account, while the answer was on its way: show nothing of it.
	if (readState()?.token !== state.token) return false;
	for (const item of data.items) notify(item.title ?? "", item.body ?? "");
	writeState({ ...state, cursor: latest as number });
	return Boolean(data.has_more) && (latest as number) > state.cursor;
}

/** One run: up to a few pages of what is new, unless another worker is on it. */
export async function poll(site: string, notify: (title: string, body: string) => void) {
	const release = lock();
	if (!release) return;
	try {
		for (let count = 0; count < PAGES_PER_RUN && (await page(site, notify)); count++);
	} finally {
		release();
	}
}

/** For as long as the app runs: what it does while it is open, and `--worker` does alone. */
export function run(site: string, notify: (title: string, body: string) => void) {
	const once = () => void poll(site, notify).catch(() => {});
	once();
	return setInterval(once, PERIOD_MS);
}

/** Starts the worker at login, so notifications arrive with the app closed. macOS has no such entry yet. */
function autostart(enable: boolean, launcher: string | null) {
	if (OS === "linux") {
		const entry = join(configDir(), "autostart", "distributor-worker.desktop");
		if (!enable) return rmSync(entry, { force: true });
		if (!launcher) return;
		mkdirSync(dirname(entry), { recursive: true });
		writeFileSync(
			entry,
			`[Desktop Entry]\nType=Application\nName=Distributor notifications\nExec="${launcher}" --worker\nNoDisplay=true\n`,
		);
	} else if (OS === "windows") {
		const key = String.raw`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`;
		if (enable && !launcher) return;
		spawnSync(
			"reg",
			enable
				? ["add", key, "/v", "DistributorNotifications", "/t", "REG_SZ", "/d", `"${launcher}" --worker`, "/f"]
				: ["delete", key, "/v", "DistributorNotifications", "/f"],
			{ windowsHide: true },
		);
	}
}
