/**
 * Keys of the record outside the schema (#1360, `ResourceExtraKey`): the pure
 * part of what `ResourceDetail` does with them - which are shown, their check
 * before a save, and their errors in the form store. An error belongs to a key
 * when it is named by the key itself or starts with `<key>.`
 * (`lines.1.quantity`). The conflict side is in `conflict.ts`, the duplicate
 * side in `duplicate.ts`.
 */
import type { AppResourceDefinition, ResourceExtraKey } from './types';

/**
 * The definition's extra keys. Throws for a key that is also a schema field,
 * `id` / `version`, or listed twice: the form and the key would write the
 * same value.
 */
export function extraKeysOf(
	definition: Pick<AppResourceDefinition, 'name' | 'extraKeys'>,
	schema: { fields: readonly { name: string }[] }
): readonly ResourceExtraKey[] {
	const extraKeys = definition.extraKeys ?? [];
	const taken = new Set(['id', 'version', ...schema.fields.map((field) => field.name)]);
	for (const { key } of extraKeys) {
		if (taken.has(key)) {
			throw new Error(
				`resource '${definition.name}': the extra key '${key}' is a schema field, 'id' / 'version', or listed twice.`
			);
		}
		taken.add(key);
	}
	return extraKeys;
}

/**
 * The extra keys the form draws. A create form draws them all (nothing is
 * stored yet). An edit form draws only the ones its record came with: a
 * record read without the key (a list row) must not be shown, and then
 * saved, as an empty one.
 */
export function shownExtraKeys<T extends { key: string }>(
	extraKeys: readonly T[],
	values: Readonly<Record<string, unknown>>,
	isNew: boolean
): T[] {
	return extraKeys.filter(({ key }) => isNew || values[key] !== undefined);
}

function owns(key: string, name: string): boolean {
	return name === key || name.startsWith(`${key}.`);
}

/** The errors of one extra key, by name. */
export function errorsOfKey(
	errors: Readonly<Record<string, string>>,
	key: string
): Record<string, string> {
	return Object.fromEntries(Object.entries(errors).filter(([name]) => owns(key, name)));
}

/** Does any of `extraKeys` have an error? */
export function firstKeyWithError<T extends { key: string }>(
	extraKeys: readonly T[],
	errors: Readonly<Record<string, string>>
): T | undefined {
	const names = Object.keys(errors);
	return extraKeys.find(({ key }) => names.some((name) => owns(key, name)));
}

/**
 * `errors` with the errors of `key` replaced by `next` (only names that
 * belong to the key are taken from it). The same object when nothing changes.
 */
export function withKeyErrors(
	errors: Readonly<Record<string, string>>,
	key: string,
	next: Readonly<Record<string, string>> = {}
): Readonly<Record<string, string>> {
	const mine = Object.entries(next).filter(([name]) => owns(key, name));
	const had = Object.keys(errors).filter((name) => owns(key, name));
	if (
		had.length === mine.length &&
		mine.every(([name, message]) => Object.hasOwn(errors, name) && errors[name] === message)
	) {
		return errors;
	}
	return {
		...Object.fromEntries(Object.entries(errors).filter(([name]) => !owns(key, name))),
		...Object.fromEntries(mine)
	};
}

/**
 * The check before a save: `errors` with every extra key's errors replaced by
 * what its `validate` finds now, and whether it found any. Pass the SHOWN keys
 * (`shownExtraKeys`): a key an edit form's record came without is not checked
 * (it is not sent either), while a create form nobody touched yet is - its
 * value is `undefined`, and the key may be required.
 */
export function checkedExtraKeys(
	extraKeys: readonly Pick<ResourceExtraKey, 'key' | 'validate'>[],
	values: Readonly<Record<string, unknown>>,
	errors: Readonly<Record<string, string>>
): { errors: Readonly<Record<string, string>>; valid: boolean } {
	let next = errors;
	let valid = true;
	for (const { key, validate } of extraKeys) {
		const found = validate ? validate(values[key]) : {};
		if (Object.keys(found).length > 0) valid = false;
		// A name that is not the key's still stops the save: show it under the key.
		const named = Object.entries(found).map(([name, message]) => [
			owns(key, name) ? name : key,
			message
		]);
		next = withKeyErrors(next, key, Object.fromEntries(named));
	}
	return { errors: next, valid };
}
