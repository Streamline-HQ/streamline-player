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

let visible = $state(document.visibilityState === "visible");

onMount(() => {
	const resize = () =>
		document.documentElement.style.setProperty(
			"--tv-zoom",
			String(window.innerWidth / STAGE_WIDTH),
		);
	resize();
	window.addEventListener("resize", resize);
	const onVisibility = () => {
		visible = document.visibilityState === "visible";
	};
	document.addEventListener("visibilitychange", onVisibility);
	const stopUpdates = canUpdate ? startUpdates(updatePort) : undefined;
	return () => {
		window.removeEventListener("resize", resize);
		document.removeEventListener("visibilitychange", onVisibility);
		stopUpdates?.();
	};
});

let toasted: string | undefined;
$effect(() => {
	const version = update.found?.version;
	// The system refuses while the app is out of sight, where a toast would expire unseen.
	if (!visible || !version || !announced()) return;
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
