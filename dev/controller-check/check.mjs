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

const creditsPort = (credits, scenes) => ({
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
	mediaTracks: async () => tracks({ intro: null, credits, scenes }),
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
	eq(pb.sceneOn, false, "the next pill showed over plain credits");
	eq(pb.upNextOn, false, "up next showed over a scene still to come");
	pb.skip();
	eq(pb.position, 200, "skip did not land on the scene after the first credits");

	pb.position = 230;
	eq(pb.creditsOn, false, "the scene between the credits counted as credits");
	eq(pb.sceneOn, true, "no next pill during the scene between the credits");

	pb.position = 300;
	pb.skip();
	eq(pb.position, 400, "skip passed the stinger after the last credits");
	eq(finished, 0, "skip ended the title before its stinger");
	eq(pb.creditsAt, 410, "up next did not fall back to the very end");
	pb.position = 405;
	eq(pb.sceneOn, true, "no next pill during the stinger");
	pb.position = 412;
	eq(pb.sceneOn, false, "the next pill stayed beside the up next card");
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

// A scene under the names: the pill from the first name to the last line, then the card, and autoplay counts from there.
{
	prefs.autoplay = true;
	let next = 0;
	const item = { mediaId: "m", titleName: "T", anime: false, start: 0, onEnd: () => next++ };
	const pb = new Playback(creditsPort([[300, 420]], [[310, 330], [340, 360]]), item);
	const end = pb.begin();
	await flush();
	pb.duration = 420;
	pb.position = 290;
	eq(pb.sceneOn, false, "the next pill showed before the credits");
	pb.position = 302;
	eq(pb.sceneOn, true, "no next pill with a scene still to come");
	eq(pb.creditsOn, false, "the skip button showed beside the next pill");
	pb.seekTo(355);
	eq(pb.upNextOn, false, "up next showed over the scene");
	eq(next, 0, "autoplay cut the scene");
	pb.seekTo(362);
	eq(pb.sceneOn, false, "the next pill outlived the scene");
	eq(pb.upNextOn, true, "no up next once only credits are left");
	eq(next, 0, "autoplay did not wait for the card");
	pb.seekTo(371);
	eq(next, 1, "autoplay did not follow the card");
	await pb.exit();
	end();
}

// A scene lasting until the file ends leaves no time for the card: the title plays to its end.
{
	let next = 0;
	const item = { mediaId: "m", titleName: "T", anime: false, start: 0, onEnd: () => next++ };
	const pb = new Playback(creditsPort([[195, 221.9]], [[198, 218.5]]), item);
	const end = pb.begin();
	await flush();
	pb.duration = 222;
	pb.seekTo(221.5);
	eq(next, 0, "autoplay cut the last seconds");
	await pb.exit();
	end();
}

// A film has nothing next: its credits keep the skip button, scene or not.
{
	const pb = new Playback(creditsPort([[300, 420]], [[310, 360]]), { mediaId: "m", titleName: "T", anime: false, start: 0 });
	const end = pb.begin();
	await flush();
	pb.duration = 420;
	pb.position = 320;
	eq(pb.sceneOn, false, "a film got a next pill");
	eq(pb.creditsOn, true, "a film lost its skip button");
	await pb.exit();
	end();
}
process.exit(0);
