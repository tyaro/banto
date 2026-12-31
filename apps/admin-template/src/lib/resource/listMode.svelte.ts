/**
 * Which load mode the resource list shows, and which one is the user's own
 * choice (Svelte 5 runes; kept out of `ResourceListPage` so the rule is
 * unit-tested without a DOM).
 *
 * The two are the same until a link opens the list "on the server, exactly"
 * (`?view=<id>&view.strict=server`, #1366 - a navigation count's link): the
 * list then SHOWS the server grid, but that is the link's doing, not the
 * user's, so it must not replace the load mode they saved (#215). `toSave`
 * is what the page stores: nothing while the shown mode came from a link,
 * and the shown mode again from the moment the user picks one themselves.
 */
import type { ListLoadMode } from './types';

export class ListModeState {
	#shown: ListLoadMode = $state('server');
	#fromLink = $state(false);

	/** `initial`: the mode the list opens in (`initialLoadMode`). */
	constructor(initial: ListLoadMode) {
		this.#shown = initial;
	}

	/** The mode on screen. */
	get shown(): ListLoadMode {
		return this.#shown;
	}

	/** The mode to store as the user's own, or `null`: store nothing now. */
	get toSave(): ListLoadMode | null {
		return this.#fromLink ? null : this.#shown;
	}

	/** The user picked a mode (the "View" menu, the row-limit notice's button). */
	choose(mode: ListLoadMode): void {
		this.#fromLink = false;
		this.#shown = mode;
	}

	/** A link asked for the server grid. Already on it: nothing changes (and it stays saved). */
	showServerForLink(): void {
		if (this.#shown === 'server') return;
		this.#fromLink = true;
		this.#shown = 'server';
	}
}
