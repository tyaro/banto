/**
 * What the audit-log screen calls the stored `resource` and `actorKind` values.
 * Display only: filters, links and the CSV keep the stored values. A value with
 * no label here is returned as it is.
 *
 * A registered resource is named by its own definition; the maps below hold
 * only the names the server writes that have no definition.
 */
import { resources } from '#lib/banto/resources/index.js';
import * as m from '#lib/paraglide/messages.js';
import { isDeviceGrant } from './deviceGrant';

export type AuditLabelResource = { readonly name: string; readonly label: string };

const BUILTIN_RESOURCES = new Map<string, () => string>([
	['attachments', () => m['audit.resourceAttachments']()],
	['audit_log', () => m['audit.resourceAuditLog']()],
	['auth', () => m['audit.resourceAuth']()],
	['backups', () => m['audit.resourceBackups']()],
	['config', () => m['audit.resourceConfig']()],
	['documents', () => m['audit.resourceDocuments']()],
	['firewall', () => m['audit.resourceFirewall']()],
	['identity', () => m['audit.resourceIdentity']()],
	['identity_apps', () => m['audit.resourceIdentityApps']()],
	['identity_keys', () => m['audit.resourceIdentityKeys']()],
	['list_views', () => m['audit.resourceListViews']()],
	['machine_tokens', () => m['audit.resourceMachineTokens']()],
	['message_languages', () => m['audit.resourceMessageLanguages']()],
	['message_overrides', () => m['audit.resourceMessageOverrides']()],
	['sessions', () => m['audit.resourceSessions']()],
	['settings', () => m['audit.resourceSettings']()],
	['system', () => m['audit.resourceSystem']()],
	['trash', () => m['audit.resourceTrash']()],
	['users', () => m['audit.resourceUsers']()]
]);

const ACTOR_KINDS = new Map<string, () => string>([
	['account', () => m['audit.actorKindAccount']()],
	['local', () => m['audit.actorKindLocal']()],
	['cli', () => m['audit.actorKindCli']()],
	['machine', () => m['audit.actorKindMachine']()],
	['grant:publicViewer', () => m['audit.actorKindPublicViewer']()]
]);

/** `defs` defaults to the registered resources; tests pass their own. */
export function auditResourceLabel(
	resource: string,
	defs: readonly AuditLabelResource[] = resources
): string {
	const def = defs.find((r) => r.name === resource);
	if (def) return def.label;
	return BUILTIN_RESOURCES.get(resource)?.() ?? resource;
}

/** The label with the stored name behind it: that name is what the list's filter takes. */
export function auditResourceDetail(
	resource: string,
	defs: readonly AuditLabelResource[] = resources
): string {
	const label = auditResourceLabel(resource, defs);
	return label === resource ? resource : m['audit.resourceWithName']({ label, name: resource });
}

/** `null` (a row without an actor) is `-`. Grants an app defines stay as stored. */
export function auditActorKindLabel(kind: string | null): string {
	if (kind === null) return '-';
	const grant = kind.startsWith('grant:') ? kind.slice('grant:'.length) : null;
	if (isDeviceGrant(grant)) return m['audit.actorKindDevice']({ kind: grant as string });
	return ACTOR_KINDS.get(kind)?.() ?? kind;
}
