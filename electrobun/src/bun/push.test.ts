import { afterAll, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// A home of its own, before `system.ts` is read: nothing of the person's is touched.
const home = mkdtempSync(join(tmpdir(), "distributor-home-"));
process.env.HOME = home;
process.env.XDG_DATA_HOME = join(home, "data");
process.env.APPDATA = join(home, "data");
const { clear, installationId, poll, save } = await import("./push");
const { dataDir } = await import("./system");
afterAll(() => rmSync(home, { recursive: true, force: true }));

test("the installation id is kept", () => {
	expect(installationId()).toBe(installationId());
});

test("a token is kept private, and only a device token is taken", () => {
	save(7, "not-a-token", 5, null);
	expect(existsSync(join(dataDir() as string, "push.json"))).toBe(false);
	save(7, "dpt_abc", 5, null);
	const path = join(dataDir() as string, "push.json");
	expect(JSON.parse(readFileSync(path, "utf8"))).toEqual({ account: 7, token: "dpt_abc", cursor: 5 });
	if (process.platform !== "win32") expect(statSync(path).mode & 0o777).toBe(0o600);
});

test("the worker shows what is new once, moves its place, and signing out removes the token", async () => {
	let calls = 0;
	const server = Bun.serve({
		port: 0,
		fetch(request) {
			const url = new URL(request.url);
			expect(request.headers.get("x-device-token")).toBe("dpt_abc");
			calls++;
			if (url.searchParams.get("after_id") === "5") {
				return Response.json({ data: { items: [{ title: "T", body: "B" }], latest_id: 9, has_more: false } });
			}
			return Response.json({ data: { items: [], latest_id: 9, has_more: false } });
		},
	});
	const shown: string[] = [];
	try {
		const site = `http://127.0.0.1:${server.port}`;
		await poll(site, (title, body) => shown.push(`${title}/${body}`));
		await poll(site, (title, body) => shown.push(`${title}/${body}`));
		expect(shown).toEqual(["T/B"]);
		expect(JSON.parse(readFileSync(join(dataDir() as string, "push.json"), "utf8")).cursor).toBe(9);
		// Another worker holds the lock: this one waits.
		writeFileSync(join(dataDir() as string, "worker.lock"), String(process.ppid));
		const before = calls;
		await poll(site, () => {});
		expect(calls).toBe(before);
		clear();
		expect(existsSync(join(dataDir() as string, "push.json"))).toBe(false);
	} finally {
		server.stop(true);
	}
});

test("a refused token is forgotten", async () => {
	save(7, "dpt_abc", 1, null);
	rmSync(join(dataDir() as string, "worker.lock"), { force: true });
	const server = Bun.serve({ port: 0, fetch: () => new Response("", { status: 401 }) });
	try {
		await poll(`http://127.0.0.1:${server.port}`, () => {});
		expect(existsSync(join(dataDir() as string, "push.json"))).toBe(false);
	} finally {
		server.stop(true);
	}
});
