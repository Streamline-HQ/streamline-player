// node --import ./dev/controller-check/register.mjs dev/update-check.ts
import assert from "node:assert/strict";
import { mock } from "node:test";

mock.timers.enable({ apis: ["setInterval"] });

const { announced, checkNow, dismiss, holdInstall, installNow, next, startUpdates, update } =
	await import("../src/lib/core/update.svelte.ts");
const { counting, finishCountdown } = await import("../src/lib/core/ask.svelte.ts");
const { nowPlaying } = await import("../src/lib/core/playback/now-playing.svelte.ts");
const { prefs } = await import("../src/lib/core/prefs.svelte.ts");

const base = {
	found: true,
	phase: "idle",
	auto: true,
	metered: false,
	playing: false,
	asked: false,
} as const;
assert.equal(next({ ...base, found: false }), "wait");
assert.equal(next(base), "download");
assert.equal(next({ ...base, metered: true }), "wait");
assert.equal(next({ ...base, auto: false }), "wait");
assert.equal(next({ ...base, phase: "downloading" }), "wait");
assert.equal(next({ ...base, phase: "ready" }), "install");
assert.equal(next({ ...base, phase: "ready", playing: true }), "wait");
assert.equal(next({ ...base, phase: "ready", asked: true }), "wait");
assert.equal(next({ ...base, phase: "ready", auto: false }), "wait");
assert.equal(next({ ...base, phase: "failed" }), "wait");

const release = (version: string) => ({
	version,
	url: `https://github.com/Streamline-HQ/streamline-player/releases/download/android-v${version}/streamline-player-${version}.apk`,
	size: 1000,
});
const calls = { check: 0, download: 0, install: 0 };
const fake = {
	found: (): Promise<ReturnType<typeof release> | null> => Promise.resolve(release("0.3.0")),
	downloaded: () => Promise.resolve(),
	metered: false,
	installed: "installing",
	progress: (_p: { bytes: number; size: number }) => {},
	listening: 0,
};
const port = {
	check: () => {
		calls.check++;
		return fake.found();
	},
	download: () => {
		calls.download++;
		return fake.downloaded();
	},
	install: () => {
		calls.install++;
		return Promise.resolve(fake.installed);
	},
	metered: () => Promise.resolve(fake.metered),
	onProgress: (cb: (p: { bytes: number; size: number }) => void) => {
		fake.progress = cb;
		fake.listening++;
		return Promise.resolve(() => void fake.listening--);
	},
};
const settle = () => new Promise((done) => setImmediate(done));
const finds = (version: string) => {
	fake.found = () => Promise.resolve(release(version));
	return checkNow();
};
const playing = { key: "movies/1" } as NonNullable<typeof nowPlaying.launch>;

prefs.autoUpdate = false;
let stop = startUpdates(port, { title: (version) => `to ${version}`, countdown: true });
await settle();
assert.equal(calls.check, 1);
assert.equal(update.found?.version, "0.3.0");
assert.equal(announced(), true);
assert.equal(calls.download, 0);

mock.timers.tick(3_600_000);
await settle();
assert.equal(calls.check, 2);

fake.found = () => Promise.reject("403");
await checkNow();
assert.equal(update.found?.version, "0.3.0");
assert.equal(update.phase, "idle");
assert.equal(announced(), true);

dismiss();
assert.equal(announced(), false);
await finds("0.3.0");
assert.equal(announced(), false);
await finds("0.3.1");
assert.equal(announced(), true);

fake.downloaded = () => Promise.reject("reset");
await installNow();
assert.equal(update.phase, "failed");
assert.equal(calls.install, 0);

fake.found = () => Promise.reject("403");
await checkNow();
assert.equal(update.phase, "failed");

fake.downloaded = () => {
	assert.equal(update.phase, "downloading");
	fake.progress({ bytes: 400, size: 1000 });
	return Promise.resolve();
};
await installNow();
assert.equal(calls.download, 2);
assert.equal(update.bytes, 400);
assert.equal(update.phase, "ready");
assert.equal(calls.install, 1);
assert.equal(counting.spec, null);

prefs.autoUpdate = true;
fake.metered = true;
await finds("0.3.2");
assert.equal(update.phase, "idle");
assert.equal(calls.download, 2);

fake.metered = false;
nowPlaying.launch = playing;
await checkNow();
assert.equal(calls.download, 3);
assert.equal(update.phase, "ready");
assert.equal(counting.spec, null);
assert.equal(calls.install, 1);

nowPlaying.launch = null;
await settle();
assert.equal(counting.spec?.title, "to 0.3.2");
assert.equal(counting.left, 10);
assert.equal(calls.install, 1);
nowPlaying.launch = playing;
finishCountdown(true);
await settle();
assert.equal(calls.install, 1);

nowPlaying.launch = null;
await settle();
finishCountdown(true);
await settle();
assert.equal(calls.install, 2);

stop();
mock.timers.tick(3_600_000);
await settle();
assert.equal(fake.listening, 0);
assert.equal(calls.check, 8);

const unhold = holdInstall();
stop = startUpdates(port, { title: (version) => `to ${version}`, countdown: false });
await settle();
assert.equal(calls.install, 2);
unhold();
await settle();
assert.equal(counting.spec, null);
assert.equal(calls.install, 3);

for (const answer of ["permission", "confirm"]) {
	const before = calls.install;
	fake.installed = answer;
	await finds(`0.4.${before}`);
	assert.equal(update.phase, "ready");
	assert.equal(calls.install, before + 1);
	mock.timers.tick(3_600_000);
	await settle();
	nowPlaying.launch = playing;
	await settle();
	nowPlaying.launch = null;
	await settle();
	assert.equal(calls.install, before + 1);
	await installNow();
	assert.equal(calls.install, before + 2);
}
stop();

prefs.autoUpdate = true;
fake.installed = "confirm";
stop = startUpdates(port, { title: (version) => `to ${version}`, countdown: true });
await settle();
await finds("0.5.0");
assert.equal(counting.spec?.title, "to 0.5.0");
const taps = calls.install;
await Promise.all([installNow(), installNow()]);
assert.equal(calls.install, taps + 1);
finishCountdown(true);
await settle();
assert.equal(calls.install, taps + 1);
stop();

console.log("update-check: ok");
