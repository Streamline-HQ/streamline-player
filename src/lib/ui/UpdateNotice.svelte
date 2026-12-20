<script lang="ts">
import { m as i18n } from "#lib/paraglide/messages.js";
import Banner from "#lib/ui/Banner.svelte";
import Button from "#lib/ui/Button.svelte";

let {
	version,
	oninstall,
	ondismiss,
}: { version: string; oninstall: () => void; ondismiss: () => void } = $props();
</script>

<div class="notice">
	<Banner status="wanted" icon="download" title={i18n.update_available({ version })}>
		{#snippet actions()}
			<Button size="sm" onclick={oninstall}>{i18n.update_install()}</Button>
			<Button variant="icon" icon="x" label={i18n.shell_close()} onclick={ondismiss} />
		{/snippet}
	</Banner>
</div>

<style>
/* The banner's tint is translucent: over a page it needs a surface of its own. */
.notice {
	border-radius: var(--radius-lg);
	background: var(--bg-elevated);
	box-shadow: var(--shadow-3);
}

.notice :global(.banner) {
	align-items: center;
}
</style>
