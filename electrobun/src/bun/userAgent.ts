// The user agent the website reads to know it runs in the desktop app (`desktopAgent` in the web repo's `app/utils/push.ts`),
// one place for the config (CEF takes it as a switch) and the app (the native web views cannot take one).

export type Os = "macos" | "windows" | "linux";

/** The system's own, as its web view says it: claiming another system's would make the page assume its keys and ways. */
export function userAgent(os: Os, cpu: string, version: string, chromium: boolean): string {
	let system: string;
	if (chromium) {
		// CEF: Chromium, whichever system it runs on (147 is the version Electrobun 2.0.8 bundles).
		const platform =
			os === "macos"
				? "Macintosh; Intel Mac OS X 10_15_7"
				: os === "windows"
					? "Windows NT 10.0; Win64; x64"
					: `X11; Linux ${cpu === "arm64" ? "aarch64" : "x86_64"}`;
		system = `Mozilla/5.0 (${platform}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36`;
	} else if (os === "macos") {
		system =
			"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
	} else if (os === "windows") {
		system =
			"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
	} else {
		system = `Mozilla/5.0 (X11; Linux ${cpu === "arm64" ? "aarch64" : "x86_64"}) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15`;
	}
	// No `DistributorMaterial`: the see-through window is Tauri-only on macOS, so the page keeps its own base colours here.
	return `${system} DistributorDesktop/${version}`;
}
