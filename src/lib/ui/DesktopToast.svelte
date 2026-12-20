<script lang="ts">
import Icon, { type IconName } from "#lib/ui/Icon.svelte";
import "#lib/ui/ui.css";

let {
	title,
	text,
	icon,
	warning = false,
	leaving = false,
	action,
}: {
	title: string;
	text?: string;
	icon: IconName;
	warning?: boolean;
	leaving?: boolean;
	action?: { label: string; onclick: () => void };
} = $props();
</script>

<div class="slot" class:leaving>
	<div
		class="sl-toast"
		role="status"
		aria-live="polite"
		style:--c={warning ? "var(--status-warning)" : "var(--status-available)"}
	>
		<Icon name={icon} />
		<div class="words">
			<div class="sl-toast__title">{title}</div>
			{#if text}
				<div class="sl-toast__text">{text}</div>
			{/if}
		</div>
		{#if action}
			<button type="button" class="act" onclick={action.onclick}>{action.label}</button>
		{/if}
	</div>
</div>

<style>
.words {
	flex: 1;
	min-width: 0;
}

/* The toasts' column lets clicks through; the button takes its own. */
.act {
	flex: none;
	align-self: center;
	padding: 6px 12px;
	border: 1px solid var(--border);
	border-radius: var(--radius-md);
	background: none;
	color: var(--accent-text);
	font: 600 13px var(--font-sans, inherit);
	cursor: pointer;
	pointer-events: auto;
}

.act:hover {
	background: color-mix(in srgb, var(--fg) 8%, transparent);
}

.slot {
	animation: slp-drop 260ms var(--ease);
	transition:
		opacity 180ms ease-in,
		transform 180ms ease-in;
}

.slot.leaving {
	opacity: 0;
	transform: translateY(-8px);
}

@keyframes slp-drop {
	from {
		opacity: 0;
		transform: translateY(-10px);
	}
}
</style>
