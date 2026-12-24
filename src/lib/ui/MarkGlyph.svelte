<script lang="ts">
/** The mark alone, without its tile, for use over artwork. `size` is its height in px. */
let { size = 26 }: { size?: number } = $props();
</script>

<svg viewBox="174 130 220 275" width={size * 0.8} height={size} aria-hidden="true">
	<path
		d="M175.9 144.27a13 13 0 0 1 19.03-11.52l187.25 98.03a5 5 0 0 1-.04 8.88L195.04 339.49A13 13 0 0 1 175.9 328.01ZM195.89 370.5c-4.26-3.16-4.77-7.44-1.7-9.08l197.61-105.45a1 1 0 0 1 1.47.89v7.62a29 29 0 0 1-15.42 25.63l-164.33 87.08a9 9 0 0 1-9.57-.72ZM226.89 398.44a3.5 3.5 0 0 1 .33-5.96l53.21-28.42a4 4 0 0 1 5.89 3.52v11.3a12.5 12.5 0 0 1-6.61 11.03l-21.16 11.3a29 29 0 0 1-30.13-1.71Z"
	/>
</svg>

<style>
svg {
	display: block;
	flex: none;
	fill: var(--player-accent);
}
</style>
