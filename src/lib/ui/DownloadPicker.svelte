<script lang="ts">
import type { PickRow } from "#lib/core/downloads-view.ts";
import Button from "#lib/ui/Button.svelte";
import ChoicePills from "#lib/ui/ChoicePills.svelte";
import Dialog from "#lib/ui/Dialog.svelte";
import Icon from "#lib/ui/Icon.svelte";
import "#lib/ui/ui.css";

let {
	title,
	note,
	video,
	audio,
	subs,
	total,
	count,
	canDownload,
	quality,
	qualities,
	remember,
	shown,
	words,
	onquality,
	onaudio,
	onsub,
	onremember,
	oncancel,
	onconfirm,
}: {
	title: string;
	note: string;
	video: { label: string; sub: string; size: string; sized: boolean };
	audio: PickRow[];
	subs: PickRow[];
	total: string;
	/** How many episodes the total is for, empty for one file. */
	count: string;
	canDownload: boolean;
	quality: string;
	qualities: [string, string][];
	remember: boolean;
	shown: boolean;
	words: {
		quality: string;
		qualityGroup: string;
		video: string;
		audio: string;
		subtitles: string;
		remember: string;
		total: string;
		cancel: string;
		download: string;
		close: string;
	};
	onquality: (q: string) => void;
	onaudio: (index: number) => void;
	onsub: (index: number) => void;
	onremember: () => void;
	oncancel: () => void;
	onconfirm: () => void;
} = $props();
</script>

{#snippet box(on: boolean)}
	<span class="box" class:on aria-hidden="true">
		<Icon name="tick" size={12} stroke={3} />
	</span>
{/snippet}

{#snippet track(t: PickRow, ontoggle: (index: number) => void)}
	<label class="row" class:off={t.disabled}>
		<input type="checkbox" checked={t.on} disabled={t.disabled} onchange={() => ontoggle(t.index)}>
		{@render box(t.on)}
		<span class="text">
			<span class="name">{t.label}</span>
			<span class="sub">{t.sub}</span>
		</span>
		{#if t.size}
			<span class="size" class:in={t.on}>{t.size}</span>
		{/if}
	</label>
{/snippet}

<Dialog {title} closeLabel={words.close} {shown} onclose={oncancel}>
	<div class="body">
		<div class="section">
			<span class="eyebrow">{words.quality}</span>
			<ChoicePills
				options={qualities}
				value={quality}
				label={words.qualityGroup}
				onchange={onquality}
			/>
			<span class="note">{note}</span>
		</div>
		<div class="list">
			<span class="eyebrow">{words.video}</span>
			<div class="row fixed">
				<span class="icon"><Icon name="film" size={18} stroke={1.75} /></span>
				<span class="text">
					<span class="name">{video.label}</span>
					{#if video.sub}
						<span class="sub">{video.sub}</span>
					{/if}
				</span>
				<span class="size" class:in={video.sized}>{video.size}</span>
			</div>
		</div>
		<div class="list">
			<span class="eyebrow">{words.audio}</span>
			{#each audio as a (a.index)}
				{@render track(a, onaudio)}
			{/each}
		</div>
		{#if subs.length}
			<div class="list">
				<span class="eyebrow">{words.subtitles}</span>
				{#each subs as s (s.index)}
					{@render track(s, onsub)}
				{/each}
			</div>
		{/if}
		<div class="remember">
			<label class="row muted">
				<input type="checkbox" checked={remember} onchange={onremember}>
				{@render box(remember)}
				<span>{words.remember}</span>
			</label>
		</div>
	</div>
	{#snippet footer()}
		<div class="foot">
			<div class="total">
				<span class="what"
					>{words.total}
					{#if count}
						<span class="count">{` · ${count}`}</span>
					{/if}</span
				>
				<span class="sum">{total}</span>
			</div>
			<div class="actions">
				<Button variant="secondary" onclick={oncancel}>{words.cancel}</Button>
				<Button variant="primary" disabled={!canDownload} onclick={onconfirm}
					>{words.download}</Button
				>
			</div>
		</div>
	{/snippet}
</Dialog>

<style>
.body {
	display: flex;
	flex-direction: column;
	gap: 16px;
}

.section,
.list {
	display: flex;
	flex-direction: column;
}

.section {
	gap: 8px;
}

.eyebrow {
	margin-bottom: 4px;
	font: 500 10.5px var(--font-mono);
	letter-spacing: 0.14em;
	text-transform: uppercase;
	color: var(--fg-subtle);
}

.section .eyebrow {
	margin-bottom: 0;
}

.note {
	font-size: 12.5px;
	line-height: 1.45;
	color: var(--fg-subtle);
	text-wrap: pretty;
}

.row {
	position: relative;
	width: calc(100% + 12px);
	margin: 0 -6px;
	display: flex;
	align-items: center;
	gap: 12px;
	min-height: 40px;
	padding: 4px 6px;
	border: 0;
	border-radius: 8px;
	background: transparent;
	color: var(--fg);
	font: inherit;
	text-align: left;
	cursor: pointer;
	transition: background var(--dur-fast);
}

.row input {
	position: absolute;
	inset: 0;
	width: 100%;
	height: 100%;
	margin: 0;
	opacity: 0;
	cursor: inherit;
}

.row.fixed {
	cursor: default;
}

.row:hover:not(.off, .fixed) {
	background: var(--surface);
}

.row.off {
	cursor: default;
	opacity: 0.5;
}

.row:has(input:focus-visible) {
	outline: 2px solid var(--accent-ring);
	outline-offset: -2px;
}

.row.muted {
	color: var(--fg-muted);
	font-size: 13px;
	line-height: 1.4;
}

.box {
	flex: none;
	width: 18px;
	height: 18px;
	display: grid;
	place-items: center;
	border-radius: 5px;
	border: 1.5px solid color-mix(in srgb, var(--fg) 28%, transparent);
	background: transparent;
	color: var(--fg-on-accent);
	transition:
		background 150ms var(--ease),
		border-color 150ms var(--ease);
}

.box :global(.sl-ico) {
	opacity: 0;
	transform: scale(0.6);
	transition:
		opacity 150ms var(--ease),
		transform 200ms var(--ease);
}

.box.on {
	border-color: var(--accent);
	background: var(--accent);
}

.box.on :global(.sl-ico) {
	opacity: 1;
	transform: scale(1);
}

.icon {
	flex: none;
	display: grid;
	place-items: center;
	width: 18px;
	color: var(--fg-subtle);
}

.text {
	flex: 1;
	min-width: 0;
	display: flex;
	flex-direction: column;
	gap: 1px;
}

.name {
	font-size: 14px;
	color: var(--fg);
}

.sub {
	font: 400 11.5px var(--font-mono);
	color: var(--fg-subtle);
}

.size {
	flex: none;
	font: 400 12px var(--font-mono);
	font-variant-numeric: tabular-nums;
	color: var(--fg-subtle);
}

.size.in {
	color: var(--fg);
}

.remember {
	padding-top: 10px;
	border-top: 1px solid var(--border);
}

.foot {
	flex: 1;
	min-width: 0;
	display: flex;
	flex-direction: column;
	gap: 12px;
}

.total {
	display: flex;
	align-items: baseline;
	justify-content: space-between;
	gap: 12px;
	color: var(--fg);
}

.what {
	font-size: 14px;
	font-weight: 600;
}

.count {
	font-weight: 400;
	color: var(--fg-subtle);
}

.sum {
	font: 600 14px var(--font-mono);
	font-variant-numeric: tabular-nums;
}

.actions {
	display: flex;
	justify-content: flex-end;
	gap: 10px;
}
</style>
