/**
 * The page name of one record's screen: "edit" only for a role that may edit
 * it, else "details" (the form is then read-only). Without a role (the caller
 * does not know it) it is the edit name.
 */
import type { ResourceDefinition } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';
import type { Role } from '#lib/permissions.js';
import { resourcePermissions } from './permissions';

export function recordPageTitle(
	definition: Pick<ResourceDefinition, 'capabilities' | 'label'>,
	role: Role | undefined,
	label: string = definition.label
): string {
	const canEdit = role === undefined || resourcePermissions(definition, role).edit;
	return canEdit
		? m['resource.editTitle']({ resource: label })
		: m['resource.detailTitle']({ resource: label });
}
