import { error } from '@sveltejs/kit';
import * as m from '#lib/paraglide/messages.js';

/** For a route guard: the retryable error page (Issue #204) - the session could not be verified. */
export function sessionCheckFailed(): never {
	error(503, `${m['app.sessionCheckFailed.title']()}: ${m['app.sessionCheckFailed.body']()}`);
}
