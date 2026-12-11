// @vitest-environment jsdom
/**
 * @banto/ui pieces of a joining app's screens (Issue #1195 段 B5c, ADR-0042):
 * `UserManagementNotice` (the name, the link only for a plain http(s) URL,
 * `onopen`), `IdentityLoginNotice` / `identityLoginText` (the two refusals
 * worded apart, nothing for any other failure) and `IdentityLinkBanner`
 * (shown for unreachable / unverified, the time, and a polite announcement
 * only when the status changes).
 */
import { cleanup, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
	IdentityLinkBanner,
	IdentityLoginNotice,
	UserManagementNotice,
	defaultUiMessages,
	identityLoginText,
	safeManagementUrl
} from '../src/index';

afterEach(cleanup);

describe('UserManagementNotice', () => {
	it('names the place; without a URL there is no link', () => {
		render(UserManagementNotice, { management: { name: '基幹システム' } });
		expect(screen.getByText('利用者は 基幹システム で管理しています。')).toBeTruthy();
		expect(screen.queryByRole('link')).toBeNull();
		// Part of the page, not an announcement.
		expect(screen.queryByRole('status')).toBeNull();
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('links to an http(s) URL in a new tab', () => {
		render(UserManagementNotice, {
			management: { name: '基幹システム', url: 'https://id.example.test/users' }
		});
		const link = screen.getByRole('link', { name: '基幹システム を開く' }) as HTMLAnchorElement;
		expect(link.getAttribute('href')).toBe('https://id.example.test/users');
		expect(link.target).toBe('_blank');
		expect(link.rel).toBe('noopener noreferrer');
	});

	it('never makes a link of anything else', () => {
		for (const url of [
			'javascript:alert(1)',
			'data:text/html,x',
			'https://user:pass@id.example.test/',
			'/relative',
			''
		]) {
			expect(safeManagementUrl(url)).toBeUndefined();
			render(UserManagementNotice, { management: { name: '基幹', url } });
			expect(screen.queryByRole('link')).toBeNull();
			cleanup();
		}
		expect(safeManagementUrl('http://id.example.test/')).toBe('http://id.example.test/');
	});

	it('onopen takes the click over', async () => {
		const onopen = vi.fn();
		render(UserManagementNotice, {
			management: { name: '基幹', url: 'https://id.example.test/' },
			onopen
		});
		const event = new MouseEvent('click', { bubbles: true, cancelable: true });
		screen.getByRole('link').dispatchEvent(event);
		expect(onopen).toHaveBeenCalledWith('https://id.example.test/');
		expect(event.defaultPrevented).toBe(true);
	});

	it('takes its text from messages', () => {
		render(UserManagementNotice, {
			management: { name: 'Core', url: 'https://id.example.test/' },
			messages: {
				userManagementNotice: (name) => `Users are managed in ${name}.`,
				userManagementOpen: (name) => `Open ${name}`
			}
		});
		expect(screen.getByText('Users are managed in Core.')).toBeTruthy();
		expect(screen.getByRole('link', { name: 'Open Core' })).toBeTruthy();
	});
});

describe('identityLoginText / IdentityLoginNotice', () => {
	it('words the two refusals apart, and nothing else', () => {
		const unreachable = identityLoginText('identity_unreachable');
		const unverified = identityLoginText('identity_unverified');
		expect(unreachable).toBe(defaultUiMessages.identityLoginUnreachable());
		expect(unverified).toBe(defaultUiMessages.identityLoginUnverified());
		expect(unreachable).not.toBe(unverified);
		expect(unreachable).toContain('しばらくしてから');
		expect(unverified).toContain('管理者に連絡');
		// An own account's 503 (`other`), a wrong password, no kind: the page's own text.
		for (const kind of [undefined, null, 'other', 'unauthorized', '']) {
			expect(identityLoginText(kind)).toBeUndefined();
		}
		expect(
			identityLoginText('identity_unreachable', { identityLoginUnreachable: () => 'Later.' })
		).toBe('Later.');
	});

	it('is an alert for the two refusals', () => {
		render(IdentityLoginNotice, { kind: 'identity_unreachable' });
		const alert = screen.getByRole('alert');
		expect(alert.textContent).toContain(defaultUiMessages.identityLoginUnreachable());
		expect(alert.dataset.kind).toBe('identity_unreachable');
		cleanup();

		render(IdentityLoginNotice, { kind: 'identity_unverified' });
		expect(screen.getByRole('alert').textContent).toContain(
			defaultUiMessages.identityLoginUnverified()
		);
	});

	it('draws nothing for any other failure', () => {
		for (const kind of [undefined, 'other']) {
			const { container } = render(IdentityLoginNotice, { kind });
			expect(screen.queryByRole('alert')).toBeNull();
			expect(container.textContent?.trim()).toBe('');
			cleanup();
		}
	});
});

describe('IdentityLinkBanner', () => {
	const banner = () => screen.queryByTestId('identity-link-banner');
	const announcement = () => screen.getByRole('status').textContent;
	const formatTime = (at: number) => `T${at}`;

	it('draws nothing while verified or unknown, and keeps the live region', () => {
		for (const status of [null, 'verified'] as const) {
			render(IdentityLinkBanner, { status, verifiedAt: 1 });
			expect(banner()).toBeNull();
			expect(announcement()).toBe('');
			cleanup();
		}
	});

	it('shows unreachable with the time, and unverified with other words', async () => {
		const view = render(IdentityLinkBanner, { status: 'unreachable', verifiedAt: 42, formatTime });
		expect(banner()?.dataset.status).toBe('unreachable');
		expect(banner()?.textContent).toContain(
			'利用者管理につながらないため、権限の変更は反映されていません。'
		);
		expect(banner()?.textContent).toContain('最後に確かめた時刻: T42');
		// The band itself is not a live region.
		expect(banner()?.getAttribute('role')).toBeNull();
		expect(banner()?.getAttribute('aria-live')).toBeNull();

		await view.rerender({ status: 'unverified', verifiedAt: 42, formatTime });
		expect(banner()?.dataset.status).toBe('unverified');
		expect(banner()?.textContent).toContain(defaultUiMessages.identityLinkUnverified());
		expect(banner()?.textContent).not.toContain(defaultUiMessages.identityLinkUnreachable());
	});

	it('leaves the time out when it is not known', () => {
		render(IdentityLinkBanner, { status: 'unverified' });
		expect(banner()?.textContent).not.toContain('最後に確かめた時刻');
	});

	it('formats the time itself by default', () => {
		const at = Date.UTC(2026, 11, 12, 3, 4);
		render(IdentityLinkBanner, { status: 'unreachable', verifiedAt: at });
		const expected = new Intl.DateTimeFormat(undefined, {
			dateStyle: 'medium',
			timeStyle: 'short'
		}).format(at);
		expect(banner()?.textContent).toContain(expected);
	});

	it('announces a change of status once, never a re-read or the time', async () => {
		const view = render(IdentityLinkBanner, { status: null, verifiedAt: null, formatTime });
		await tick();
		expect(announcement()).toBe('');

		// null -> verified: nothing to say.
		await view.rerender({ status: 'verified', verifiedAt: 10, formatTime });
		expect(announcement()).toBe('');

		await view.rerender({ status: 'unreachable', verifiedAt: 10, formatTime });
		const region = screen.getByRole('status');
		expect(region.textContent).toBe(defaultUiMessages.identityLinkUnreachable());
		expect(region.getAttribute('aria-live')).toBe('polite');
		expect(region.textContent).not.toContain('T10');

		// The monitor's re-reads: same status, the time moving. The region's
		// text node is not touched, so nothing is read out again.
		const changes = vi.fn();
		const observer = new MutationObserver(changes);
		observer.observe(region, { childList: true, characterData: true, subtree: true });
		await view.rerender({ status: 'unreachable', verifiedAt: 10, formatTime });
		await view.rerender({ status: 'unreachable', verifiedAt: 99, formatTime });
		await tick();
		expect(changes).not.toHaveBeenCalled();
		expect(banner()?.textContent).toContain('T99');
		observer.disconnect();

		await view.rerender({ status: 'unverified', verifiedAt: 99, formatTime });
		expect(announcement()).toBe(defaultUiMessages.identityLinkUnverified());

		await view.rerender({ status: 'verified', verifiedAt: 100, formatTime });
		expect(banner()).toBeNull();
		expect(announcement()).toBe(defaultUiMessages.identityLinkRestored());
	});

	it('announces a first reading that is already unreachable, and falls silent on logout', async () => {
		const view = render(IdentityLinkBanner, { status: 'unreachable', verifiedAt: 1, formatTime });
		await tick();
		expect(announcement()).toBe(defaultUiMessages.identityLinkUnreachable());

		// Logout / another user: no "restored", nothing left to read.
		await view.rerender({ status: null, verifiedAt: null, formatTime });
		expect(banner()).toBeNull();
		expect(announcement()).toBe('');
	});

	it('takes its text from messages', async () => {
		render(IdentityLinkBanner, {
			status: 'unreachable',
			verifiedAt: 5,
			formatTime,
			messages: {
				identityLinkUnreachable: () => 'Permission changes have not arrived.',
				identityLinkVerifiedAt: (time) => `Last verified: ${time}`
			}
		});
		await tick();
		expect(banner()?.textContent).toContain('Permission changes have not arrived.');
		expect(banner()?.textContent).toContain('Last verified: T5');
		expect(announcement()).toBe('Permission changes have not arrived.');
	});
});
