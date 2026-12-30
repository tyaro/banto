/**
 * The trash's own endpoints as the screens call them (Issue #1361,
 * trash-design §5): REST `/api/trash/*`, Tauri `trash_*`. Restoring a record
 * is the `DataProvider`'s (`restoreMany`), not this file's.
 *
 * Plain `vite dev`/`vite preview` has no server: the answer about resources is
 * the list the demo's InMemory provider keeps a trash for, and the trash
 * screen's list and purge are refused (conventions §10).
 */
import { ProviderError, type ListParams, type ListResult } from '@banto/admin-core';
import { httpRequest, invokeCommand } from './adminTransport';
import { demoModeMessage } from './clientText';
import { DEMO_TRASH_RESOURCES } from './providers/demoTrash';
import { getBantoMode } from './setup';

/** The header a single delete reports its trash id in (`TRASH_ID_HEADER` of the server). */
const TRASH_ID_HEADER = 'X-Banto-Trash-Id';

/** `{ resources: string[] }` of an answer, or `null` for any other shape. */
export function parseTrashResources(answer: unknown): string[] | null {
	if (typeof answer !== 'object' || answer === null) return null;
	const resources = (answer as { resources?: unknown }).resources;
	if (!Array.isArray(resources) || !resources.every((name) => typeof name === 'string')) {
		return null;
	}
	return [...resources];
}

/**
 * The resources whose deletes go to the trash (`GET /api/trash/resources` /
 * `trash_resources`; any signed-in role, a read). Rejects when the endpoint
 * is not there (an older server), fails, or answers another shape - the
 * caller takes every rejection as "no trash". Says nothing to the user and
 * never touches the session.
 *
 * Over HTTP it also rejects when this page cannot read `X-Banto-Trash-Id` on
 * the answer (the server sends it with `0`): a delete's trash id comes in that
 * header, so a cross-origin page it is not exposed to, or one behind a proxy
 * that drops it, could not offer "undo".
 */
export async function readTrashResources(): Promise<string[]> {
	const mode = getBantoMode();
	if (mode === 'demo') return [...DEMO_TRASH_RESOURCES];
	let trashIdReadable = mode === 'tauri';
	const answer =
		mode === 'tauri'
			? await invokeCommand<unknown>('trash_resources')
			: await httpRequest<unknown>('/api/trash/resources', {
					method: 'GET',
					onResponse: (response) => {
						trashIdReadable = response.headers.get(TRASH_ID_HEADER) !== null;
					}
				});
	if (!trashIdReadable) throw new Error('the trash id header cannot be read from this page');
	const resources = parseTrashResources(answer);
	if (resources === null) throw new Error('unexpected answer from the trash resources endpoint');
	return resources;
}

/** One row of the trash (`TrashListRow` of the server). Never the deleted record's copy. */
export interface TrashRow {
	/** The trash id: what restoring and purging take. */
	id: number;
	resource: string;
	/** The id the record had. */
	resourceId: string;
	title: string;
	deletedAt: string;
	deletedBy: string | null;
	/** A clean-up AFTER this time removes the row; not a promise of that moment. */
	purgeAfter: string | null;
}

/** The answer of a purge (`PurgeResult` of the server): the two add up to the ids asked for. */
export interface PurgeAnswer {
	purged: number;
	/** Gone for good, with attachments the server's clean-up still has to remove. */
	attachmentsPending: number;
}

/** Is there a trash screen here? Not in the demo: there is no server trash (conventions §10). */
export function isTrashScreenAvailable(): boolean {
	return getBantoMode() !== 'demo';
}

function isCount(value: unknown): value is number {
	return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

function isTrashRow(value: unknown): value is TrashRow {
	if (typeof value !== 'object' || value === null) return false;
	const row = value as Record<string, unknown>;
	const optionalText = (v: unknown) => v === null || typeof v === 'string';
	return (
		isCount(row.id) &&
		row.id > 0 &&
		typeof row.resource === 'string' &&
		typeof row.resourceId === 'string' &&
		typeof row.title === 'string' &&
		typeof row.deletedAt === 'string' &&
		optionalText(row.deletedBy) &&
		optionalText(row.purgeAfter)
	);
}

/** `{ rows, totalCount }` of an answer, or `null` for any other shape. */
export function parseTrashList(answer: unknown): ListResult<TrashRow> | null {
	if (typeof answer !== 'object' || answer === null) return null;
	const { rows, totalCount } = answer as { rows?: unknown; totalCount?: unknown };
	if (!Array.isArray(rows) || !rows.every(isTrashRow) || !isCount(totalCount)) return null;
	return { rows: [...rows], totalCount };
}

/** `{ purged, attachmentsPending }` of an answer, or `null` for any other shape. */
export function parsePurgeAnswer(answer: unknown): PurgeAnswer | null {
	if (typeof answer !== 'object' || answer === null) return null;
	const { purged, attachmentsPending } = answer as Record<string, unknown>;
	if (!isCount(purged) || !isCount(attachmentsPending)) return null;
	return { purged, attachmentsPending };
}

function demoModeError(): ProviderError {
	return new ProviderError({ kind: 'other', message: demoModeMessage() });
}

/**
 * The trash (`POST /api/trash/list`, whose body is the `ListParams` / Tauri
 * `trash_list`). `admin` only. `signal` aborts the REST request. Rejects on
 * an answer of another shape.
 */
export async function listTrash(
	params: ListParams,
	signal?: AbortSignal
): Promise<ListResult<TrashRow>> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	const answer =
		mode === 'tauri'
			? await invokeCommand<unknown>('trash_list', { params })
			: await httpRequest<unknown>('/api/trash/list', { method: 'POST', body: params, signal });
	const list = parseTrashList(answer);
	if (list === null) throw new Error('unexpected answer from the trash list endpoint');
	return list;
}

/**
 * Remove rows for good (`POST /api/trash/purge` / Tauri `trash_purge`).
 * `admin` only. All or nothing: a `not_found` removed none. Resolves to
 * `null` for an answer of another shape (what happened is then unknown).
 */
export async function purgeTrash(trashIds: number[]): Promise<PurgeAnswer | null> {
	const mode = getBantoMode();
	if (mode === 'demo') throw demoModeError();
	const answer =
		mode === 'tauri'
			? await invokeCommand<unknown>('trash_purge', { trashIds })
			: await httpRequest<unknown>('/api/trash/purge', { method: 'POST', body: { trashIds } });
	return parsePurgeAnswer(answer);
}
