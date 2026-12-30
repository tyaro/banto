import { describe, expect, it } from 'vitest';
import { formatStoredDateTime } from '#lib/banto/dateTime.js';
import * as m from '#lib/paraglide/messages.js';
import {
	auditSessionFields,
	auditSessionRest,
	auditDetailRest,
	auditFieldLabel,
	auditRefusalReason,
	formatAuditValue,
	parseAuditChanges
} from './auditChanges';

describe('parseAuditChanges', () => {
	it('reads changes and masked entries', () => {
		const detail = JSON.stringify({
			name: 'a',
			changes: [
				{ field: 'price', before: 1, after: 2 },
				{ field: 'token', masked: true }
			]
		});
		expect(parseAuditChanges('update', detail)).toEqual([
			{ field: 'price', masked: false, before: 1, after: 2 },
			{ field: 'token', masked: true, before: undefined, after: undefined }
		]);
	});

	it('Issue #697: reads a permissions entry as added / removed lists, next to the other fields', () => {
		const detail = JSON.stringify({
			username: 'bob',
			role: 'viewer',
			changes: [
				{ field: 'displayName', before: 'B', after: 'Bob' },
				{ field: 'permissions', added: ['alarm.ack', 7], removed: ['equipment.operate'] }
			]
		});
		expect(parseAuditChanges('update', detail)).toEqual([
			{ field: 'displayName', masked: false, before: 'B', after: 'Bob' },
			{
				field: 'permissions',
				masked: false,
				before: undefined,
				after: undefined,
				added: ['alarm.ack'],
				removed: ['equipment.operate']
			}
		]);
		// One side missing is an empty list, never undefined (the screen reads both).
		const only = parseAuditChanges(
			'update',
			JSON.stringify({ changes: [{ field: 'permissions', added: ['a.b'] }] })
		);
		expect(only?.[0]).toMatchObject({ added: ['a.b'], removed: [] });
	});

	it('keeps an empty changes array (nothing changed) distinct from no changes', () => {
		expect(parseAuditChanges('update', '{"name":"a","changes":[]}')).toEqual([]);
	});

	it('reads create and delete values, but ignores unrelated actions', () => {
		const detail = '{"name":"a","changes":[{"field":"price","before":1,"after":2}]}';
		for (const action of ['create', 'delete']) {
			expect(parseAuditChanges(action, detail)).toEqual([
				{ field: 'price', masked: false, before: 1, after: 2 }
			]);
		}
		expect(parseAuditChanges('settings_change', detail)).toBeNull();
		expect(parseAuditChanges(null, detail)).toBeNull();
	});

	it('returns null for old records, other shapes and broken JSON', () => {
		expect(parseAuditChanges('update', '{"name":"a"}')).toBeNull();
		expect(parseAuditChanges('update', '{"changes":"x"}')).toBeNull();
		expect(parseAuditChanges('update', '[1]')).toBeNull();
		expect(parseAuditChanges('update', 'not json')).toBeNull();
		expect(parseAuditChanges('update', null)).toBeNull();
		expect(parseAuditChanges('create', '{"name":"old"}')).toBeNull();
		expect(parseAuditChanges('delete', '{"attachmentsRemoved":2}')).toBeNull();
	});
});

describe('auditDetailRest', () => {
	it('keeps everything but changes', () => {
		const detail = JSON.stringify({ name: 'a', changes: [], extra: 1 });
		expect(JSON.parse(auditDetailRest(detail, 'items') ?? 'null')).toEqual({ name: 'a', extra: 1 });
	});

	it('is null when nothing is left or detail is not an object', () => {
		expect(auditDetailRest('{"changes":[]}', 'items')).toBeNull();
		expect(auditDetailRest('[1]', 'items')).toBeNull();
		expect(auditDetailRest('not json', 'items')).toBeNull();
		expect(auditDetailRest(null, 'items')).toBeNull();
	});

	it('keeps attachment sweep metadata next to delete values', () => {
		const detail = JSON.stringify({
			name: 'Deleted',
			changes: [{ field: 'stock', before: 3, after: null }],
			attachmentsRemoved: 2
		});
		expect(parseAuditChanges('delete', detail)).toEqual([
			{ field: 'stock', masked: false, before: 3, after: null }
		]);
		expect(JSON.parse(auditDetailRest(detail, 'items') ?? 'null')).toEqual({
			name: 'Deleted',
			attachmentsRemoved: 2
		});
	});

	it('hides a duplicate top-level role when changes already shows it', () => {
		const detail = JSON.stringify({
			username: 'target',
			role: 'editor',
			changes: [{ field: 'role', before: 'editor', after: null }]
		});
		expect(JSON.parse(auditDetailRest(detail, 'users') ?? 'null')).toEqual({ username: 'target' });
		expect(JSON.parse(auditDetailRest(detail, 'items') ?? 'null')).toEqual({
			username: 'target',
			role: 'editor'
		});
		expect(
			JSON.parse(auditDetailRest('{"username":"target","role":"editor"}', 'users') ?? 'null')
		).toEqual({
			username: 'target',
			role: 'editor'
		});
	});
});

describe('auditFieldLabel / formatAuditValue', () => {
	it('falls back to the internal name', () => {
		expect(auditFieldLabel('no-such-resource', 'price')).toBe('price');
		expect(auditFieldLabel('items', 'no_such_field')).toBe('no_such_field');
	});

	it('labels the users fields and role values', () => {
		expect(auditFieldLabel('users', 'displayName')).toBe(m['common.displayName']());
		expect(auditFieldLabel('users', 'role')).toBe(m['common.role']());
		expect(auditFieldLabel('users', 'permissions')).toBe(m['common.permissions']());
		expect(auditFieldLabel('items', 'permissions')).toBe('permissions');
		expect(auditFieldLabel('users', 'other')).toBe('other');
		expect(formatAuditValue('editor', 'users', 'role')).toBe(m['role.editor']());
		expect(formatAuditValue('admin', 'users', 'role')).toBe(m['role.admin']());
		// not a users role: raw value
		expect(formatAuditValue('editor', 'items', 'role')).toBe('editor');
		expect(formatAuditValue('custom', 'users', 'role')).toBe('custom');
	});

	it('formats values', () => {
		expect(formatAuditValue(null)).toBe('-');
		expect(formatAuditValue(12)).toBe('12');
		expect(formatAuditValue('x')).toBe('x');
		expect(formatAuditValue('')).toBe('""');
	});
});

describe('disable / enable and the refusal reason (Issue #1351)', () => {
	it('reads the disabledAt change of disable and enable', () => {
		const at = '2026-12-29 01:02:03';
		const detail = JSON.stringify({ changes: [{ field: 'disabledAt', before: null, after: at }] });
		for (const action of ['disable', 'enable']) {
			expect(parseAuditChanges(action, detail)).toEqual([
				{ field: 'disabledAt', masked: false, before: null, after: at }
			]);
		}
		expect(auditFieldLabel('users', 'disabledAt')).toBe(m['common.accountStatus']());
		expect(formatAuditValue(null, 'users', 'disabledAt')).toBe(m['common.accountEnabled']());
		expect(formatAuditValue(at, 'users', 'disabledAt')).toBe(
			m['common.accountDisabledSince']({ at: formatStoredDateTime(at) })
		);
	});

	it('names only the known reason of a refused login or issue', () => {
		const detail = JSON.stringify({ reason: 'account_disabled', via: 'autologin' });
		expect(auditRefusalReason('login_failed', detail)).toBe('account_disabled');
		expect(auditRefusalReason('issue_failed', detail)).toBe('account_disabled');
		expect(auditRefusalReason('denied', detail)).toBeNull();
		expect(auditRefusalReason('login_failed', '{"reason":"other"}')).toBeNull();
		expect(auditRefusalReason('login_failed', 'not json')).toBeNull();
		expect(auditRefusalReason('login_failed', null)).toBeNull();
	});
});

describe('the "must change the password" mark (Issue #1351)', () => {
	const detail = JSON.stringify({
		changes: [{ field: 'mustChangePassword', before: false, after: true }]
	});

	it('reads the change of the two actions and of a reset that moved the mark', () => {
		for (const action of ['require_password_change', 'clear_password_change', 'password_reset']) {
			expect(parseAuditChanges(action, detail)).toEqual([
				{ field: 'mustChangePassword', masked: false, before: false, after: true }
			]);
		}
		expect(parseAuditChanges('password_reset', null)).toBeNull();
	});

	it('says the field and its values in words', () => {
		expect(auditFieldLabel('users', 'mustChangePassword')).toBe(
			m['common.accountPasswordChange']()
		);
		expect(formatAuditValue(true, 'users', 'mustChangePassword')).toBe(
			m['common.accountPasswordChangeRequired']()
		);
		expect(formatAuditValue(false, 'users', 'mustChangePassword')).toBe(
			m['common.accountPasswordChangeNotRequired']()
		);
	});

	it('names the refusal reason of a marked account', () => {
		const refused = JSON.stringify({ reason: 'password_change_required' });
		expect(auditRefusalReason('login_failed', refused)).toBe('password_change_required');
		expect(auditRefusalReason('issue_failed', refused)).toBe('password_change_required');
	});
});

describe('the forced logout records (Issue #1363)', () => {
	it('reads one ended session: user, kind and the time it started', () => {
		const detail = JSON.stringify({
			username: 'alice',
			kind: 'account',
			startedAt: '2026-01-02 03:04:05'
		});
		expect(auditSessionFields('revoke', 'sessions', detail)).toEqual([
			{ label: m['common.username'](), value: 'alice' },
			{ label: m['settings.sessionsColKind'](), value: m['settings.sessionKindAccount']() },
			{
				label: m['settings.sessionsColStarted'](),
				value: formatStoredDateTime('2026-01-02 03:04:05')
			}
		]);
	});

	it('reads ending all of an account, and leaves other records alone', () => {
		const detail = JSON.stringify({ username: 'alice', role: 'editor' });
		expect(auditSessionFields('end_sessions', 'users', detail)).toEqual([
			{ label: m['common.username'](), value: 'alice' },
			{ label: m['common.role'](), value: m['role.editor']() }
		]);
		expect(auditSessionFields('delete', 'users', detail)).toBeNull();
		expect(auditSessionFields('revoke', 'sessions', 'broken')).toBeNull();
		expect(auditSessionFields('revoke', 'sessions', detail)).toBeNull();
	});
});

describe('auditSessionRest', () => {
	it('keeps the keys the labelled fields do not show', () => {
		const detail = JSON.stringify({
			username: 'sato',
			role: 'editor',
			bulk: { id: 'b1', count: 2 }
		});
		expect(JSON.parse(auditSessionRest('end_sessions', 'users', detail)!)).toEqual({
			bulk: { id: 'b1', count: 2 }
		});
	});

	it('is null when every key is shown', () => {
		const detail = JSON.stringify({ username: 'sato', role: 'editor' });
		expect(auditSessionRest('end_sessions', 'users', detail)).toBeNull();
	});
});
