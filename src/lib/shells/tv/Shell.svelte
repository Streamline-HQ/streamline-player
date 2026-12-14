<script lang="ts">
import { prefs } from "#lib/core/prefs.svelte.ts";
import { toast } from "#lib/core/toast.svelte.ts";
import { announced, startUpdates, update } from "#lib/core/update.svelte.ts";
import { m as i18n } from "#lib/paraglide/messages.js";
import Toast from "#lib/ui/Toast.svelte";
import { canUpdate, updatePort } from "#platform";
import type { Snippet } from "svelte";
import { onMount } from "svelte";

const STAGE_WIDTH = 1920;
let { children }: { children: Snippet } = $props();

onMount(() => {
	const resize = () =>
		document.documentElement.style.setProperty(
			"--tv-zoom",
			String(window.innerWidth / STAGE_WIDTH),
		);
	resize();
	window.addEventListener("resize", resize);
	const stopUpdates = canUpdate ? startUpdates(updatePort) : undefined;
	return () => {
		window.removeEventListener("resize", resize);
		stopUpdates?.();
	};
});

let toasted: string | undefined;
$effect(() => {
	const version = update.found?.version;
	if (!version || !announced()) return;
	// Said again once the system has refused to install it alone: Settings is then the only way.
	const alone = prefs.autoUpdate && update.asked !== version;
	const key = `${version} ${alone}`;
	if (key === toasted) return;
	toasted = key;
	toast(i18n.update_available({ version }), {
		text: alone ? i18n.update_by_itself() : i18n.update_in_settings(),
	});
});
</script>

{@render children()}
<Toast />
