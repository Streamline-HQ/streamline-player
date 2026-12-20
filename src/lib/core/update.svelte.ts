import { nowPlaying } from "#lib/core/playback/now-playing.svelte.ts";
import { prefs } from "#lib/core/prefs.svelte.ts";

export type Update = { version: string; url: string; size: number };
export type UpdatePort = {
	check(): Promise<Update | null>;
	download(): Promise<void>;
	/** `silent`: only if the system asks the user nothing, and no system screen opens otherwise. */
	install(silent: boolean): Promise<string>;
	metered(): Promise<boolean>;
	/** Whether the app is out of sight, and a callback for each time it gets there. */
	away(): boolean;
	onAway(cb: () => void): () => void;
	onProgress(cb: (p: { bytes: number; size: number }) => void): Promise<() => void>;
};
type Phase = "idle" | "downloading" | "ready" | "failed";
export type Step = "wait" | "download" | "install";

const CHECK_MS = 3_600_000;

export const update = $state<{
	found: Update | null;
	phase: Phase;
	bytes: number;
	dismissed: string | null;
	/** The version the system would not install without the user: only Install takes it further. */
	asked: string | null;
}>({ found: null, phase: "idle", bytes: 0, dismissed: null, asked: null });

let run: UpdatePort | null = null;
let held = $state(0);
let installing = false;

const playing = () => nowPlaying.launch !== null || held > 0;

/** For a player that runs outside `nowPlaying`: no automatic install until the returned function is called. */
export function holdInstall(): () => void {
	held++;
	return () => {
		held--;
	};
}

/** What automatic updates do next; an update the user asked for skips this. */
export function next(s: {
	found: boolean;
	phase: Phase;
	auto: boolean;
	metered: boolean;
	playing: boolean;
	asked: boolean;
	away: boolean;
}): Step {
	if (!s.found || !s.auto) return "wait";
	if (s.phase === "idle") return s.metered ? "wait" : "download";
	// Installing kills the process: never under the eyes of someone using the app.
	if (s.phase === "ready") return s.away && !s.playing && !s.asked ? "install" : "wait";
	return "wait";
}

async function download(port: UpdatePort) {
	update.phase = "downloading";
	update.bytes = 0;
	try {
		await port.download();
		update.phase = "ready";
	} catch {
		update.phase = "failed";
	}
}

async function install(port: UpdatePort, version: string, silent: boolean) {
	if (installing) return;
	installing = true;
	try {
		if ((await port.install(silent)) !== "installing") update.asked = version;
	} catch {
		update.phase = "failed";
	} finally {
		installing = false;
	}
}

async function act() {
	const port = run;
	if (!port) return;
	// A link that cannot be read counts as metered: no download nobody asked for.
	const metered = await port.metered().catch(() => true);
	const found = update.found;
	const step = next({
		found: found !== null,
		phase: update.phase,
		auto: prefs.autoUpdate,
		metered,
		playing: playing(),
		asked: found?.version === update.asked,
		away: port.away(),
	});
	if (step === "download") {
		await download(port);
		await act();
	} else if (step === "install" && found) await install(port, found.version, true);
}

export function startUpdates(port: UpdatePort): () => void {
	run = port;
	const offProgress = port.onProgress((p) => {
		update.bytes = p.bytes;
	});
	const offAway = port.onAway(act);
	const timer = setInterval(checkNow, CHECK_MS);
	let wasPlaying = false;
	const unwatch = $effect.root(() => {
		// Only `playing` is tracked: `act` reads the rest of the state after its first await.
		$effect(() => {
			const now = playing();
			if (wasPlaying && !now) act();
			wasPlaying = now;
		});
	});
	checkNow();
	return () => {
		clearInterval(timer);
		unwatch();
		offAway();
		offProgress.then((off) => off());
		run = null;
	};
}

export async function checkNow(): Promise<void> {
	if (!run) return;
	let found: Update | null;
	try {
		found = await run.check();
	} catch {
		// Silent: what was found stays, and the next check is an hour away.
		return;
	}
	// The download under way is the one Rust goes on writing; the next check catches up.
	if (update.phase === "downloading") return;
	if (found?.version !== update.found?.version) {
		update.phase = "idle";
		update.bytes = 0;
	}
	update.found = found;
	await act();
}

export async function installNow(): Promise<void> {
	if (!run || !update.found || update.phase === "downloading") return;
	if (update.phase !== "ready") await download(run);
	if (update.phase === "ready") await install(run, update.found.version, false);
}

export function dismiss(): void {
	update.dismissed = update.found?.version ?? null;
}

export const announced = () => update.found !== null && update.found.version !== update.dismissed;
