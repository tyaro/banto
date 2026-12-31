import { afterEach, describe, expect, it } from 'vitest';
import { internalErrorId, isProviderError, ProviderError, type ErrorBody } from '../src/errors';
import { setAdminCoreMessages, type AdminCoreMessages } from '../src/messages';

describe('ProviderError kind "forbidden" (spec M10 RBAC)', () => {
	it('carries the wire-shaped body with no extra fields, mirroring BantoError::Forbidden', () => {
		const err = new ProviderError({ kind: 'forbidden' });

		expect(isProviderError(err)).toBe(true);
		expect(err.body).toEqual({ kind: 'forbidden' });
	});

	it('describes itself with the Japanese user-facing message, same convention as other kinds', () => {
		const err = new ProviderError({ kind: 'forbidden' });

		// This IS what list.svelte.ts/form.svelte.ts/usersAdmin.ts toast verbatim
		// via notify('error', err.message) - unlike 'unauthorized', a 'forbidden'
		// is meant to be shown to the user (see errors.ts's describe()).
		expect(err.message).toBe('この操作を行う権限がありません');
	});
});

describe('ProviderError kind "conflict" (Issue #638 optimistic lock)', () => {
	it('carries the current record, mirroring BantoError::Conflict', () => {
		const err = new ProviderError({
			kind: 'conflict',
			message: 'changed',
			current: { id: 1, version: 2 }
		});

		expect(isProviderError(err)).toBe(true);
		expect(err.body).toEqual({
			kind: 'conflict',
			message: 'changed',
			current: { id: 1, version: 2 }
		});
	});

	it('describes itself with the Japanese user-facing message, like "forbidden"', () => {
		const err = new ProviderError({ kind: 'conflict', message: 'changed' });

		expect(err.message).toBe('他の人が先に変更しました。最新の内容を確かめてください');
	});
});

describe('ProviderError kind "storage" (Issue #1328)', () => {
	afterEach(() => setAdminCoreMessages({}));

	it('shows the fixed sentence with the correlation id, not the server text', () => {
		const error = new ProviderError({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });
		expect(error.message).toBe(
			'サーバーの内部でエラーが発生しました。管理者に ID を伝えてください (ID: 1a2b3c4d)'
		);
		expect(error.body).toEqual({ kind: 'storage', message: 'internal error (id: 1a2b3c4d)' });
	});

	it('follows the sentence an app registers', () => {
		setAdminCoreMessages({ internalError: () => 'Internal server error' });
		const error = new ProviderError({ kind: 'storage', message: 'internal error (id: 00ff00ff)' });
		expect(error.message).toBe('Internal server error (ID: 00ff00ff)');
	});

	it('takes an app written before the sentence existed, and uses the default for it', () => {
		// Type check included: every item of `AdminCoreMessages` as of v15.1.0.
		const written: Required<AdminCoreMessages> = {
			forbidden: () => 'a',
			conflict: () => 'b',
			saved: () => 'c',
			deleted: () => 'd',
			networkError: () => 'e',
			loginSuperseded: () => 'f',
			panelLoginUnavailable: () => 'g',
			panelPasswordUnavailable: () => 'h',
			bodyNotJson: () => 'i'
		};
		setAdminCoreMessages(written);
		const error = new ProviderError({ kind: 'storage', message: 'internal error (id: 00ff00ff)' });
		expect(error.message).toBe(
			'サーバーの内部でエラーが発生しました。管理者に ID を伝えてください (ID: 00ff00ff)'
		);
	});

	it('reads the id only from the exact sentence', () => {
		expect(internalErrorId('internal error (id: 1a2b3c4d)')).toBe('1a2b3c4d');
		expect(internalErrorId('internal error (id: 1A2B3C4D)')).toBeNull();
		expect(internalErrorId('x internal error (id: 1a2b3c4d)')).toBeNull();
		expect(internalErrorId('database is locked')).toBeNull();
	});

	it('shows a message without an id as before (an older server)', () => {
		const error = new ProviderError({ kind: 'storage', message: 'database is locked' });
		expect(error.message).toBe('storage error: database is locked');
	});
});

describe('ProviderError message of a validation error', () => {
	it('is the reasons the server wrote, so a toast without a form says why', () => {
		const error = new ProviderError({
			kind: 'validation',
			field_errors: [
				{ field: 'status', message: '承認済みの見積は削除できません' },
				{ field: 'items', message: '使われています' }
			]
		});
		expect(error.message).toBe('承認済みの見積は削除できません / 使われています');
	});

	it('stays generic, without throwing, for a body that has no list', () => {
		const body = { kind: 'validation' } as unknown as ErrorBody;
		expect(new ProviderError(body).message).toBe('validation failed');
	});

	it('takes only text as a reason, without throwing on anything else', () => {
		const broken = [null, 'text', {}, { message: 42 }, { message: {} }, { message: ['x'] }];
		const of = (field_errors: unknown[]) =>
			new ProviderError({ kind: 'validation', field_errors } as unknown as ErrorBody);
		expect(of(broken).message).toBe('validation failed');
		expect(of([...broken, { field: 'b', message: '理由' }]).message).toBe('理由');
		expect(of(broken).body.kind).toBe('validation');
	});

	it('leaves out empty reasons and stays generic when there is none', () => {
		const some = new ProviderError({
			kind: 'validation',
			field_errors: [
				{ field: 'a', message: '' },
				{ field: 'b', message: '理由' }
			]
		});
		expect(some.message).toBe('理由');
		for (const field_errors of [[], [{ field: 'a', message: '  ' }]]) {
			expect(new ProviderError({ kind: 'validation', field_errors }).message).toBe(
				'validation failed'
			);
		}
	});
});
