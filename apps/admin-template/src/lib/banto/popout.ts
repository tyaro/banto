/**
 * Pop-out panel windows (spec §5.3 v2 "ウィンドウ分離", Tauri only): this
 * app's binding of `@banto/admin-core`'s `createPanelPopOut` (ADR-0037).
 *
 * The behaviour is not here any more. The frontend half - open the window,
 * hear that it closed, put the panel back - is `@banto/admin-core`'s
 * `panelWindow.ts`; the Tauri half - one window per id, the
 * `banto://panel-closed` notice, the position / size memory, closing with
 * the main window - is the plugin `banto-tauri-panel`, registered in
 * `src-tauri/src/lib.rs` and allowed in `src-tauri/capabilities/default.json`
 * (`banto-tauri-panel:allow-open`, `banto-tauri-panel:allow-list`,
 * `banto-tauri-panel:allow-close` - the last one for `closeWindows`, which
 * the dashboard's "reset layout" calls: #1021).
 *
 * This file only hands over what admin-core does not import itself:
 * `isTauri`, `invoke` and `listen`, a `localStorage` entry for the memory of
 * the popped-out panels (#1013), and Svelte's reactivity for `isPoppedOut`
 * (#1014). It keeps the `@tauri-apps/api` imports in `lib/banto`
 * (conventions §10), out of the route.
 *
 * One thing it does decide: the title a window is opened with on a tab that
 * tries a language out (`usualPanelWindowArgs`, ADR-0044 "試し表示") - the
 * plugin keeps that title outside the page.
 *
 * It also holds the joint between the two packages that must not know each
 * other (conventions §4: admin-core imports no option): `createLayoutSaveWatch`
 * turns what `@banto/dock-svelte`'s layout store answers to each `commit`
 * into the promise admin-core's `restore` returns (#1019).
 */
import { createSubscriber } from 'svelte/reactivity';
import { invoke } from '@tauri-apps/api/core'; // safe to import outside Tauri (see setup.ts) - only ever CALLED when isTauri()
import {
	createPanelPopOut,
	PANEL_OPEN_COMMAND,
	type PanelPopOut,
	type PanelPopOutOptions,
	type PanelPopOutStorage,
	type PanelWindowContent
} from '@banto/admin-core';
import { languageWasTried, withUsualLanguage } from './displayLanguage';
import { isTauri } from './setup';

/**
 * Let the WebView publish the focus change before the pop-out button leaves
 * the dock (#1224). A visible but stalled renderer can skip this courtesy.
 * If the window hides, cancel the operation instead of opening it on return.
 */
export function waitForPopOutFocus(): Promise<boolean> {
	if (document.hidden) return Promise.resolve(false);
	return new Promise((resolve) => {
		const cancel = () => finish(false);
		const resume = () => finish(!document.hidden);
		function finish(proceed: boolean) {
			document.removeEventListener('visibilitychange', cancel);
			clearTimeout(timeout);
			cancelAnimationFrame(frame);
			resolve(proceed);
		}
		document.addEventListener('visibilitychange', cancel);
		const timeout = setTimeout(resume, 250);
		let frame = requestAnimationFrame(() => {
			frame = requestAnimationFrame(resume);
		});
	});
}

export async function notifyPanelReady(): Promise<void> {
	if (!isTauri()) return;
	const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
	const window = getCurrentWebviewWindow();
	await window.emitTo(window.label, 'banto://panel-ready');
}

/**
 * The memory of the popped-out panel ids (#1013) as one `localStorage` entry:
 * a JSON array of ids, removed when it is empty. Anything else found under
 * the key reads as "nothing". A storage that throws is admin-core's to
 * survive (it treats the memory as best effort).
 */
export function panelPopOutLocalStorage(key: string): PanelPopOutStorage {
	return {
		load: () => {
			const raw = localStorage.getItem(key);
			if (raw === null) return [];
			const value: unknown = JSON.parse(raw);
			return Array.isArray(value) ? value.filter((id): id is string => typeof id === 'string') : [];
		},
		save: (ids) => {
			if (ids.length === 0) localStorage.removeItem(key);
			else localStorage.setItem(key, JSON.stringify(ids));
		}
	};
}

/** `createLayoutSaveWatch()`: "the layout as it is from now on has been saved". */
export interface LayoutSaveWatch {
	/**
	 * Hand over what the layout store answered to a `commit`
	 * (`@banto/dock-svelte`'s `DockLayoutSaveOutcome`, by shape: only
	 * `'saved'` counts). Call it for EVERY report, in the order they are made.
	 */
	track: (outcome: Promise<string>) => void;
	/**
	 * Resolves `true` once a report made AFTER this call is saved. It stays
	 * pending while none is (a failed write, a write dropped with its session,
	 * no report at all): a later report that is saved still answers it, since
	 * that write carries the layout as it is then.
	 */
	next: () => Promise<boolean>;
}

/**
 * Joins the dock's layout store to the pop-out's `restore` (#1019). A panel
 * put back into the dock must stay in the pop-out's memory until the layout
 * that has it again is in the provider; the store answers that per `commit`,
 * but the report of a restored panel is made by the dock host, later, not by
 * `restore` itself. So the page routes every report through `track`, and
 * `restore` takes `next()` BEFORE it changes the dock and returns it:
 *
 * ```ts
 * const saves = createLayoutSaveWatch();
 * const reportLayout = (layout, reason) => saves.track(dockLayout.commit(layout, reason));
 * // <DockHost onLayoutCommit={reportLayout} />
 * restore: (id) => {
 * 	const saved = saves.next();
 * 	dock.open(id);
 * 	return saved;
 * }
 * ```
 *
 * Why "a report made after": a write already on its way when the panel came
 * back holds the layout without it, and its success says nothing. Why ANY
 * later report: each write holds the whole layout, so the first one that
 * lands settles it - also when the user has closed the panel again by then
 * (that is then what is saved, and what the next start must show).
 */
export function createLayoutSaveWatch(): LayoutSaveWatch {
	/** Reports handed to `track` so far. */
	let reports = 0;
	let waiting: { after: number; resolve: (saved: boolean) => void }[] = [];
	return {
		track: (outcome) => {
			const report = ++reports;
			void outcome.then(
				(result) => {
					if (result !== 'saved') return;
					const answered = waiting.filter((w) => w.after < report);
					waiting = waiting.filter((w) => w.after >= report);
					for (const w of answered) w.resolve(true);
				},
				() => {}
			);
		},
		next: () => {
			const after = reports;
			return new Promise<boolean>((resolve) => waiting.push({ after, resolve }));
		}
	};
}

export interface AppPanelPopOutOptions<C extends PanelWindowContent> extends Pick<
	PanelPopOutOptions<C>,
	'detach' | 'restore' | 'onError' | 'onListError'
> {
	/**
	 * `localStorage` key the popped-out panel ids are remembered under, so a
	 * panel that was out in a window when the app was closed is back in the
	 * dock at the next start (#1013). One key per dock, per user - the same
	 * owner as the dock's saved layout, since that layout is what lacks the
	 * panel. `null` = not remembered across a restart.
	 */
	storageKey: string | null;
	/**
	 * The title of the panel `id`, read from its definition at the call
	 * (`undefined` = not a panel this app defines). Give it whenever the titles
	 * are screen texts: the title of a window goes to the plugin, which keeps it
	 * as the native window's title and in that window's initialization script -
	 * outside this page. On a page that tries a language out (ADR-0044
	 * "試し表示") the dock holds the panel's title in that language, so the
	 * plugin is given this one instead, read in the usual language
	 * ({@link usualPanelWindowArgs}). Without it - and for an id it does not
	 * know - the title the caller passed goes on as it is.
	 */
	titleOf?: (id: string) => string | undefined;
}

/**
 * What the plugin's `open` is given for a window, with the title a page that
 * tries a language out must not hand over replaced (ADR-0044 "試し表示": its
 * texts stay in the memory of the page; PR #1289 review). Every way to a
 * window - a pop-out, `focus`, a window opened again - ends in this one
 * command, so the title is settled here and not at each caller.
 *
 * On a page that never showed a trial the arguments are returned as they
 * are. Otherwise the title is `titleOf(id)` read in the usual language
 * (`withUsualLanguage`) - also after the trial ended, since the dock still
 * holds the titles it was given meanwhile. An id `titleOf` does not know keeps
 * its title.
 */
export function usualPanelWindowArgs(
	args: Record<string, unknown> | undefined,
	titleOf: ((id: string) => string | undefined) | undefined
): Record<string, unknown> | undefined {
	if (args === undefined || titleOf === undefined || !languageWasTried()) return args;
	const { id } = args;
	if (typeof id !== 'string') return args;
	const title = withUsualLanguage(() => titleOf(id));
	return title === undefined ? args : { ...args, title };
}

// --- The window's background colour (Issue #1015) -------------------------
//
// What the current screen's background is, as `#rrggbb`, so a pop-out window
// is built in that colour and is not white until its page is drawn. The plugin
// takes it as `open`'s `background`; `createAppPanelPopOut` hands
// `readPageBackground` to admin-core, which asks at every open, so a theme
// change is followed. `cssColorToHex` is pure (tested without a DOM).

/** Smallest alpha treated as "this layer paints the background itself". */
const OPAQUE = 1;

const hex2 = (n: number) =>
	Math.min(255, Math.max(0, Math.round(n)))
		.toString(16)
		.padStart(2, '0');

/** A number or a percentage of `scale` (`rgb(50% ...)`, `alpha 50%`). */
function component(token: string, scale: number): number | undefined {
	if (!/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?%?$/i.test(token)) return undefined;
	const value = Number.parseFloat(token);
	return token.endsWith('%') ? (value / 100) * scale : value;
}

/**
 * Reads the CSS colour `value` (what `getComputedStyle(...).backgroundColor`
 * gives) as `#rrggbb`, or `undefined` when it is not an opaque colour this
 * can read: `rgb()` / `rgba()` (comma or space separated, `/ alpha`) and
 * `color(srgb r g b)`. Anything else - `transparent`, an alpha below 1, a
 * keyword, `oklch()`, ... - is `undefined`. (Browsers keep an `oklch()`
 * colour as written when computing it, so the theme's own colours come back
 * as that; `readPageBackground` has a fallback for them.)
 */
export function cssColorToHex(value: string): string | undefined {
	const match = /^\s*(rgba?|color)\(\s*([^)]*?)\s*\)\s*$/i.exec(value);
	if (!match) return undefined;
	const isColorFn = match[1].toLowerCase() === 'color';
	// "r g b / a" and "r, g, b, a" differ only in their separators.
	const tokens = match[2].split(/[\s,/]+/).filter((t) => t !== '');
	if (isColorFn && tokens.shift()?.toLowerCase() !== 'srgb') return undefined;
	if (tokens.length !== 3 && tokens.length !== 4) return undefined;
	if (tokens.length === 4) {
		const alpha = component(tokens[3], 1);
		if (alpha === undefined || alpha < OPAQUE) return undefined;
	}
	const channels = tokens.slice(0, 3).map((t) => component(t, isColorFn ? 1 : 255));
	if (channels.some((c) => c === undefined)) return undefined;
	const [r, g, b] = channels.map((c) => (isColorFn ? c! * 255 : c!));
	return `#${hex2(r)}${hex2(g)}${hex2(b)}`;
}

/**
 * What the DOM side needs: injected so the walk is testable without a
 * browser's computed styles (the default reads the real `document`).
 */
export interface BackgroundEnvironment {
	/** Elements to look at, innermost first (default: `body`, `documentElement`). */
	elements: () => Element[];
	/** `getComputedStyle(element).backgroundColor`. */
	computed: (element: Element) => string;
	/**
	 * Turns a colour `cssColorToHex` cannot read (`oklch()`, a keyword, ...)
	 * into `#rrggbb` by painting it - or `undefined` when it cannot.
	 */
	rasterize?: (color: string) => string | undefined;
}

/** Paints `color` on a 1x1 canvas and reads the pixel back (any CSS colour the browser knows). */
function rasterizeWithCanvas(color: string): string | undefined {
	try {
		const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
		if (!context) return undefined;
		// An unparsable colour leaves `fillStyle` at its old value; a sentinel
		// tells that apart from "painted black".
		context.fillStyle = '#010203';
		context.fillStyle = color;
		context.clearRect(0, 0, 1, 1);
		context.fillRect(0, 0, 1, 1);
		const [r, g, b, a] = context.getImageData(0, 0, 1, 1).data;
		if (a !== 255) return undefined;
		return `#${hex2(r)}${hex2(g)}${hex2(b)}`;
	} catch {
		return undefined;
	}
}

const domEnvironment: BackgroundEnvironment = {
	elements: () => [document.body, document.documentElement].filter((e) => e != null),
	computed: (element) => getComputedStyle(element).backgroundColor,
	rasterize: rasterizeWithCanvas
};

/**
 * The background of the current screen as `#rrggbb`: the first of `body`,
 * then `html` (the theme paints `html`) whose background is not transparent.
 * `undefined` when there is none or it cannot be read - the plugin's own
 * default applies then. Never throws (a colour is a nicety).
 */
export function readPageBackground(
	environment: BackgroundEnvironment = domEnvironment
): string | undefined {
	try {
		for (const element of environment.elements()) {
			const value = environment.computed(element).trim();
			if (value === '' || value === 'transparent' || /^rgba\(.*[\s,/]0\)$/i.test(value)) continue;
			const direct = cssColorToHex(value);
			if (direct) return direct;
			// Readable but not a plain colour (oklch, a keyword): let the
			// browser convert it.
			const painted = environment.rasterize?.(value);
			if (painted) return painted;
		}
	} catch {
		// fall through
	}
	return undefined;
}

/**
 * `createPanelPopOut` with this app's Tauri functions filled in. In a plain
 * browser the result's `onPopOut` is `undefined` (the dock then draws no
 * pop-out button), `connect()` registers nothing and `isPoppedOut` is always
 * `false`.
 *
 * `isPoppedOut` is reactive here: read in a `$derived` / `$effect` / the
 * template, it re-runs them when a panel is popped out or put back.
 */
export function createAppPanelPopOut<C extends PanelWindowContent>(
	options: AppPanelPopOutOptions<C>
): PanelPopOut<C> {
	const { storageKey, titleOf, ...rest } = options;
	const popOut = createPanelPopOut<C>({
		isTauri,
		invoke: (command, args) =>
			invoke(command, command === PANEL_OPEN_COMMAND ? usualPanelWindowArgs(args, titleOf) : args),
		// Dynamic import: `listen` talks to a Tauri IPC channel that does not
		// exist in a browser tab (same reasoning as setup.ts's event provider).
		listen: async (event, cb) => (await import('@tauri-apps/api/event')).listen(event, cb),
		background: readPageBackground,
		storage: storageKey === null ? undefined : panelPopOutLocalStorage(storageKey),
		...rest
	});
	// admin-core tells "the popped-out set changed" through a plain
	// subscription; this turns it into a dependency of whoever reads.
	const track = createSubscriber((update) => popOut.subscribe(update));
	return {
		...popOut,
		isPoppedOut: (id) => {
			track();
			return popOut.isPoppedOut(id);
		}
	};
}
