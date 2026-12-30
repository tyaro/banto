/**
 * The trash's own endpoints as the screens call them (Issue #1361,
 * trash-design §5): REST `/api/trash/*`, Tauri `trash_*`. Restoring a record
 * is the `DataProvider`'s (`restoreMany`), not this file's.
 *
 * Plain `vite dev`/`vite preview` has no server: the answer is the list of
 * resources the demo's InMemory provider keeps a trash for (conventions §10).
 */
import { httpRequest, invokeCommand } from './adminTransport';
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
