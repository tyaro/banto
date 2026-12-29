/**
 * State of the sessions card (Issue #1363), apart from the component so it can
 * be tested. The list is read when the card opens, after an operation and on
 * "refresh" only; a late answer never replaces a newer one.
 */
import { isProviderError, type ProviderError } from '@banto/admin-core';
import { isRefusal, toLoadError } from '#lib/resource/loadFailure.js';
import {
	endUserSessions,
	listSessions,
	revokeSession,
	type SessionEntry,
	type SessionList
} from './sessionsAdmin';

export interface SessionsCardApi {
	listSessions: typeof listSessions;
	revokeSession: typeof revokeSession;
	endUserSessions: typeof endUserSessions;
}

/** What an operation did, for the message the component shows. */
export type OperationOutcome = 'done' | 'gone' | { error: unknown };

export class SessionsCardState {
	list = $state<SessionList | null>(null);
	error = $state<ProviderError | null>(null);
	loading = $state(false);
	busy = $state(false);
	#token = 0;
	#api: SessionsCardApi;

	constructor(api: SessionsCardApi = { listSessions, revokeSession, endUserSessions }) {
		this.#api = api;
	}

	async load(): Promise<void> {
		const token = ++this.#token;
		this.loading = true;
		try {
			const list = await this.#api.listSessions();
			if (token !== this.#token) return;
			this.list = list;
			this.error = null;
		} catch (cause) {
			if (token !== this.#token) return;
			this.error = toLoadError(cause);
			// A refusal withdraws what was shown; other failures keep it, marked.
			if (isRefusal(this.error)) this.list = null;
		} finally {
			if (token === this.#token) this.loading = false;
		}
	}

	async revoke(entry: SessionEntry): Promise<OperationOutcome> {
		return this.#operate(() => this.#api.revokeSession(entry.id));
	}

	async endAll(id: number, self: boolean): Promise<OperationOutcome> {
		return this.#operate(() => this.#api.endUserSessions(id, self));
	}

	async #operate(run: () => Promise<void>): Promise<OperationOutcome> {
		this.busy = true;
		// A read under way may hold rows from before the operation.
		this.#token++;
		let outcome: OperationOutcome = 'done';
		try {
			await run();
		} catch (error) {
			outcome =
				isProviderError(error) && error.body.kind === 'not_found' ? 'gone' : { error: error };
		}
		try {
			await this.load();
		} finally {
			this.busy = false;
		}
		return outcome;
	}
}
