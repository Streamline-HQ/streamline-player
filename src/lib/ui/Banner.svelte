<script lang="ts">
import Icon, { type IconName } from "#lib/ui/Icon.svelte";
import type { Snippet } from "svelte";

let {
	status,
	icon,
	title,
	detail,
	actions,
}: {
	status: "paused" | "failed" | "wanted";
	icon: IconName;
	title: string;
	detail?: string;
	actions?: Snippet;
} = $props();
</script>

<div class="banner" style:--c="var(--status-{status})">
	<Icon name={icon} />
	<div>
		<div class="t">{title}</div>
		{#if detail}
			<div class="d">{detail}</div>
		{/if}
	</div>
	{#if actions}
		<div class="actions">{@render actions()}</div>
	{/if}
</div>

<style>
.banner {
	display: flex;
	align-items: flex-start;
	gap: 10px;
	padding: 12px 16px;
	border: 1px solid color-mix(in srgb, var(--c) 30%, transparent);
	border-radius: var(--radius-lg);
	background: color-mix(in srgb, var(--c) 10%, transparent);
	font-size: 14px;
	color: var(--c);
}

.banner > :global(.sl-ico) {
	margin-top: 2px;
	font-size: 16px;
}

.t {
	font-weight: 600;
}

.d {
	margin-top: 2px;
	font-size: 12px;
	color: var(--fg-muted);
}

.actions {
	display: flex;
	align-items: center;
	gap: 4px;
	align-self: center;
	margin-left: auto;
}
</style>
