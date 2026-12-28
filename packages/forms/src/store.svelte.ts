/**
 * `FormStore` (spec §7.3): Runes-based value/dirty/touched/error state for a
 * schema-driven form. `BantoForm` reads/writes this directly; `admin-core`'s
 * `createFormResource` supplies server-side errors via `setServerErrors`.
 */
import { isTemporalType, type FieldDef, type FieldError, type FormSchema } from './types';
import { emptyFileValue, hasPendingFiles, withoutFileFields } from './fields/file';
import {
	assertFormSchema,
	dependencyOrder,
	isFieldVisible,
	optionsOf,
	submitValuesOf
} from './layout';
import { validateAll, validateField, type ValidationMessages } from './validate';

function defaultsFrom(schema: FormSchema): Record<string, unknown> {
	const values: Record<string, unknown> = {};
	for (const field of schema.fields) {
		if (field.default !== undefined) values[field.name] = field.default;
		else values[field.name] = emptyValueOf(field);
	}
	return values;
}

/** What a field with nothing entered holds. */
function emptyValueOf(field: FieldDef): unknown {
	if (field.type === 'checkbox') return false;
	// An empty multiselect is an empty array, not `''`.
	if (field.type === 'multiselect') return [];
	// An empty date / time / datetime is `null`, not `''` (date-time-pickers D6).
	if (isTemporalType(field.type)) return null;
	// A reference with nothing chosen is `null` (the value is an id, never typed text).
	if (field.type === 'reference') return null;
	// A file field: the record's files not known yet, nothing chosen.
	if (field.type === 'file') return emptyFileValue();
	return '';
}

/** `Object.is`, and item by item for the arrays of a multiselect. */
export function isSameValue(a: unknown, b: unknown): boolean {
	if (Array.isArray(a) && Array.isArray(b)) {
		return a.length === b.length && a.every((item, i) => Object.is(item, b[i]));
	}
	return Object.is(a, b);
}

/**
 * What a dependent field's value becomes after a parent changed: the same
 * value when it may stay, else the empty value of its type.
 */
function revalidatedValue(field: FieldDef, values: Record<string, unknown>): unknown {
	const current = values[field.name];
	if (current === undefined || current === null || current === '') return current;
	if (field.type === 'select' || field.type === 'radio') {
		return optionsOf(field, values).some((o) => o.value === current) ? current : '';
	}
	if (field.type === 'multiselect') {
		if (!Array.isArray(current)) return current;
		const offered = new Set<unknown>(optionsOf(field, values).map((o) => o.value));
		const kept = current.filter((item) => offered.has(item));
		return kept.length === current.length ? current : kept;
	}
	return emptyValueOf(field);
}

/**
 * `def.compute` for these values. `undefined`, `NaN` and infinity become the
 * type's empty value; a choice the field does not offer is emptied.
 */
function computedValue(def: FieldDef, values: Record<string, unknown>): unknown {
	const result = def.compute?.(values);
	if (result === undefined || (typeof result === 'number' && !Number.isFinite(result))) {
		return emptyValueOf(def);
	}
	return def.type === 'select' || def.type === 'radio' || def.type === 'multiselect'
		? revalidatedValue(def, { ...values, [def.name]: result })
		: result;
}

/**
 * The values a form opens with: the defaults under `loaded`, and each computed
 * or suggested field (`FieldDef.compute`) whose key `loaded` does not have.
 */
function openingValues(
	schema: FormSchema,
	order: FieldDef[],
	loaded: Record<string, unknown> | undefined
): Record<string, unknown> {
	const values: Record<string, unknown> = { ...defaultsFrom(schema), ...loaded };
	for (const def of order) {
		if (!def.compute || (loaded && Object.hasOwn(loaded, def.name))) continue;
		values[def.name] = computedValue(def, values);
	}
	return values;
}

/**
 * `values` with the computed fields (`compute` + `readonly`) settled against a
 * saved record: a field whose `dependsOn` values all equal those of `saved`
 * takes the value of `saved`, any other is computed again (as is one `saved`
 * does not have). Suggestions (`compute` without `readonly`) are not touched.
 * Returns a new object. Used to resolve a save conflict.
 */
export function recalculated(
	schema: FormSchema,
	values: Record<string, unknown>,
	saved: Record<string, unknown>
): Record<string, unknown> {
	const next = { ...values };
	for (const def of dependencyOrder(schema)) {
		if (!def.compute || !def.readonly) continue;
		const unchanged = (def.dependsOn ?? []).every((name) => isSameValue(next[name], saved[name]));
		next[def.name] =
			unchanged && Object.hasOwn(saved, def.name) ? saved[def.name] : computedValue(def, next);
	}
	return next;
}

export class FormStore {
	values: Record<string, unknown> = $state({});
	errors: Record<string, string> = $state({});
	touched: Record<string, boolean> = $state({});

	/** Counts `setServerErrors` calls, so `BantoForm` can tell that a submit was answered with field errors. */
	serverErrorRevision = 0;

	#schema: FormSchema;
	// Parents before dependents, so one pass settles every `dependsOn` chain.
	#order: FieldDef[];
	#messages: ValidationMessages;
	// `$state` (issue #214): `markClean()` moves the baseline without touching
	// `values`, so `isDirty` must also track the snapshot itself - otherwise an
	// "unsaved changes" indicator would keep showing after a successful save.
	#initialSnapshot = $state('');

	constructor(
		schema: FormSchema,
		initial?: Record<string, unknown>,
		messages: ValidationMessages = {}
	) {
		// A second `file` field (or one without a client) is an error here, when the form is defined (§4.12).
		assertFormSchema(schema);
		this.#schema = schema;
		this.#order = dependencyOrder(schema);
		this.#messages = messages;
		this.values = openingValues(schema, this.#order, initial);
		this.#initialSnapshot = this.#snapshot();
	}

	// `file` fields stay out of the snapshot: their dirtiness is "has chosen
	// files that are not uploaded", whatever the baseline is.
	#snapshot(): string {
		return JSON.stringify(withoutFileFields(this.#schema, this.values));
	}

	/**
	 * True when `values` differs from the snapshot taken at construction/last
	 * reset, or a visible `file` field has chosen files that are not uploaded
	 * (those stay unsaved until they are uploaded or taken off; `markClean()`
	 * does not clear them).
	 */
	get isDirty(): boolean {
		return this.#snapshot() !== this.#initialSnapshot || hasPendingFiles(this.#schema, this.values);
	}

	/** The validation messages given at construction (a `file` field checks picked files with them). */
	get messages(): ValidationMessages {
		return this.#messages;
	}

	/**
	 * `values` without the fields `visibleWhen` hides and without `file` fields
	 * (files never travel with the record): what `BantoForm` hands to
	 * `onSubmit`. Hidden input stays in `values` (and in `isDirty`), it is just
	 * not sent.
	 */
	get submitValues(): Record<string, unknown> {
		return submitValuesOf(this.#schema, this.values);
	}

	#fieldDef(name: string): FieldDef | undefined {
		return this.#schema.fields.find((field) => field.name === name);
	}

	/**
	 * Set one value from input. When it really changes, the fields that depend
	 * on it (`FieldDef.dependsOn`, and theirs) are computed again
	 * (`FieldDef.compute`), or else checked again and emptied where the value no
	 * longer fits. Assigning `values` does not do this.
	 */
	setValue(name: string, value: unknown): void {
		const same = isSameValue(this.values[name], value);
		const next: Record<string, unknown> = { ...this.values, [name]: value };
		// The fields whose error goes: the one set, and the ones changed for it.
		const changed = new Set([name]);
		if (!same) {
			for (const def of this.#order) {
				if (!def.dependsOn?.some((parent) => changed.has(parent))) continue;
				const kept = def.compute ? computedValue(def, next) : revalidatedValue(def, next);
				if (isSameValue(kept, next[def.name])) continue;
				next[def.name] = kept;
				changed.add(def.name);
			}
		}
		this.values = next;
		if ([...changed].some((field) => this.errors[field])) {
			const errors = { ...this.errors };
			for (const field of changed) delete errors[field];
			this.errors = errors;
		}
		// A field this change hid has nothing on screen to show its error.
		const stale = Object.keys(this.errors).filter((field) => {
			const def = this.#fieldDef(field);
			return def && !isFieldVisible(def, this.values);
		});
		if (stale.length > 0) {
			const next = { ...this.errors };
			for (const field of stale) delete next[field];
			this.errors = next;
		}
	}

	/** Mark a field as touched and validate just that field (e.g. on blur). */
	touch(name: string): void {
		this.touched = { ...this.touched, [name]: true };
		const def = this.#fieldDef(name);
		if (!def || !isFieldVisible(def, this.values)) return;
		const message = validateField(def, this.values[name], this.values, this.#messages);
		const next = { ...this.errors };
		if (message) next[name] = message;
		else delete next[name];
		this.errors = next;
	}

	/** Validate every field, populate `errors`, and return whether the form is valid. */
	validateAll(): boolean {
		const errors = validateAll(this.#schema, this.values, this.#messages);
		this.errors = Object.fromEntries(errors.map((error) => [error.field, error.message]));
		return errors.length === 0;
	}

	/** Merge server-side field errors (e.g. from a failed submit) onto the current errors. */
	setServerErrors(fieldErrors: FieldError[]): void {
		if (fieldErrors.length > 0) this.serverErrorRevision += 1;
		this.errors = {
			...this.errors,
			...Object.fromEntries(fieldErrors.map((e) => [e.field, e.message]))
		};
	}

	/**
	 * Adopt the current `values` as the clean baseline without changing them
	 * (issue #214: call right after a successful save, so `isDirty` - and an
	 * unsaved-changes guard reading it - stops reporting the saved values as
	 * unsaved). Unlike `reset()`, values/errors/touched are left as they are.
	 */
	markClean(): void {
		this.#initialSnapshot = this.#snapshot();
	}

	/**
	 * Reset values to schema defaults merged with `newInitial` (computing the
	 * `compute` fields it does not have), and clear errors/touched.
	 */
	reset(newInitial?: Record<string, unknown>): void {
		this.values = openingValues(this.#schema, this.#order, newInitial);
		this.#initialSnapshot = this.#snapshot();
		this.errors = {};
		this.touched = {};
	}
}

export function createFormStore(
	schema: FormSchema,
	initial?: Record<string, unknown>,
	messages?: ValidationMessages
): FormStore {
	return new FormStore(schema, initial, messages);
}
