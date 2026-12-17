/**
 * Fixed sentences the client code itself builds (Issue #1266), shared by the
 * `*Admin.ts` adapters and the demo provider. Each reads Paraglide when called,
 * never at module load (that would freeze the base locale's English). Keys are
 * under `common.*`, which `pnpm scaffold` never removes, so a feature that is
 * cut cannot take these away from the modules that stay.
 */
import * as m from '#lib/paraglide/messages.js';

/** The feature has no backend in the plain-browser demo. */
export function demoModeMessage(): string {
	return m['common.demoModeUnavailable']();
}

/** The server did not answer. */
export function networkErrorMessage(): string {
	return m['common.networkError']();
}

/** The operation needs the desktop app. */
export function desktopOnlyMessage(): string {
	return m['common.desktopOnly']();
}
