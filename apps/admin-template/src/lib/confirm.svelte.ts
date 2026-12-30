/**
 * The app's confirm store: one `@banto/ui` store (Issue #556), shown by
 * `ConfirmHost` (components/ConfirmHost.svelte) in the root layout. Handlers
 * ask with
 *
 *     if (!(await confirmAction({ title, message, danger: true }))) return;
 *
 * in place of `window.confirm`. The unsaved-changes guard (`unsavedChanges.ts`)
 * uses it too, by holding the move while it asks. What stays on
 * `window.confirm`: the window-close guard (banto/windowCloseGuard.ts), and a
 * move that unloads the page.
 */
import { createConfirmStore, type ConfirmOptions } from '@banto/ui';

export const confirmStore = createConfirmStore();

/** Shows the in-page confirm dialog; `true` when the user confirmed. */
export function confirmAction(options: ConfirmOptions): Promise<boolean> {
	return confirmStore.confirm(options);
}
