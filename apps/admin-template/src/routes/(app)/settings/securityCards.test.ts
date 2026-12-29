import { describe, expect, it } from 'vitest';
import { securityCards, type SecurityViewer } from './securityCards';

const viewer = (overrides: Partial<SecurityViewer>): SecurityViewer => ({
	tauri: false,
	role: 'viewer',
	authDisabled: false,
	publicViewer: false,
	...overrides
});

describe('securityCards (#1363)', () => {
	it('gives a LAN administrator the sessions, not the login mode', () => {
		expect(securityCards(viewer({ role: 'admin' }))).toEqual({ authMode: false, sessions: true });
	});

	it('gives the desktop administrator both', () => {
		expect(securityCards(viewer({ tauri: true, role: 'admin' }))).toEqual({
			authMode: true,
			sessions: true
		});
	});

	it('keeps the way back from login-not-required mode for a lower role, without the sessions', () => {
		expect(securityCards(viewer({ tauri: true, authDisabled: true }))).toEqual({
			authMode: true,
			sessions: false
		});
	});

	it('shows nothing to other roles or to the public viewer', () => {
		for (const hidden of [
			viewer({}),
			viewer({ role: 'editor' }),
			viewer({ tauri: true }),
			viewer({ role: 'admin', publicViewer: true })
		]) {
			expect(securityCards(hidden)).toEqual({ authMode: false, sessions: false });
		}
	});
});
