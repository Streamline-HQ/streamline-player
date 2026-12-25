import { on } from "svelte/events";

/**
 * A place above the player's bar that does not move while the mouse is on it. The bar comes up as the mouse arrives, and a
 * button that rose with it would leave before the click ended.
 */
export function steady(bottom: () => number) {
	let held = $state<number | null>(null);
	return {
		get bottom() {
			return held ?? bottom();
		},
		attach(node: HTMLElement) {
			const release = () => (held = null);
			const offs = [
				on(node, "pointerenter", (e) => {
					if (e.pointerType === "mouse") held = bottom();
				}),
				on(node, "pointerleave", release),
				release,
			];
			return () => {
				for (const off of offs) off();
			};
		},
	};
}
