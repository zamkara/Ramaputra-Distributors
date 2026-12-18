import type { ElectrobunConfig } from "electrobun";
import { userAgent, type Os } from "./src/bun/userAgent";

// Everything the app knows of its website and its releases is given when it is built (build.sh), as for the Tauri app
// (`desktop/build.rs`): no URL in the source, and no secret anywhere.
function need(name: string): string {
	const value = process.env[name]?.trim();
	if (!value) throw new Error(`Set ${name}`);
	return value;
}

const site = need("RPD_UPSTREAM_URL").replace(/\/+$/, "");
if (!/^https?:$/.test(new URL(site).protocol)) throw new Error("RPD_UPSTREAM_URL must be an http(s) URL");
const version = need("RPD_VERSION_NAME");
const repo = need("RPD_RELEASE_REPO");
// Only a test of the updater points this elsewhere than GitHub.
const releaseBase = (process.env.RPD_RELEASE_BASE?.trim() || "https://github.com").replace(/\/+$/, "");

const cpu = process.env.ELECTROBUN_ARCH ?? "x64";
// Linux brings CEF (Chromium) rather than rely on the system's WebKitGTK; macOS and Windows use the system's web view
// (WKWebView, WebView2). RPD_ELECTROBUN_CEF=1 brings CEF there too, which is also the only way to set the user agent the
// website reads in its server-rendered HTML (the native web views take none).
const web = (os: Os) => {
	const cef = (process.env.RPD_ELECTROBUN_CEF ?? (os === "linux" ? "1" : "0")) === "1";
	return {
		bundleCEF: cef,
		defaultRenderer: cef ? ("cef" as const) : ("native" as const),
		chromiumFlags: { "user-agent": userAgent(os, cpu, version, true) },
	};
};

export default {
	app: {
		name: "Distributor",
		identifier: "id.co.ramaputra.dms",
		version,
		description: "Distributor Ramaputra",
	},
	build: {
		mainProcess: "bun",
		bun: {
			entrypoint: "src/bun/index.ts",
			// Replaced where `constants.ts` names them.
			define: {
				RPD_UPSTREAM_URL: JSON.stringify(site),
				RPD_RELEASE_REPO: JSON.stringify(repo),
				RPD_RELEASE_BASE: JSON.stringify(releaseBase),
				RPD_VERSION_NAME: JSON.stringify(version),
				RPD_IN_APP_URLS: JSON.stringify(process.env.RPD_IN_APP_URLS?.trim() ?? ""),
			},
		},
		mac: {
			...web("macos"),
			// The whole app in the disk image, as the Tauri build's: the default is a self-extracting stub that unpacks itself
			// into the data folder on first launch, which `update.ts` could not replace in place.
			bundleMode: "expanded",
			// The disk image is made by build.sh, the same as the Tauri build's (same layout and background, no Finder).
			createDmg: false,
			icons: "assets/icon.iconset",
		},
		win: {
			...web("windows"),
			icon: "assets/icon.ico",
			// WebView2 only, and for every origin it loads (the navigation rules leave the site's alone).
			autoGrantPermissions: ["camera", "microphone", "geolocation"],
		},
		linux: { ...web("linux"), icon: "assets/icon.png" },
	},
	// Closing the window quits the app, as in the Tauri build on Windows and Linux.
	runtime: { exitOnLastWindowClosed: true },
	release: { installer: { showProgress: false } },
	scripts: { postWrap: "./scripts/post-wrap.ts" },
} satisfies ElectrobunConfig;
