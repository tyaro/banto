/**
 * What `CountLinkAnnouncer.svelte` says, apart from its element: the text of a
 * navigation count's link that led to the page already on screen.
 */
interface Move {
	from: { url: URL } | null;
	to: { url: URL } | null;
}

/** The text goes in this long after it was emptied, so the same text is read again. */
export const SAY_AFTER_MS = 100;

export function createCountLinkAnnouncement(say: (text: string) => void) {
	let pressed: { href: string; text: string } | null = null;
	let timer: ReturnType<typeof setTimeout> | undefined;
	return {
		/** The link to `href` (absolute) was pressed. */
		expect(href: string, text: string): void {
			pressed = { href, text };
		},
		/** A navigation is over (`afterNavigate`). */
		navigated({ from, to }: Move): void {
			const was = pressed;
			pressed = null;
			clearTimeout(timer);
			say('');
			// Another move: the link opened a new tab, or its own move was called off.
			if (!was || to?.url.href !== was.href) return;
			// Another page has another title, which is read.
			if (from?.url.pathname !== to.url.pathname) return;
			timer = setTimeout(() => say(was.text), SAY_AFTER_MS);
		},
		stop(): void {
			clearTimeout(timer);
		}
	};
}
