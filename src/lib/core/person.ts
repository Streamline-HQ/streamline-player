import type { Person } from "#lib/core/types.ts";
import { dateLocale } from "#lib/core/date-locale.ts";
import { m as i18n } from "#lib/paraglide/messages.js";
import { getLocale } from "#lib/paraglide/runtime.js";

/** A birthday as the provider gave it: a full date written out, a bare year as is. */
export function birthDate(raw: string, locale = getLocale()) {
	const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(raw);
	if (!m) return raw;
	return new Intl.DateTimeFormat(dateLocale(locale), {
		day: "numeric",
		month: "long",
		year: "numeric",
		timeZone: "UTC",
	}).format(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
}

/** What the header lists under the name: born, birthplace. */
export function personFacts(p: Person) {
	return [
		p.birthday ? { k: i18n.person_born(), v: birthDate(p.birthday) } : null,
		p.place_of_birth ? { k: i18n.person_birthplace(), v: p.place_of_birth } : null,
	].filter((f) => f !== null);
}

/** The facts on one line, for the phone and the TV. */
export function bornLine(p: Person) {
	if (!p.birthday) return "";
	const date = birthDate(p.birthday);
	return p.place_of_birth
		? i18n.person_born_in({ date, place: p.place_of_birth })
		: i18n.person_born_on({ date });
}

export type PersonLink = { label: string; href: string; aria: string; path: string };

// Neutral glyphs, not the services' logos: a film strip for TMDB, a star for IMDb, an open book for Wikipedia.
const FILM = "M4 4h16v16H4zM8 4v16M16 4v16M4 9h4M4 15h4M16 9h4M16 15h4";
const STAR = "M12 3.5l2.6 5.3 5.8.8-4.2 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.2-4.1 5.8-.8z";
const BOOK =
	"M2.5 5h6a3.5 3.5 0 0 1 3.5 3.5V20a2.5 2.5 0 0 0-2.5-2.5h-7zM21.5 5h-6A3.5 3.5 0 0 0 12 8.5V20a2.5 2.5 0 0 1 2.5-2.5h7z";

/** The person's pages elsewhere: by the ids the server keeps, else a search by name. */
export function personLinks(p: Person, locale = getLocale()): PersonLink[] {
	const q = encodeURIComponent(p.name);
	return [
		{
			label: "TMDB",
			href: p.tmdb_id
				? `https://www.themoviedb.org/person/${p.tmdb_id}`
				: `https://www.themoviedb.org/search/person?query=${q}`,
			path: FILM,
		},
		{
			label: "IMDb",
			href: p.imdb_id
				? `https://www.imdb.com/name/${encodeURIComponent(p.imdb_id)}/`
				: `https://www.imdb.com/find/?s=nm&q=${q}`,
			path: STAR,
		},
		{
			label: "Wikipedia",
			href: `https://${locale}.wikipedia.org/w/index.php?search=${q}`,
			path: BOOK,
		},
	].map((l) => ({ ...l, aria: i18n.person_link_aria({ name: p.name, site: l.label }) }));
}
