// node dev/episode-code-check.ts: the one way an episode is written, and no screen or message writing its own.
import { deepStrictEqual as eq } from "node:assert";
import { readdirSync, readFileSync } from "node:fs";
import {
	episodeCode,
	episodeList,
	episodeNumber,
	episodeRange,
} from "../src/lib/core/episode-code.ts";

eq(episodeNumber(1), "E01");
eq(episodeCode(1, 1), "S01E01");
eq(episodeCode(0, 3), "S00E03");
eq(episodeCode(12, 104), "S12E104");
eq(episodeRange(1, 1, 3), "S01E01–E03");
eq(episodeList(2, [8]), "S02E08");
eq(episodeList(2, [9, 8]), "S02E08–E09");
eq(episodeList(2, [10, 8]), "S02E08, E10");
eq(episodeList(2, [8, 9, 11]), "S02E08, E09, E11");

// S{…}, S${…}, E{…} or É{…} outside the formatter is a code built by hand.
const byHand = /(?<![\p{L}$])(S|E|É)\$?\{/u;
const sources = readdirSync("src", { recursive: true, encoding: "utf8" })
	.filter((f) => /\.(svelte|ts)$/.test(f) && !f.includes("paraglide"))
	.map((f) => `src/${f}`)
	.filter((f) => !f.endsWith("core/episode-code.ts"));
const found = [...sources, "messages/en.json", "messages/fr.json"].flatMap((f) =>
	readFileSync(f, "utf8")
		.split("\n")
		.flatMap((line, i) => (byHand.test(line) ? [`${f}:${i + 1}: ${line.trim()}`] : [])),
);
eq(found, []);

console.log("episode-code-check: ok");
