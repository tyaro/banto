/**
 * The field-level values a create/update/delete audit record carries:
 * `detail = { name (users: username, role), changes: [{ field, before, after } | { field, masked }] }`.
 * A `users` update that changed the per-user permissions (Issue #697) also
 * carries `{ field: 'permissions', added: [...], removed: [...] }` (a set
 * difference, no before/after).
 *
 * Plain TypeScript so the parsing and the label lookup can be unit-tested; the
 * screens (audit-log detail, the drawer's history tab) only draw the result.
 * `detail` is the stored JSON text; a record without a `changes` array (older
 * records, other operations) gives `null` and the caller keeps its own display.
 * For create/update/delete audit detail, `changes` is reserved for field
 * entries shaped as `{ field, before, after }` or `{ field, masked: true }`.
 */
import { resources } from '#lib/banto/resources/index.js';
import { formatStoredDateTime } from '#lib/banto/dateTime.js';
import { roleLabel } from '#lib/banto/roleLabel.js';
import { sessionKindLabel } from '#lib/banto/sessionKind.js';
import * as m from '#lib/paraglide/messages.js';

export interface AuditChange {
	field: string;
	/** `true`: the value was deliberately not recorded (a secret field). */
	masked: boolean;
	before: unknown;
	after: unknown;
	/** `permissions` only (Issue #697): the keys granted / withdrawn by this update. */
	added?: string[];
	removed?: string[];
}

function stringList(value: unknown): string[] | undefined {
	return Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : undefined;
}

/** The actions whose `detail.changes` is read as the field table. */
const CHANGE_ACTIONS: readonly string[] = [
	'create',
	'update',
	'delete',
	'disable',
	'enable',
	'require_password_change',
	'clear_password_change',
	// Only when the reset moved the "must change the password" mark (#1351).
	'password_reset'
];

/**
 * The refusal reason of a failed login / proof issue that the screen can say in
 * words (Issue #1351); `null` for anything else, which stays as raw `detail`.
 */
export function auditRefusalReason(
	action: string | null | undefined,
	detail: string | null | undefined
): 'account_disabled' | 'password_change_required' | null {
	if ((action !== 'login_failed' && action !== 'issue_failed') || !detail) return null;
	try {
		const parsed: unknown = JSON.parse(detail);
		const reason = (parsed as { reason?: unknown } | null)?.reason;
		return reason === 'account_disabled' || reason === 'password_change_required' ? reason : null;
	} catch {
		return null;
	}
}

/**
 * The detail of a forced logout (Issue #1363) as labelled values: `revoke` on
 * `sessions` (`{ username, kind, startedAt }`) and `end_sessions` on `users`
 * (`{ username, role }`). `null` for anything else, or a detail that is not of
 * that shape (the screen then keeps the JSON).
 */
export function auditSessionFields(
	action: string | null | undefined,
	resource: string | null | undefined,
	detail: string | null | undefined
): { label: string; value: string }[] | null {
	const revoke = action === 'revoke' && resource === 'sessions';
	if (!(revoke || (action === 'end_sessions' && resource === 'users')) || !detail) return null;
	let parsed: unknown;
	try {
		parsed = JSON.parse(detail);
	} catch {
		return null;
	}
	const { username, kind, startedAt, role } = (parsed ?? {}) as Record<string, unknown>;
	if (typeof username !== 'string') return null;
	const out = [{ label: m['common.username'](), value: username }];
	if (revoke) {
		if (typeof kind !== 'string' || typeof startedAt !== 'string') return null;
		out.push({ label: m['settings.sessionsColKind'](), value: sessionKindLabel(kind) });
		out.push({
			label: m['settings.sessionsColStarted'](),
			value: formatStoredDateTime(startedAt)
		});
	} else {
		if (typeof role !== 'string') return null;
		out.push({ label: m['common.role'](), value: roleLabel(role) });
	}
	return out;
}

/**
 * The keys of a forced logout's `detail` that `auditSessionFields` does not
 * show, as pretty JSON; `null` when there are none.
 */
export function auditSessionRest(
	action: string | null | undefined,
	resource: string | null | undefined,
	detail: string | null | undefined
): string | null {
	if (!detail || !auditSessionFields(action, resource, detail)) return null;
	const rest = JSON.parse(detail) as Record<string, unknown>;
	const shown = action === 'revoke' ? ['username', 'kind', 'startedAt'] : ['username', 'role'];
	for (const key of shown) delete rest[key];
	return Object.keys(rest).length > 0 ? JSON.stringify(rest, null, 2) : null;
}

/**
 * `null` unless a record of `CHANGE_ACTIONS` has a `changes` array. Older
 * records and unrelated operations keep their existing detail display.
 */
export function parseAuditChanges(
	action: string | null | undefined,
	detail: string | null | undefined
): AuditChange[] | null {
	if (!action || !CHANGE_ACTIONS.includes(action)) return null;
	if (!detail) return null;
	let parsed: unknown;
	try {
		parsed = JSON.parse(detail);
	} catch {
		return null;
	}
	if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return null;
	const changes = (parsed as { changes?: unknown }).changes;
	if (!Array.isArray(changes)) return null;
	const out: AuditChange[] = [];
	for (const entry of changes) {
		if (typeof entry !== 'object' || entry === null) continue;
		const e = entry as Record<string, unknown>;
		if (typeof e.field !== 'string') continue;
		const change: AuditChange = {
			field: e.field,
			masked: e.masked === true,
			before: e.before,
			after: e.after
		};
		const added = stringList(e.added);
		const removed = stringList(e.removed);
		if (added || removed) {
			change.added = added ?? [];
			change.removed = removed ?? [];
		}
		out.push(change);
	}
	return out;
}

/**
 * `detail` without its `changes` array, as pretty JSON, so the screens can show
 * the rest (`name` and anything else) next to the diff. `null` when nothing is
 * left, or when `detail` is not a JSON object.
 */
export function auditDetailRest(
	detail: string | null | undefined,
	resource: string | null | undefined
): string | null {
	if (!detail) return null;
	let parsed: unknown;
	try {
		parsed = JSON.parse(detail);
	} catch {
		return null;
	}
	if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return null;
	const { changes, ...rest } = parsed as Record<string, unknown>;
	// `users` keeps a top-level `role` for older consumers. Hide that duplicate
	// only for users; another resource may use the two `role` keys differently.
	if (
		resource === 'users' &&
		Array.isArray(changes) &&
		changes.some((entry) => typeof entry === 'object' && entry !== null && entry.field === 'role')
	) {
		delete rest.role;
	}
	return Object.keys(rest).length > 0 ? JSON.stringify(rest, null, 2) : null;
}

/**
 * The label a resource's form schema gives a field (the record is stored by
 * its internal name), else the internal name itself.
 */
export function auditFieldLabel(resource: string, field: string): string {
	// `users` is a built-in screen, not a registered resource: its form labels are the common ones.
	if (resource === 'users') {
		if (field === 'displayName') return m['common.displayName']();
		if (field === 'role') return m['common.role']();
		if (field === 'permissions') return m['common.permissions']();
		if (field === 'disabledAt') return m['common.accountStatus']();
		if (field === 'mustChangePassword') return m['common.accountPasswordChange']();
	}
	const def = resources.find((r) => r.name === resource);
	const own = def?.auditFieldLabel?.(field);
	if (own) return own;
	// `ResourceDefinition.schema` is `unknown` (admin-core does not know the form library).
	const schema = def?.schema as { fields?: { name: string; label?: unknown }[] } | undefined;
	const raw = schema?.fields?.find((f) => f.name === field)?.label;
	// A label may be a message function (`() => m['…']()`) rather than a string.
	const label = typeof raw === 'function' ? (raw as () => unknown)() : raw;
	return typeof label === 'string' && label !== '' ? label : field;
}

/**
 * A recorded value as text (`null`/missing as `-`; objects as JSON). With
 * `resource` and `field`, a `users` role is shown as its role name.
 */
export function formatAuditValue(value: unknown, resource?: string, field?: string): string {
	if (resource === 'users' && field === 'role') {
		if (value === 'admin') return m['role.admin']();
		if (value === 'editor') return m['role.editor']();
		if (value === 'viewer') return m['role.viewer']();
	}
	if (resource === 'users' && field === 'mustChangePassword') {
		if (value === true) return m['common.accountPasswordChangeRequired']();
		if (value === false) return m['common.accountPasswordChangeNotRequired']();
	}
	// `disabledAt`: `null` is an enabled account, a timestamp a disabled one.
	if (resource === 'users' && field === 'disabledAt') {
		if (value === null) return m['common.accountEnabled']();
		if (typeof value === 'string') {
			return m['common.accountDisabledSince']({ at: formatStoredDateTime(value) });
		}
	}
	if (value === null || value === undefined) return '-';
	if (typeof value === 'string') return value === '' ? '""' : value;
	if (typeof value === 'object') return JSON.stringify(value);
	return String(value);
}
