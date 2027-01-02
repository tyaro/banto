/**
 * What `CountLinkAnnouncer.svelte` says, apart from its element: the text of a
 * navigation count's link that led to the page already on screen.
 *
 * A press is good for its own move only, and a move is the press's own when it is
 * a link's and ends at the link's URL. Both ends are looked at, because neither is
 * enough: SvelteKit does not call `beforeNavigate` for a link pressed while another
 * move is under way, nor for a redirect, and a move that is called off has no
 * `afterNavigate`. So an old count is never read after another move, nor after a
 * later one to the same URL (the browser's back button, say).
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
	/** `begun`: its `beforeNavigate` has been. */
	let press: { href: string; text: string; begun: boolean } | null = null;
	let timer: ReturnType<typeof setTimeout> | undefined;
	return {
		/** The link to `href` (absolute) was pressed. */
		pressed(event: Press, href: string, text: string): void {
			if (!opensHere(event)) return;
			clearTimeout(timer);
			press = { href, text, begun: false };
		},
		/** A navigation begins, or is asked for and called off (`beforeNavigate`). */
		leaving({ type, to }: Move): void {
			clearTimeout(timer);
			say('');
			if (press && !press.begun && type === 'link' && to?.url.href === press.href) {
				press.begun = true;
			} else {
				press = null;
			}
		},
		/** A navigation is over (`afterNavigate`). */
		arrived({ type, from, to }: Move): void {
			const own = type === 'link' && press !== null && to?.url.href === press.href ? press : null;
			press = null;
			clearTimeout(timer);
			say('');
			// Another page has another title, which is read.
			if (!own || from?.url.pathname !== to?.url.pathname) return;
			timer = setTimeout(() => say(own.text), SAY_AFTER_MS);
		},
		stop(): void {
			press = null;
			clearTimeout(timer);
		}
	};
}
