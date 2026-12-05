<script lang="ts">
import { appQuery, goto } from "#lib/ui/nav.ts";
import { page } from "$app/state";
import { IS_WEB } from "#lib/platform/target.ts";
import Approve from "#lib/screens/Approve.svelte";
import { onMount } from "svelte";

onMount(() => {
	if (!IS_WEB) goto("/", { replace: true });
});
</script>

{#if IS_WEB}
	<Approve code={appQuery(page.url).get("code")} />
{/if}
