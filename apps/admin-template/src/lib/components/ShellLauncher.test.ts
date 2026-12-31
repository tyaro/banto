/**
 * #1366: how the dock shows an entry with a count. Rendered on the server (this suite has no DOM): the markup is
 * what is checked. The package's part is tested in @banto/ui.
 */
import { afterEach, describe, expect, it, vi } from 'vitest';
import { render } from 'svelte/server';
import type { NavItem } from '#lib/navigation.js';

const shell = vi.hoisted(() => ({
	counts: {} as Record<string, number>,
	badges: {} as Record<string, number>,
	items: [] as unknown[],
	admin: [] as unknown[]
}));

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/tasks') } }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => `/${path}` }));
vi.mock('#lib/session.svelte.js', () => ({
	sessionStore: { publicViewer: false, role: 'admin' }
}));
vi.mock('#lib/navCounts.svelte.js', () => ({
	navCounts: { count: (path: string) => shell.counts[path] ?? 0 }
}));
vi.mock('#lib/navBadges.svelte.js', () => ({
	navBadges: { count: (path: string) => shell.badges[path] ?? 0 }
}));
vi.mock('#lib/navigation.js', async (importOriginal) => ({
	...(await importOriginal<typeof import('#lib/navigation.js')>()),
	navSections: () => ({ main: shell.items, admin: shell.admin })
}));
vi.mock('#lib/settings.svelte.js', () => ({ settings: { launcherPosition: 'bottom' } }));

import ShellLauncher from './ShellLauncher.svelte';
import * as m from '#lib/paraglide/messages.js';

const item = (path: string, extra: Partial<NavItem> = {}): NavItem =>
	({ path, label: () => path.slice(1), icon: 'settings', ...extra }) as NavItem;

const counted = item('/tasks', {
	count: {
		read: async () => 0,
		label: (count) => `${count} overdue`,
		href: () => '/tasks?view=overdue&view.strict=server'
	}
});

/** The text of a piece of markup, its white space collapsed: only what stands between two tags. */
function textOf(markup: string): string {
	const runs = [...`>${markup}<`.matchAll(/>([^<>]+)</g)].map(([, text]) => text);
	return runs.join(' ').replace(/\s+/g, ' ').trim();
}

/** Each link of the markup with its text. */
function links(html: string): { tag: string; text: string }[] {
	return [...html.matchAll(/(<a\b[^>]*>)([\s\S]*?)<\/a>/g)].map(([, tag, inner]) => ({
		tag: tag!,
		text: textOf(inner!)
	}));
}

afterEach(() => {
	shell.counts = {};
	shell.badges = {};
	shell.admin = [];
});

function draw(items: NavItem[]) {
	shell.items = items;
	return links(render(ShellLauncher, { props: {} }).body);
}

describe('ShellLauncher: an entry with a count (#1366)', () => {
	it('shows the count with its sentence, on the plain link of the entry', () => {
		shell.counts = { '/tasks': 3 };
		const [entry, ...rest] = draw([counted]);
		expect(rest).toHaveLength(0);
		expect(entry!.tag).toContain('href="/tasks"');
		expect(entry!.text).toBe('tasks 3 tasks 3 overdue');
	});

	it('caps the text at 99+ and names the exact number, in the admin group too', () => {
		shell.counts = { '/tasks': 120 };
		shell.admin = [counted];
		const [entry] = draw([]);
		expect(entry!.text).toBe('tasks 99+ tasks 120 overdue');
	});

	it('draws no badge for 0', () => {
		expect(draw([counted])[0]!.text).toBe('tasks tasks');
	});

	it('shows the count only, never the unseen changes of the same entry - not even at 0', () => {
		shell.badges = { '/tasks': 5 };
		expect(draw([counted])[0]!.text).toBe('tasks tasks');
		shell.counts = { '/tasks': 3 };
		expect(draw([counted])[0]!.text).toBe('tasks 3 tasks 3 overdue');
	});

	it('leaves an entry without a count as it was', () => {
		shell.badges = { '/other': 120 };
		const updates = m['shell.navUpdates']({ count: 120 });
		expect(draw([item('/other')])[0]!.text).toBe(`other 99+ other ${updates}`);
	});
});
