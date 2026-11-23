<script lang="ts">
import { m as i18n } from "#lib/paraglide/messages.js";
import Icon from "#lib/ui/Icon.svelte";

let {
	text,
	lines,
	variant,
	color,
}: {
	text: string;
	lines: number;
	/** The overview on a desktop or tablet title page, on a phone's, or a person's biography (desktop, phone). */
	variant: "hero" | "phone" | "bio" | "bio-phone";
	color?: string;
} = $props();

let p = $state<HTMLParagraphElement>();
let more = $state(false);
let long = $state(false);

$effect(() => {
	text;
	more = false;
});

// Only a clamped paragraph can tell whether it is cut: measure while it is clamped, keep the answer while it is open.
$effect(() => {
	const el = p;
	if (!el || more) return;
	text;
	const measure = () => {
		long = el.scrollHeight > el.clientHeight + 1;
	};
	measure();
	const ro = new ResizeObserver(measure);
	ro.observe(el);
	return () => ro.disconnect();
});
</script>

<p
	bind:this={p}
	class={variant}
	style:color
	style:-webkit-line-clamp={more ? "unset" : lines}
	style:line-clamp={more ? "unset" : lines}
>
	{text}
</p>
{#if long}
	<button
		type="button"
		class="toggle {variant}"
		aria-expanded={more}
		onclick={() => (more = !more)}
	>
		{more ? i18n.common_less() : i18n.common_more()}<span class="chev" class:up={more}
			><Icon name="chevron-down" size={14} stroke={2.2} /></span
		>
	</button>
{/if}

<style>
p {
	margin: 0;
	color: var(--fg-muted);
	text-wrap: pretty;
	display: -webkit-box;
	-webkit-box-orient: vertical;
	overflow: hidden;
}

p.hero {
	max-width: 600px;
	font-size: 15px;
	line-height: 1.55;
}

p.phone {
	margin-top: 2px;
	font-size: 14.5px;
	line-height: 1.55;
	text-align: left;
}

p.bio {
	font-size: 14.5px;
	line-height: 1.6;
}

p.bio-phone {
	font-size: 14px;
	line-height: 1.55;
}

.toggle {
	align-self: flex-start;
	display: inline-flex;
	align-items: center;
	gap: 4px;
	padding: 2px 0;
	border: 0;
	background: none;
	color: var(--fg);
	font: 600 13px / 1.4 var(--font-sans);
	cursor: pointer;
}

.toggle:hover {
	color: var(--accent-text);
}

.toggle.hero {
	margin-top: -8px;
}

.toggle.phone {
	margin-top: -4px;
	font-size: 13.5px;
}

.toggle.bio-phone {
	margin-top: -2px;
	font-size: 13.5px;
}

.chev {
	display: inline-flex;
	transition: transform 180ms var(--ease);
}

.chev.up {
	transform: rotate(180deg);
}
</style>
