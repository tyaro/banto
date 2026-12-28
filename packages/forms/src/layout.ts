/**
 * Pure layout decisions for schema-driven forms (Issue #714): which fields
 * are visible, which values are submitted, and how the visible fields group
 * into sections and columns. No Svelte imports - `BantoForm` only renders the
 * result.
 */
import type { FieldDef, FieldOption, FormColumns, FormSchema, FormSection } from './types';

/** True unless the field has a `visibleWhen` that says no for these values. */
export function isFieldVisible(def: FieldDef, values: Record<string, unknown>): boolean {
	return def.visibleWhen ? def.visibleWhen(values) : true;
}

/** The choices of a select / radio / multiselect field for these values. */
export function optionsOf(def: FieldDef, values: Record<string, unknown>): FieldOption[] {
	return def.optionsFor ? def.optionsFor(values) : (def.options ?? []);
}

/**
 * The fields with every parent (`dependsOn`) before the fields that depend on
 * it. Throws for a name no field has and for a cycle (itself included).
 */
export function dependencyOrder(schema: FormSchema): FieldDef[] {
	const byName = new Map(schema.fields.map((def) => [def.name, def]));
	const order: FieldDef[] = [];
	const done = new Set<string>();
	const path: string[] = [];
	const visit = (def: FieldDef) => {
		if (done.has(def.name)) return;
		if (path.includes(def.name)) {
			const cycle = [...path.slice(path.indexOf(def.name)), def.name].join(' -> ');
			throw new Error(`@banto/forms: \`dependsOn\` makes a cycle (${cycle}).`);
		}
		path.push(def.name);
		for (const name of def.dependsOn ?? []) {
			const parent = byName.get(name);
			if (!parent) {
				throw new Error(
					`@banto/forms: the field '${def.name}' depends on '${name}', which no field has.`
				);
			}
			visit(parent);
		}
		path.pop();
		done.add(def.name);
		order.push(def);
	};
	schema.fields.forEach(visit);
	return order;
}

/** The names of the fields hidden for these values. */
export function hiddenFieldNames(schema: FormSchema, values: Record<string, unknown>): Set<string> {
	const hidden = new Set<string>();
	for (const def of schema.fields) if (!isFieldVisible(def, values)) hidden.add(def.name);
	return hidden;
}

/**
 * `values` without the keys of hidden fields and of `file` fields. Keys that
 * no field names (a lock version, say) stay. A new object; `values` is not
 * changed.
 *
 * A `file` field is never submitted (§4.12): the record's API takes no `File`
 * and no file content - files only go through the field's injected client.
 */
export function submitValuesOf(
	schema: FormSchema,
	values: Record<string, unknown>
): Record<string, unknown> {
	const left = hiddenFieldNames(schema, values);
	for (const def of schema.fields) if (def.type === 'file') left.add(def.name);
	if (left.size === 0) return { ...values };
	return Object.fromEntries(Object.entries(values).filter(([name]) => !left.has(name)));
}

/**
 * Throws for a schema forms cannot run, at the time the form is defined
 * (`createFormStore`): more than one `file` field - attachments belong to the
 * record, not to a field, so two fields would show the same list (§4.12) - or
 * a `file` field without its client or with `dependsOn` (emptying it would
 * drop chosen files), a `compute` without `dependsOn` (it would never run
 * again), and a `dependsOn` that names no field or makes a cycle.
 */
export function assertFormSchema(schema: FormSchema): void {
	const files = schema.fields.filter((def) => def.type === 'file');
	if (files.length > 1) {
		const names = files.map((def) => `'${def.name}'`).join(', ');
		throw new Error(
			`@banto/forms: a form takes one 'file' field at most (found ${names}). ` +
				'Files are attached to the record, not to a field.'
		);
	}
	for (const def of files) {
		if (!def.file?.client || !def.file.resource) {
			throw new Error(
				`@banto/forms: the 'file' field '${def.name}' needs \`file.client\` and \`file.resource\`.`
			);
		}
		if (def.dependsOn?.length) {
			throw new Error(`@banto/forms: the 'file' field '${def.name}' takes no \`dependsOn\`.`);
		}
	}
	const idle = schema.fields.find((def) => def.compute && !def.dependsOn?.length);
	if (idle) {
		throw new Error(`@banto/forms: the field '${idle.name}' has \`compute\` but no \`dependsOn\`.`);
	}
	dependencyOrder(schema);
}

/** Columns of a group: its own, else the form's, else 1; anything but 1-3 counts as 1. */
export function resolveColumns(own?: number, fallback?: number): FormColumns {
	for (const n of [own, fallback]) {
		if (n === 1 || n === 2 || n === 3) return n;
	}
	return 1;
}

export interface LayoutField {
	def: FieldDef;
	/** Position in `schema.fields`; stable under hiding, so element ids do not move. */
	index: number;
}

export interface LayoutGroup {
	/** `null` for the fields without a (known) section. */
	section: FormSection | null;
	columns: FormColumns;
	fields: LayoutField[];
}

/**
 * The visible fields as groups in render order: the fields without a section
 * first (in `fields` order), then each section in `sections` order. A group
 * with no visible field is left out, so a section whose fields are all
 * hidden loses its heading too. A `section` id that no section has counts
 * as no section.
 */
export function layoutOf(schema: FormSchema, values: Record<string, unknown>): LayoutGroup[] {
	return layoutWhere(schema, (def) => isFieldVisible(def, values));
}

function layoutWhere(schema: FormSchema, shown: (def: FieldDef) => boolean): LayoutGroup[] {
	const known = new Map((schema.sections ?? []).map((section) => [section.id, section]));
	const loose: LayoutField[] = [];
	const bySection = new Map<string, LayoutField[]>();
	schema.fields.forEach((def, index) => {
		if (!shown(def)) return;
		const id = def.section !== undefined && known.has(def.section) ? def.section : undefined;
		if (id === undefined) loose.push({ def, index });
		else bySection.set(id, [...(bySection.get(id) ?? []), { def, index }]);
	});
	const groups: LayoutGroup[] = [];
	if (loose.length > 0)
		groups.push({ section: null, columns: resolveColumns(schema.columns), fields: loose });
	for (const section of schema.sections ?? []) {
		const fields = bySection.get(section.id);
		if (fields)
			groups.push({
				section,
				columns: resolveColumns(section.columns, schema.columns),
				fields
			});
	}
	return groups;
}

/**
 * Where focus may go when the field it was on gets hidden: the names of the
 * visible fields in DISPLAY order (as `layoutOf` renders them, sections
 * included), nearest first - the ones before the hidden field, going back,
 * then the ones after it, going forward. The caller tries them in order until
 * one really takes focus (a disabled field does not), and falls back to the
 * submit button when none does. Empty when nothing is visible.
 */
export function focusCandidateNames(
	schema: FormSchema,
	values: Record<string, unknown>,
	hiddenName: string
): string[] {
	// Lay out as if the hidden field were still shown, to know where it sat.
	const order = layoutWhere(
		schema,
		(def) => def.name === hiddenName || isFieldVisible(def, values)
	).flatMap((group) => group.fields.map((f) => f.def.name));
	const at = order.indexOf(hiddenName);
	if (at < 0) return order.filter((name) => name !== hiddenName);
	return [...order.slice(0, at).reverse(), ...order.slice(at + 1)];
}
