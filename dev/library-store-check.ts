// node --import ./dev/controller-check/register.mjs dev/library-store-check.ts
import { deepStrictEqual as deep, strictEqual as eq, ok } from "node:assert";
import type { HomeFeed, Kind, Title, Watch } from "../src/lib/core/types.ts";

const { applyHidden, applyWatch, lib, loadLibrary } = await import(
	"../src/lib/core/library.svelte.ts"
);

const movie = (id: number, size: number): Title => ({
	id,
	title: `Movie ${id}`,
	year: 2000 + id,
	overview: "",
	genres: ["Drama"],
	rating: 7,
	added_at: "2026-11-01T00:00:00Z",
	file_summary: { resolution: "1080p", size },
});
const sizes = [10, 20, 30];
const port = {
	async library(kind: Kind) {
		return kind === "movies" ? sizes.map((s, i) => movie(i + 1, s)) : [];
	},
	async watchState(): Promise<Watch[]> {
		return [
			{ media_id: "m1", movie_id: 1, position_seconds: 5, duration_seconds: 100, watched: false },
		];
	},
	async home(): Promise<HomeFeed> {
		return { featured: [], arrivals: [] };
	},
	async title(): Promise<Title> {
		throw new Error("unused");
	},
};

await loadLibrary({
	...port,
	async library() {
		throw new Error("unauthorized");
	},
});
ok(lib.error?.includes("unauthorized"));
const retry = loadLibrary(port);
eq(lib.error, null);
await retry;

const [movies, watch, feed] = [lib.movies, lib.watch, lib.feed];
const [first, second] = [lib.movies[0], lib.movies[1]];

await loadLibrary(port, true);
eq(lib.movies, movies);
eq(lib.watch, watch);
eq(lib.feed, feed);

sizes[1] = 99;
await loadLibrary(port, true);
ok(lib.movies !== movies);
eq(lib.movies[0], first);
ok(lib.movies[1] !== second);
eq(lib.movies[1]?.file_summary?.size, 99);
eq(lib.watch, watch);

// A load under way when a mark is made here answers with the state from before it.
const row = (media_id: string, watched: boolean, position_seconds = 0): Watch => ({
	media_id,
	series_id: 7,
	position_seconds,
	duration_seconds: 100,
	watched,
});
const marks = () => lib.watch.map((w) => `${w.media_id}:${w.watched}:${w.position_seconds}`);
let server = [row("e1", false, 5), row("e2", false), row("e3", false)];
const reading = (gate?: Promise<void>) => ({
	...port,
	async watchState() {
		const rows = server;
		await gate;
		return rows;
	},
});
await loadLibrary(reading(), true);

let answer = () => {};
const slow = loadLibrary(reading(new Promise((r) => (answer = r))), true);
applyWatch("e2", true);
applyWatch("e4", true, { series_id: 7 });
applyWatch("e1", false);
answer();
await slow;
deep(marks(), ["e4:true:0", "e1:false:0", "e2:true:0", "e3:false:0"]);

// Hidden while a load is under way: the title's newest row, as the server will have it.
const hiding = loadLibrary(reading(new Promise((r) => (answer = r))), true);
applyHidden({ ...row("e3", false), hidden: true });
answer();
await hiding;
eq(lib.watch[0]?.media_id, "e3");
eq(lib.watch[0]?.hidden, true);

// A load that starts after them is the server's word, another device's changes included.
server = [row("e2", false, 40), row("e1", true)];
await loadLibrary(reading(), true);
deep(marks(), ["e2:false:40", "e1:true:0"]);
