<script lang="ts">
import { untrack } from "svelte";
import { m as i18n } from "#lib/paraglide/messages.js";
import Sheet from "#lib/shells/phone/Sheet.svelte";
import { type TitleSheetSpec, useTitleSheet } from "#lib/shells/phone/title-sheet.svelte.ts";
import Icon from "#lib/ui/Icon.svelte";
import { presence } from "#lib/ui/presence.svelte.ts";

const sheet = useTitleSheet();
const open = $derived(!!sheet?.spec);
const panel = presence(() => open, 230);
let last = $state.raw<TitleSheetSpec>();
$effect(() => {
	if (sheet?.spec) last = sheet.spec;
});

let rows = $state<HTMLElement>();
$effect(() => {
	if (!open || !rows) return;
	// The sheet is still below the screen: scrolling to the row would drag the whole shell up.
	rows.querySelector<HTMLElement>("[aria-current]")?.focus({ preventScroll: true });
	return () => untrack(() => last?.trigger?.focus({ preventScroll: true }));
});

function onkeydown(e: KeyboardEvent) {
	if (e.key === "Escape") sheet?.spec?.onclose();
}
</script>

<svelte:window {onkeydown} />

{#if panel.mounted && last}
	<Sheet
		title={last.title}
		closeLabel={i18n.shell_close()}
		shown={panel.shown && open}
		onclose={() => sheet?.spec?.onclose()}
	>
		<div class="rows" bind:this={rows}>
			{#each last.items as o (o.key)}
				{@const on = o.key === last.here}
				<button
					type="button"
					class:on
					aria-current={on ? "page" : undefined}
					onclick={() => sheet?.spec?.onpick(o.key)}
				>
					<Icon name={o.icon} size={22} stroke={1.75} />
					<span class="text">
						<span class="label">{o.label}</span>
						<span class="sub">{o.sub}</span>
					</span>
					{#if o.badge}
						<span class="badge">{o.badge}</span>
					{/if}
					<span class="end">
						{#if on}
							<Icon name="tick" size={18} stroke={2.25} />
						{:else}
							<Icon name="chevron-right" size={18} stroke={1.75} />
						{/if}
					</span>
				</button>
			{/each}
		</div>
	</Sheet>
{/if}

<style>
/* The rows' own padding lines their icons up with the sheet's title. */
.rows {
	display: flex;
	flex-direction: column;
	gap: 2px;
	margin: 4px -10px;
}

button {
	width: 100%;
	min-height: 60px;
	display: flex;
	align-items: center;
	gap: 14px;
	padding: 12px 10px;
	border: 0;
	border-radius: 12px;
	background: transparent;
	color: var(--fg-muted);
	text-align: left;
	cursor: pointer;
}

button.on {
	background: var(--accent-soft);
	color: var(--accent-text);
}

button > :global(.sl-ico) {
	flex: none;
}

.text {
	flex: 1;
	min-width: 0;
	display: flex;
	flex-direction: column;
	gap: 4px;
}

.label {
	font-size: 15px;
	font-weight: 500;
	line-height: 1.25;
	letter-spacing: -0.01em;
}

.sub {
	font: 400 11px / 1.3 var(--font-mono);
	color: var(--fg-subtle);
	white-space: nowrap;
	overflow: hidden;
	text-overflow: ellipsis;
}

.on .sub {
	color: color-mix(in srgb, var(--accent-text) 80%, transparent);
}

.badge {
	flex: none;
	min-width: 18px;
	height: 18px;
	padding: 0 5px;
	display: grid;
	place-items: center;
	border-radius: var(--radius-full);
	background: var(--accent);
	color: var(--fg-on-accent);
	font: 500 10.5px var(--font-mono);
}

.end {
	flex: none;
	display: flex;
	color: var(--fg-subtle);
}

.on .end {
	color: inherit;
}
</style>
