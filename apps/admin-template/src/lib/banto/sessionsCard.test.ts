import { ProviderError } from '@banto/admin-core';
import { describe, expect, it, vi } from 'vitest';
import { SessionsCardState, type SessionsCardApi } from './sessionsCard.svelte';
import type { SessionEntry, SessionList } from './sessionsAdmin';

const entry = (id: string): SessionEntry => ({
	id,
	username: 'alice',
	displayName: 'Alice',
	role: 'editor',
	kind: 'account',
	startedAt: '2026-01-01 00:00:00',
	lastActiveAt: '2026-01-01 00:00:00',
	remembered: false,
	ip: null,
	current: false
});
const listOf = (...ids: string[]): SessionList => ({
	sessions: ids.map(entry),
	publicViewers: 0
});

function api(overrides: Partial<SessionsCardApi> = {}): SessionsCardApi {
	return {
		listSessions: vi.fn(async () => listOf('a')),
		listUserRefs: vi.fn(async () => [{ id: 7, username: 'alice' }]),
		revokeSession: vi.fn(async () => {}),
		endUserSessions: vi.fn(async () => {}),
		...overrides
	};
}

describe('SessionsCardState', () => {
	it('drops a late answer that was read before a newer one', async () => {
		let first!: (list: SessionList) => void;
		const listSessions = vi
			.fn<SessionsCardApi['listSessions']>()
			.mockImplementationOnce(() => new Promise((resolve) => (first = resolve)))
			.mockResolvedValue(listOf('b'));
		const state = new SessionsCardState(api({ listSessions }));

		const slow = state.load();
		await state.load();
		first(listOf('a', 'b'));
		await slow;

		expect(state.list?.sessions.map((row) => row.id)).toEqual(['b']);
		expect(state.loading).toBe(false);
	});

	it('a read under way when an operation starts does not bring the row back', async () => {
		let first!: (list: SessionList) => void;
		const listSessions = vi
			.fn<SessionsCardApi['listSessions']>()
			.mockImplementationOnce(() => new Promise((resolve) => (first = resolve)))
			.mockResolvedValue(listOf());
		const state = new SessionsCardState(api({ listSessions }));

		const slow = state.load();
		const outcome = await state.revoke(entry('a'));
		first(listOf('a'));
		await slow;

		expect(outcome).toBe('done');
		expect(state.list?.sessions).toEqual([]);
		expect(state.busy).toBe(false);
	});

	it('answers "gone" for a 404 and reads the list again', async () => {
		const listSessions = vi.fn(async () => listOf());
		const state = new SessionsCardState(
			api({
				listSessions,
				revokeSession: vi.fn(async () => {
					throw new ProviderError({ kind: 'not_found', resource: 'sessions', id: '' });
				})
			})
		);

		expect(await state.revoke(entry('a'))).toBe('gone');
		expect(listSessions).toHaveBeenCalledTimes(1);
	});

	it('keeps the list without "all devices" when the accounts cannot be read', async () => {
		const state = new SessionsCardState(
			api({
				listUserRefs: vi.fn(async () => {
					throw new ProviderError({ kind: 'other', message: '404 Not Found' });
				})
			})
		);
		await state.load();

		expect(state.list?.sessions).toHaveLength(1);
		expect(state.users.size).toBe(0);
		expect(state.error).toBeNull();
	});

	it('a failed read is an error, not an empty list; a refusal withdraws the rows', async () => {
		const listSessions = vi
			.fn<SessionsCardApi['listSessions']>()
			.mockResolvedValueOnce(listOf('a'))
			.mockRejectedValueOnce(new ProviderError({ kind: 'storage', message: 'locked' }))
			.mockRejectedValueOnce(new ProviderError({ kind: 'forbidden' } as never));
		const state = new SessionsCardState(api({ listSessions }));
		await state.load();

		await state.load();
		expect(state.error).not.toBeNull();
		expect(state.list?.sessions).toHaveLength(1);

		await state.load();
		expect(state.list).toBeNull();
	});
});
