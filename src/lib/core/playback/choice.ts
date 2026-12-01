import type { AudioTrack, SubTrack } from "#lib/core/playback/port.ts";
import { initialAudio, language } from "#lib/core/playback/rules.ts";

/** `audio` is a language's English name; `subs` is "off", "forced" (the track that goes with the audio) or a language's English name. */
export type Choice = { audio: string; subs: string };
export type Choices = Record<string, Choice>;
export type Scope = "title" | "season" | "episode";
export type Ref = { kind: "movies" | "series"; id: number; season?: number; episode?: number };

const KEY = "lang-choices";

const keyOf = (r: Ref, scope: Scope = "episode") =>
	[
		r.kind,
		r.id,
		...(scope !== "title" && r.season !== undefined ? [r.season] : []),
		...(scope === "episode" && r.episode !== undefined ? [r.episode] : []),
	].join(":");

/** The most specific choice that applies: the episode's, else its season's, else the title's. */
export function effectiveChoice(all: Choices, r: Ref): Choice | null {
	return all[keyOf(r, "episode")] ?? all[keyOf(r, "season")] ?? all[keyOf(r, "title")] ?? null;
}

/** Setting a wider scope clears the narrower choices inside it, so the newest word wins. */
export function applyChoice(all: Choices, r: Ref, scope: Scope, c: Choice): Choices {
	const at = keyOf(r, scope);
	const next = Object.fromEntries(
		Object.entries(all).filter(([k]) => scope === "episode" || !k.startsWith(`${at}:`)),
	);
	next[at] = c;
	return next;
}

/** The scope whose rule plays now, so a pick in the player changes that rule; with none, the whole title's. */
export function scopeInForce(all: Choices, r: Ref): Scope {
	if (r.episode !== undefined && all[keyOf(r, "episode")]) return "episode";
	if (r.season !== undefined && all[keyOf(r, "season")]) return "season";
	return "title";
}

export type ChoiceRow = Choice & { key: string };
/** The account's choices on the server, which this device's storage mirrors. */
export type ChoicePort = {
	langChoices(): Promise<ChoiceRow[]>;
	setLangChoice(key: string, c: Choice): Promise<unknown>;
};

let port: ChoicePort | null = null;
export const useChoicePort = (p: ChoicePort) => {
	port = p;
};

/** Device storage holds the account's choices so a player can read them before any request. */
export function loadChoices(): Choices {
	try {
		return JSON.parse(localStorage.getItem(KEY) ?? "{}");
	} catch {
		return {};
	}
}

function keep(key: string, value: string) {
	try {
		localStorage.setItem(key, value);
	} catch {
		// Applies until the app closes.
	}
}

const cache = (all: Choices) => keep(KEY, JSON.stringify(all));

/** Saves a choice on this device and for the account, and returns the device's choices after it. */
export function storeChoice(all: Choices, r: Ref, scope: Scope, c: Choice): Choices {
	const next = applyChoice(all, r, scope, c);
	cache(next);
	// ponytail: a save that fails (offline) holds on this device until the next refresh brings the server's copy; queue it if that bites.
	port?.setLangChoice(keyOf(r, scope), c).catch(() => {});
	return next;
}

const UPLOADED = "lang-choices-uploaded";

function loadFlag() {
	try {
		return localStorage.getItem(UPLOADED) === "1";
	} catch {
		return false;
	}
}

/** The server's copy replaces the device's. The first time, the choices this device kept alone go up first, the wider before the narrower ones they would clear. */
export async function refreshChoices(): Promise<Choices> {
	if (!port) return loadChoices();
	if (!loadFlag()) {
		const mine = Object.entries(loadChoices()).sort(
			([a], [b]) => a.split(":").length - b.split(":").length,
		);
		for (const [key, c] of mine) await port.setLangChoice(key, c);
		keep(UPLOADED, "1");
	}
	const all = Object.fromEntries(
		(await port.langChoices()).map(({ key, audio, subs }) => [key, { audio, subs }]),
	);
	cache(all);
	return all;
}

export const choiceFor = (r: Ref) => effectiveChoice(loadChoices(), r);

export const audioLanguages = (audio: AudioTrack[]) => [
	...new Set(audio.map((t) => language(t.language))),
];

export const subtitleLanguages = (subs: SubTrack[]) => [
	...new Set(subs.filter((t) => !t.forced).map((t) => language(t.language))),
];

/** What the player does with nothing chosen: the device's settings applied to this file's tracks. */
export function defaultChoice(
	audio: AudioTrack[],
	o: {
		audioLang: string;
		subsMode: string;
		myLanguage: string;
		anime?: boolean;
		animeRule?: boolean;
	},
): Choice {
	const played = initialAudio(audio, {
		anime: !!o.anime,
		animeRule: !!o.animeRule,
		audioLang: o.audioLang,
	});
	const original = (audio.find((t) => t.default) ?? audio[0])?.language;
	const lang = played?.language ?? original;
	return {
		audio: lang ? language(lang) : "",
		subs:
			o.subsMode === "Off"
				? "off"
				: o.subsMode === "Always" || (lang && language(lang) !== o.myLanguage)
					? o.myLanguage
					: "forced",
	};
}

/** The subtitle rule the player runs: the title's own choice, else the device's mode. */
export function subsRule(
	c: Choice | null | undefined,
	deviceMode: string,
): { subsMode: string; subLanguage?: string } {
	if (!c) return { subsMode: deviceMode };
	if (c.subs === "off") return { subsMode: "Off" };
	// Not "Auto", which would read a foreign audio's lines out: the viewer asked for the forced ones only.
	if (c.subs === "forced") return { subsMode: "Forced" };
	return { subsMode: deviceMode, subLanguage: c.subs };
}
