<script lang="ts">
import { ChevronRight } from "@lucide/svelte";
import { onMount } from "svelte";
import { steady } from "#lib/ui/steady.svelte.ts";

let {
	controls,
	label,
	name,
	bottom,
	tv = false,
	onclick,
}: {
	controls: boolean;
	label: string;
	name: string;
	bottom: number;
	tv?: boolean;
	onclick: () => void;
} = $props();

const SHOWN_MS = 6000;

const place = steady(() => bottom);

let fresh = $state(true);
let timer: ReturnType<typeof setTimeout> | undefined;

export function wake() {
	fresh = true;
	clearTimeout(timer);
	timer = setTimeout(() => (fresh = false), SHOWN_MS);
}

onMount(() => {
	wake();
	return () => clearTimeout(timer);
});
</script>

<div
	class="slot"
	class:tv
	class:on={controls || fresh}
	style:bottom="{place.bottom}px"
	{@attach place.attach}
>
	<button type="button" class="next" data-tv={tv ? "1" : undefined} aria-label={name} {onclick}>
		<span class="touch" aria-hidden="true"></span>{label}
		<ChevronRight size={14} strokeWidth={2.2} aria-hidden="true" />
	</button>
</div>

<style>
.slot {
	position: absolute;
	right: 32px;
	opacity: 0;
	visibility: hidden;
	transition:
		opacity 600ms var(--ease-in),
		visibility 0s 600ms,
		bottom 250ms var(--ease);
}

.slot.on {
	opacity: 1;
	visibility: visible;
	transition:
		opacity var(--dur-base) var(--ease),
		bottom 250ms var(--ease);
}

.slot.tv {
	right: 70px;
	zoom: 1.75;
}

.next {
	position: relative;
	display: inline-flex;
	align-items: center;
	gap: 4px;
	height: 32px;
	padding: 0 10px 0 14px;
	border: 1px solid rgba(255, 255, 255, 0.16);
	border-radius: 16px;
	background: rgba(0, 0, 0, 0.6);
	backdrop-filter: blur(8px);
	color: var(--player-ink);
	font: 500 13px var(--font-sans);
	cursor: pointer;
	outline: none;
	transition: transform var(--dur-fast);
}

.next:hover,
.next:focus-visible,
.tv .next:focus {
	background: var(--player-ink);
	color: var(--fg-on-accent);
}

.next:focus-visible,
.tv .next:focus {
	transform: scale(1.06);
}

.touch {
	position: absolute;
	inset: -10px;
}
</style>
