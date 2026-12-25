/**
 * The state of reading ONE value (a settings section, Issue #1326), the
 * counterpart of `readState.svelte.ts` for a list: a failed read must not look
 * like a default, "off" or "nothing there".
 *
 * - `value === null`: never read, or refused (403 / 401) - draw no field or
 *   save button from it; with `error`, draw the failure in its place.
 * - `value` and `error`: a later read failed - the earlier value stays, with
 *   the failure said beside it.
 * - `error` is kept while the next read is in flight, so the failure view (and
 *   its button) stays put until the answer is in.
 */
import type { ProviderError } from '@banto/admin-core';
import { isRefusal, toLoadError } from './loadFailure';

export class ValueRead<T> {
	#value: T | null = $state(null);
	#error: ProviderError | null = $state(null);
	#read: () => Promise<T>;
	// Only the latest read (or assignment) may write.
	#latest = 0;

	constructor(read: () => Promise<T>) {
		this.#read = read;
	}

	get value(): T | null {
		return this.#value;
	}

	/** A save's answer: it is the current value, and a read still in flight is older. */
	set value(next: T) {
		this.#latest++;
		this.#value = next;
		this.#error = null;
	}

	get error(): ProviderError | null {
		return this.#error;
	}

	/** Read (again). Never rejects: the failure is in `error`. */
	async load(): Promise<void> {
		const ticket = ++this.#latest;
		try {
			const value = await this.#read();
			if (ticket !== this.#latest) return;
			this.#value = value;
			this.#error = null;
		} catch (error) {
			if (ticket !== this.#latest) return;
			this.#error = toLoadError(error);
			if (isRefusal(this.#error)) this.#value = null;
		}
	}

	/** Forget what an earlier screen read, then read: for a module singleton's next visit. */
	open(): Promise<void> {
		this.#value = null;
		this.#error = null;
		return this.load();
	}
}
