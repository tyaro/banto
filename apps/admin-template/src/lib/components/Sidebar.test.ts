/**
 * #1366: how the sidebar draws an entry with a count. Rendered on the server
 * (this suite has no DOM): the markup is what is checked - which links exist,
 * their order and their names. Hover, focus and the drawer are the e2e's.
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { NavItem } from '#lib/navigation.js';

const shell = vi.hoisted(() => ({
	collapsed: false,
	narrow: false,
	counts: {} as Record<string, number>,
	badges: {} as Record<string, number>,
	items: [] as unknown[]
}));

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/tasks') } }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));
vi.mock('#lib/settings.svelte.js', () => ({
	settings: {
		get sidebarCollapsed() {
			return shell.collapsed;
		},
		kiosk: false,
		toggleSidebar: () => {}
	}
}));
vi.mock('#lib/session.svelte.js', () => ({
	sessionStore: { publicViewer: false, role: 'viewer' }
}));
vi.mock('#lib/navCounts.svelte.js', () => ({
	navCounts: { count: (path: string) => shell.counts[path] ?? 0 }
}));
vi.mock('#lib/navBadges.svelte.js', () => ({
	navBadges: { count: (path: string) => shell.badges[path] ?? 0 }
}));
vi.mock('#lib/navigation.js', async (importOriginal) => ({
	...(await importOriginal<typeof import('#lib/navigation.js')>()),
	navSections: () => ({ main: shell.items, admin: [] })
}));
vi.mock('@banto/ui', async (importOriginal) => ({
	...(await importOriginal<typeof import('@banto/ui')>()),
	narrowViewport: {
		get current() {
			return shell.narrow;
		}
	}
}));

import Sidebar from './Sidebar.svelte';
import * as m from '#lib/paraglide/messages.js';

/** The name of an entry whose count is not a link of its own. */
const withCount = m['shell.navItemWithCount']({ label: 'tasks', detail: '3 overdue' });

const item = (path: string, extra: Partial<NavItem> = {}): NavItem =>
	({ path, label: () => path.slice(1), icon: 'settings', ...extra }) as NavItem;

const counted = (href: boolean): NavItem =>
	item('/tasks', {
		count: {
			read: async () => 0,
			label: (count) => `${count} overdue`,
			...(href ? { href: () => '/tasks?view=overdue&view.strict=server' } : {})
		}
	});

/** The `<a ...>` tags of the markup, in order. */
function links(html: string): string[] {
	return html.match(/<a\b[^>]*>/g) ?? [];
}

function draw(items: NavItem[]): string {
	shell.items = items;
	return render(Sidebar, { props: {} }).body;
}

afterEach(() => {
	shell.collapsed = false;
	shell.narrow = false;
	shell.counts = {};
	shell.badges = {};
});

describe('Sidebar: an entry with a count (#1366)', () => {
	it('draws the count as a link of its own, right after the entry - not inside it', () => {
		shell.counts = { '/tasks': 3 };
		const html = draw([counted(true), item('/other')]);
		const [entry, count, other] = links(html);
		expect(entry).toContain('href="/tasks"');
		expect(entry).toContain('class="nav-item');
		expect(entry).not.toContain('aria-label');
		expect(count).toContain('href="/tasks?view=overdue&amp;view.strict=server"');
		expect(count).toContain('aria-label="3 overdue"');
		expect(other).toContain('href="/other"');
		// Siblings: the entry's link is closed before the count's opens.
		expect(html.indexOf('</a>')).toBeLessThan(html.indexOf(count!));
		// The number is shown once to assistive tech: by the link's name.
		const badges = html.match(/<span class="nav-badge[^>]*>/g) ?? [];
		expect(badges).toHaveLength(2);
		for (const badge of badges) expect(badge).toContain('aria-hidden="true"');
	});

	it('caps the text at 99+ and names the exact number', () => {
		shell.counts = { '/tasks': 120 };
		const html = draw([counted(true)]);
		expect(links(html)[1]).toContain('aria-label="120 overdue"');
		expect(html).toMatch(/>\s*99\+\s*<\/span>\s*<\/a>/);
	});

	it('draws no badge and no second link for 0', () => {
		const html = draw([counted(true)]);
		expect(links(html)).toHaveLength(1);
		expect(html).not.toContain('nav-badge');
	});

	it('folded: a dot inside the entry, no link of its own, the count in the entry name', () => {
		shell.counts = { '/tasks': 3 };
		shell.collapsed = true;
		const html = draw([counted(true)]);
		expect(links(html)).toHaveLength(1);
		expect(links(html)[0]).toContain(`aria-label="${withCount}"`);
		expect(html).toContain('nav-badge');
		expect(html).not.toContain('nav-count');
	});

	it('folded setting in the <=900px drawer: the labels show, so the count is a link', () => {
		shell.counts = { '/tasks': 3 };
		shell.collapsed = true;
		shell.narrow = true;
		expect(links(draw([counted(true)]))).toHaveLength(2);
	});

	it('without an href the count cannot be pressed and is part of the entry name', () => {
		shell.counts = { '/tasks': 3 };
		const html = draw([counted(false)]);
		expect(links(html)).toHaveLength(1);
		expect(links(html)[0]).toContain(`aria-label="${withCount}"`);
		expect(html).toContain('title="3 overdue"');
	});

	it('shows the count only, never the unseen-change badge of the same entry', () => {
		shell.counts = { '/tasks': 3 };
		shell.badges = { '/tasks': 5 };
		const html = draw([counted(true)]);
		expect(html).not.toMatch(/>\s*5\s*</);
		expect(html).not.toContain(m['shell.navUpdates']({ count: 5 }));
		expect(html).toContain('3 overdue');
	});

	it('leaves an entry without a count as it was', () => {
		shell.badges = { '/other': 2 };
		const html = draw([item('/other')]);
		expect(html).not.toContain('nav-row');
		expect(links(html)).toHaveLength(1);
		expect(html).toMatch(/<span class="nav-badge[^"]*" aria-label="[^"]*2[^"]*">/);
	});
});
