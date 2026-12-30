/**
 * The words of the delete confirmations (trash-design §14.5): what is deleted,
 * and whether it comes back. Lines are separated by `\n` (`ConfirmDialog`
 * draws them, and wraps a long name anywhere).
 */
import * as m from '#lib/paraglide/messages.js';
import { recordTitle } from './recordTitle';
import type { DeleteFate } from './trashAvailability';
import type { AppResourceDefinition, ResourceRow } from './types';

/** The record's name (`recordTitle`), else `{resource} ID {id}`. */
export function deleteTargetName(
	definition: Pick<AppResourceDefinition, 'recordTitle' | 'label'>,
	row: ResourceRow
): string {
	const title = recordTitle(definition, row);
	return title === `#${row.id}`
		? m['resource.drawerTitle']({ resource: definition.label, id: String(row.id) })
		: title;
}

function withFate(question: string, fate: DeleteFate): string {
	if (fate === 'unknown') return question;
	const answer =
		fate === 'restorable' ? m['resource.deleteRestorable']() : m['resource.deleteIrreversible']();
	return `${question}\n${answer}`;
}

/** One record. `unsaved`: the form holds input that no restore brings back. */
export function deleteConfirmText(name: string, fate: DeleteFate, unsaved: boolean): string {
	if (fate === 'restorable' && unsaved) {
		return m['resource.deleteConfirmUnsavedRecord']({ name });
	}
	return withFate(m['resource.deleteConfirmRecord']({ name }), fate);
}

/** A bulk delete; `question` already carries the count. */
export function bulkDeleteConfirmText(question: string, fate: DeleteFate): string {
	return withFate(question, fate);
}
