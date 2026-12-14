import { createSubscriber } from "svelte/reactivity";
import { isPhoneSize, type Size, shellSize } from "#lib/platform/form-factor.ts";
import { FORM_FACTOR, type FormFactor, IS_WEB, TARGET } from "#lib/platform/target.ts";

export { isPhoneSize };

const OVERRIDES: FormFactor[] = ["phone", "tablet", "desktop"];

const override = (): FormFactor | null => {
	if (!import.meta.env.DEV) return null;
	try {
		const asked =
			new URLSearchParams(location.search).get("form") ?? localStorage.getItem("slp.form");
		return OVERRIDES.find((f) => f === asked) ?? null;
	} catch {
		return null;
	}
};
// Read once: a client-side navigation drops the query, the module outlives it.
const forced = override();

/** How long the picture-in-picture size is still ignored after it ends, when no resize says the window is back. */
const PIP_SETTLE_MS = 1000;

let pip = false;
let size: Size | null = null;

const typing = () => {
	const el = document.activeElement;
	return el instanceof HTMLElement && (el.isContentEditable || el.matches("input, textarea"));
};

const subscribe = createSubscriber((update) => {
	const coarse = matchMedia("(pointer: coarse)");
	let settle: ReturnType<typeof setTimeout> | undefined;
	// Android says picture-in-picture ended before it lays the webview out at full size again: the
	// hold lasts until that resize.
	const settled = () => {
		clearTimeout(settle);
		if (pip && settle !== undefined) pip = false;
		settle = undefined;
		update();
	};
	const onPip = (e: { active: boolean }) => {
		clearTimeout(settle);
		settle = e.active ? undefined : setTimeout(settled, PIP_SETTLE_MS);
		pip = true;
	};
	let stopPip: (() => void) | undefined;
	let gone = false;
	if (TARGET === "android")
		import("@tauri-apps/api/core")
			.then((t) => t.addPluginListener("player", "pip", onPip))
			.then((h) => {
				if (gone) h.unregister();
				else stopPip = () => h.unregister();
			})
			.catch(() => {});
	window.addEventListener("resize", settled);
	window.addEventListener("orientationchange", update);
	coarse.addEventListener("change", update);
	return () => {
		gone = true;
		stopPip?.();
		clearTimeout(settle);
		pip = false;
		window.removeEventListener("resize", settled);
		window.removeEventListener("orientationchange", update);
		coarse.removeEventListener("change", update);
	};
});

export function formFactor(): FormFactor {
	if (FORM_FACTOR === "tv") return "tv";
	if (TARGET === "darwin" || TARGET === "linux" || TARGET === "windows") return "desktop";
	subscribe();
	if (forced) return forced;
	const touch = !IS_WEB || matchMedia("(pointer: coarse)").matches;
	if (!touch) return "desktop";
	size = shellSize(
		size,
		{ width: window.innerWidth, height: window.innerHeight },
		{ pip, typing: typing() },
	);
	return isPhoneSize(size.width, size.height) ? "phone" : "tablet";
}

export const isTablet = () => formFactor() === "tablet";
export const isPhone = () => formFactor() === "phone";
