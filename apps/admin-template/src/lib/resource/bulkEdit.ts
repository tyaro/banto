/**
 * Bulk edit on the resource list (#1362, docs/design/bulk-edit-design.md §6):
 * the decisions of the flow that need no component - which fields a definition
 * may name, the dialog's form schema, what is sent, and what a failure means.
 *
 * The update is ONE all-or-nothing `DataProvider.updateMany` request
 * (`POST /api/<resource>/bulk-update` / `<resource>_bulk_update`): the role,
 * version and value checks and the audit are the backend's.
 */
import { isProviderError } from '@banto/admin-core';
import type {
	DeleteManyItem,
	FieldError,
	ListParams,
	ListResult,
	UpdateManyItem,
	UpdateManyRequest,
	UpdateManyResult
} from '@banto/admin-core';
import type { FieldDef, FormSchema } from '@banto/forms';
import type { RowId } from '@banto/grid-svelte';
import { collectMatchingItems, type ListConditions, type VersionCapture } from './bulkDelete';
import { restoreFailureOf } from './undoDelete';

/** The most records one request may change: the server's `MAX_BULK_UPDATE_ROWS`. */
export const BULK_EDIT_MAX_ROWS = 1000;

/** What the checks read of a resource definition. */
export interface BulkEditDefinition {
	name: string;
	bulkEdit?: readonly string[];
	/** The resource's `FormSchema`. */
	schema?: unknown;
}

/**
 * Throws for a `bulkEdit` that cannot work: empty, a name listed twice or
 * naming no schema field, or a field whose value belongs to its own record -
 * `readonly`, computed (`compute`), `file`, with `dependsOn`, or named by
 * another field's `dependsOn` (one value on every row would break the
 * combination). A definition without `bulkEdit` passes. Unique fields cannot
 * be told from the schema: leave them out.
 */
export function assertBulkEdit(definition: BulkEditDefinition): void {
	const names = definition.bulkEdit;
	if (names === undefined) return;
	const fail = (reason: string): never => {
		throw new Error(`resource '${definition.name}': bulkEdit ${reason}`);
	};
	if (names.length === 0) fail('is empty (leave it out to offer no bulk edit).');
	const fields = (definition.schema as FormSchema | undefined)?.fields ?? [];
	const seen = new Set<string>();
	for (const name of names) {
		if (seen.has(name)) fail(`names '${name}' twice.`);
		seen.add(name);
		const field = fields.find((entry) => entry.name === name);
		if (!field) fail(`names '${name}', which is not a field of the schema.`);
		else if (field.readonly) fail(`names '${name}', which is readonly.`);
		else if (field.compute) fail(`names '${name}', which is computed (compute).`);
		else if (field.type === 'file') fail(`names '${name}', which is a file field.`);
		else if (field.dependsOn?.length) fail(`names '${name}', which has dependsOn.`);
		else {
			const child = fields.find((entry) => entry.dependsOn?.includes(name));
			if (child) fail(`names '${name}', which the dependsOn of '${child.name}' names.`);
		}
	}
}

/**
 * The fields `bulkEdit` names, in its order (none without `bulkEdit`). Throws
 * as `assertBulkEdit` does.
 */
export function bulkEditFieldsOf(definition: BulkEditDefinition): FieldDef[] {
	assertBulkEdit(definition);
	const fields = (definition.schema as FormSchema | undefined)?.fields ?? [];
	return (definition.bulkEdit ?? []).map((name) => fields.find((field) => field.name === name)!);
}

/**
 * Is the bulk edit offered on this list? The definition names fields, the
 * provider has `updateMany` (optional) and the user may edit
 * (`resourcePermissions().edit`).
 */
export function bulkEditOffered(input: {
	bulkEdit: readonly string[] | undefined;
	provider: { updateMany?: unknown };
	canEdit: boolean;
}): boolean {
	return (
		(input.bulkEdit?.length ?? 0) > 0 &&
		typeof input.provider.updateMany === 'function' &&
		input.canEdit
	);
}

/**
 * The dialog's form: `fields` as the resource defines them, without `default`
 * (a default must not be written to every row unnoticed), without sections,
 * and each shown only while `isChosen` says so - so an unchosen field is not
 * validated and not submitted. The field's own `visibleWhen` is replaced: it
 * judges values of one record, which this form does not have.
 */
export function bulkEditSchema(
	fields: readonly FieldDef[],
	isChosen: (name: string) => boolean
): FormSchema {
	return {
		fields: fields.map((field) => {
			// Descriptors, not a spread: a `label` getter stays one (it follows the locale).
			const copy = Object.defineProperties({}, Object.getOwnPropertyDescriptors(field)) as FieldDef;
			delete copy.default;
			delete copy.section;
			copy.visibleWhen = () => isChosen(field.name);
			return copy;
		})
	};
}

/** Is nothing entered for the field? `false` of a checkbox is a value. */
export function isBulkEditEmpty(value: unknown): boolean {
	return (
		value === undefined ||
		value === null ||
		value === '' ||
		(Array.isArray(value) && value.length === 0)
	);
}

export type BulkEditChanges =
	| { ok: true; changes: Record<string, unknown> }
	/** No field is chosen. */
	| { ok: false; reason: 'noFields' }
	/** These required fields are chosen and empty. */
	| { ok: false; reason: 'requiredEmpty'; fields: string[] };

/**
 * `changes` of the request: the chosen fields only, in the order of `fields`.
 * An empty optional field is `null` (empty it); an empty multiselect stays the
 * empty array it is in a single update.
 */
export function bulkEditChanges(
	fields: readonly FieldDef[],
	chosen: ReadonlySet<string>,
	values: Readonly<Record<string, unknown>>
): BulkEditChanges {
	const changes: Record<string, unknown> = {};
	const missing: string[] = [];
	for (const field of fields) {
		if (!chosen.has(field.name)) continue;
		const value = values[field.name];
		if (!isBulkEditEmpty(value)) changes[field.name] = value;
		else if (field.required) missing.push(field.name);
		else changes[field.name] = field.type === 'multiselect' ? [] : null;
	}
	if (missing.length > 0) return { ok: false, reason: 'requiredEmpty', fields: missing };
	if (Object.keys(changes).length === 0) return { ok: false, reason: 'noFields' };
	return { ok: true, changes };
}

export type BulkEditItems =
	| { ok: true; items: UpdateManyItem[] }
	/** A record without a known version. Unlike the bulk delete, none may be left out. */
	| { ok: false; reason: 'versionMissing' }
	| { ok: false; reason: 'noRows' }
	| { ok: false; reason: 'tooMany' };

/**
 * The records of the request, from `collectMatchingItems`' result ("all
 * matching"): every one needs a `version`.
 */
export function bulkEditItems(
	records: readonly DeleteManyItem[],
	max: number = BULK_EDIT_MAX_ROWS
): BulkEditItems {
	const items: UpdateManyItem[] = [];
	for (const { id, version } of records) {
		if (version === undefined) return { ok: false, reason: 'versionMissing' };
		items.push({ id, version });
	}
	if (items.length === 0) return { ok: false, reason: 'noRows' };
	if (items.length > max) return { ok: false, reason: 'tooMany' };
	return { ok: true, items };
}

/**
 * The records of a selection, from the versions captured when the rows were
 * selected (`updateVersionCapture`).
 */
export function bulkEditItemsFromCapture(
	selectedIds: readonly RowId[],
	capture: VersionCapture,
	max: number = BULK_EDIT_MAX_ROWS
): BulkEditItems {
	const records: DeleteManyItem[] = [...new Set(selectedIds)].map((id) => ({
		id,
		version: capture.get(id) ?? undefined
	}));
	return bulkEditItems(records, max);
}

/** The server's answers that refuse a request: nothing was changed. */
export type BulkEditRefusal =
	'conflict' | 'validation' | 'badRequest' | 'unauthorized' | 'forbidden' | 'notFound';

export type BulkEditFailure =
	/**
	 * Refused, nothing changed: keep the dialog and the selection.
	 * `fieldErrors` (of `validation`, else empty) go under their fields; the
	 * field `items` is about a record, not an input.
	 */
	| { kind: 'refused'; reason: BulkEditRefusal; message: string; fieldErrors: FieldError[] }
	/**
	 * The records may or may not have changed (design §6): say neither, close,
	 * drop the selection and read the list again. Never send again on its own.
	 */
	| { kind: 'unknown'; detail?: string };

/**
 * What a failed `updateMany` means. It sorts as `restoreFailureOf` does (no
 * answer, or one without the server's error body, is `unknown`), and here a
 * `storage` body - a `500` - is `unknown` too: a lost COMMIT answer leaves
 * every row changed (ADR-0035).
 */
export function bulkEditFailureOf(err: unknown): BulkEditFailure {
	const shared = restoreFailureOf(err);
	if (
		shared.kind === 'unknown' ||
		shared.kind === 'unconfirmed' ||
		!isProviderError(err) ||
		err.body.kind === 'storage' ||
		err.body.kind === 'other'
	) {
		return { kind: 'unknown', detail: err instanceof Error ? err.message : undefined };
	}
	const reasons = {
		conflict: 'conflict',
		validation: 'validation',
		bad_request: 'badRequest',
		unauthorized: 'unauthorized',
		forbidden: 'forbidden',
		not_found: 'notFound'
	} as const;
	return {
		kind: 'refused',
		reason: reasons[err.body.kind],
		message: err.message,
		fieldErrors: err.body.kind === 'validation' ? err.body.field_errors : []
	};
}

export interface BulkEditRequest {
	/** The selected ids (`allMatching`: only the loaded ones - not used then). */
	ids: readonly RowId[];
	/** The grid's "all matching" mode: change what `conditions` match. */
	allMatching: boolean;
	capture: VersionCapture;
	/** The list's conditions at the press (used by `allMatching`). */
	conditions: ListConditions;
}

/** The records to change, or why nothing can be sent. */
export type BulkEditPrepared =
	| { kind: 'ready'; items: UpdateManyItem[] }
	| { kind: 'versionMissing' }
	| { kind: 'noRows' }
	| { kind: 'tooMany' }
	/** The matching rows moved while they were read. */
	| { kind: 'changed' }
	/** The session or the list changed while they were read. */
	| { kind: 'stale' }
	| { kind: 'error'; message: string };

/**
 * The first half of the flow: the records, fixed before the dialog shows their
 * count - the captured selection, or (in "all matching" mode) a fresh read of
 * what the conditions match. Never throws.
 */
export async function prepareBulkEdit(
	request: BulkEditRequest,
	deps: {
		getList: (params: ListParams) => Promise<ListResult<Record<string, unknown>>>;
		/** `captureSendGuard`'s function, captured at the press. */
		canSend: () => boolean;
		max?: number;
		pageSize?: number;
	}
): Promise<BulkEditPrepared> {
	const max = deps.max ?? BULK_EDIT_MAX_ROWS;
	let built: BulkEditItems;
	if (request.allMatching) {
		try {
			const collected = await collectMatchingItems(deps.getList, request.conditions, {
				max,
				pageSize: deps.pageSize
			});
			if (collected.kind !== 'ok') return collected;
			built = bulkEditItems(collected.items, max);
		} catch (err) {
			return { kind: 'error', message: err instanceof Error ? err.message : String(err) };
		}
		if (!deps.canSend()) return { kind: 'stale' };
	} else {
		built = bulkEditItemsFromCapture(request.ids, request.capture, max);
	}
	return built.ok ? { kind: 'ready', items: built.items } : { kind: built.reason };
}

export type BulkEditOutcome =
	| { kind: 'done'; updated: number; unchanged: number }
	/** The session or the list changed before the send. Nothing sent. */
	| { kind: 'stale' }
	| BulkEditFailure;

/**
 * The second half: check the session and the list once more, then send ONE
 * request with the records already counted. Never throws, never sends again.
 */
export async function sendBulkEdit(
	items: UpdateManyItem[],
	changes: Record<string, unknown>,
	deps: {
		updateMany: (request: UpdateManyRequest) => Promise<UpdateManyResult>;
		canSend: () => boolean;
	}
): Promise<BulkEditOutcome> {
	if (!deps.canSend()) return { kind: 'stale' };
	try {
		const { updated, unchanged } = await deps.updateMany({ kind: 'ids', items, changes });
		// The provider may be the app's own: counts that do not add up to the
		// records sent are not a success to report.
		const counts = [updated, unchanged].every((n) => Number.isSafeInteger(n) && n >= 0);
		if (!counts || updated + unchanged !== items.length) return { kind: 'unknown' };
		return { kind: 'done', updated, unchanged };
	} catch (err) {
		return bulkEditFailureOf(err);
	}
}

/** What the page and the dialog do once an outcome is in. */
export interface BulkEditAfter {
	/** `locked`: stays open with its input, and can only be closed. */
	dialog: 'close' | 'keep' | 'locked';
	clearSelection: boolean;
	reload: boolean;
	/** After a conflict: the selection takes the versions of the reloaded rows. */
	refreshVersions: boolean;
	/** `toast`: said outside the dialog (it closes). `null`: nothing to say. */
	say: 'toast' | 'dialog' | null;
}

/**
 * The effects of an outcome on the screen as it is NOW. `sessionCurrent`
 * false: nothing of the old session's result reaches the new one. `sameView`
 * false: the search, mode or selection are no longer the ones the request was
 * built from, so the new selection is left alone and the dialog (which is
 * about the old one) does not stay for another try.
 */
export function afterBulkEdit(
	outcome: BulkEditOutcome | Exclude<BulkEditPrepared, { kind: 'ready' }>,
	screen: { sessionCurrent: boolean; sameView: boolean }
): BulkEditAfter {
	const nothing = { clearSelection: false, reload: false, refreshVersions: false };
	if (!screen.sessionCurrent) return { ...nothing, dialog: 'close', say: null };
	const { sameView } = screen;
	switch (outcome.kind) {
		case 'done':
		case 'unknown':
			return {
				...nothing,
				dialog: 'close',
				clearSelection: sameView,
				reload: true,
				say: 'toast'
			};
		case 'noRows':
			return {
				...nothing,
				dialog: 'locked',
				clearSelection: sameView,
				reload: true,
				say: 'dialog'
			};
		case 'refused': {
			const conflict = outcome.reason === 'conflict';
			return {
				clearSelection: false,
				reload: conflict,
				refreshVersions: conflict && sameView,
				dialog: !sameView ? 'close' : conflict ? 'locked' : 'keep',
				say: sameView ? 'dialog' : 'toast'
			};
		}
		default:
			return { ...nothing, dialog: 'locked', say: 'dialog' };
	}
}

/**
 * The server's field errors: those of an input on the form go under it, the
 * rest (the field `items`, about a record) are said for the whole form.
 */
export function splitBulkEditErrors(
	errors: readonly FieldError[],
	shown: ReadonlySet<string>
): { fields: FieldError[]; general: string[] } {
	return {
		fields: errors.filter((error) => shown.has(error.field)),
		general: errors.filter((error) => !shown.has(error.field)).map((error) => error.message)
	};
}
