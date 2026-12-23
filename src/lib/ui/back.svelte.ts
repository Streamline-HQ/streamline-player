import { untrack } from "svelte";

type Listen = (onback: () => void) => Promise<() => unknown>;

/** The menus, sheets and panels open now, the last one opened last. */
const layers: { close: () => void }[] = [];
let listen: Listen | null = null;
let listening: Promise<() => unknown> | null = null;

/** The root layout gives the system's Back, where there is one that a page has to answer. */
export const useBack = (port: Listen) => {
	listen = port;
};

/**
 * Puts a layer on top for Back to close; the returned function takes it off. The system is listened
 * to only while there is one: without a listener Android goes back through the page history, and
 * leaves the app at its start.
 */
export function claimBack(close: () => void) {
	if (!listen) return () => {};
	const layer = { close };
	layers.push(layer);
	listening ??= listen(() => layers.at(-1)?.close());
	return () => {
		const at = layers.indexOf(layer);
		if (at < 0) return;
		layers.splice(at, 1);
		if (layers.length > 0) return;
		listening?.then((stop) => stop()).catch(() => {});
		listening = null;
	};
}

/** Back closes this layer while it is `open`, instead of leaving the page under it. Call during component setup. */
export function closeOnBack(open: () => boolean, close: () => void) {
	const shown = $derived(open());
	$effect(() => {
		if (shown) return untrack(() => claimBack(close));
	});
}
