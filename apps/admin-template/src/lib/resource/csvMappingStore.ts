/**
 * Remembered CSV column mappings (#1352), per resource and signed-in user on
 * this device - the same rules as `recentRecords.ts`:
 *
 * - a READ returns only what was saved for the scope's owner (another user's
 *   entry, or a corrupt one, is invisible);
 * - a WRITE happens only while the scope is still the live session, and never
 *   for a scope without a confirmed owner. Another owner's entry is replaced
 *   by the first write.
 *
 * Only header names and column ids are stored, never data. An `id` assignment
 * is kept only for a header that is exactly `id`. Everything is best-effort: a
 * full or disabled localStorage silently no-ops.
 */
import { isCurrentSessionScope, type SessionScope } from '@banto/admin-core';
import type { GridColumn } from '@banto/grid-svelte';
import { applyRemembered, autoMapping, type ImportTarget } from './csvMapping';
import type { ResourceRow } from './types';

export const CSV_MAPPING_KEY_PREFIX = 'banto.csvMapping.';
/** Kept header layouts per resource; the oldest goes first. */
export const CSV_MAPPING_LIMIT = 10;

interface Saved {
	header: string[];
	targets: ImportTarget[];
}

export interface CsvMappingStoreOptions {
	/** Defaults to the global `localStorage` (`null`/absent when unavailable). */
	storage?: Storage | null;
	/** Defaults to `isCurrentSessionScope`. */
	isCurrent?: (scope: SessionScope) => boolean;
}

function resolveStorage(storage: Storage | null | undefined): Storage | null {
	if (storage !== undefined) return storage;
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

function isSaved(value: unknown): value is Saved {
	if (!value || typeof value !== 'object') return false;
	const entry = value as Record<string, unknown>;
	return (
		Array.isArray(entry.header) &&
		entry.header.every((cell) => typeof cell === 'string') &&
		Array.isArray(entry.targets) &&
		entry.targets.length === entry.header.length &&
		entry.targets.every((target) => target === null || typeof target === 'string')
	);
}

function readEntries(store: Storage, resource: string, owner: string): Saved[] {
	try {
		const raw = store.getItem(CSV_MAPPING_KEY_PREFIX + resource);
		if (!raw) return [];
		const parsed: unknown = JSON.parse(raw);
		if (!parsed || typeof parsed !== 'object') return [];
		const candidate = parsed as Record<string, unknown>;
		if (candidate.owner !== owner || !Array.isArray(candidate.entries)) return [];
		return candidate.entries.filter(isSaved);
	} catch {
		return [];
	}
}

const trimmed = (header: string[]) => header.map((cell) => cell.trim());

/** Same header cells in the same order. */
function sameList(a: readonly unknown[], b: readonly unknown[]): boolean {
	return a.length === b.length && a.every((value, i) => value === b[i]);
}

/**
 * The assignment remembered for exactly this header, applied over the automatic
 * one; null when there is none or it changes nothing.
 */
export function loadCsvMapping(
	scope: SessionScope,
	resource: string,
	header: string[],
	columns: GridColumn<ResourceRow>[],
	options: CsvMappingStoreOptions = {}
): ImportTarget[] | null {
	const store = resolveStorage(options.storage);
	if (!store || scope.owner === null) return null;
	const names = trimmed(header);
	const saved = readEntries(store, resource, scope.owner).find((e) => sameList(e.header, names));
	if (!saved) return null;
	const assignment = applyRemembered(header, columns, saved.targets);
	return sameList(assignment, autoMapping(header, columns)) ? null : assignment;
}

/**
 * Remember the assignment of a successful import. One that equals the automatic
 * matching is not stored (and removes what was stored for this header). No-op
 * unless `scope` is the live session with a confirmed owner.
 */
export function saveCsvMapping(
	scope: SessionScope,
	resource: string,
	header: string[],
	assignment: ImportTarget[],
	columns: GridColumn<ResourceRow>[],
	options: CsvMappingStoreOptions = {}
): void {
	const store = resolveStorage(options.storage);
	const isCurrent = options.isCurrent ?? isCurrentSessionScope;
	if (!store || scope.owner === null || !isCurrent(scope)) return;
	const names = trimmed(header);
	const targets = names.map((name, i) =>
		assignment[i] === 'id' && name !== 'id' ? null : (assignment[i] ?? null)
	);
	const before = readEntries(store, resource, scope.owner);
	const others = before.filter((e) => !sameList(e.header, names));
	const isAuto = sameList(targets, autoMapping(header, columns));
	// Nothing to add and nothing to forget: leave the stored value alone.
	if (isAuto && others.length === before.length) return;
	const entries = (isAuto ? others : [{ header: names, targets }, ...others]).slice(
		0,
		CSV_MAPPING_LIMIT
	);
	try {
		store.setItem(
			CSV_MAPPING_KEY_PREFIX + resource,
			JSON.stringify({ owner: scope.owner, entries })
		);
	} catch {
		// Best-effort convenience feature.
	}
}
