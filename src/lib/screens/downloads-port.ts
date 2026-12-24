import type { AskPort } from "#lib/core/download-ask.svelte.ts";
import type { DownloadsPort } from "#lib/core/downloads.svelte.ts";
import {
	decisions,
	downloadStorage,
	downloads,
	onDownloads,
	playbackPort,
	removeDownloads,
	retryDownload,
	startDownloads,
} from "#platform";

export const downloadsPort: DownloadsPort = {
	downloads,
	onDownloads,
	startDownloads,
	removeDownloads,
	retryDownload,
	downloadStorage,
};

export const askPort: AskPort = {
	downloads: downloadsPort,
	tracks: (mediaId) => playbackPort.mediaTracks(mediaId),
	// Without the file's bit rate the picker still opens, and says the video's size is unknown.
	rates: (mediaId) =>
		decisions(mediaId, [{}]).then(
			(r) => ({
				minutes: (r.duration ?? 0) / 60,
				file: r.bit_rate,
				video: r.video_bit_rate ?? 0,
				codec: r.transcode_codec ?? "",
			}),
			() => ({ minutes: 0, file: 0, video: 0, codec: "" }),
		),
	capabilities: () => playbackPort.capabilities(),
};
