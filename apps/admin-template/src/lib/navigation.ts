/**
 * Sidebar navigation definition.
 *
 * From M2, entries for CRUD pages are derived from resource definitions
 * (spec §3.1); manual entries like the ones below remain possible.
 */
import { getDataProvider } from '@banto/admin-core';
import { isPathActive, resolveAppPath, type AppPath } from '#lib/appPath.js';
import type { Component } from 'svelte';
import type { RouteId } from '$app/types';
import { isDemoBuild } from '#lib/banto/environment.js';
import { resources } from '#lib/banto/resources/index.js';
import { isAdmin, type Role } from '#lib/permissions.js';
import * as m from '#lib/paraglide/messages.js';
import { serverStrictViewHref } from '#lib/resource/listViews.js';
import { navCountListParams, navCountProblem, navCountView } from '#lib/resource/navCount.js';
import { recordPageTitle } from '#lib/resource/recordPageTitle.js';
import type { AppResourceDefinition } from '#lib/resource/types.js';
import type { NavCount, NavCountEntry } from '#lib/navCounts.svelte.js';
// [scaffold:message-overrides] begin
// The entry of the message-overrides edit screen (ADR-0044 decision 9). It carries its label and icon
// itself, like a resource entry: the unions below are edited by exact text (scripts/scaffold.mjs).
import { Languages } from '@lucide/svelte';
import { messageOverridesEditable } from '#lib/banto/messageOverridesLoader.js';
// [scaffold:message-overrides] end
// [scaffold:trash-screen] begin
// The trash screen's entry (Issue #1361), with its own label and icon for the same reason.
import { Trash2 } from '@lucide/svelte';
import { isTrashScreenAvailable } from '#lib/banto/trashAdmin.js';
// [scaffold:trash-screen] end

/** Icon resolution key (visual-refresh-design.md §5.1). Resolved to an actual
 *  icon component only in the display layer (#lib/components/navIcons.ts) -
 *  this module stays UI-agnostic. */
export type NavIconKey = 'dashboard' | 'tree' | 'users' | 'audit-log' | 'settings';

/** Paraglide message key for a nav entry's visible label (i18n layer ②,
 *  ADR-0005). The label itself is resolved at render time via `m[labelKey]()`
 *  so it tracks the active locale — see `pageTitle` below and Sidebar.svelte. */
export type NavLabelKey =
	'nav.dashboard' | 'nav.tree' | 'nav.users' | 'nav.auditLog' | 'nav.settings';

/** Keys of the demo-only catalog entry (`NavItem.demoOnly`). Kept out of the unions above on purpose:
 *  scaffold's removers edit those unions by exact text (scripts/scaffold.mjs). */
export type DemoNavIconKey = 'ui-demo' | 'chart-gallery' | 'theme-lab';
export type DemoNavLabelKey = 'nav.uiDemo' | 'nav.chartGallery' | 'nav.themeLab';

/** Dictionary key of a nav group's name (`NavItem.group`). A separate union from the icon / label
 *  unions above on purpose: scaffold's removers edit those by exact text (scripts/scaffold.mjs). */
export type NavGroupKey = 'nav.group.demo';

export interface NavItem {
	path: AppPath;
	/** Fixed pages name a dictionary key; resource entries give `label` instead. */
	labelKey?: NavLabelKey | DemoNavLabelKey;
	/** Lazy label (resource entries: `nav.label` or the resource label). Read it via `navLabel()`. */
	label?: () => string;
	/** Fixed pages use a key resolved in navIcons.ts; resource entries carry the component from `nav.icon`. */
	icon: NavIconKey | DemoNavIconKey | Component;
	/** Resource whose current localized label is passed to route-specific titles. */
	pageTitleResource?: string;
	/** Exact route IDs keep static child pages distinct from record-edit routes. */
	pageTitles?: Partial<Record<RouteId, (resourceLabel: string, role?: Role) => string>>;
	/** Spec M10 RBAC: only shown to the `admin` role. Undefined/false = visible to every role. */
	adminOnly?: boolean;
	/**
	 * admin-core resource name whose `invalidate()` bus (spec §3.4 - own
	 * mutations AND `resource_changed` server events) feeds this entry's
	 * unseen-change badge (#lib/navBadges.svelte.ts, wired by
	 * routes/(app)/+layout.svelte). Undefined = no badge for this entry.
	 */
	badgeResource?: string;

	/**
	 * A count on this entry ("3 overdue", #1366): `read` says how many,
	 * `#lib/navCounts.svelte.ts` decides when to ask (wired by
	 * routes/(app)/+layout.svelte for the entries a session sees). The sidebar,
	 * the dock and the menu bar show it; only the sidebar makes it a link of
	 * its own next to the entry (`href`). An entry has one badge: with a count,
	 * `badgeResource` is neither shown nor counted.
	 * A resource entry gets this from `nav.count` (a view's id).
	 */
	count?: NavCount;

	/**
	 * Opt-in allowlist for the LAN "viewer-public" session
	 * (viewer-public-plan §3.1-6, ADR-0012): `sessionStore.publicViewer`
	 * sessions see ONLY entries with `publicViewer: true` in the sidebar, and
	 * `(app)/+layout.ts`'s guard redirects any other path to the first such
	 * entry. This narrows the SCREEN surface only - the actual data boundary
	 * is RBAC's `viewer` role (ADR-0012 §帰結), so this flag must never be
	 * treated as an authorization check. Undefined/false = hidden from a
	 * public-viewer session. Template default: `/dashboard` and `/items`.
	 */
	publicViewer?: boolean;

	/**
	 * Show this entry in the sidebar / command palette only in the static demo
	 * build (`VITE_BANTO_DEMO=1`, see `isDemoBuild`). The route itself stays
	 * reachable by URL in every build - this hides the nav entry, nothing more
	 * (a catalog page like `/ui-demo`, not a feature).
	 */
	demoOnly?: boolean;

	/**
	 * Show this entry only while this returns `true` (asked whenever a session's entries are listed,
	 * `navSections()`): for a screen that exists only in some ways of running the app. Like
	 * `adminOnly`, it hides the entry and nothing more - the route guards itself. Undefined = always.
	 */
	available?: () => boolean;

	/**
	 * Group this entry belongs to (nav-menubar-plan §4.10). Entries sharing a key are gathered at the
	 * first member's position by `navBarEntries()`. Ignored for `adminOnly` entries (the admin nav is
	 * one group of its own). Undefined = a standalone entry.
	 */
	group?: NavGroupKey;
}

export { isPathActive, resolveAppPath, type AppPath } from '#lib/appPath.js';
export type { NavCount } from '#lib/navCounts.svelte.js';

/** The entry's visible label, resolved lazily so it follows the active locale. */
export function navLabel(item: NavItem): string {
	return item.label ? item.label() : m[item.labelKey as NavLabelKey | DemoNavLabelKey]();
}

/**
 * A resource's `nav.count` as the entry's count (#1366): the view's `filters`
 * and `search` counted by the server (`limit: 0`, read again on every call),
 * the link that opens that view "on the server, exactly", and the resource's
 * own changes as what reads it again. A declaration that cannot work
 * (`navCountProblem`) gives no count; `defineResource` already threw for it,
 * so this only meets definitions written without that helper.
 */
export function resourceNavCount(resource: AppResourceDefinition): NavCount | undefined {
	const declared = resource.nav ? resource.nav.count : undefined;
	if (!declared) return undefined;
	const problem = navCountProblem(resource);
	const view = navCountView(resource);
	if (problem !== null || !view) {
		if (import.meta.env.DEV) console.error(`[banto] ${problem} The count is not shown.`);
		return undefined;
	}
	return {
		read: async () =>
			(await getDataProvider().getList(resource.name, navCountListParams(view))).totalCount,
		label: declared.label,
		href: () => serverStrictViewHref(resolveAppPath(resource.path), view.id),
		resources: [resource.name],
		...(declared.intervalMs === undefined ? {} : { intervalMs: declared.intervalMs })
	};
}

/**
 * Entries derived from the resource definitions (ADR-0030 §8): every resource
 * with a `nav` object, in `resources` array order (placed right after the
 * dashboard). Labels stay functions so module evaluation does not freeze the
 * locale. `nav` false/undefined = no entry.
 */
function resourceNavItems(): NavItem[] {
	return resources.flatMap((resource) => {
		const nav = resource.nav;
		if (!nav) return [];
		const count = resourceNavCount(resource);
		const createRoute = `/(app)${resource.path}/new`;
		const editRoute = `/(app)${resource.path}/[id]`;
		return [
			{
				path: resource.path,
				label: nav.label ?? (() => resource.label),
				icon: nav.icon,
				// One badge per entry (N8): with a count the unseen-change badge is off.
				badgeResource: nav.badge && !count ? resource.name : undefined,
				...(count ? { count } : {}),
				pageTitleResource: resource.name,
				pageTitles: {
					[createRoute]: (name: string) => m['resource.createTitle']({ resource: name }),
					[editRoute]: (name: string, role?: Role) => recordPageTitle(resource, role, name)
				} as NavItem['pageTitles'],
				publicViewer: nav.publicViewer,
				adminOnly: nav.adminOnly,
				group: nav.group
			}
		];
	});
}

const allNavItems: NavItem[] = [
	{ path: '/dashboard', labelKey: 'nav.dashboard', icon: 'dashboard', publicViewer: true },
	...resourceNavItems(),
	{ path: '/tree', labelKey: 'nav.tree', icon: 'tree' },
	{
		path: '/ui-demo',
		labelKey: 'nav.uiDemo',
		icon: 'ui-demo',
		demoOnly: true,
		group: 'nav.group.demo'
	},
	{
		path: '/chart-gallery',
		labelKey: 'nav.chartGallery',
		icon: 'chart-gallery',
		demoOnly: true,
		group: 'nav.group.demo'
	},
	{
		path: '/theme-lab',
		labelKey: 'nav.themeLab',
		icon: 'theme-lab',
		demoOnly: true,
		group: 'nav.group.demo'
	},
	{ path: '/users', labelKey: 'nav.users', icon: 'users', adminOnly: true },
	{ path: '/audit-log', labelKey: 'nav.auditLog', icon: 'audit-log', adminOnly: true },
	// [scaffold:trash-screen] begin
	{
		path: '/trash',
		label: () => m['trash.nav'](),
		icon: Trash2,
		adminOnly: true,
		// Not in the demo: there is no server trash to show.
		available: isTrashScreenAvailable
	},
	// [scaffold:trash-screen] end
	// [scaffold:message-overrides] begin
	{
		path: '/message-overrides',
		label: () => m['messageOverrides.nav'](),
		icon: Languages,
		adminOnly: true,
		// Not in the demo (no stored overrides) and not in a build without the override hook.
		available: messageOverridesEditable
	},
	// [scaffold:message-overrides] end
	{ path: '/settings', labelKey: 'nav.settings', icon: 'settings' }
];

/** The entries the shell shows: `demoOnly` ones only in the demo build (`isDemoBuild()` is a build-time constant). */
export const navItems: NavItem[] = allNavItems.filter((item) => !item.demoOnly || isDemoBuild());

/** `navItems` entries visible to a LAN "viewer-public" session (see `NavItem.publicViewer`'s doc comment). Order preserved - the first entry is the guard's redirect target. */
export function publicNavItems(): NavItem[] {
	return navItems.filter((item) => item.publicViewer);
}

/**
 * The sidebar's two sections for a session: `main` (primary nav) and `admin`
 * (own heading). Pure - the session values come in as arguments so this module
 * stays UI-agnostic (Sidebar.svelte passes `sessionStore` fields).
 *
 * Spec M10 RBAC: admin-only entries (the user-management page) are hidden
 * rather than shown disabled - navigation-level hiding, same as
 * routes/(app)/users/+page.ts redirecting a non-admin instead of rendering a
 * 403 screen.
 *
 * viewer-public-plan §3.1-6 (ADR-0012): a LAN "viewer-public" session sees ONLY
 * the `publicViewer` allowlist and never the admin section, regardless of role
 * (a publicViewer grant identity's role is always `viewer`, so `admin` would
 * already be empty, but the explicit check keeps this correct even if that
 * ever changed).
 */
export function navSections(session: { publicViewer: boolean; role: Role }): {
	main: NavItem[];
	admin: NavItem[];
} {
	const available = (item: NavItem) => item.available?.() ?? true;
	return {
		main: (session.publicViewer
			? publicNavItems()
			: navItems.filter((item) => !item.adminOnly)
		).filter(available),
		admin:
			!session.publicViewer && isAdmin(session.role)
				? navItems.filter((item) => item.adminOnly && available(item))
				: []
	};
}

/** The entries of a session's sections that declare a count: what `navCounts.start` is given (#1366). */
export function navCountEntries(sections: ReturnType<typeof navSections>): NavCountEntry[] {
	return [...sections.main, ...sections.admin].flatMap((item) =>
		item.count ? [{ path: item.path, count: item.count }] : []
	);
}

/**
 * The entries whose unseen changes are counted (`navBadges`): the ones with a `badgeResource` and
 * no `count` - an entry has one badge (nav-count-design N8), in every form of the nav.
 */
export function navBadgeItems(items: NavItem[]): (NavItem & { badgeResource: string })[] {
	return items.filter(
		(item): item is NavItem & { badgeResource: string } =>
			item.badgeResource !== undefined && item.count === undefined
	);
}

/** One slot of a grouped nav bar: a standalone entry, or a group of entries gathered at the first member's position. */
export type NavBarEntry =
	{ kind: 'item'; item: NavItem } | { kind: 'group'; key: NavGroupKey; items: NavItem[] };

/**
 * Orders `items` into bar slots (nav-menubar-plan §4.10). A group sits where its first member is and
 * collects the later members too, in their original order. `adminOnly` entries ignore `group`. Pure -
 * apply it to an already-filtered list (e.g. `navSections().main`).
 */
export function navBarEntries(items: NavItem[]): NavBarEntry[] {
	const entries: NavBarEntry[] = [];
	const groups = new Map<NavGroupKey, NavItem[]>();
	for (const item of items) {
		if (!item.group || item.adminOnly) {
			entries.push({ kind: 'item', item });
			continue;
		}
		const members = groups.get(item.group);
		if (members) {
			members.push(item);
		} else {
			const created = [item];
			groups.set(item.group, created);
			entries.push({ kind: 'group', key: item.group, items: created });
		}
	}
	return entries;
}

// "Banto" is the product brand (owner-fixed): kept as a component constant,
// never entered into the dictionary (PR-B2 scope rule).
export const BRAND = 'Banto';

export function pageTitle(pathname: string, routeId?: RouteId | null, role?: Role): string {
	// Over every entry, not just the visible ones: a `demoOnly` page keeps its title when opened by URL.
	const item = allNavItems.find((entry) => isPathActive(entry.path, pathname));
	if (!item) return BRAND;
	const title = routeId ? item.pageTitles?.[routeId] : undefined;
	if (title) {
		// Read the definition lazily: localized getters and replacement resources
		// work without requiring the runtime registry to have been initialized.
		const label = resources.find((resource) => resource.name === item.pageTitleResource)?.label;
		return title(label ?? navLabel(item), role);
	}
	return navLabel(item);
}
