import { describe, it, expect } from 'vitest';
import { parseCsv } from '@banto/grid-svelte';
import { auditLogCsv } from './auditLogCsv';
import type { AuditLogEntry } from './auditLogAdmin';

describe('auditLogCsv (#1298)', () => {
	it('writes a UTF-8 BOM and the stable header even with no matches', () => {
		expect(auditLogCsv([])).toBe(
			'\uFEFFid,ts,actorUsername,actorId,actorUid,actorRole,actorKind,action,resource,entityId,origin,result,detail'
		);
	});
	it('preserves order across pages, raw identity, JSON and empty fields, guarding formula cells', () => {
		const record: AuditLogEntry = {
			id: 1001,
			ts: '2026-12-19 00:00:00',
			actorUsername: '＝山田',
			actorId: 2,
			actorUid: 'uid',
			actorRole: 'admin',
			actorKind: 'account',
			action: 'update',
			resource: 'items',
			entityId: '=5',
			origin: 'rest',
			result: 'ok',
			detail: '{"name":"a,b"}'
		};
		const csv = auditLogCsv(
			Array.from({ length: 1001 }, (_, i) => ({
				...record,
				id: record.id - i,
				detail: i === 0 ? record.detail : null
			}))
		);
		const lines = parseCsv(csv);
		expect(lines).toHaveLength(1002);
		expect(lines[1]).toEqual([
			'1001',
			record.ts,
			"'＝山田",
			'2',
			'uid',
			'admin',
			'account',
			'update',
			'items',
			"'=5",
			'rest',
			'ok',
			record.detail
		]);
		expect(lines[1001][0]).toBe('1');
		expect(lines[1001].at(-1)).toBe('');
	});
});
