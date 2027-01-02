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
	import { afterNavigate, beforeNavigate } from '$app/navigation';
	import { createCountLinkAnnouncement } from '#lib/countLinkAnnouncement.js';

	let text = $state('');
	const announcement = createCountLinkAnnouncement((next) => (text = next));

	/** The link was pressed. Said once its own move is over, if that stayed on the page. */
	export function pressed(
		event: MouseEvent & { currentTarget: HTMLAnchorElement },
		what: string
	): void {
		announcement.pressed(event, event.currentTarget.href, what);
	}

	// Shallow: the list takes `?view=` off its own URL - no move of the user's.
	beforeNavigate((navigation) => {
		if (!navigation.shallow) announcement.leaving(navigation);
	});
	afterNavigate((navigation) => {
		if (!navigation.shallow) announcement.arrived(navigation);
	});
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
