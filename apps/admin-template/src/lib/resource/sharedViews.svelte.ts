/**
 * The shared views of one list (Issue #1312), as `ResourceListPage` holds them:
 * what was read, and the writes of an administrator. Kept out of the component
 * so the conflict / failure / late-answer rules can be tested without a DOM.
 *
 * - A write names the revision that was read when the user asked for it
 *   (`ifRevision`). On a `conflict` the answer's `current` replaces what is
 *   held and nothing is sent again: the user looks and decides once more.
 * - Every write replaces the whole value, so saving AND removing are refused
 *   while the last read failed, or when the stored value cannot be interpreted
 *   (it must not be overwritten).
 * - A read refused by the server (401 / 403) also drops what is held: this
 *   session may no longer see it. Any other failure keeps it.
 * - A read that answers after a later read or write, or after `dispose()`, is
 *   dropped.
 */
import { isProviderError, uiSettingConflict } from '@banto/admin-core';
import { getSharedViews, setSharedViews, type SharedViewsSnapshot } from '../banto/listViewsAdmin';
import {
	newSharedViewId,
	parseSharedViews,
	removeSavedView,
	serializeSavedViews,
	upsertSavedView,
	type ListViewContent,
	type SavedListView
} from './listViews';

/** Why the shared views cannot be written right now. */
export type ShareBlock = 'loading' | 'failed' | 'unreadable';

export type SharedWriteResult =
	| { kind: 'done' }
	/** `limit`: already at the limit. `busy`: a write is running. `cancelled`: not confirmed. */
	| { kind: 'limit' | 'busy' | 'cancelled' | 'blocked' | 'conflict' | 'disposed' }
	| { kind: 'error'; error: unknown };

export interface SharedViewsClient {
	get(resource: string): Promise<SharedViewsSnapshot>;
	set(resource: string, value: string, ifRevision: string): Promise<SharedViewsSnapshot>;
}

const serverClient: SharedViewsClient = { get: getSharedViews, set: setSharedViews };

export function createSharedViews(resource: string, client: SharedViewsClient = serverClient) {
	let views: SavedListView[] = $state.raw([]);
	let readable = $state(true);
	let load: 'idle' | 'loading' | 'ready' | 'failed' = $state('idle');
	let busy = $state(false);
	let revision = '0';
	/** The newest read or write: an older read's answer is not applied. */
	let generation = 0;
	let disposed = false;

	function take(snapshot: SharedViewsSnapshot): void {
		const parsed = parseSharedViews(snapshot.value);
		views = parsed.views;
		readable = parsed.readable;
		revision = snapshot.revision;
		load = 'ready';
	}

	/** Read (again). A failure keeps what was read before. Never rejects. */
	async function reload(): Promise<void> {
		if (disposed || busy) return;
		const mine = ++generation;
		if (load !== 'ready') load = 'loading';
		try {
			const snapshot = await client.get(resource);
			if (disposed || mine !== generation) return;
			take(snapshot);
		} catch (error) {
			if (disposed || mine !== generation) return;
			load = 'failed';
			if (isProviderError(error) && ['unauthorized', 'forbidden'].includes(error.body.kind)) {
				views = [];
			}
		}
	}

	async function write(next: SavedListView[], ifRevision: string): Promise<SharedWriteResult> {
		// A read still on its way is older than this write's answer.
		generation += 1;
		try {
			const snapshot = await client.set(resource, serializeSavedViews(next), ifRevision);
			if (disposed) return { kind: 'disposed' };
			generation += 1;
			take(snapshot);
			return { kind: 'done' };
		} catch (error) {
			if (disposed) return { kind: 'disposed' };
			generation += 1;
			const current = uiSettingConflict(error);
			if (current) {
				take(current);
				return { kind: 'conflict' };
			}
			// The read cut off above (first load) must not stay `loading`.
			if (load === 'loading') load = 'failed';
			return { kind: 'error', error };
		}
	}

	async function exclusive(run: () => Promise<SharedWriteResult>): Promise<SharedWriteResult> {
		if (disposed) return { kind: 'disposed' };
		if (busy) return { kind: 'busy' };
		busy = true;
		try {
			return await run();
		} finally {
			busy = false;
		}
	}

	function shareBlock(): ShareBlock | null {
		if (load === 'failed') return 'failed';
		if (load !== 'ready') return 'loading';
		return readable ? null : 'unreadable';
	}

	return {
		get views() {
			return views;
		},
		/** `idle` / `loading`: no answer yet. */
		get load() {
			return load;
		},
		get busy() {
			return busy;
		},
		get block() {
			return shareBlock();
		},
		reload,
		/**
		 * Share `content` under `label`. A shared view of that name is replaced
		 * in place, after `confirmOverwrite` said yes.
		 */
		save(
			label: string,
			content: ListViewContent,
			confirmOverwrite: (name: string) => Promise<boolean>
		): Promise<SharedWriteResult> {
			return exclusive(async () => {
				if (shareBlock() !== null) return { kind: 'blocked' };
				const base = views;
				const baseRevision = revision;
				const result = upsertSavedView(base, label, content, () => newSharedViewId(base));
				if (result.kind === 'limit') return { kind: 'limit' };
				if (result.kind === 'replaced' && !(await confirmOverwrite(result.view.label))) {
					return { kind: 'cancelled' };
				}
				if (disposed) return { kind: 'disposed' };
				return write(result.views, baseRevision);
			});
		},
		/** Remove a shared view after `confirm` said yes. `blocked` also when it is no longer there. */
		remove(id: string, confirm: () => Promise<boolean>): Promise<SharedWriteResult> {
			return exclusive(async () => {
				const base = views;
				const baseRevision = revision;
				if (shareBlock() !== null || !base.some((view) => view.id === id)) {
					return { kind: 'blocked' };
				}
				if (!(await confirm())) return { kind: 'cancelled' };
				if (disposed) return { kind: 'disposed' };
				return write(removeSavedView(base, id), baseRevision);
			});
		},
		dispose(): void {
			disposed = true;
		}
	};
}
