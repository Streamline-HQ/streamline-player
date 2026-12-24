<script lang="ts">
let {
	options,
	value,
	label,
	disabled = false,
	compact = false,
	onchange,
}: {
	options: [string, string][];
	value: string;
	label: string;
	disabled?: boolean;
	compact?: boolean;
	onchange: (value: string) => void;
} = $props();

const index = $derived(
	Math.max(
		0,
		options.findIndex(([v]) => v === value),
	),
);

let buttons = $state<HTMLButtonElement[]>([]);
let widths = $state<number[]>([]);
// Measured: a long label makes its column wider than the others.
const pill = $derived.by(() => {
	const measured = options.every((_, i) => widths[i]);
	const on = buttons[index];
	return measured && on ? { left: on.offsetLeft, width: widths[index] } : null;
});
</script>

<fieldset class="filters" class:compact aria-label={label} {disabled}>
	{#if pill}
		<span
			class="pill"
			style:width="{pill.width}px"
			style:transform="translateX({pill.left}px)"
		></span>
	{/if}
	{#each options as [v, text], i (v)}
		<button
			bind:this={buttons[i]}
			bind:offsetWidth={widths[i]}
			type="button"
			class:on={v === value}
			aria-pressed={v === value}
			{disabled}
			onclick={() => onchange(v)}
		>
			{text}
		</button>
	{/each}
</fieldset>

<style>
.filters {
	margin: 0;
	min-inline-size: 0;
	position: relative;
	display: grid;
	grid-auto-flow: column;
	grid-auto-columns: 1fr;
	gap: 3px;
	padding: 3px;
	border-radius: 9px;
	background: var(--bg-deep);
	border: 1px solid var(--border);
}

.filters:disabled {
	opacity: 0.5;
}

.pill {
	position: absolute;
	top: 3px;
	bottom: 3px;
	left: 0;
	border-radius: 7px;
	background: var(--bg-selected);
	transition:
		transform 240ms var(--ease),
		width 240ms var(--ease);
}

button {
	position: relative;
	height: 30px;
	padding: 0 12px;
	border: 0;
	border-radius: 7px;
	background: transparent;
	transition: color 180ms;
	color: var(--fg-subtle);
	font-size: 12.5px;
	font-weight: 500;
	cursor: pointer;
	white-space: nowrap;
}

.compact {
	max-width: 100%;
}

.compact .pill {
	transition-duration: 220ms;
}

.compact button {
	height: 28px;
	padding: 0 11px;
}

button:hover:not(:disabled),
button.on {
	color: var(--fg);
}

button:disabled {
	cursor: default;
}
</style>
