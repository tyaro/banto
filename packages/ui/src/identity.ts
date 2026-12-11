/**
 * Pieces of a joining app's screens that need no component (Issue #1195 段
 * B5c, ADR-0042). @banto/ui holds no data contract and imports no other
 * package (conventions §5): these are the same shapes `@banto/admin-core`
 * hands out (`UserManagement`, `IdentityRefusalKind`, `IdentityLinkStatus`),
 * written structurally.
 */
import { defaultUiMessages, type UiMessages } from './messages';

/** Where the app's users are managed (`status().userManagement`). */
export interface UserManagementPlace {
	name: string;
	/** Shown as a link only when it is a plain `http(s)` URL. */
	url?: string;
}

/** Why a joining app refused a login (`AuthOperationResult.errorKind`). */
export type IdentityLoginRefusal = 'identity_unreachable' | 'identity_unverified';

/** The session's link to the issuer (`IdentityLinkMonitor.status`). */
export type IdentityLinkState = 'verified' | 'unreachable' | 'unverified';

/**
 * The login screen's words for a login a joining app refused, or
 * `undefined` for any other failure - so a login page keeps its own text
 * for those:
 *
 * ```ts
 * error = identityLoginText(result.errorKind, messages) ?? result.error;
 * ```
 */
export function identityLoginText(kind: unknown, messages?: UiMessages): string | undefined {
	const t = { ...defaultUiMessages, ...messages };
	if (kind === 'identity_unreachable') return t.identityLoginUnreachable();
	if (kind === 'identity_unverified') return t.identityLoginUnverified();
	return undefined;
}

/** `url` if it may become a link: `http:` / `https:`, no credentials. Otherwise `undefined`. */
export function safeManagementUrl(url: string | undefined): string | undefined {
	if (typeof url !== 'string') return undefined;
	let parsed: URL;
	try {
		parsed = new URL(url);
	} catch {
		return undefined;
	}
	const web = parsed.protocol === 'https:' || parsed.protocol === 'http:';
	return web && parsed.username === '' && parsed.password === '' ? url : undefined;
}
