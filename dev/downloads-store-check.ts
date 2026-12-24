// node --import ./dev/controller-check/register.mjs dev/downloads-store-check.ts
import { strictEqual as eq, deepStrictEqual as same } from "node:assert";
import { mock } from "node:test";
import type { DownloadEntry, DownloadsEvent } from "../src/lib/core/types.ts";

const {
	anyActive,
	dl,
	entry,
	initDownloads,
	refreshStorage,
	remove,
	resetDownloads,
	retry,
	start,
} = await import("../src/lib/core/downloads.svelte.ts");
const { asking, confirmPick, request } = await import("../src/lib/core/download-ask.svelte.ts");
const { activeToast } = await import("../src/lib/core/toast.svelte.ts");
const { net, reportUnreachable, watchOnline } = await import("../src/lib/core/online.svelte.ts");

const row = (key: string, state: DownloadEntry["state"]) =>
	({ key, state, progress: 0, bytes: 0, size: 1 }) as unknown as DownloadEntry;

function port(initial: DownloadEntry[]) {
	const p = {
		loads: 0,
		listeners: [] as ((e: DownloadsEvent) => void)[],
		calls: [] as unknown[][],
		async downloads() {
			p.loads++;
			return initial;
		},
		async onDownloads(cb: (e: DownloadsEvent) => void) {
			p.listeners.push(cb);
			return () => {
				p.listeners = p.listeners.filter((l) => l !== cb);
			};
		},
		async startDownloads(...a: unknown[]) {
			p.calls.push(["start", ...a]);
		},
		async removeDownloads(...a: unknown[]) {
			p.calls.push(["remove", ...a]);
		},
		async retryDownload(...a: unknown[]) {
			p.calls.push(["retry", ...a]);
		},
		async downloadStorage() {
			return { used: 1, other: 2, free: 3 };
		},
		emit(items: DownloadEntry[], rate = 0) {
			for (const l of p.listeners) l({ items, rate });
		},
	};
	return p;
}

const p = port([row("a", "done"), row("b", "downloading")]);
const done: string[] = [];
const stop = await initDownloads(p, (e) => done.push(e.key));
eq(p.loads, 1);
eq(dl.loaded, true);
eq(dl.items.length, 2);
eq(entry("b")?.state, "downloading");
eq(entry("zz"), undefined);
same(done, []);

p.emit([row("a", "done"), row("b", "done")], 2e6);
same(done, ["b"]);
eq(dl.rate, 2e6);
p.emit([row("a", "done"), row("b", "done"), row("c", "queued")]);
same(done, ["b"]);
p.emit([row("a", "done"), row("b", "done"), row("c", "done")]);
same(done, ["b", "c"]);

eq(anyActive(), false);
for (const s of ["queued", "preparing", "downloading", "waiting"] as const) {
	p.emit([row("a", "done"), row("x", s)]);
	eq(anyActive(), true, s);
}
p.emit([row("a", "done"), row("x", "failed")]);
eq(anyActive(), false);

await start(p, [{ key: "k" } as never], { caps: 1 });
await remove(p, ["a", "b"]);
await retry(p, "x");
same(p.calls, [
	["start", [{ key: "k" }], { caps: 1 }],
	["remove", ["a", "b"]],
	["retry", "x"],
]);

await refreshStorage(p);
same(dl.storage, { used: 1, other: 2, free: 3 });
stop();
eq(p.listeners.length, 0);

resetDownloads();
const late = port([row("a", "downloading")]);
await initDownloads(late, (e) => done.push(`late-${e.key}`));
late.emit([row("a", "done")]);
eq(done.at(-1), "late-a");

const handlers = new Map<string, () => void>();
Object.assign(globalThis, {
	addEventListener: (n: string, f: () => void) => handlers.set(n, f),
	removeEventListener: (n: string) => handlers.delete(n),
});
mock.timers.enable({ apis: ["setTimeout"] });
const flush = () => new Promise<void>((r) => setImmediate(r));
let up = false;
let asked = 0;
const changes: boolean[] = [];
const off = watchOnline(
	{
		reachable: async () => {
			asked++;
			return up;
		},
	},
	(o) => changes.push(o),
);
await flush();
same(changes, [false]);
eq(net.online, false);
eq(asked, 1);
mock.timers.tick(5000);
await flush();
eq(asked, 2);
same(changes, [false]);
up = true;
mock.timers.tick(5000);
await flush();
same(changes, [false, true]);
eq(net.online, true);
mock.timers.tick(20000);
await flush();
eq(asked, 3);

up = false;
reportUnreachable();
await flush();
same(changes, [false, true, false]);
eq(asked, 4);
up = true;
handlers.get("online")?.();
await flush();
same(changes, [false, true, false, true]);

off();
eq(handlers.size, 0);
reportUnreachable();
await flush();
eq(asked, 5);
// The sheet sizes the first file by its own runtime, and the others by the catalogue's when it has one.
{
	const item = (key: string, minutes: number) => ({
		key,
		mediaId: key,
		label: key,
		minutes,
		watched: false,
		meta: { kind: "series", title_id: 1, season: 1, episode: 1 } as DownloadEntry["meta"],
	});
	const ask = (minutes: number, file: number) => ({
		downloads: port([]),
		tracks: async () => ({
			preparing: false,
			container: "mkv",
			video: null,
			chapters: [],
			markers: { intro: null, credits: [] },
			audio: [{ index: 1, codec: "eac3", channels: 6, language: "eng", default: true }],
			subtitles: [],
			fonts: [],
			trickplay: null,
		}),
		rates: async () => ({ minutes, file, video: 0, codec: "" }),
		capabilities: async () => ({}),
	});
	const items = [item("a", 52), item("b", 50), item("c", 0)];
	await request(ask(57, 3e6), items, "Season 1");
	same(
		asking.pick?.items.map((it) => it.minutes),
		[57, 50, 57],
	);
	eq(asking.pick?.video.rate, 3e6 - 640_000);
	await request(ask(0, 0), items, "Season 1");
	same(
		asking.pick?.items.map((it) => it.minutes),
		[52, 50, 0],
	);
	eq(asking.pick?.video.rate, 0);
	asking.pick = null;

	// What is queued carries the estimate, or 0 when the video's size is unknown: never the tracks passed off as the whole.
	const started = async (file: number) => {
		const p = { ...ask(60, file), downloads: port([]) };
		await request(p, items.slice(0, 2), "Season 1");
		await confirmPick();
		const [call] = p.downloads.calls as [string, { size: number }[]][];
		return [call?.[1].map((r) => r.size), activeToast()?.title];
	};
	same(await started(3e6), [[1_350_000_000, 1_125_000_000], "Downloading 2 episodes · 2.5 GB"]);
	same(await started(0), [[0, 0], "Downloading 2 episodes · 528 MB + video"]);
}

console.log("downloads-store-check: ok");
