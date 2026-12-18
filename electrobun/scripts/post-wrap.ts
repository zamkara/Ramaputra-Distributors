// Electrobun's Info.plist has no place for the macOS privacy descriptions, and without them the system refuses the camera, the
// microphone and the location to the page. They are the Tauri app's own (`desktop/Info.plist`), added here so they stay one list.
import { readFileSync } from "node:fs";
import { join } from "node:path";

if (process.env.ELECTROBUN_OS === "macos") {
	const bundle = process.env.ELECTROBUN_WRAPPER_BUNDLE_PATH;
	if (!bundle) throw new Error("This hook requires the app bundle");
	const plist = join(bundle, "Contents", "Info.plist");
	const source = readFileSync(join(process.cwd(), "..", "desktop", "Info.plist"), "utf8");
	for (const [, key, text] of source.matchAll(/<key>(NS\w+UsageDescription)<\/key>\s*<string>([^<]*)<\/string>/g)) {
		const set = Bun.spawnSync(["/usr/libexec/PlistBuddy", "-c", `Add :${key} string ${text}`, plist]);
		if (!set.success) throw new Error(`Could not add ${key}: ${set.stderr.toString()}`);
	}
}
