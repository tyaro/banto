/**
 * Re-resolve the panel titles of a saved dock layout in today's locale (#729 review).
 *
 * A saved `DockLayout` carries each panel's `title` as it was when the layout was written, so a
 * layout saved in `ja` and opened in `en` would show Japanese in the title bars and in the dock's
 * own action names (`panelMenu(title)` and so on). This is the `validate` hook of
 * `createDockLayoutStore`: positions, sizes and open / docked state are kept as stored; only the
 * `title` of a panel the app knows (by id) is replaced. An unknown id (an adopter's panel, a
 * stale entry) keeps what was stored. A value that is not JSON is returned unchanged for the
 * dock's own `hydrate` validation to reject.
 *
 * Titles live in: `floating[]` (also a closed window hidden from the dock, `dockShare`), the docked tree's
 * panel nodes and tab-group children, `autoHidden[].node` (a panel or a tab group), and the tree
 * of the places of the regions in the edge bands (`dockedWithAutoHidden`: the docked tree again,
 * with those regions' panes in it).
 *
 * **The other direction** (ADR-0044 "試し表示", PR #1289 review): a layout that is WRITTEN carries
 * the titles too. On a page that tries a language out they are that language's texts, which must
 * stay in the memory of the page - so what the store writes (the local copy and the provider's
 * value) gets its titles read again in the usual language: `usualPanelTitles`, put around the
 * store's two ways out by `savingUsualTitles` (the provider) and `usualTitleStorage` (the local
 * copy). The dock itself, and so the screen, keeps the titles it shows. A page that never showed
 * a trial is given the provider and the storage it would have had (nothing is wrapped).
 *
 * App layer only. Removed together with the dock by `scripts/scaffold.mjs` (`removeDock`).
 */
import { languageWasTried, withUsualLanguage } from './displayLanguage';

type Json = Record<string, unknown>;

const isObject = (v: unknown): v is Json =>
	typeof v === 'object' && v !== null && !Array.isArray(v);

export function refreshPanelTitles(
	json: string,
	titleOf: (id: string) => string | undefined
): string {
	let layout: unknown;
	try {
		layout = JSON.parse(json);
	} catch {
		return json;
	}
	if (!isObject(layout)) return json;

	const fix = (node: unknown): void => {
		if (!isObject(node)) return;
		if (typeof node.id === 'string' && (node.type === 'panel' || node.type === undefined)) {
			const title = titleOf(node.id);
			if (title !== undefined) node.title = title;
		}
		if (Array.isArray(node.children)) node.children.forEach(fix);
	};

	if (Array.isArray(layout.floating)) layout.floating.forEach(fix);
	fix(layout.docked);
	if (Array.isArray(layout.autoHidden)) {
		for (const entry of layout.autoHidden) if (isObject(entry)) fix(entry.node);
	}
	fix(layout.dockedWithAutoHidden);
	return JSON.stringify(layout);
}

/**
 * `json` as it may be written somewhere that outlives the page: on a page that showed a trial
 * (also after it ended - the dock still holds the titles it was given meanwhile) the titles are
 * `titleOf(id)` read in the usual language; otherwise `json` itself. `titleOf` must read the text
 * at the call (a message function, a lazy `title` getter), not return one it kept.
 */
export function usualPanelTitles(
	json: string,
	titleOf: (id: string) => string | undefined
): string {
	if (!languageWasTried()) return json;
	return withUsualLanguage(() => refreshPanelTitles(json, titleOf));
}

/** The part of a settings provider a dock layout store uses (`@banto/dock-svelte`'s `DockLayoutSettings`, by shape). */
interface LayoutSettings {
	get(key: string): Promise<{ readonly value: string | null }>;
	set(key: string, value: string, options?: { keepalive?: boolean }): Promise<unknown>;
	remove?(key: string, options?: { keepalive?: boolean }): Promise<unknown>;
	sessionGuard?(): () => boolean;
}

/**
 * `provider` for a dock layout store (`provider: () => savingUsualTitles(getUiSettings(), titleOf)`):
 * what it is asked to save goes through {@link usualPanelTitles}. `provider` itself on a page that
 * never showed a trial.
 */
export function savingUsualTitles(
	provider: LayoutSettings,
	titleOf: (id: string) => string | undefined
): LayoutSettings {
	if (!languageWasTried()) return provider;
	const wrapped: LayoutSettings = {
		get: (key) => provider.get(key),
		set: (key, value, ...rest) => provider.set(key, usualPanelTitles(value, titleOf), ...rest)
	};
	if (typeof provider.remove === 'function') {
		wrapped.remove = (key, ...rest) => provider.remove!(key, ...rest);
	}
	if (typeof provider.sessionGuard === 'function') {
		wrapped.sessionGuard = () => provider.sessionGuard!();
	}
	return wrapped;
}

/**
 * `storage` for a dock layout store (the first-paint copy): `undefined` - the store's own default,
 * the global `localStorage` - on a page that never showed a trial; otherwise `localStorage` with
 * {@link usualPanelTitles} applied to what is written (`null` where there is no storage, as the
 * store's default decides).
 */
export function usualTitleStorage(
	titleOf: (id: string) => string | undefined
): Storage | null | undefined {
	if (!languageWasTried()) return undefined;
	let storage: Storage;
	try {
		if (typeof localStorage === 'undefined') return null;
		storage = localStorage;
	} catch {
		return null;
	}
	return {
		get length() {
			return storage.length;
		},
		clear: () => storage.clear(),
		key: (index) => storage.key(index),
		getItem: (key) => storage.getItem(key),
		removeItem: (key) => storage.removeItem(key),
		setItem: (key, value) => storage.setItem(key, usualPanelTitles(value, titleOf))
	};
}
