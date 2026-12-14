import { countdown, counting } from "#lib/core/ask.svelte.ts";
import { nowPlaying } from "#lib/core/playback/now-playing.svelte.ts";
import { prefs } from "#lib/core/prefs.svelte.ts";

export type Update = { version: string; url: string; size: number };
export type UpdatePort = {
	check(): Promise<Update | null>;
	download(): Promise<void>;
	install(): Promise<string>;
	metered(): Promise<boolean>;
	onProgress(cb: (p: { bytes: number; size: number }) => void): Promise<() => void>;
};
type Phase = "idle" | "downloading" | "ready" | "failed";
export type Step = "wait" | "download" | "install";

const CHECK_MS = 3_600_000;
const COUNTDOWN_S = 10;

export const update = $state<{
	found: Update | null;
	phase: Phase;
	bytes: number;
	dismissed: string | null;
}>({ found: null, phase: "idle", bytes: 0, dismissed: null });

let run: {
	port: UpdatePort;
	opts: { title: (version: string) => string; countdown: boolean };
} | null = null;
let held = $state(0);
// The version whose install ended on a system screen: the "install unknown apps" setting, or the
// confirmation. Trying again by itself would reopen that screen every hour.
let asked: string | null = null;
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
}): Step {
	if (!s.found || !s.auto) return "wait";
	if (s.phase === "idle") return s.metered ? "wait" : "download";
	if (s.phase === "ready") return s.playing || s.asked ? "wait" : "install";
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

async function install(port: UpdatePort, version: string) {
	if (installing) return;
	installing = true;
	try {
		if ((await port.install()) !== "installing") asked = version;
	} catch {
		update.phase = "failed";
	} finally {
		installing = false;
	}
}

async function act() {
	if (!run) return;
	const { port, opts } = run;
	// A link that cannot be read counts as metered: no download nobody asked for.
	const metered = await port.metered().catch(() => true);
	const found = update.found;
	const step = next({
		found: found !== null,
		phase: update.phase,
		auto: prefs.autoUpdate,
		metered,
		playing: playing(),
		asked: found?.version === asked,
	});
	if (step === "download") {
		await download(port);
		await act();
	} else if (step === "install" && found) {
		if (!opts.countdown) await install(port, found.version);
		// The countdown is shared: one already running, a server restart's included, is left alone.
		else if (!counting.spec)
			countdown({
				title: opts.title(found.version),
				seconds: COUNTDOWN_S,
				note: "",
				// Playback can start during the countdown, and installing kills the process. So can
				// a tap on Install, which already took this version to the system.
				ondone: () => {
					if (!playing() && asked !== found.version) install(port, found.version);
				},
			});
	}
}

export function startUpdates(port: UpdatePort, opts: NonNullable<typeof run>["opts"]): () => void {
	run = { port, opts };
	const offProgress = port.onProgress((p) => {
		update.bytes = p.bytes;
	});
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
		offProgress.then((off) => off());
		run = null;
	};
}

export async function checkNow(): Promise<void> {
	if (!run) return;
	let found: Update | null;
	try {
		found = await run.port.check();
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
	if (update.phase !== "ready") await download(run.port);
	if (update.phase === "ready") await install(run.port, update.found.version);
}

export function dismiss(): void {
	update.dismissed = update.found?.version ?? null;
}

export const announced = () => update.found !== null && update.found.version !== update.dismissed;
