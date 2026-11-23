<script lang="ts">
import type { PersonLink } from "#lib/core/person.ts";

let {
	links,
	phone = false,
	onopen,
}: { links: PersonLink[]; phone?: boolean; onopen: (href: string) => void } = $props();

const open = (e: MouseEvent, href: string) => {
	e.preventDefault();
	onopen(href);
};
</script>

<div class="links" class:phone>
	{#each links as l (l.label)}
		<a
			href={l.href}
			target="_blank"
			rel="noopener noreferrer"
			aria-label={l.aria}
			onclick={(e) => open(e, l.href)}
		>
			<svg class="glyph" viewBox="0 0 24 24" aria-hidden="true"><path d={l.path}></path></svg>
			{l.label}<svg class="out" viewBox="0 0 24 24" aria-hidden="true">
				<path d="M7 17L17 7M8 7h9v9"></path>
			</svg>
		</a>
	{/each}
</div>

<style>
.links {
	display: flex;
	flex-wrap: wrap;
	gap: 6px;
}

a {
	display: inline-flex;
	align-items: center;
	gap: 5px;
	height: 28px;
	padding: 0 10px;
	border-radius: 999px;
	border: 1px solid var(--border-strong);
	background: var(--surface);
	color: var(--fg);
	font: 500 12px var(--font-sans);
	text-decoration: none;
}

a:hover {
	background: var(--surface-2);
}

.phone a {
	height: 32px;
	padding: 0 12px;
	font-size: 12.5px;
}

svg {
	flex: none;
	fill: none;
	stroke-linecap: round;
	stroke-linejoin: round;
}

.glyph {
	width: 14px;
	height: 14px;
	stroke: var(--accent-text);
	stroke-width: 1.9;
}

.phone .glyph {
	width: 15px;
	height: 15px;
}

.out {
	width: 11px;
	height: 11px;
	stroke: currentColor;
	stroke-width: 2.4;
}
</style>
