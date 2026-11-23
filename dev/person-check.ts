// node dev/person-check.ts
import { deepStrictEqual as eq } from "node:assert";
import { birthDate, personLinks } from "../src/lib/core/person.ts";
import type { Person } from "../src/lib/core/types.ts";

eq(birthDate("1983-10-19", "en"), "19 October 1983");
eq(birthDate("1983-10-19", "fr"), "19 octobre 1983");
eq(birthDate("1984", "en"), "1984");
eq(birthDate("", "en"), "");

const p = (tmdb_id: number, imdb_id: string): Person => ({
	id: "1",
	name: "Rebecca Ferguson",
	department: "Acting",
	biography: "",
	birthday: "",
	place_of_birth: "",
	tmdb_id,
	imdb_id,
	credits: [],
	known_for: [],
});
eq(
	personLinks(p(933238, "nm0272581"), "fr").map((l) => l.href),
	[
		"https://www.themoviedb.org/person/933238",
		"https://www.imdb.com/name/nm0272581/",
		"https://fr.wikipedia.org/w/index.php?search=Rebecca%20Ferguson",
	],
);
eq(
	personLinks(p(0, ""), "en").map((l) => l.href),
	[
		"https://www.themoviedb.org/search/person?query=Rebecca%20Ferguson",
		"https://www.imdb.com/find/?s=nm&q=Rebecca%20Ferguson",
		"https://en.wikipedia.org/w/index.php?search=Rebecca%20Ferguson",
	],
);
console.log("person-check: ok");
