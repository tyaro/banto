/**
 * Duplicating a record (#1359): whether it is offered, and which values of
 * the source record the new form starts with. Pure, so both are tested
 * without a component.
 */
import { editableFieldNames } from './listState';
import type { ResourcePermissions } from './permissions';
import type { AppResourceDefinition, ResourceExtraKey } from './types';

/** "Duplicate" is shown when the definition turns it on AND the role may create. */
export function duplicateOffered(
	definition: Pick<AppResourceDefinition, 'duplicate'>,
	permissions: Pick<ResourcePermissions, 'create'>
): boolean {
	return !!definition.duplicate && permissions.create;
}

/**
 * The values of `record` a duplicate's create form starts with: the schema's
 * editable fields, without `id` / `version`, `password` and `file` fields and
 * the definition's `exclude`. What is left out is not in the result, so the
 * form store opens it with the schema's default. Arrays and objects are
 * copied, never shared with the source.
 *
 * A key outside the schema (`extraKeys`, #1360) is copied only through its own
 * `duplicate` (which takes the `id`s off its rows), and only when the source
 * record has it.
 */
export function duplicateValues(
	schema: {
		fields: readonly { name: string; readonly?: boolean; type?: string }[];
	},
	record: Record<string, unknown>,
	duplicate: AppResourceDefinition['duplicate'],
	extraKeys: readonly Pick<ResourceExtraKey, 'key' | 'duplicate'>[] = []
): Record<string, unknown> {
	const excluded = new Set([
		'id',
		'version',
		...(typeof duplicate === 'object' ? duplicate.exclude : []),
		...schema.fields.filter((field) => field.type === 'password').map((field) => field.name)
	]);
	const values: Record<string, unknown> = {};
	for (const name of editableFieldNames(schema)) {
		if (excluded.has(name) || record[name] === undefined) continue;
		values[name] = copyValue(record[name]);
	}
	for (const extra of extraKeys) {
		if (!extra.duplicate || excluded.has(extra.key) || record[extra.key] === undefined) continue;
		values[extra.key] = extra.duplicate(copyValue(record[extra.key]));
	}
	return values;
}

// Not `structuredClone`: a loaded record is a `$state` proxy, which it refuses.
function copyValue(value: unknown): unknown {
	if (Array.isArray(value)) return value.map(copyValue);
	if (value === null || typeof value !== 'object') return value;
	const prototype = Object.getPrototypeOf(value);
	if (prototype !== Object.prototype && prototype !== null) return structuredClone(value);
	return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, copyValue(item)]));
}
