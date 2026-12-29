/** What a kind of session is called (Issue #1363): the list and the audit log. */
import * as m from '#lib/paraglide/messages.js';
import { isDeviceGrant } from './deviceGrant';

export function sessionKindLabel(kind: string): string {
	if (kind === 'account') return m['settings.sessionKindAccount']();
	if (isDeviceGrant(kind)) return m['settings.sessionKindDevice']();
	return kind;
}
