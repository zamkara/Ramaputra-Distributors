// Updates without an app store, as the Tauri app does them (`desktop/src/update.rs`; Electrobun's own `Updater` cannot honour
// our `latest.json`: it reads its own `update.json` and `.tar.zst` archives, hashed its own way). Through the bridge the page asks
// whether a newer release exists (`update-check`) and, when the user agrees, for it to be installed (`update-install`); the words
// and the dialog are the website's (`useAppUpdate` there).
//
// The release workflow publishes `latest.json` beside the packages, with each one's SHA-256. The app reads it from the latest
// release, downloads the package of its own system and CPU, checks it against that hash, and puts it in place: Linux unpacks the
// tarball over `distributor.app`, macOS replaces the `.app`, Windows runs the installer once the app has quit. A copy that is not
// where those expect it (a build run from its folder) is left alone.
//
// Nothing here imports Electrobun, so it is tested alone (`update.test.ts`); quitting and starting again are the caller's.

import { spawn, spawnSync } from "node:child_process";
import { closeSync, mkdirSync, mkdtempSync, openSync, readdirSync, renameSync, rmSync, statSync, writeSync } from "node:fs";
import { dirname, join, sep } from "node:path";
import { tmpdir } from "node:os";
import type { Os } from "./userAgent";

const MAX_MANIFEST = 1024 * 1024;
const MAX_PACKAGE = 512 * 1024 * 1024;
const TIMEOUT_MS = 20_000;
const DOWNLOAD_TIMEOUT_MS = 900_000;
const TEMP_PREFIX = "distributor-update-";

export interface Source {
	/** `owner/name` of the repository whose latest release this app updates from. */
	repo: string;
	/** `https://github.com`; only a test of the updater builds it otherwise. */
	base: string;
}

export type Answer =
	| { state: "available"; version: string }
	| { state: "current" | "installing" | "managed" | "error" };

/** The package of this system and CPU, as the release names it (the Electrobun builds carry their engine's name). */
export function packageName(os: Os, cpu: string | null): string | null {
	if (!cpu) return null;
	// Electrobun's Windows installer is a zip of the setup and its payload, not a lone `.exe` (see README.md).
	const extension = { macos: ".dmg", windows: "-setup.zip", linux: ".tar.gz" }[os];
	return `distributor-ramaputra-${os}-${cpu}-electrobun${extension}`;
}

/** `1.0.25` is newer than `1.0.9`: the parts are numbers, not text. */
export function newer(latest: string, current: string): boolean {
	const parts = (version: string) => version.split(".").map((part) => Number.parseInt(part, 10) || 0);
	const [a, b] = [parts(latest), parts(current)];
	for (let index = 0; index < Math.max(a.length, b.length); index++) {
		const [x, y] = [a[index] ?? 0, b[index] ?? 0];
		if (x !== y) return x > y;
	}
	return false;
}

const url = (source: Source, name: string) => `${source.base}/${source.repo}/releases/latest/download/${name}`;

interface Release {
	version: string;
	name: string;
	sha256: string;
}

async function latest(source: Source, name: string): Promise<Release | null> {
	try {
		const response = await fetch(url(source, "latest.json"), { signal: AbortSignal.timeout(TIMEOUT_MS) });
		const text = await response.text();
		if (!response.ok || text.length > MAX_MANIFEST) return null;
		const manifest = JSON.parse(text);
		const sha256 = manifest.assets?.[name]?.sha256;
		return typeof manifest.version === "string" && typeof sha256 === "string"
			? { version: manifest.version, name, sha256 }
			: null;
	} catch {
		return null;
	}
}

/** `update-check`: `available` (with the version), `current`, or `error` (offline, or no manifest). */
export async function check(source: Source, name: string | null, current: string): Promise<Answer> {
	const release = name && (await latest(source, name));
	if (!release) return { state: "error" };
	return newer(release.version, current) ? { state: "available", version: release.version } : { state: "current" };
}

/** Where this copy of the app lives, which decides whether, and how, it can replace itself. */
export type Place = { kind: "tree" | "bundle"; path: string } | { kind: "installer" };

/** `…/distributor.app/bin/bun` (the tarball `install` unpacks), `…/Distributor.app/Contents/MacOS/bun`, or Windows. */
export function placeOf(os: Os, executable: string): Place | null {
	if (os === "windows") return { kind: "installer" };
	if (os === "macos") {
		const bundle = executable.split(`${sep}Contents${sep}MacOS${sep}`)[0];
		return bundle !== executable && bundle.endsWith(".app") ? { kind: "bundle", path: bundle } : null;
	}
	const tree = dirname(dirname(executable));
	return tree.endsWith(`${sep}distributor.app`) ? { kind: "tree", path: tree } : null;
}

/** The package, checked against the manifest's SHA-256 as it comes down. */
export async function download(source: Source, release: Release, folder: string): Promise<string> {
	const response = await fetch(url(source, release.name), { signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS) });
	if (!response.ok || !response.body) throw new Error("the package did not come down");
	const path = join(folder, release.name);
	const hasher = new Bun.CryptoHasher("sha256");
	const file = openSync(path, "w");
	let size = 0;
	try {
		const reader = response.body.getReader();
		for (let part = await reader.read(); !part.done; part = await reader.read()) {
			size += part.value.length;
			if (size > MAX_PACKAGE) throw new Error("the package is too large");
			hasher.update(part.value);
			writeSync(file, part.value);
		}
	} finally {
		closeSync(file);
	}
	if (hasher.digest("hex") !== release.sha256.toLowerCase()) throw new Error("the package does not match its checksum");
	return path;
}

const run = (command: string, args: string[]) => {
	const done = spawnSync(command, args, { stdio: "ignore", windowsHide: true });
	if (done.status !== 0) throw new Error(`${command} failed`);
};

/** Linux: the tarball unpacked beside the app, then swapped for it. The running binary keeps its own file until it restarts. */
export function replaceTree(tree: string, pack: string) {
	const prefix = dirname(tree);
	const staging = join(prefix, ".distributor-update");
	const old = join(prefix, ".distributor.app.old");
	rmSync(staging, { recursive: true, force: true });
	rmSync(old, { recursive: true, force: true });
	mkdirSync(staging, { recursive: true });
	const fresh = join(staging, "distributor.app");
	try {
		run("tar", ["-xzf", pack, "-C", staging]);
		if (!statSync(join(fresh, "bin", "distributor"), { throwIfNoEntry: false })?.isFile()) {
			throw new Error("the package has no app");
		}
		renameSync(tree, old);
		try {
			renameSync(fresh, tree);
		} catch (error) {
			renameSync(old, tree);
			throw error;
		}
		rmSync(old, { recursive: true, force: true });
	} finally {
		rmSync(staging, { recursive: true, force: true });
	}
}

/** macOS: the disk image mounted, its app copied beside the old one and swapped for it. */
export function replaceBundle(bundle: string, pack: string, scratch: string) {
	const parent = dirname(bundle);
	const mount = join(scratch, "volume");
	mkdirSync(mount, { recursive: true });
	run("hdiutil", ["attach", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint", mount, pack]);
	try {
		const source = readdirSync(mount).find((name) => name.endsWith(".app"));
		if (!source) throw new Error("no app in the disk image");
		const fresh = join(parent, ".Distributor.new.app");
		const old = join(parent, ".Distributor.old.app");
		rmSync(fresh, { recursive: true, force: true });
		rmSync(old, { recursive: true, force: true });
		run("ditto", [join(mount, source), fresh]);
		renameSync(bundle, old);
		try {
			renameSync(fresh, bundle);
		} catch (error) {
			renameSync(old, bundle);
			throw error;
		}
		rmSync(old, { recursive: true, force: true });
	} finally {
		spawnSync("hdiutil", ["detach", mount, "-quiet"], { stdio: "ignore" });
	}
}

/**
 * Windows: Electrobun's installer is a zip of `Setup.exe` and its hidden payload (no silent switch; with `showProgress` off it
 * installs per user without a window, then opens the app). It runs once this app has quit, so it can replace the files.
 */
function startInstaller(pack: string, scratch: string) {
	run("tar", ["-xf", pack, "-C", scratch]);
	const setup = readdirSync(scratch).find((name) => /setup.*\.exe$/i.test(name));
	if (!setup) throw new Error("no installer in the package");
	// A few seconds' wait lets this app quit.
	spawn("cmd", ["/C", `ping -n 4 127.0.0.1 >nul & "${join(scratch, setup)}"`], {
		detached: true,
		stdio: "ignore",
		windowsHide: true,
	}).unref();
}

export interface Plan {
	os: Os;
	cpu: string | null;
	executable: string;
	current: string;
}

/**
 * `update-install`: downloads, checks and installs. `restart` is called when the new copy is in place (the app then quits and
 * starts again; on Windows the installer does). An answer comes back only when it did not work: `managed`, `current`, or `error`.
 */
export async function install(source: Source, plan: Plan, restart: (place: Place) => void): Promise<Answer> {
	const name = packageName(plan.os, plan.cpu);
	const release = name && (await latest(source, name));
	if (!release || !newer(release.version, plan.current)) return { state: "current" };
	const place = placeOf(plan.os, plan.executable);
	if (!place) return { state: "managed" };
	const scratch = mkdtempSync(join(tmpdir(), TEMP_PREFIX));
	try {
		const pack = await download(source, release, scratch);
		if (place.kind === "tree") replaceTree(place.path, pack);
		else if (place.kind === "bundle") replaceBundle(place.path, pack, scratch);
		else startInstaller(pack, scratch);
	} catch {
		rmSync(scratch, { recursive: true, force: true });
		return { state: "error" };
	}
	// On Windows the installer still reads from the scratch folder; the others are done with it.
	if (place.kind !== "installer") rmSync(scratch, { recursive: true, force: true });
	restart(place);
	return { state: "installing" };
}
