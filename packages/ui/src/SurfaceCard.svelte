<script lang="ts" module>
	/**
	 * Visual tier (#623): `primary` = emphasised (shadow md), `default` = the
	 * standard card, `subtle` = flat auxiliary (border only, subtle surface).
	 */
	export type SurfaceCardTone = 'primary' | 'default' | 'subtle';
</script>

<script lang="ts">
	/**
	 * Generic elevated surface for section/card content
	 * (visual-refresh-design.md §6.4). The Glass preset repaints
	 * `--banto-surface` etc. globally, so no branching is needed here.
	 */
	import type { Snippet } from 'svelte';

	interface Props {
		tone?: SurfaceCardTone;
		title?: string;
		description?: string;
		children: Snippet;
		footer?: Snippet;
	}

	let { tone = 'default', title, description, children, footer }: Props = $props();
</script>

<section class="surface-card" data-tone={tone}>
	{#if title || description}
		<header>
			{#if title}
				<h2><span class="title">{title}</span></h2>
			{/if}
			{#if description}
				<p>{description}</p>
			{/if}
		</header>
	{/if}
	<div class="body">
		{@render children()}
	</div>
	{#if footer}
		<footer>
			{@render footer()}
		</footer>
	{/if}
</section>

<style>
	.surface-card {
		display: flex;
		flex-direction: column;
		gap: var(--banto-space-3);
		background: var(--banto-surface);
		border: var(--banto-border-width) solid var(--banto-border);
		border-radius: var(--banto-radius-lg);
		box-shadow: var(--banto-card-default-shadow);
		padding: var(--banto-space-5);
		/* Glass preset (spec M12): cards are in the translucent scope
		   (plan §3.3) - no-op under standard (--banto-backdrop: none). */
		backdrop-filter: var(--banto-backdrop, none);
		-webkit-backdrop-filter: var(--banto-backdrop, none);
	}

	.surface-card[data-tone='primary'] {
		box-shadow: var(--banto-card-primary-shadow);
	}

	.surface-card[data-tone='subtle'] {
		background: var(--banto-card-subtle-bg);
		box-shadow: var(--banto-card-subtle-shadow);
	}

	h2 {
		margin: 0;
		font-size: var(--banto-font-size-base);
		font-weight: 600;
		font-feature-settings: 'palt';
	}

	header p {
		margin: var(--banto-space-1) 0 0;
		color: var(--banto-text-muted);
		font-size: var(--banto-font-size-sm);
		text-wrap: pretty;
	}

	.body {
		flex: 1;
		min-width: 0;
	}

	/* control-room preset (Issue #1000): the title sits on a blue plate at the
	   card's top-left corner - as wide as the title plus its padding, cut
	   diagonally at the right end only - and a thin line runs from the plate's
	   lower edge to the card's right edge. The plate does not follow the card's
	   corner tokens except where it touches the corner itself. A long title
	   wraps inside the plate (the cut is padding, never over the text). */
	:global([data-banto-preset='control-room']) .surface-card > header:has(> h2) {
		margin: calc(-1 * var(--banto-space-5)) calc(-1 * var(--banto-space-5)) 0;
	}

	:global([data-banto-preset='control-room']) .surface-card h2 {
		display: flex;
		align-items: stretch;
		font-weight: 700;
	}

	:global([data-banto-preset='control-room']) .surface-card h2::after {
		content: '';
		flex: 1 1 0;
		min-width: var(--banto-space-4);
		border-bottom: var(--banto-border-width) solid var(--banto-control-room-line);
	}

	:global([data-banto-preset='control-room']) .surface-card .title {
		min-width: 0;
		padding: var(--banto-space-1) calc(var(--banto-space-3) + var(--banto-control-room-plate-cut))
			var(--banto-space-1) var(--banto-space-4);
		border-top-left-radius: max(0px, calc(var(--banto-radius-lg) - var(--banto-border-width)));
		background: var(--banto-control-room-plate);
		color: var(--banto-control-room-plate-text);
		clip-path: polygon(0 0, calc(100% - var(--banto-control-room-plate-cut)) 0, 100% 100%, 0 100%);
		overflow-wrap: anywhere;
	}

	:global([data-banto-preset='control-room']) .surface-card > header:has(> h2) > p {
		margin: var(--banto-space-2) var(--banto-space-5) 0;
	}

	footer {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: var(--banto-space-2);
		padding-top: var(--banto-space-3);
		border-top: var(--banto-border-width) solid var(--banto-border);
	}
</style>
