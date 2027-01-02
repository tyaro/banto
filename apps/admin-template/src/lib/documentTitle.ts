/**
 * The document's title per screen (WCAG 2.4.2). SvelteKit's route announcer
 * reads `document.title` after a navigation: with one title for every screen the
 * text does not change and a screen reader says nothing. Applied by the root
 * layout (`routes/+layout.svelte`).
 */
import * as m from '#lib/paraglide/messages.js';
import { loginBrand } from '#lib/banto/loginBrand.js';
import { withUsualLanguage } from '#lib/banto/displayLanguage.js';
import { isStartupDeferral } from '#lib/banto/startupGate.js';
import { BRAND, pageTitle } from '#lib/navigation.js';
import type { Role } from '#lib/permissions.js';
import type { RouteId } from '$app/types';

/** Routes that set their own `<title>` in `<svelte:head>`: left alone. */
const OWN_TITLE: readonly string[] = ['/panel/[id]', '/reach'];

/**
 * The own name of a screen below a nav entry (the entry's name alone would be the
 * same as its sibling screens'): the default export of a `screenName.ts` next to
 * that route's `+page.svelte`. There, not in a table here, so that removing the
 * route (scripts/scaffold.mjs) removes its name and message keys with it.
 */
const SCREEN_NAMES = new Map(
	Object.entries(
		import.meta.glob<() => string>('../routes/**/screenName.ts', {
			eager: true,
			import: 'default'
		})
	).map(([file, name]) => [file.slice('../routes'.length, -'/screenName.ts'.length), name])
);

export interface DocumentTitleState {
	pathname: string;
	routeId: RouteId | null;
	role: Role;
	/** `page.error`: the error page is shown instead of the screen. */
	error: App.Error | null;
	/** A language trial ended and the page waits to be loaded again (ADR-0044 "試し表示"). */
	leaving: boolean;
}

/** The screen's name, or `null` when there is none to give. */
function screenName({ pathname, routeId, role, error }: DocumentTitleState): string | null {
	// The error page is not the screen of the URL. Startup deferred: the splash is shown.
	if (error !== null) return isStartupDeferral(error) ? null : m['app.error.title']();
	const id: string | null = routeId;
	if (id === '/login') return m['auth.login']();
	if (id === '/password-change') return m['auth.changeRequiredTitle']();
	const entry = pageTitle(pathname, routeId, role);
	const names = [SCREEN_NAMES.get(id ?? '')?.(), entry === BRAND ? undefined : entry];
	// The narrower name first: "Account - Settings".
	return names.filter(Boolean).join(' - ') || null;
}

/** `<screen> - <app name>` (`<screen> - <nav entry> - <app name>` below an entry), the app name alone, or `null` = the route's own `<title>` stays. */
export function documentTitle(state: DocumentTitleState): string | null {
	// The app name is the one `scripts/rename.mjs` rewrites, like app.html's `<title>`.
	if (state.leaving) return loginBrand.name;
	if (state.error === null && OWN_TITLE.includes(state.routeId ?? '')) return null;
	// The browser keeps titles in its history: never a text that is only tried out (ADR-0044).
	const name = withUsualLanguage(() => screenName(state));
	return name === null ? loginBrand.name : `${name} - ${loginBrand.name}`;
}
