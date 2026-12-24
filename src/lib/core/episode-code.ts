/** How an episode is written everywhere in the app, whatever the language: the manager's S01E01. */
const two = (n: number) => String(n).padStart(2, "0");

/** One episode where its season is already said: E01. */
export const episodeNumber = (episode: number) => `E${two(episode)}`;

export const episodeCode = (season: number, episode: number) =>
	`S${two(season)}${episodeNumber(episode)}`;

/** From one episode to another of a season: S01E01–E03. */
export const episodeRange = (season: number, from: number, to: number) =>
	`${episodeCode(season, from)}–${episodeNumber(to)}`;

/** Several episodes of a season: S01E01–E03 when they follow each other, S01E01, E03 otherwise. */
export function episodeList(season: number, episodes: number[]) {
	const [first = 0, ...rest] = [...episodes].sort((a, b) => a - b);
	const last = rest.at(-1);
	if (last !== undefined && rest.every((n, i) => n === first + i + 1))
		return episodeRange(season, first, last);
	return [episodeCode(season, first), ...rest.map(episodeNumber)].join(", ");
}
