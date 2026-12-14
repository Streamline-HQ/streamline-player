// node --import ./dev/controller-check/register.mjs dev/controller-check/check.mjs
import { strictEqual as eq } from "node:assert";

const { Playback } = await import("../../src/lib/core/playback/playback.svelte.ts");
const { prefs } = await import("../../src/lib/core/prefs.svelte.ts");

const flush = async () => {
	for (let i = 0; i < 30; i++) await new Promise((r) => setImmediate(r));
};
const session = {
	session_id: "s1",
	mode: "direct",
	url: "http://e/x",
	bandwidth: 8e6,
	video: { action: "copy", codec: "h264", width: 1920, height: 1080, hdr: "sdr" },
	audio: { action: "copy", codec: "aac", channels: 2 },
	video_reasons: [],
	audio_reasons: [],
	hw: "",
};
const tracks = (markers) => ({
	preparing: false,
	container: "mkv",
	video: null,
	chapters: [],
	markers,
	audio: [{ index: 0, codec: "aac", channels: 2, language: "eng", default: true }],
	subtitles: [],
	fonts: [],
	trickplay: null,
});

// Back while media_tracks is in flight: when it lands, the unmounted player must not auto-play or auto-skip.
async function backDuringTracks(item, markers) {
	let release;
	const pending = new Promise((r) => {
		release = r;
	});
	const log = [];
	const port = {
		playerName: "mpv",
		command: async (cmd) => {
			log.push(cmd);
			return cmd === "stats" ? {} : null;
		},
		on: async () => () => {},
		capabilities: async () => ({}),
		decisions: async () => ({ bit_rate: 8e6, decisions: [] }),
		network: async () => "home",
		serverHost: async () => "host",
		startSession: async () => session,
		patchSession: async () => session,
		sessionInfo: async () => ({ speed: null }),
		stopSession: async () => {},
		heartbeat: async () => {},
		mediaTracks: () => pending,
		mediaText: async () => "",
	};
	const pb = new Playback(port, { mediaId: "m", titleName: "T", anime: false, ...item });
	const end = pb.begin();
	await flush();
	await pb.exit();
	end();
	const before = log.length;
	release(tracks(markers));
	await flush();
	return log.slice(before);
}

let ended = 0;
await backDuringTracks({ start: 150, onEnd: () => ended++ }, { intro: null, credits: [[100, 1400]] });
eq(ended, 0, "autoplay fired after the viewer left");

prefs.autoSkip = true;
eq(
	(await backDuringTracks({ start: 5 }, { intro: [0, 90], credits: [] })).includes("seek"),
	false,
	"intro auto-skip seeked a stopped player",
);

// A viewer who seeks into the intro stays there: the auto-skip is for an intro playback runs into.
{
	const log = [];
	const port = {
		playerName: "mpv",
		command: async (cmd) => {
			log.push(cmd);
			return cmd === "stats" ? {} : null;
		},
		on: async () => () => {},
		capabilities: async () => ({}),
		decisions: async () => ({ bit_rate: 8e6, decisions: [] }),
		network: async () => "home",
		serverHost: async () => "host",
		startSession: async () => session,
		patchSession: async () => session,
		sessionInfo: async () => ({ speed: null }),
		stopSession: async () => {},
		heartbeat: async () => {},
		mediaTracks: async () => tracks({ intro: [0, 90], credits: [] }),
		mediaText: async () => "",
	};
	const pb = new Playback(port, { mediaId: "m", titleName: "T", anime: false, start: 200 });
	const end = pb.begin();
	await flush();
	const before = log.length;
	pb.seekTo(40);
	await flush();
	eq(log.slice(before).filter((c) => c === "seek").length, 1, "a seek into the intro was skipped past");
	await pb.exit();
	end();
}

const creditsPort = (credits) => ({
	playerName: "mpv",
	command: async (cmd) => (cmd === "stats" ? {} : null),
	on: async () => () => {},
	capabilities: async () => ({}),
	decisions: async () => ({ bit_rate: 8e6, decisions: [] }),
	network: async () => "home",
	serverHost: async () => "host",
	startSession: async () => session,
	patchSession: async () => session,
	sessionInfo: async () => ({ speed: null }),
	stopSession: async () => {},
	heartbeat: async () => {},
	mediaTracks: async () => tracks({ intro: null, credits }),
	mediaText: async () => "",
});

// Two stretches of credits with a scene between them, and a stinger after the last: skip lands on each scene, and
// up next waits for the very end.
{
	let finished = 0;
	const item = { mediaId: "m", titleName: "T", anime: false, start: 0, onEnd: () => {} };
	const pb = new Playback(creditsPort([[100, 200], [260, 400]]), item, { ended: () => finished++ });
	const end = pb.begin();
	await flush();
	pb.duration = 420;

	pb.position = 150;
	eq(pb.creditsOn, true, "no skip button inside the first credits");
	eq(pb.upNextOn, false, "up next showed over a scene still to come");
	pb.skip();
	eq(pb.position, 200, "skip did not land on the scene after the first credits");

	pb.position = 230;
	eq(pb.creditsOn, false, "the scene between the credits counted as credits");

	pb.position = 300;
	pb.skip();
	eq(pb.position, 400, "skip passed the stinger after the last credits");
	eq(finished, 0, "skip ended the title before its stinger");
	eq(pb.creditsAt, 410, "up next did not fall back to the very end");
	await pb.exit();
	end();
}

// Credits that run to the end: up next starts with them, and skip finishes the title.
{
	let finished = 0;
	const item = { mediaId: "m", titleName: "T", anime: false, start: 0 };
	const pb = new Playback(creditsPort([[300, 419]]), item, { ended: () => finished++ });
	const end = pb.begin();
	await flush();
	pb.duration = 420;
	eq(pb.creditsAt, 300, "credits running to the end did not start up next");
	pb.position = 320;
	pb.skip();
	eq(finished, 1, "skip in the last credits did not finish the title");
	end();
}
process.exit(0);
