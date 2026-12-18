// What the web app asks of its shell through `window.NativePush` (the same bridge the Android and iOS apps give it:
// `app/utils/push.ts` in the web repo, and `desktop/src/native.rs` for the Tauri app), answered by the system. The theme is not
// asked of the page at all: the window follows the system's.

import { spawn } from "node:child_process";
import { Utils } from "electrobun/main";
import { RELEASES, VERSION } from "./constants";
import { CPU, OS } from "./system";
import * as push from "./push";
import * as update from "./update";

/** What goes back to the page as the `rpd-push` event; `refresh` makes the page re-read the permissions (a focus event). */
export type Answer = Record<string, unknown> & { refresh?: boolean };

export interface Shell {
	/** The executable that starts the app (the login worker's, and where a restart goes). */
	launcher: string | null;
	/** A new copy is in place: quits, and starts the app again (on Windows the installer does that). */
	restart: (place: update.Place) => void;
}

/** The system's page for a setting the page cannot change. Best effort: where there is none, nothing opens. */
function settings(location: boolean) {
	if (OS === "macos") {
		Utils.openExternal(
			location
				? "x-apple.systempreferences:com.apple.preference.security?Privacy_LocationServices"
				: "x-apple.systempreferences:com.apple.Notifications-Settings.extension",
		);
	} else if (OS === "windows") {
		// The documented Settings URIs (Microsoft: "Launch the Windows Settings app").
		Utils.openExternal(location ? "ms-settings:privacy-location" : "ms-settings:notifications");
	} else {
		const kde = (process.env.XDG_CURRENT_DESKTOP ?? "").includes("KDE");
		// Plasma has no location setting.
		if (kde && location) return;
		const [command, args] = kde
			? ["systemsettings", ["kcm_notifications"]]
			: ["gnome-control-center", [location ? "privacy" : "notifications"]];
		spawn(command as string, args as string[], { detached: true, stdio: "ignore" }).on("error", () => {}).unref();
	}
}

/** A system without a permission gate for the app's notifications (Electrobun cannot read macOS's either, README.md). */
const granted = (request: number): Answer => ({
	request,
	permission: "granted",
	tools: true,
	installationId: push.installationId(),
});

/** One message from `window.NativePush.postMessage`; the answer, if there is one, is what goes back as the `rpd-push` event. */
export async function handle(message: Record<string, unknown>, shell: Shell): Promise<Answer | null> {
	const request = typeof message.request === "number" ? message.request : 0;
	const text = (key: string) => (typeof message[key] === "string" ? (message[key] as string) : "");
	const number = (key: string) => (typeof message[key] === "number" ? (message[key] as number) : 0);
	const source = RELEASES;
	switch (message.action) {
		case "status":
		case "connect":
			return granted(request);
		case "test":
			Utils.showNotification({ title: text("title"), body: text("body") });
			return null;
		case "save":
			push.save(number("account"), text("token"), number("latestId"), shell.launcher);
			return null;
		case "disconnect":
			push.clear();
			return null;
		// The page asks whether there is a newer release, and for it to be installed (`update.ts`).
		case "update-check":
			return { request, update: await update.check(source, update.packageName(OS, CPU), VERSION) };
		case "update-install": {
			const plan = { os: OS, cpu: CPU, executable: process.execPath, current: VERSION };
			return { request, update: await update.install(source, plan, shell.restart) };
		}
		case "settings":
		case "app":
		case "location":
			settings(message.action === "location");
			return { refresh: true };
		// "strings" (the save panel's title) and "print" (macOS's web view has no `window.print()`) have nothing to do here.
		default:
			return null;
	}
}
