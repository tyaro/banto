<script lang="ts">
	/**
	 * Says what a navigation count's link opened when it led to the page already
	 * on screen (the list at `/items`, narrowed by the count). Any other move
	 * changes `document.title`, which SvelteKit's own announcer reads
	 * (`#lib/documentTitle.ts`); here the title stays, and nothing would be read.
	 *
	 * The shell keeps one, outside the sidebar: the drawer closes on the same
	 * press, and a live region in a hidden part is not read.
	 */
	import { onDestroy } from 'svelte';
	import { afterNavigate } from '$app/navigation';
	import { createCountLinkAnnouncement } from '#lib/countLinkAnnouncement.js';

	let text = $state('');
	const announcement = createCountLinkAnnouncement((next) => (text = next));

	/** The link was pressed. Said once the move to `href` is over, if it stayed on the page. */
	export function expect(href: string, what: string): void {
		announcement.expect(new URL(href, location.href).href, what);
	}

	afterNavigate((navigation) => announcement.navigated(navigation));
	onDestroy(() => announcement.stop());
</script>

<p class="announcement" role="status" data-testid="count-link-announcement">{text}</p>

<style>
	.announcement {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
</style>
