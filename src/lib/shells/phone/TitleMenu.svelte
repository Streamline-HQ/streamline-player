<script lang="ts">
import { type TitleItem, useTitleSheet } from "#lib/shells/phone/title-sheet.svelte.ts";
import { closeOnBack } from "#lib/ui/back.svelte.ts";
import { dismiss } from "#lib/ui/dismiss.ts";
import Icon from "#lib/ui/Icon.svelte";
import { presence } from "#lib/ui/presence.svelte.ts";

/**
 * A page title that opens a menu of the page's siblings: the title names the one shown. The menu is a
 * bottom sheet on the phone and a dropdown elsewhere. With nothing to switch to, it is a plain title.
 */
let {
	here,
	title,
	label,
	sheetTitle = label,
	items,
	onpick,
}: {
	here: string;
	title: string;
	label: string;
	sheetTitle?: string;
	items: TitleItem[];
	onpick: (key: string) => void;
} = $props();

const sheet = useTitleSheet();
const switches = $derived(items.length > 1);
let trigger = $state<HTMLElement>();
let open = $state(false);
const menu = presence(() => open && !sheet, 150);
// The sheet answers Back itself.
closeOnBack(
	() => open && !sheet,
	() => (open = false),
);

$effect(() => {
	if (!sheet || !open || !switches) return;
	sheet.spec = {
		title: sheetTitle,
		here,
		items,
		trigger,
		onpick: pick,
		onclose: () => (open = false),
	};
	return () => {
		sheet.spec = null;
	};
});
$effect(() => {
	if (!switches) open = false;
});

function pick(key: string) {
	open = false;
	if (key !== here) onpick(key);
}
</script>

{#snippet button(popup: "dialog" | "menu")}
	<h1>
		<button
			bind:this={trigger}
			type="button"
			class="title"
			class:open
			aria-haspopup={popup}
			aria-expanded={open}
			onclick={() => (open = !open)}
		>
			{title}
			<span class="chev"><Icon name="chevron-down" size={18} stroke={2} /></span>
		</button>
	</h1>
{/snippet}

{#if !switches}
	<div class="scope"><h1>{title}</h1></div>
{:else if sheet}
	<div class="scope">{@render button("dialog")}</div>
{:else}
	<div class="scope" use:dismiss={() => (open = false)}>
		{@render button("menu")}
		{#if menu.mounted}
			<div class="menu" class:shown={menu.shown && open} role="menu" aria-label={label}>
				{#each items as o (o.key)}
					<button
						type="button"
						role="menuitemradio"
						aria-checked={o.key === here}
						class:on={o.key === here}
						onclick={() => pick(o.key)}
					>
						<span class="ico"><Icon name={o.icon} size={16} stroke={1.75} /></span>
						<span class="text">
							<span class="label">{o.label}</span>
							<span class="sub">{o.sub}</span>
						</span>
						{#if o.badge}
							<span class="badge">{o.badge}</span>
						{/if}
						<span class="check" class:on={o.key === here}
							><Icon name="tick" size={14} stroke={2.5} /></span
						>
					</button>
				{/each}
			</div>
		{/if}
	</div>
{/if}

<style>
.scope {
	position: relative;
	align-self: flex-start;
	max-width: 100%;
}

h1 {
	margin: 0;
	font-size: var(--title-size, 30px);
	font-weight: 700;
	letter-spacing: -0.025em;
}

.title {
	display: inline-flex;
	align-items: center;
	gap: 8px;
	margin: -4px -8px;
	padding: 4px 8px;
	border: 0;
	border-radius: var(--radius-md);
	background: transparent;
	font: inherit;
	letter-spacing: inherit;
	color: var(--fg);
	cursor: pointer;
	white-space: nowrap;
}

.title.open {
	background: var(--surface);
}

.chev {
	display: inline-flex;
	color: var(--fg-subtle);
	transition: transform var(--dur-base) var(--ease);
}

.open .chev {
	transform: rotate(180deg);
}

.menu {
	position: absolute;
	left: -8px;
	top: calc(100% + 8px);
	z-index: 30;
	width: 300px;
	max-width: calc(100vw - 32px);
	box-sizing: border-box;
	padding: 6px;
	border-radius: 12px;
	background: var(--bg-elevated);
	border: 1px solid var(--border-strong);
	box-shadow: var(--shadow-4);
	transform-origin: top left;
	opacity: 0;
	transform: translateY(-6px) scale(0.97);
	pointer-events: none;
	transition:
		opacity 130ms var(--ease-in),
		transform 150ms var(--ease-in);
}

.menu.shown {
	opacity: 1;
	transform: none;
	pointer-events: auto;
	transition:
		opacity 160ms var(--ease),
		transform 220ms var(--ease);
}

.menu button {
	width: 100%;
	display: flex;
	align-items: center;
	gap: 12px;
	padding: 8px 10px;
	border: 0;
	border-radius: 8px;
	background: transparent;
	color: var(--fg);
	text-align: left;
	cursor: pointer;
}

.menu button.on {
	background: var(--surface);
}

.ico {
	flex: none;
	width: 32px;
	height: 32px;
	border-radius: 9px;
	display: grid;
	place-items: center;
	background: var(--bg-deep);
	border: 1px solid var(--border);
	color: var(--accent-text);
}

.text {
	flex: 1;
	min-width: 0;
	display: flex;
	flex-direction: column;
	gap: 1px;
}

.label {
	font-size: 13.5px;
	font-weight: 500;
	white-space: nowrap;
}

.sub {
	font: 400 11px var(--font-mono);
	color: var(--fg-subtle);
	white-space: nowrap;
	overflow: hidden;
	text-overflow: ellipsis;
}

.badge {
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

.check {
	flex: none;
	width: 14px;
	color: var(--accent);
	opacity: 0;
}

.check.on {
	opacity: 1;
}
</style>
