/**
 * `@banto/admin-core` fixed sentences from Paraglide (Issue #1266, conventions
 * §13), registered once in `setup.ts` before `initBanto`.
 *
 * Every item is mapped (`Required`): an item left out would show the package's
 * Japanese default under the English locale.
 */
import type { AdminCoreExtraMessages, AdminCoreMessages } from '@banto/admin-core';
import * as m from '#lib/paraglide/messages.js';

export function adminCoreMessages(): Required<AdminCoreMessages & AdminCoreExtraMessages> {
	return {
		forbidden: () => m['common.forbidden'](),
		conflict: () => m['common.conflict'](),
		saved: () => m['common.saved'](),
		deleted: () => m['common.deleted'](),
		networkError: () => m['common.networkError'](),
		loginSuperseded: () => m['common.loginSuperseded'](),
		panelLoginUnavailable: () => m['common.panelLoginUnavailable'](),
		panelPasswordUnavailable: () => m['common.panelPasswordUnavailable'](),
		bodyNotJson: () => m['common.bodyNotJson'](),
		internalError: () => m['common.internalError']()
	};
}
