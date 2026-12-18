// Distributor desktop app on Electrobun (experimental; the Tauri app in `desktop/` is the one that ships): a native window around
// the website (`RPD_UPSTREAM_URL`, set when it is built, as for Android, iOS and the Tauri app). Nothing of the server, and no
// secret, is in the app. What a browser would ask the user for is the system's job here, and goes through `bridge.ts`.

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { BrowserWindow, Utils } from "electrobun/main";
// The script that runs in the page, as text.
import shell from "../preload.js" with { type: "text" };
import { handle, type Shell } from "./bridge";
import { SITE, VERSION } from "./constants";
import { saveCopy } from "./download";
import { inApp, rules } from "./links";
import * as push from "./push";
import { OS, startedAsWorker } from "./system";
import { userAgent } from "./userAgent";
import type { Place } from "./update";

const origin = new URL(SITE).origin;
const notify = (title: string, body: string) => Utils.showNotification({ title, body });

/** The executable that starts the app, which the login worker and a restart run (Linux: the tarball's `bin/distributor`). */
const launcher = (): string | null => {
	const folder = dirname(process.execPath);
	const names = OS === "windows" ? ["launcher.exe"] : OS === "macos" ? ["launcher"] : ["distributor", "launcher"];
	const found = names.map((name) => join(folder, name)).find((path) => existsSync(path));
	return found ?? null;
};

/** Runs a command that outlives this process, a second from now (after this app has quit). */
const later = (command: string, args: string[]) =>
	spawn("sh", ["-c", 'sleep 1; exec "$@"', "sh", command, ...args], { detached: true, stdio: "ignore" }).unref();

const restart = (place: Place) => {
	// The executable itself, as the Tauri app restarts (`app.restart()`), so the new copy keeps this one's environment.
	if (place.kind === "bundle") later(join(place.path, "Contents", "MacOS", "launcher"), []);
	else if (place.kind === "tree") later(join(place.path, "bin", "distributor"), []);
	// Let the answer reach the page first.
	setTimeout(() => Utils.quit(), 500);
};

/** `distributor --worker`: only the notifications worker, with no window, started at login (`push.ts`). */
push.run(SITE, notify);
if (!startedAsWorker()) start();

function start() {
	const bridge: Shell = { launcher: launcher(), restart };
	const win = new BrowserWindow({
		title: "Distributor",
		url: SITE,
		frame: { width: 1440, height: 900 },
		// The page gets no Electrobun RPC (`sandbox`), only the one-way channel `preload.js` uses, and may show only its own site,
		// the apps beside it and the single sign-on (`links.ts`): anything else, a link or a window, goes to the default browser.
		sandbox: true,
		navigationRules: JSON.stringify(rules(origin)),
		preload: `window.__RPD__=${JSON.stringify({ version: VERSION, agent: userAgent(OS, process.arch, VERSION, false) })};\n${shell}`,
	});
	const view = win.webview;
	// `BrowserView.on` types only some events; the emitter takes them all.
	const on = (name: string, handler: (event: { data: { detail: unknown } }) => void) =>
		(view as unknown as { on: (name: string, handler: unknown) => void }).on(name, handler);

	// Where the page is, from the web view's own events: only the website's own origin is answered.
	let here = "";
	for (const name of ["did-commit-navigation", "did-navigate", "dom-ready"]) {
		on(name, (event) => {
			if (typeof event.data.detail === "string") here = event.data.detail;
		});
	}
	const onSite = () => {
		try {
			return new URL(here).origin === origin;
		} catch {
			return false;
		}
	};

	const answer = (value: unknown) => {
		const body = value && (value as { refresh?: boolean }).refresh
			? "window.dispatchEvent(new Event('focus'))" // the permission may have changed: the page re-reads on focus
			: `window.dispatchEvent(new CustomEvent('rpd-push',{detail:${JSON.stringify(value)}}))`;
		view.executeJavascript(body);
	};

	on("host-message", (event) => {
		const message = event.data.detail;
		if (!onSite() || typeof message !== "object" || message === null) return;
		void handle(message as Record<string, unknown>, bridge)
			.then((value) => value && answer(value))
			.catch(() => {});
	});

	// window.open, target="_blank" and links to other sites go to the default browser, as in Safari's own links to other sites.
	const external = (target: unknown) => {
		try {
			const url = new URL(String(target));
			if (["http:", "https:", "mailto:", "tel:"].includes(url.protocol)) Utils.openExternal(url.href);
		} catch {}
	};
	on("new-window-open", (event) => {
		const target = (event.data.detail as { url?: string })?.url;
		if (target && inApp(target)) view.loadURL(target);
		else external(target);
	});
	on("will-navigate", (event) => {
		try {
			const { url, allowed } = JSON.parse(String(event.data.detail));
			if (allowed === false) external(url);
		} catch {}
	});

	on("download-completed", (event) => void saveCopy(event.data.detail).catch(() => {}));
}
