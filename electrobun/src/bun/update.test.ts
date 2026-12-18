import { afterAll, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { check, download, newer, packageName, placeOf, replaceTree } from "./update";

const root = mkdtempSync(join(tmpdir(), "distributor-test-"));
afterAll(() => rmSync(root, { recursive: true, force: true }));

const tarball = (version: string) => {
	const made = join(root, `made-${version}`, "distributor.app", "bin");
	mkdirSync(made, { recursive: true });
	writeFileSync(join(made, "distributor"), version);
	const pack = join(root, `${version}.tar.gz`);
	spawnSync("tar", ["-czf", pack, "-C", join(root, `made-${version}`), "distributor.app"]);
	return pack;
};

test("versions compare as numbers", () => {
	expect(newer("1.0.25", "1.0.9")).toBe(true);
	expect(newer("2.0.0", "1.9.9")).toBe(true);
	expect(newer("1.0.25", "1.0.25")).toBe(false);
	expect(newer("1.0.9", "1.0.25")).toBe(false);
});

test("packages are named as the release names them", () => {
	expect(packageName("macos", "arm64")).toBe("distributor-ramaputra-macos-arm64-electrobun.dmg");
	expect(packageName("linux", "x64")).toBe("distributor-ramaputra-linux-x64-electrobun.tar.gz");
	expect(packageName("windows", "x64")).toBe("distributor-ramaputra-windows-x64-electrobun-setup.zip");
	expect(packageName("linux", null)).toBeNull();
});

test("the place of the app is read from its executable", () => {
	expect(placeOf("macos", "/Applications/Distributor.app/Contents/MacOS/bun")).toEqual({
		kind: "bundle",
		path: "/Applications/Distributor.app",
	});
	expect(placeOf("macos", "/tmp/bun")).toBeNull();
	expect(placeOf("linux", "/home/u/.local/distributor.app/bin/bun")).toEqual({
		kind: "tree",
		path: "/home/u/.local/distributor.app",
	});
	expect(placeOf("linux", "/usr/bin/bun")).toBeNull();
});

test("a tree is replaced by the unpacked package, and a broken package leaves it as it was", () => {
	const tree = join(root, "local", "distributor.app");
	mkdirSync(join(tree, "bin"), { recursive: true });
	writeFileSync(join(tree, "bin", "distributor"), "old");
	const broken = join(root, "broken.tar.gz");
	writeFileSync(broken, "not a tarball");
	expect(() => replaceTree(tree, broken)).toThrow();
	expect(readFileSync(join(tree, "bin", "distributor"), "utf8")).toBe("old");
	replaceTree(tree, tarball("new"));
	expect(readFileSync(join(tree, "bin", "distributor"), "utf8")).toBe("new");
	expect(existsSync(join(root, "local", ".distributor-update"))).toBe(false);
	expect(existsSync(join(root, "local", ".distributor.app.old"))).toBe(false);
});

test("the manifest says what is available, and a package must match its hash", async () => {
	const pack = tarball("served");
	const name = packageName("linux", "x64") as string;
	const sha256 = new Bun.CryptoHasher("sha256").update(readFileSync(pack)).digest("hex");
	const server = Bun.serve({
		port: 0,
		fetch(request) {
			const path = new URL(request.url).pathname;
			if (path.endsWith("/latest.json")) {
				return Response.json({ version: "1.0.30", assets: { [name]: { sha256 } } });
			}
			return path.endsWith(`/${name}`) ? new Response(Bun.file(pack)) : new Response("", { status: 404 });
		},
	});
	const source = { repo: "o/r", base: `http://127.0.0.1:${server.port}` };
	try {
		expect(await check(source, name, "1.0.28")).toEqual({ state: "available", version: "1.0.30" });
		expect(await check(source, name, "1.0.30")).toEqual({ state: "current" });
		expect(await check({ ...source, base: "http://127.0.0.1:1" }, name, "1.0.28")).toEqual({ state: "error" });
		const folder = mkdtempSync(join(root, "d-"));
		const path = await download(source, { version: "1.0.30", name, sha256 }, folder);
		expect(readFileSync(path).length).toBe(readFileSync(pack).length);
		await expect(download(source, { version: "1.0.30", name, sha256: "0".repeat(64) }, folder)).rejects.toThrow();
	} finally {
		server.stop(true);
	}
});
