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
 */
export async function readTrashResources(): Promise<string[]> {
	const mode = getBantoMode();
	if (mode === 'demo') return [...DEMO_TRASH_RESOURCES];
	const answer =
		mode === 'tauri'
			? await invokeCommand<unknown>('trash_resources')
			: await httpRequest<unknown>('/api/trash/resources', { method: 'GET' });
	const resources = parseTrashResources(answer);
	if (resources === null) throw new Error('unexpected answer from the trash resources endpoint');
	return resources;
}
