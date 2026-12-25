/**
 * Where `BantoForm` puts the focus when a submit stops on errors (Issue #1349).
 * It works on the rendered DOM, so an injected input (possibly inside a
 * `display: contents` wrapper) is handled like a native one.
 */
const FOCUSABLE =
	'input:not([type="hidden"]), select, textarea, button, a[href], [tabindex], [contenteditable]:not([contenteditable="false"])';

function isUsable(el: HTMLElement, root: HTMLElement): boolean {
	if (el.matches(':disabled') || el.getAttribute('tabindex') === '-1') return false;
	if (el.closest('[hidden], [inert]')) return false;
	if (getComputedStyle(el).visibility === 'hidden') return false;
	for (let node: HTMLElement | null = el; node && node !== root; node = node.parentElement) {
		if (getComputedStyle(node).display === 'none') return false;
	}
	return true;
}

/** The field's controls, the one to try first at the front. */
function candidatesOf(field: HTMLElement, controlId: string): HTMLElement[] {
	const all = [...field.querySelectorAll<HTMLElement>(FOCUSABLE)];
	const own = all.find((el) => el.id === controlId);
	// A radio group is entered at its chosen radio, as with Tab.
	const chosen = all.find(
		(el) => el instanceof HTMLInputElement && el.type === 'radio' && el.checked
	);
	return [...new Set([chosen, own, ...all].filter((el): el is HTMLElement => !!el))];
}

/**
 * Focus the first control that takes it among `fields` (the invalid ones, in
 * display order) and scroll it into view. A field with nothing to focus is
 * passed over; with none at all, the first field is only scrolled to.
 */
export function focusFirstInvalid(
	root: HTMLElement,
	fields: HTMLElement[],
	controlIdOf: (name: string) => string
): void {
	const nearest: ScrollIntoViewOptions = { block: 'nearest', inline: 'nearest' };
	for (const field of fields) {
		for (const el of candidatesOf(field, controlIdOf(field.dataset.field ?? ''))) {
			if (!isUsable(el, root)) continue;
			el.focus();
			if (document.activeElement !== el) continue;
			// The whole field (label, error) if it fits; the control in any case.
			field.scrollIntoView?.(nearest);
			el.scrollIntoView?.(nearest);
			return;
		}
	}
	fields[0]?.scrollIntoView?.(nearest);
}
