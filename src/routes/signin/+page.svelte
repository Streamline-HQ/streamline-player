<script lang="ts">
import { appQuery, goto } from "#lib/ui/nav.ts";
import { page } from "$app/state";
import { safeNext } from "#lib/core/auth.ts";
import SignIn from "#lib/screens/SignIn.svelte";

const next = $derived(safeNext(appQuery(page.url).get("next")));
</script>

<SignIn
	{next}
	failed={appQuery(page.url).get("error")}
	done={() => goto(next, { replace: true })}
/>
