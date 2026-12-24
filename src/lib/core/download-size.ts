import type { AudioTrack, SubTrack } from "#lib/core/playback/port.ts";
import type { DownloadQuality } from "#lib/core/types.ts";

const CONVERTED_RATE = 640_000;
const IMAGE_SUB_BYTES = 30e6;
const TEXT_SUB_BYTES = 60e3;
const VIDEO_CAP: Record<DownloadQuality, number> = {
	original: Number.POSITIVE_INFINITY,
	"1080p": 8_000_000,
	"720p": 4_000_000,
};
const HEIGHT_CAP: Record<DownloadQuality, number> = {
	original: Number.POSITIVE_INFINITY,
	"1080p": 1080,
	"720p": 720,
};
/**
 * The engine's `MIN_BITRATE_AT_1080P` and `MIN_H264_BITRATE_AT_1080P`: under them a downscale of a
 * compressed source falls apart.
 */
const MIN_RATE_AT_1080P = 4_000_000;
const MIN_H264_RATE_AT_1080P = 8_000_000;
const PIXELS_1080P = 1920 * 1080;

const IMAGE_SUBS = /pgs|dvd|dvb|vobsub|xsub/i;
export const isImageSub = (codec: string) => IMAGE_SUBS.test(codec);

/** Bit/s of an audio track the file gives no rate for: the design's `audioGb`, with EAC3 standing in for Atmos. */
export function audioRate(codec: string, _channels: number) {
	if (/truehd/i.test(codec)) return 4_600_000;
	if (/dts/i.test(codec)) return 3_400_000;
	if (/^e?ac-?3$/i.test(codec)) return CONVERTED_RATE;
	return 192_000;
}

const trackRate = (t: AudioTrack) => t.bit_rate || audioRate(t.codec, t.channels);

/** Whether the server re-encodes this audio at this quality. */
export const converts = (codec: string, q: DownloadQuality) =>
	q !== "original" && !/^(aac|e?ac-?3)$/i.test(codec);

const bytesOver = (rate: number, minutes: number) => (rate * (minutes * 60)) / 8;

/** Bytes of one audio track over the runtime, as the download carries it. */
export const audioBytes = (t: AudioTrack, q: DownloadQuality, minutes: number) =>
	bytesOver(converts(t.codec, q) ? CONVERTED_RATE : trackRate(t), minutes);

/** Bytes of one subtitle over `files` files of `minutes` in all, each at a flat guess when the file gives no rate. */
export const subBytes = (s: SubTrack, minutes: number, files = 1) =>
	s.bit_rate
		? bytesOver(s.bit_rate, minutes)
		: files * (isImageSub(s.codec) ? IMAGE_SUB_BYTES : TEXT_SUB_BYTES);

/** Under this a video rate left over from guessed audio rates says the guesses are wrong, not the video small. */
const LEAST_LEFT_OVER = 1_000_000;

/** Whether a download this size is not worth a conversion: within a tenth of the original's. */
export const savesNothing = (size: number, original: number) => size >= original * 0.9;

/**
 * Bit/s of the file's video: what the engine reports, else the file's rate without its audio
 * tracks, each at its own rate or the one `audioRate` guesses. 0 when those say nothing: no size
 * is then drawn for the video.
 */
export function videoRate(rates: { file: number; video: number }, audio: AudioTrack[]) {
	if (rates.video > 0) return rates.video;
	const own = audio.reduce((n, t) => n + trackRate(t), 0);
	const left = rates.file - own;
	return left >= (audio.every((t) => t.bit_rate) ? 1 : LEAST_LEFT_OVER) ? left : 0;
}

/** Whether this quality makes the picture smaller: a source within its lines keeps its own. */
export const downscales = (q: DownloadQuality, source: { height: number }) =>
	source.height > HEIGHT_CAP[q];

/**
 * Bit/s of the video a quality downloads, as the engine sizes a transcode: the source's rate
 * scaled by the pixels kept, not under its minimum for that picture, then the quality's cap. The
 * minimum depends on `codec`, the one the engine would encode in: H.264 needs twice what HEVC and
 * AV1 do. Unknown, it is read as one of those two.
 */
export function qualityRate(
	quality: DownloadQuality,
	rate: number,
	source?: { width: number; height: number } | null,
	codec = "",
) {
	if (!source || !downscales(quality, source)) return Math.min(rate, VIDEO_CAP[quality]);
	const kept = (HEIGHT_CAP[quality] / source.height) ** 2;
	const min = codec === "h264" ? MIN_H264_RATE_AT_1080P : MIN_RATE_AT_1080P;
	const floor = (min * source.width * source.height * kept) / PIXELS_1080P;
	return Math.min(Math.max(rate * kept, Math.min(floor, rate)), VIDEO_CAP[quality]);
}

/** Bytes of each part and of what is picked. With no `videoRate`, `video` is 0 and `total` leaves it out. */
export function estimate(i: {
	quality: DownloadQuality;
	/** 0 when unknown. */
	videoRate: number;
	source?: { width: number; height: number } | null;
	/** The codec a transcode comes out in, where the engine says. */
	codec?: string;
	minutes: number;
	audio: AudioTrack[];
	picked: number[];
	subs: SubTrack[];
	pickedSubs: number[];
	/** How many files `minutes` covers. */
	files?: number;
}) {
	const video = bytesOver(qualityRate(i.quality, i.videoRate, i.source, i.codec), i.minutes);
	const audioOf = (t: AudioTrack) => audioBytes(t, i.quality, i.minutes);
	const subOf = (s: SubTrack) => subBytes(s, i.minutes, i.files);
	const sum = <T extends { index: number }>(list: T[], on: number[], size: (t: T) => number) =>
		list.reduce((n, t) => n + (on.includes(t.index) ? size(t) : 0), 0);
	return {
		video,
		audio: i.audio.map(audioOf),
		subs: i.subs.map(subOf),
		total: video + sum(i.audio, i.picked, audioOf) + sum(i.subs, i.pickedSubs, subOf),
	};
}

export function sizeText(bytes: number) {
	if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
	if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
	return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
}
