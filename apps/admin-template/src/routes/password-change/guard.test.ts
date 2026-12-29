/**
 * The guard of the forced password change (Issue #1351): the reverse of the
 * `(app)` guard - only a confirmed session that carries the mark stays.
 */
import { isHttpError, isRedirect } from '@sveltejs/kit';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ ready: true, resolveSettled: vi.fn() }));

vi.mock('#lib/banto/setup.js', () => ({ isBantoReady: () => mocks.ready }));
vi.mock('@banto/admin-core', () => ({
	getSessionController: () => ({}),
	resolveSettled: mocks.resolveSettled
}));
vi.mock('#lib/paraglide/messages.js', () => ({
	'app.starting': () => 'starting',
	'app.sessionCheckFailed.title': () => 'title',
	'app.sessionCheckFailed.body': () => 'body'
}));

import { load } from './+page';

const run = () =>
	load().then(
		(value) => ({ value, err: null as unknown }),
		(err: unknown) => ({ value: null, err })
	);

const answer = (status: string, identity: object | null = null) => ({
	outcome: 'confirmed',
	snapshot: { status, identity, generation: 3 },
	ticket: { epoch: 1, revision: '4.0' }
});

describe('password-change guard', () => {
	beforeEach(() => {
		mocks.ready = true;
		mocks.resolveSettled.mockReset();
	});

	it('stays for a marked account', async () => {
		mocks.resolveSettled.mockResolvedValue(answer('active', { passwordChangeRequired: true }));
		expect((await run()).value).toEqual({
			sessionGeneration: 3,
			credentialRevision: '4.0'
		});
	});

	it.each([
		['without the mark', answer('active', { id: 'u' }), '/'],
		['with no session', answer('none'), '/login']
	])('leaves %s', async (_name, result, location) => {
		mocks.resolveSettled.mockResolvedValue(result);
		const { err } = await run();
		expect(isRedirect(err)).toBe(true);
		expect((err as { location: string }).location).toBe(location);
	});

	it('is the retryable error page when the session cannot be verified', async () => {
		mocks.resolveSettled.mockResolvedValue({ outcome: 'unverified', snapshot: {} });
		expect(isHttpError((await run()).err, 503)).toBe(true);
	});

	it('defers until startup has finished', async () => {
		mocks.ready = false;
		expect(isHttpError((await run()).err, 503)).toBe(true);
		expect(mocks.resolveSettled).not.toHaveBeenCalled();
	});
});
