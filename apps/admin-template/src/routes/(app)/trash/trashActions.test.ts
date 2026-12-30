import { describe, expect, it, vi } from 'vitest';
import { ProviderError } from '@banto/admin-core';
import type { TrashRow } from '#lib/banto/trashAdmin.js';
import {
	captureRows,
	keepListed,
	restoreByResource,
	runPurge,
	trashFailureOf
} from './trashActions';

const row = (id: number, resource = 'items'): TrashRow => ({
	id,
	resource,
	resourceId: String(id),
	title: `t${id}`,
	deletedAt: '2026-12-30T00:00:00Z',
	deletedBy: 'admin',
	purgeAfter: null
});

const current = () => true;
const notFound = () => new ProviderError({ kind: 'not_found', resource: 'trash', id: '1' });
const offline = () =>
	new ProviderError({ kind: 'other', message: 'offline' }, { networkFailure: 'network' });

describe('captureRows / keepListed', () => {
	it('holds the selected rows only, keeping what was captured', () => {
		const first = captureRows(new Map(), [1, 2], (id) => row(id));
		const next = captureRows(first, [2, 3, 'x'], (id) => (id === 3 ? row(3) : undefined));
		expect([...next.keys()]).toEqual([2, 3]);
	});

	it('drops the ids a re-read no longer lists (sparse rows)', () => {
		const rows: (TrashRow | undefined)[] = [];
		rows[0] = row(1);
		rows[5000] = row(3);
		expect(keepListed([1, 2, 3], rows)).toEqual([1, 3]);
		expect(keepListed([1], [])).toEqual([]);
	});
});

describe('trashFailureOf', () => {
	it('separates a server answer from no answer', () => {
		expect(trashFailureOf(notFound())).toEqual({ kind: 'gone' });
		expect(trashFailureOf(new ProviderError({ kind: 'forbidden' }))).toEqual({ kind: 'forbidden' });
		expect(trashFailureOf(offline())).toEqual({ kind: 'unknown' });
		// A gateway's timeout page has no error body: not a known failure.
		expect(
			trashFailureOf(new ProviderError({ kind: 'other', message: '504 Gateway Timeout' }))
		).toEqual({ kind: 'unknown', detail: '504 Gateway Timeout' });
		expect(trashFailureOf(new SyntaxError('Unexpected end of JSON input')).kind).toBe('unknown');
		expect(trashFailureOf(new ProviderError({ kind: 'storage', message: 'x' })).kind).toBe(
			'failed'
		);
	});
});

describe('restoreByResource', () => {
	it('sends one request per resource, in order', async () => {
		const restoreMany = vi.fn(async (_: string, ids: number[]) => ({ restored: ids.length }));
		const outcome = await restoreByResource({
			rows: [row(1), row(2, 'quotes'), row(3)],
			restoreMany,
			isCurrent: current
		});
		expect(restoreMany.mock.calls).toEqual([
			['items', [1, 3]],
			['quotes', [2]]
		]);
		expect(outcome).toEqual({
			kind: 'done',
			restored: 3,
			restoredIds: [1, 3, 2],
			failures: [],
			resources: ['items', 'quotes']
		});
	});

	it('goes on after a failed resource and reports it apart from the restored', async () => {
		const outcome = await restoreByResource({
			rows: [row(1), row(2, 'quotes'), row(3, 'notes')],
			restoreMany: async (resource, ids) => {
				if (resource === 'items') throw new ProviderError({ kind: 'conflict', message: 'x' });
				if (resource === 'notes') return { restored: 0 };
				return { restored: ids.length };
			},
			isCurrent: current
		});
		expect(outcome).toMatchObject({
			kind: 'done',
			restored: 1,
			restoredIds: [2],
			failures: [
				{ resource: 'items', count: 1, failure: { kind: 'conflict' } },
				{ resource: 'notes', count: 1, failure: { kind: 'unknown' } }
			]
		});
	});

	it('sends nothing more, and says nothing, once the session changed', async () => {
		let same = true;
		const restoreMany = vi.fn(async (_: string, ids: number[]) => {
			same = false;
			return { restored: ids.length };
		});
		const outcome = await restoreByResource({
			rows: [row(1), row(2, 'quotes')],
			restoreMany,
			isCurrent: () => same
		});
		expect(outcome).toEqual({ kind: 'stale' });
		expect(restoreMany).toHaveBeenCalledTimes(1);
	});
});

describe('runPurge', () => {
	it('counts attachments left behind as done', async () => {
		const outcome = await runPurge({
			ids: [1, 2],
			purge: async () => ({ purged: 1, attachmentsPending: 1 }),
			isCurrent: current
		});
		expect(outcome).toEqual({ kind: 'done', count: 2, attachmentsPending: 1 });
	});

	it('is unknown for an answer that does not add up, gone for a 404', async () => {
		for (const answer of [null, { purged: 1, attachmentsPending: 0 }]) {
			const outcome = await runPurge({
				ids: [1, 2],
				purge: async () => answer,
				isCurrent: current
			});
			expect(outcome).toEqual({ kind: 'failed', failure: { kind: 'unknown' } });
		}
		const gone = await runPurge({
			ids: [1],
			purge: async () => {
				throw notFound();
			},
			isCurrent: current
		});
		expect(gone).toEqual({ kind: 'failed', failure: { kind: 'gone' } });
	});

	it('sends nothing for another session', async () => {
		const purge = vi.fn();
		expect(await runPurge({ ids: [1], purge, isCurrent: () => false })).toEqual({ kind: 'stale' });
		expect(purge).not.toHaveBeenCalled();
	});
});
