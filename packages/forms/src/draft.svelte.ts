/**
 * `FormDraft` (spec §7; shared-primitives-upstream-plan §3.5・D3, Issue #432):
 * unapplied form input that outlives the pane showing it.
 *
 * A page (or controller) creates the draft; a pane borrows it each time it
 * mounts. Docking / undocking a pane re-mounts its content (plan §3.5: the two
 * trees are separate and a portal is not used, ADR-0018 §10), so state kept in
 * the component would be lost - the draft is kept outside it instead.
 *
 * What the draft keeps:
 *
 * - `raw`: the text being typed, including incomplete or invalid numbers
 *   (`"1e"`, `"-"`). It becomes a value only on `commit(field)` (blur / Enter),
 *   and only when it parses and validates. A `<input type="number">` cannot
 *   report such text (its `value` is `''`), so a field that wants it uses a
 *   text input - `DraftNumberField` (plan §3.5 "未決" decided in this PR).
 *   A date's raw text is typed text in any lenient form (`2026/11/7`); commit
 *   normalises it to `YYYY-MM-DD` (blank -> `null`) - `DraftDateField`
 *   (date-time-pickers §5.3 / §5.7). Times (`HH:mm`) and dates and times
 *   (`YYYY-MM-DDTHH:mm`) the same way (PR-5).
 * - `values` / `baseline` / `dirty` / `errors` like `FormStore`, but `baseline`
 *   is never the same object as `values` (in-place mutation of one never moves
 *   the other; the #437 review).
 * - `revision`: bumped on every input / commit / discard.
 *
 * Applying (plan §3.5 "baseline にするのは適用を始めた時点の snapshot"):
 * take `snapshotForApply()` when the apply STARTS, send its values, and call
 * `markApplied(snapshot)` only after the apply succeeded. The baseline becomes
 * that snapshot - not the current values - so input typed while the apply was
 * awaited stays dirty. A failed / cancelled apply changes nothing.
 * `draftSourceFrom` wires all of this for `DraftCoordinator`.
 *
 * Not persisted to disk, no expiry, no multi-tab sync (Issue #432: out of scope).
 */
import { untrack } from 'svelte';
import { parseDateText, parseDateTimeText, parseTimeText } from './date';
import { isFieldVisible, submitValuesOf } from './layout';
import { isTemporalType, type FieldDef, type FormSchema } from './types';
import {
	dateInvalidMessage,
	dateTimeInvalidMessage,
	notANumberMessage,
	timeInvalidMessage,
	validateField,
	visibilityUnsettledMessage,
	type ValidationMessages
} from './validate';
import type { DraftSource } from './draftCoordinator.svelte';

/** What `snapshotForApply()` returns and `markApplied()` accepts. */
export interface FormDraftSnapshot<V = Record<string, unknown>> {
	readonly values: V;
	/** `values` without the keys of fields hidden by `visibleWhen`: what an apply sends. `values` stays whole (it becomes the baseline). */
	readonly submitValues: Record<string, unknown>;
	readonly revision: number;
}

/** pane の寿命から独立した draft（shared-primitives-upstream-plan §3.5）。ページ（または controller）が作り、pane は mount のたびに借りる。 */
export interface FormDraft<V = Record<string, unknown>> {
	readonly key: string;
	/** Parsed, committed values. Reactive. A fresh object on every change; never the baseline object. */
	readonly values: V;
	/** Uncommitted text per field (incomplete / invalid numbers included). A field is absent once committed. */
	readonly raw: Readonly<Record<string, string>>;
	/** The values last applied (or the initial values). A separate copy: mutating `values` never changes it. */
	readonly baseline: V;
	/** `values` differ from `baseline`, or some `raw` text differs from its committed value. */
	readonly dirty: boolean;
	readonly errors: Readonly<Record<string, string>>;
	/** Bumped on every input, commit and discard. */
	readonly revision: number;
	/** Keep `text` as the field's raw input (does not change `values`). Clears the field's error. */
	setRaw(field: string, text: string): void;
	/** Set a value directly (checkbox / select / programmatic), dropping the field's raw text. */
	setValue(field: string, value: unknown): void;
	/**
	 * Commit (blur / Enter). Parses the raw text by the field type and
	 * validates it; on success `values` gets the value and the raw text is
	 * dropped. On failure the raw text stays and `errors` gets the message.
	 * Returns whether the field is valid now.
	 */
	commit(field: string): boolean;
	/**
	 * Interpret every raw field into one final `values`, then validate every
	 * schema field against it. All or nothing: when anything fails, nothing is
	 * committed (raw stays) and `errors` lists every failing field.
	 */
	commitAll(): boolean;
	/** A copy of the values and the revision at the START of an apply (commit first). */
	snapshotForApply(): FormDraftSnapshot<V>;
	/**
	 * After the apply of `applied` SUCCEEDED, make (a copy of) its values the
	 * baseline. Input made during the apply (a higher `revision`) stays dirty.
	 * Ignored - returns false - for a snapshot older than the current baseline
	 * (a slower, earlier apply finishing last) or one this draft never issued.
	 */
	markApplied(applied: Pick<FormDraftSnapshot<V>, 'values' | 'revision'>): boolean;
	/** Back to the baseline: values = a copy of it, raw text and errors cleared. */
	discard(): void;
	/**
	 * Free slot for the pane to put back selection / scroll after a re-mount
	 * (plan §3.5). The draft never reads it. Not used when the DOM is kept.
	 */
	view: { selection?: { field: string; start: number; end: number }; scrollTop?: number };
}

export interface FormDraftOptions {
	/** Identifies the form; the same key as its `DraftSource` (usually the pane / panel id). */
	key: string;
	schema: FormSchema;
	initial?: Record<string, unknown>;
	/** Resolved validation messages (i18n layer ①). */
	messages?: ValidationMessages;
}

type Values = Record<string, unknown>;

/** A deep copy that never shares objects with its source ($state.snapshot clones plain objects / arrays). */
function copy<T>(value: T): T {
	return $state.snapshot(value) as T;
}

function defaultsFrom(schema: FormSchema): Values {
	const values: Values = {};
	for (const field of schema.fields) {
		if (field.default !== undefined) values[field.name] = field.default;
		else if (field.type === 'checkbox') values[field.name] = false;
		// An empty multiselect is an empty array, not `''`.
		else if (field.type === 'multiselect') values[field.name] = [];
		// An empty date / time / datetime is `null`, not `''` (date-time-pickers D6).
		else if (isTemporalType(field.type)) values[field.name] = null;
		// A reference with nothing chosen is `null` (the value is an id, never typed text).
		else if (field.type === 'reference') values[field.name] = null;
		else values[field.name] = '';
	}
	return values;
}

/** Key-order independent serialisation for the dirty comparison. */
function stable(value: unknown): string {
	return JSON.stringify(value, (_key, v: unknown) =>
		v && typeof v === 'object' && !Array.isArray(v)
			? Object.fromEntries(Object.entries(v as Values).sort(([a], [b]) => (a < b ? -1 : 1)))
			: v
	);
}

/** How a committed value is shown as text (what an untouched input displays). */
export function formatDraftValue(value: unknown): string {
	return value === '' || value === undefined || value === null ? '' : String(value);
}

type Parsed = { ok: true; value: unknown } | { ok: false; message: string };

function parse(
	def: FieldDef | undefined,
	text: string,
	messages: ValidationMessages,
	current: unknown
): Parsed {
	if (!def) return { ok: true, value: text };
	switch (def.type) {
		case 'number': {
			const trimmed = text.trim();
			if (trimmed === '') return { ok: true, value: '' };
			const num = Number(trimmed);
			return Number.isFinite(num)
				? { ok: true, value: num }
				: { ok: false, message: notANumberMessage(def, messages) };
		}
		case 'date': {
			// Lenient typed text -> canonical `YYYY-MM-DD`; blank -> `null`
			// (date-time-pickers §5.3, D6). The range / disabled-day checks are
			// `validateField`'s, run by `commit` after this.
			if (text.trim() === '') return { ok: true, value: null };
			const date = parseDateText(text);
			return date !== null
				? { ok: true, value: date }
				: { ok: false, message: dateInvalidMessage(def, messages) };
		}
		case 'time': {
			// Lenient typed text -> canonical `HH:mm`; the same flow as date.
			if (text.trim() === '') return { ok: true, value: null };
			const time = parseTimeText(text);
			return time !== null
				? { ok: true, value: time }
				: { ok: false, message: timeInvalidMessage(def, messages) };
		}
		case 'datetime': {
			// Lenient typed text (`2026/11/7 9:30`) -> canonical `YYYY-MM-DDTHH:mm`.
			if (text.trim() === '') return { ok: true, value: null };
			const dateTime = parseDateTimeText(text);
			return dateTime !== null
				? { ok: true, value: dateTime }
				: { ok: false, message: dateTimeInvalidMessage(def, messages) };
		}
		case 'checkbox':
			return { ok: true, value: text === 'true' };
		case 'radio':
		case 'select': {
			const option = def.options?.find((o) => String(o.value) === text);
			return { ok: true, value: option ? option.value : text };
		}
		case 'reference':
			// The value is an id picked from the candidates (`setValue`): typed
			// text is never read as one. Blank text clears it; any other text
			// leaves the value as it was.
			return { ok: true, value: text.trim() === '' ? null : current };
		case 'multiselect':
			// Never kept as raw text (the group sets its array with `setValue`);
			// a comma-separated text is read as the option values, for completeness.
			return {
				ok: true,
				value:
					text === ''
						? []
						: text
								.split(',')
								.map((part) => def.options?.find((o) => String(o.value) === part)?.value ?? part)
			};
		default:
			return { ok: true, value: text };
	}
}

function without<T>(record: Readonly<Record<string, T>>, field: string): Record<string, T> {
	if (!(field in record)) return record as Record<string, T>;
	const next = { ...record };
	delete next[field];
	return next;
}

class Draft implements FormDraft<Values> {
	readonly key: string;
	view: FormDraft['view'] = {};

	readonly #schema: FormSchema;
	readonly #messages: ValidationMessages;
	// `$state.raw` + whole-object replacement: no deep proxies, so the objects
	// handed out are plain and `copy()` is the only way values reach baseline.
	#values = $state.raw<Values>({});
	#baseline = $state.raw<Values>({});
	#raw = $state.raw<Record<string, string>>({});
	#errors = $state.raw<Record<string, string>>({});
	#revision = $state(0);
	// Revision of the snapshot the baseline came from (0 = initial values).
	#baselineRevision = 0;

	constructor(options: FormDraftOptions) {
		this.key = options.key;
		this.#schema = options.schema;
		this.#messages = options.messages ?? {};
		const initial = { ...defaultsFrom(options.schema), ...copy(options.initial ?? {}) };
		this.#values = copy(initial);
		this.#baseline = copy(initial);
	}

	get values(): Values {
		return this.#values;
	}
	get baseline(): Values {
		return this.#baseline;
	}
	get raw(): Readonly<Record<string, string>> {
		return this.#raw;
	}
	get errors(): Readonly<Record<string, string>> {
		return this.#errors;
	}
	get revision(): number {
		return this.#revision;
	}

	get dirty(): boolean {
		const values = this.#values;
		for (const [field, text] of Object.entries(this.#raw)) {
			if (text !== formatDraftValue(values[field])) return true;
		}
		return stable(values) !== stable(this.#baseline);
	}

	#def(field: string): FieldDef | undefined {
		return this.#schema.fields.find((def) => def.name === field);
	}

	// Mutators may be called from an `$effect` (a pane restoring its draft on
	// mount). Every read of our own state inside them is untracked, otherwise
	// the effect would subscribe to what it writes and re-run forever
	// (conventions §8; same as admin-core `request.svelte.ts` `#bump()`).
	#bump(): void {
		this.#revision = untrack(() => this.#revision) + 1;
	}

	setRaw(field: string, text: string): void {
		untrack(() => {
			this.#raw = { ...this.#raw, [field]: text };
			this.#errors = without(this.#errors, field);
		});
		this.#bump();
	}

	setValue(field: string, value: unknown): void {
		untrack(() => {
			this.#values = { ...this.#values, [field]: value };
			this.#raw = without(this.#raw, field);
			this.#errors = without(this.#errors, field);
		});
		this.#bump();
	}

	commit(field: string): boolean {
		return untrack(() => {
			const def = this.#def(field);
			const text = this.#raw[field];
			let values = this.#values;
			if (text !== undefined) {
				const parsed = parse(def, text, this.#messages, values[field]);
				if (!parsed.ok) {
					this.#errors = { ...this.#errors, [field]: parsed.message };
					return false;
				}
				values = { ...values, [field]: parsed.value };
			}
			const message = def ? validateField(def, values[field], values, this.#messages) : null;
			if (message) {
				this.#errors = { ...this.#errors, [field]: message };
				return false;
			}
			this.#errors = without(this.#errors, field);
			if (text !== undefined) {
				this.#values = values;
				this.#raw = without(this.#raw, field);
				this.#bump();
			}
			return true;
		});
	}

	commitAll(): boolean {
		return untrack(() => {
			const rawFields = Object.keys(this.#raw);
			const names = new Set([...rawFields, ...this.#schema.fields.map((d) => d.name)]);
			const errors: Record<string, string> = {};
			// Interpret every raw field first, so that a validator that reads
			// another field sees that field's final value, not a stale one.
			let values = this.#values;
			const parseErrors: Record<string, string> = {};
			for (const field of rawFields) {
				const parsed = parse(this.#def(field), this.#raw[field]!, this.#messages, values[field]);
				if (parsed.ok) values = { ...values, [field]: parsed.value };
				else parseErrors[field] = parsed.message;
			}
			// A field hidden by `visibleWhen` is not validated and keeps its old
			// value and its raw text, so showing it again restores what the user
			// had typed. What is judged (visibility, validation) must be the values
			// that are finally kept, so: reset the hidden fields to their old
			// values, judge again, and repeat until the hidden set stops changing
			// (bounded; resetting a field can show or hide others).
			const hiddenOf = (vals: Values): Set<string> => {
				const set = new Set<string>();
				for (const field of names) {
					const def = this.#def(field);
					if (def && !isFieldVisible(def, vals)) set.add(field);
				}
				return set;
			};
			const resetHidden = (set: Set<string>): Values => {
				let next = values;
				for (const field of set) next = { ...next, [field]: this.#values[field] };
				return next;
			};
			let hidden = hiddenOf(values);
			let unsettled: Set<string> | null = null;
			for (let i = 0; i <= names.size; i++) {
				const next = hiddenOf(resetHidden(hidden));
				const flipped = new Set([...next, ...hidden].filter((f) => next.has(f) !== hidden.has(f)));
				hidden = next;
				unsettled = flipped.size > 0 ? flipped : null;
				if (!unsettled) break;
			}
			// `visibleWhen` that never settles (showing a field and hiding it flip
			// each other, alone or through other fields): no consistent combination
			// to validate and send, so commit nothing - values, raw text and the
			// baseline stay - and say so on the fields that keep flipping.
			if (unsettled) {
				// The fields that keep flipping may be hidden on screen (judged
				// against the committed values, which do not change here), so also
				// mark the fields with pending text that are visible there: the
				// edits the user can look at and change.
				const targets = new Set(unsettled);
				for (const field of rawFields) {
					const def = this.#def(field);
					if (def && isFieldVisible(def, this.#values)) targets.add(field);
				}
				const unsettledErrors: Record<string, string> = {};
				for (const field of targets) {
					const def = this.#def(field);
					if (def) unsettledErrors[field] = visibilityUnsettledMessage(def, this.#messages);
				}
				this.#errors = unsettledErrors;
				return false;
			}
			values = resetHidden(hidden);
			for (const field of names) {
				if (hidden.has(field)) continue;
				if (field in parseErrors) {
					errors[field] = parseErrors[field];
					continue;
				}
				const def = this.#def(field);
				const message = def ? validateField(def, values[field], values, this.#messages) : null;
				if (message) errors[field] = message;
			}
			if (Object.keys(errors).length > 0) {
				// All or nothing: nothing is committed against a combination that failed.
				this.#errors = errors;
				return false;
			}
			this.#errors = {};
			if (rawFields.length > 0) {
				// Hidden fields keep their old value and their raw text (`values` already has them reset).
				const kept: Record<string, string> = {};
				for (const field of rawFields) if (hidden.has(field)) kept[field] = this.#raw[field]!;
				this.#values = values;
				this.#raw = kept;
				this.#bump();
			}
			return true;
		});
	}

	snapshotForApply(): FormDraftSnapshot<Values> {
		return untrack(() => ({
			values: copy(this.#values),
			submitValues: copy(submitValuesOf(this.#schema, this.#values)),
			revision: this.#revision
		}));
	}

	markApplied(applied: Pick<FormDraftSnapshot<Values>, 'values' | 'revision'>): boolean {
		return untrack(() => {
			if (applied.revision < this.#baselineRevision || applied.revision > this.#revision) {
				return false;
			}
			this.#baseline = copy(applied.values);
			this.#baselineRevision = applied.revision;
			return true;
		});
	}

	discard(): void {
		untrack(() => {
			this.#values = copy(this.#baseline);
			this.#raw = {};
			this.#errors = {};
		});
		this.#bump();
	}
}

/** Create a draft that outlives its pane (shared-primitives-upstream-plan §3.5). */
export function createFormDraft(options: FormDraftOptions): FormDraft {
	// A draft copies its values (snapshots, baselines) and outlives the pane; a
	// chosen `File` is neither copied nor kept that way. `file` fields are for
	// `FormStore` / `BantoForm` only (§4.12).
	const file = options.schema.fields.find((def) => def.type === 'file');
	if (file) {
		throw new Error(
			`@banto/forms: a FormDraft does not take a 'file' field ('${file.name}'). Use FormStore / BantoForm.`
		);
	}
	// A draft has its own `setValue` and does not check or compute dependent values.
	const linked = options.schema.fields.find(
		(def) => def.dependsOn || def.optionsFor || def.compute
	);
	if (linked) {
		throw new Error(
			`@banto/forms: a FormDraft does not take \`dependsOn\` / \`optionsFor\` / \`compute\` ('${linked.name}'). Use FormStore / BantoForm.`
		);
	}
	return new Draft(options);
}

/**
 * A `DraftSource` for a `FormDraft`, for `DraftCoordinator.register`
 * (plan §3.5). `apply` sends the values and resolves true on success.
 *
 * Its `apply()`: commit every field (a validation failure resolves false and
 * keeps everything), take the snapshot, call `apply` with a separate copy of
 * its values (so the consumer mutating what it got cannot move the baseline),
 * and `markApplied` only on success. No `capture` / `restore`: the draft
 * itself outlives the pane.
 */
export function draftSourceFrom(
	draft: FormDraft,
	apply: (values: Record<string, unknown>) => Promise<boolean>
): DraftSource {
	return {
		key: draft.key,
		isDirty: () => draft.dirty,
		async apply() {
			if (!draft.commitAll()) return false;
			const snapshot = draft.snapshotForApply();
			if ((await apply(copy(snapshot.submitValues))) !== true) return false;
			draft.markApplied(snapshot);
			return true;
		},
		discard: () => draft.discard()
	};
}
