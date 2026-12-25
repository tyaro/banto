/**
 * `FormStore` (spec §7.3): Runes-based value/dirty/touched/error state for a
 * schema-driven form. `BantoForm` reads/writes this directly; `admin-core`'s
 * `createFormResource` supplies server-side errors via `setServerErrors`.
 */
import { isTemporalType, type FieldDef, type FieldError, type FormSchema } from './types';
import { emptyFileValue, hasPendingFiles, withoutFileFields } from './fields/file';
import { assertFormSchema, isFieldVisible, submitValuesOf } from './layout';
import { validateAll, validateField, type ValidationMessages } from './validate';

function defaultsFrom(schema: FormSchema): Record<string, unknown> {
	const values: Record<string, unknown> = {};
	for (const field of schema.fields) {
		if (field.default !== undefined) values[field.name] = field.default;
		else if (field.type === 'checkbox') values[field.name] = false;
		// An empty multiselect is an empty array, not `''`.
		else if (field.type === 'multiselect') values[field.name] = [];
		// An empty date / time / datetime is `null`, not `''` (date-time-pickers D6).
		else if (isTemporalType(field.type)) values[field.name] = null;
		// A reference with nothing chosen is `null` (the value is an id, never typed text).
		else if (field.type === 'reference') values[field.name] = null;
		// A file field: the record's files not known yet, nothing chosen.
		else if (field.type === 'file') values[field.name] = emptyFileValue();
		else values[field.name] = '';
	}
	return values;
}

export class FormStore {
	values: Record<string, unknown> = $state({});
	errors: Record<string, string> = $state({});
	touched: Record<string, boolean> = $state({});

	/** Counts `setServerErrors` calls, so `BantoForm` can tell that a submit was answered with field errors. */
	serverErrorRevision = 0;

	#schema: FormSchema;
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
		this.#messages = messages;
		this.values = { ...defaultsFrom(schema), ...initial };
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

	setValue(name: string, value: unknown): void {
		this.values = { ...this.values, [name]: value };
		if (this.errors[name]) {
			const next = { ...this.errors };
			delete next[name];
			this.errors = next;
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

	/** Reset values to schema defaults merged with `newInitial`, and clear errors/touched. */
	reset(newInitial?: Record<string, unknown>): void {
		this.values = { ...defaultsFrom(this.#schema), ...newInitial };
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
