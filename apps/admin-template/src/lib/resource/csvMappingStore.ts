/**
 * Remembered CSV column mappings (#1352), per resource and signed-in user on
 * this device:
 *
 * - a READ returns only what was saved for the scope's owner (another user's
 *   entry, or a corrupt one, is invisible);
 * - a WRITE happens only while the scope is still the live session, and never
 *   for a scope without a confirmed owner. Other users' entries are kept (a
 *   shared device), unlike `recentRecords.ts`.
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
/** Kept header layouts per resource and user; the oldest goes first. */
export const CSV_MAPPING_LIMIT = 10;

interface Saved {
	owner: string;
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
		typeof entry.owner === 'string' &&
		Array.isArray(entry.header) &&
		entry.header.every((cell) => typeof cell === 'string') &&
		Array.isArray(entry.targets) &&
		entry.targets.length === entry.header.length &&
		entry.targets.every((target) => target === null || typeof target === 'string')
	);
}

/** Every user's entries, newest first. */
function readEntries(store: Storage, resource: string): Saved[] {
	try {
		const raw = store.getItem(CSV_MAPPING_KEY_PREFIX + resource);
		if (!raw) return [];
		const parsed: unknown = JSON.parse(raw);
		if (!parsed || typeof parsed !== 'object') return [];
		const candidate = parsed as Record<string, unknown>;
		return Array.isArray(candidate.entries) ? candidate.entries.filter(isSaved) : [];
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
	const saved = readEntries(store, resource).find(
		(e) => e.owner === scope.owner && sameList(e.header, names)
	);
	if (!saved) return null;
	const assignment = applyRemembered(header, columns, saved.targets);
	return sameList(assignment, autoMapping(header, columns)) ? null : assignment;
}

/** What may be stored of an assignment: an ID only for a header that is exactly `id`. */
function storable(header: string[], assignment: ImportTarget[]): ImportTarget[] {
	return header.map((cell, i) =>
		assignment[i] === 'id' && cell.trim() !== 'id' ? null : (assignment[i] ?? null)
	);
}

/** Would `saveCsvMapping` store this assignment (it differs from the automatic matching)? */
export function isWorthRemembering(
	header: string[],
	assignment: ImportTarget[],
	columns: GridColumn<ResourceRow>[]
): boolean {
	return !sameList(storable(header, assignment), autoMapping(header, columns));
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
	const targets = storable(header, assignment);
	const { owner } = scope;
	const all = readEntries(store, resource);
	const before = all.filter((e) => e.owner === owner);
	const others = before.filter((e) => !sameList(e.header, names));
	const isAuto = !isWorthRemembering(header, assignment, columns);
	// Nothing to add and nothing to forget: leave the stored value alone.
	if (isAuto && others.length === before.length) return;
	const entries = [
		...(isAuto ? others : [{ owner, header: names, targets }, ...others]).slice(
			0,
			CSV_MAPPING_LIMIT
		),
		...all.filter((e) => e.owner !== owner)
	];
	try {
		store.setItem(CSV_MAPPING_KEY_PREFIX + resource, JSON.stringify({ entries }));
	} catch {
		// Best-effort convenience feature.
	}
}

/** Drop what was remembered for this header: the automatic matching is never stored. */
export function forgetCsvMapping(
	scope: SessionScope,
	resource: string,
	header: string[],
	columns: GridColumn<ResourceRow>[],
	options: CsvMappingStoreOptions = {}
): void {
	saveCsvMapping(scope, resource, header, autoMapping(header, columns), columns, options);
}
