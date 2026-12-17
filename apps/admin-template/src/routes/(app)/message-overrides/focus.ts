/**
 * Where the focus goes when an action of the message-overrides screens ends.
 * A button that was disabled meanwhile has dropped the focus to the top of
 * the page: it goes back to that button (`trigger`), or to `fallback()` when
 * the button is gone or still disabled. A focus the user has moved elsewhere
 * stays there.
 */
export function restoreLostFocus(
	trigger: Element | null,
	fallback: () => HTMLElement | null
): void {
	// A button disabled a moment ago, or one in a dialog that is still fading out
	// (inert), counts as focused until the next frame: that focus is lost too.
	const active = document.activeElement;
	if (
		active !== null &&
		active !== document.body &&
		!active.matches(':disabled') &&
		active.closest('[inert]') === null
	) {
		return;
	}
	const usable =
		trigger?.isConnected &&
		trigger !== document.body &&
		!trigger.matches(':disabled') &&
		trigger.closest('[inert]') === null;
	const target = usable && trigger instanceof HTMLElement ? trigger : fallback();
	target?.focus();
}
