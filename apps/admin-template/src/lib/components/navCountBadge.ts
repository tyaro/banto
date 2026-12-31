/**
 * What the sidebar shows for a navigation count (#1366), kept out of
 * `Sidebar.svelte` so it is unit-tested without a DOM.
 */
import type { NavCount } from '#lib/navCounts.svelte.js';

/** A badge's text: capped at `99+` so the row keeps its width (the exact number is in the label). */
export function navBadgeText(count: number): string {
	return count > 99 ? '99+' : String(count);
}

export interface NavCountBadge {
	/** The pill's text (`99+` at most). */
	text: string;
	/** `count.label(count)`: the accessible name and the tooltip. */
	label: string;
	/** Where the count's own link leads. Absent: the count cannot be pressed. */
	href?: string;
}

/**
 * The badge of an entry whose count is `value`, or `undefined` for nothing
 * to show (0: zero, not read yet, or not allowed). `dotOnly`: the folded
 * sidebar, where the badge is a dot - never a link of its own.
 */
export function navCountBadge(
	count: NavCount,
	value: number,
	dotOnly: boolean
): NavCountBadge | undefined {
	if (!(value > 0)) return undefined;
	const href = dotOnly ? undefined : count.href?.();
	return {
		text: navBadgeText(value),
		label: count.label(value),
		...(href === undefined ? {} : { href })
	};
}
