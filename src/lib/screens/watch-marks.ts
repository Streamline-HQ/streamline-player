import { episodeState } from "#lib/core/detail.ts";
import { episodeNumber } from "#lib/core/episode-code.ts";
import { applyWatch, lib } from "#lib/core/library.svelte.ts";
import { toast } from "#lib/core/toast.svelte.ts";
import type { Episode } from "#lib/core/types.ts";
import { m as i18n } from "#lib/paraglide/messages.js";
import { setWatched } from "#platform";

export type MarkTarget = {
	media: string;
	ref: { movie_id?: number; series_id?: number; season?: number; episode_id?: number };
};
export type WatchMark = { watched: boolean; label: string; onclick: () => void };

export const episodeTarget = (series: number, season: number, e: Episode): MarkTarget => ({
	media: e.media_file_id,
	ref: { series_id: series, season, episode_id: e.id },
});

/**
 * Marks files watched or unwatched, toasting `message` once the server took them all. Each file it
 * took shows at once, so a season half refused reads as what the server holds.
 */
export async function mark(targets: MarkTarget[], to: boolean, message: string) {
	const answers = await Promise.allSettled(targets.map((x) => setWatched(x.media, to)));
	targets.forEach((x, i) => {
		if (answers[i]?.status === "fulfilled") applyWatch(x.media, to, x.ref);
	});
	if (answers.every((a) => a.status === "fulfilled")) toast(message);
}

/** The control that marks one episode. */
export function episodeMark(series: number, season: number, e: Episode): WatchMark {
	const watched = episodeState(e, lib.watch) === "watched";
	const code = episodeNumber(e.number);
	return {
		watched,
		label: watched
			? i18n.detail_mark_episode_unwatched({ code })
			: i18n.detail_mark_episode_watched({ code }),
		onclick: () =>
			mark(
				[episodeTarget(series, season, e)],
				!watched,
				watched
					? i18n.detail_episode_marked_unwatched({ code })
					: i18n.detail_episode_marked_watched({ code }),
			),
	};
}

/** The control that marks a whole season, watched once every one of its episodes is. */
export function seasonMark(series: number, season: number, eps: Episode[]): WatchMark {
	const watched = eps.length > 0 && eps.every((e) => episodeState(e, lib.watch) === "watched");
	return {
		watched,
		label: watched
			? i18n.detail_mark_season_unwatched({ n: season })
			: i18n.detail_mark_season_watched({ n: season }),
		onclick: () =>
			mark(
				eps.map((e) => episodeTarget(series, season, e)),
				!watched,
				watched
					? i18n.detail_season_marked_unwatched({ n: season })
					: i18n.detail_season_marked_watched({ n: season }),
			),
	};
}
