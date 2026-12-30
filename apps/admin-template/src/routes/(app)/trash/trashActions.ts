/**
 * The trash screen's decisions (Issue #1361, trash-design §14.6), kept out of
 * the component so they can be tested without one: which rows stay selected,
 * one restore per resource and how each went, and how a purge went.
 */
import { isNetworkError, isProviderError } from '@banto/admin-core';
import type { PurgeAnswer, TrashRow } from '#lib/banto/trashAdmin.js';
import { restoreFailureOf, restoredAll } from '#lib/resource/undoDelete.js';

/** The most rows one restore / purge takes (the server's limit). */
export const TRASH_ACTION_MAX_ROWS = 1000;

export type SelectedRows = ReadonlyMap<number, TrashRow>;

/**
 * The selected rows' data, after the selection changed: `ids` only, each as
 * it was captured when it was selected (`lookup` finds a newly selected one
 * among the loaded rows).
 */
export function captureRows(
	previous: SelectedRows,
	ids: readonly (string | number)[],
	lookup: (id: number) => TrashRow | undefined
): Map<number, TrashRow> {
	const next = new Map<number, TrashRow>();
	for (const id of ids) {
		if (typeof id !== 'number') continue;
		const row = previous.get(id) ?? lookup(id);
		if (row) next.set(id, row);
	}
	return next;
}

/**
 * The selection after the list was read again: the ids still among the rows
 * read. A row that is gone, or that the new read did not reach (it cannot be
 * told apart), is no longer selected.
 */
export function keepListed(
	ids: readonly (string | number)[],
	rows: readonly (TrashRow | undefined)[]
): number[] {
	const listed = new Set<number>();
	// Only the loaded slots: `rows.length` can span many holes.
	for (const key of Object.keys(rows)) {
		const row = rows[Number(key)];
		if (row) listed.add(row.id);
	}
	return ids.filter((id): id is number => typeof id === 'number' && listed.has(id));
}

export type TrashFailure =
	/** Already restored or purged (404). */
	| { kind: 'gone' }
	/** Restore only: a record with the same key exists. */
	| { kind: 'conflict' }
	| { kind: 'forbidden' }
	/** No answer that says what happened: neither success nor failure. */
	| { kind: 'unknown' }
	| { kind: 'failed'; message: string };

/**
 * What a failed restore / purge means. `other` is what an answer without the
 * server's error body becomes (a gateway's timeout page, a lost desktop
 * call): whether the request ran is not known.
 */
export function trashFailureOf(err: unknown): TrashFailure {
	if (isNetworkError(err) || (isProviderError(err) && err.body.kind === 'other')) {
		return { kind: 'unknown' };
	}
	const failure = restoreFailureOf(err);
	if (failure.kind === 'error') return { kind: 'failed', message: failure.message };
	if (failure.kind === 'unconfirmed') return { kind: 'unknown' };
	return failure;
}

export interface ResourceFailure {
	resource: string;
	count: number;
	failure: TrashFailure;
}

export type RestoreOutcome =
	/** The session changed: nothing more is sent, nothing is said. */
	| { kind: 'stale' }
	| {
			kind: 'done';
			restored: number;
			/** The trash ids of the resources that came back. */
			restoredIds: number[];
			failures: ResourceFailure[];
			/** Every resource a request was sent for (its list may have changed). */
			resources: string[];
	  };

/**
 * Restore `rows`: ONE request per resource, one after the other, each all or
 * nothing. A resource that fails does not stop the next one.
 */
export async function restoreByResource(input: {
	rows: readonly TrashRow[];
	restoreMany: (resource: string, trashIds: number[]) => Promise<unknown>;
	/** Is this still the session that asked? Read before each request and after it. */
	isCurrent: () => boolean;
}): Promise<RestoreOutcome> {
	const groups = new Map<string, number[]>();
	for (const row of input.rows) {
		const ids = groups.get(row.resource);
		if (ids) ids.push(row.id);
		else groups.set(row.resource, [row.id]);
	}
	let restored = 0;
	const restoredIds: number[] = [];
	const failures: ResourceFailure[] = [];
	const resources: string[] = [];
	for (const [resource, ids] of groups) {
		if (!input.isCurrent()) return { kind: 'stale' };
		resources.push(resource);
		try {
			const answer = await input.restoreMany(resource, [...ids]);
			if (!input.isCurrent()) return { kind: 'stale' };
			if (restoredAll(answer, ids.length)) {
				restored += ids.length;
				restoredIds.push(...ids);
			} else {
				failures.push({ resource, count: ids.length, failure: { kind: 'unknown' } });
			}
		} catch (err) {
			if (!input.isCurrent()) return { kind: 'stale' };
			failures.push({ resource, count: ids.length, failure: trashFailureOf(err) });
		}
	}
	return { kind: 'done', restored, restoredIds, failures, resources };
}

export type PurgeOutcome =
	| { kind: 'stale' }
	| { kind: 'done'; count: number; attachmentsPending: number }
	| { kind: 'failed'; failure: TrashFailure };

/** Purge `ids` with one request (all or nothing). */
export async function runPurge(input: {
	ids: readonly number[];
	purge: (trashIds: number[]) => Promise<PurgeAnswer | null>;
	isCurrent: () => boolean;
}): Promise<PurgeOutcome> {
	if (!input.isCurrent()) return { kind: 'stale' };
	try {
		const answer = await input.purge([...input.ids]);
		if (!input.isCurrent()) return { kind: 'stale' };
		if (answer === null || answer.purged + answer.attachmentsPending !== input.ids.length) {
			return { kind: 'failed', failure: { kind: 'unknown' } };
		}
		return { kind: 'done', count: input.ids.length, attachmentsPending: answer.attachmentsPending };
	} catch (err) {
		if (!input.isCurrent()) return { kind: 'stale' };
		return { kind: 'failed', failure: trashFailureOf(err) };
	}
}
