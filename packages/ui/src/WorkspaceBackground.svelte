<script lang="ts">
	/**
	 * The rearmost, decorative layer of a workspace (Issue #1000 "ワークスペースの背景レイヤー"): what
	 * shows where no panel is, e.g. behind the floating windows of a dock.
	 *
	 * - No `src` (the default), an image still loading, or one that failed to load: only the theme's
	 *   background colour (`--banto-bg`). The `<img>` is drawn once it has loaded, so neither a broken
	 *   image icon nor a half-decoded picture ever shows.
	 * - `dim` (0-1) is how far the image is taken back toward that colour: 0 = as it is, 1 = not
	 *   visible. It is the image's opacity over the theme colour, so it darkens on a dark theme and
	 *   lightens on a light one; no blur at run time (the app ships an image prepared as it wants).
	 * - Decoration only: `aria-hidden` + `inert` + `pointer-events: none`, so it takes no click,
	 *   touch or focus and is not read. The image is the app's choice; this package ships none.
	 *
	 * It fills its nearest positioned ancestor (`position: absolute; inset: 0`). Place it FIRST in a
	 * `position: relative` container whose content is positioned above it - `@banto/dock-svelte`'s
	 * `DockHost` does that for its `background` snippet.
	 */
	import { clampWorkspaceDim, DEFAULT_WORKSPACE_DIM } from './workspaceBackground';

	interface Props {
		/** URL of the image (the app's own asset). Omitted / empty = no image. */
		src?: string | null;
		/** 0 (the image as it is) to 1 (only the theme colour). Out of range is clamped; default 0.5. */
		dim?: number;
		/** How the image fills the layer (`object-fit`). */
		fit?: 'cover' | 'contain';
		/** Called when the image failed to load (the layer then shows the theme colour). */
		onerror?: (src: string) => void;
	}

	let { src = null, dim = DEFAULT_WORKSPACE_DIM, fit = 'cover', onerror }: Props = $props();

	// What happened to the current image. It belongs to one selection of `src`, not to the URL: it is
	// cleared whenever `src` changes (also "A, none, A"), and only the image that is on screen may set it.
	let settled = $state<{ ok: boolean } | null>(null);
	let img = $state<HTMLImageElement | null>(null);

	const url = $derived(src ? src : null);
	const failed = $derived(url !== null && settled !== null && !settled.ok);
	const loaded = $derived(url !== null && settled?.ok === true);
	const phase = $derived(url === null ? 'none' : failed ? 'error' : loaded ? 'loaded' : 'loading');

	$effect.pre(() => {
		void url;
		settled = null;
	});

	function settle(ok: boolean, from: Element): void {
		// A late event of an image that is no longer the current one must not touch the new state.
		if (url === null || from !== img || settled !== null) return;
		settled = { ok };
		if (!ok) onerror?.(url);
	}

	// An image served from the cache can be complete before its `load` listener is attached.
	$effect(() => {
		if (!img || url === null || settled !== null) return;
		if (img.complete && img.naturalWidth > 0) settle(true, img);
	});
</script>

<div class="banto-workspace-bg" aria-hidden="true" inert data-state={phase}>
	{#if url !== null && !failed}
		{#key url}
			<img
				bind:this={img}
				src={url}
				alt=""
				draggable="false"
				decoding="async"
				class:loaded
				class:contain={fit === 'contain'}
				style:--banto-workspace-bg-opacity={1 - clampWorkspaceDim(dim)}
				onload={(e) => settle(true, e.currentTarget)}
				onerror={(e) => settle(false, e.currentTarget)}
			/>
		{/key}
	{/if}
</div>

<style>
	.banto-workspace-bg {
		position: absolute;
		inset: 0;
		overflow: hidden;
		background: var(--banto-bg);
		pointer-events: none;
		user-select: none;
	}

	img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: center;
		opacity: 0;
		transition: opacity var(--banto-duration-slow) var(--banto-ease-out, ease-out);
	}

	img.contain {
		object-fit: contain;
	}

	img.loaded {
		opacity: var(--banto-workspace-bg-opacity, 1);
	}

	@media (prefers-reduced-motion: reduce) {
		img {
			transition: none;
		}
	}
</style>
