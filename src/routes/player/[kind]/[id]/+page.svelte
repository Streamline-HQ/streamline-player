<script lang="ts">
import type { Kind } from "#lib/core/types.ts";
import { isPhone } from "#lib/platform/form-factor.svelte.ts";
import { FORM_FACTOR } from "#lib/platform/target.ts";
import Player from "#lib/screens/Player.svelte";
import PhonePlayer from "#lib/screens/phone/Player.svelte";
import TvPlayer from "#lib/screens/tv/Player.svelte";
import { appQuery } from "#lib/ui/nav.ts";
import { page } from "$app/state";

const query = $derived(appQuery(page.url));
const props = $derived({
	kind: page.params.kind as Kind,
	id: Number(page.params.id),
	epId: Number(query.get("ep")) || null,
	resume: query.has("resume"),
	local: query.has("local")
		? {
				season: Number(query.get("s")) || null,
				episode: Number(query.get("e")) || null,
			}
		: null,
});
</script>

{#if FORM_FACTOR === "tv"}
	<TvPlayer {...props} />
{:else if isPhone()}
	<PhonePlayer {...props} />
{:else}
	<Player {...props} />
{/if}
