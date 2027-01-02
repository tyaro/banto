/**
 * What `CountLinkAnnouncer.svelte` says, apart from its element: the text of a
 * navigation count's link that led to the page already on screen.
 *
 * A press is good for one thing only: the navigation that begins next, and only
 * if that is the link's own. Whatever comes of it - done, called off, overtaken
 * by another - the press is used up, so an old count is never read after a later
 * move to the same URL (the browser's back button, say).
 */
interface Move {
	type: string;
	from: { url: URL } | null;
	to: { url: URL } | null;
}

type Press = Pick<
	MouseEvent,
	'button' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey' | 'defaultPrevented'
>;

/** The text goes in this long after it was emptied, so the same text is read again. */
export const SAY_AFTER_MS = 100;

/** Whether the press opens the link in this tab (not a new tab or window, not a download). */
function opensHere(event: Press): boolean {
	return (
		event.button === 0 &&
		!(event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) &&
		!event.defaultPrevented
	);
}

export function createCountLinkAnnouncement(say: (text: string) => void) {
	let pressed: { href: string; text: string } | null = null;
	/** The press whose navigation is under way. */
	let moving: string | null = null;
	let timer: ReturnType<typeof setTimeout> | undefined;
	function reset(): void {
		moving = null;
		clearTimeout(timer);
	}
	return {
		/** The link to `href` (absolute) was pressed. */
		pressed(event: Press, href: string, text: string): void {
			pressed = opensHere(event) ? { href, text } : null;
		},
		/** A navigation begins, or is asked for and called off (`beforeNavigate`). */
		leaving({ type, from, to }: Move): void {
			const was = pressed;
			pressed = null;
			reset();
			say('');
			if (!was || type !== 'link' || to?.url.href !== was.href) return;
			// Another page has another title, which is read.
			if (from?.url.pathname === to.url.pathname) moving = was.text;
		},
		/** The navigation is over (`afterNavigate`). */
		arrived({ type }: Pick<Move, 'type'>): void {
			const text = moving;
			reset();
			if (text !== null && type === 'link') timer = setTimeout(() => say(text), SAY_AFTER_MS);
		},
		stop(): void {
			pressed = null;
			reset();
		}
	};
}
