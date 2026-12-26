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
 * - `refused`: refused and not read since, whatever the later reads failed
 *   with - for a screen that draws this value together with others.
 */
import type { ProviderError } from '@banto/admin-core';
import { isRefusal, toLoadError } from './loadFailure';

export class ValueRead<T> {
	#value: T | null = $state(null);
	#error: ProviderError | null = $state(null);
	#refused = $state(false);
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
		this.#refused = false;
	}

	get error(): ProviderError | null {
		return this.#error;
	}

	get refused(): boolean {
		return this.#refused;
	}

	/**
	 * Read (again). Never rejects: the failure is in `error`. `true` only when
	 * this read's value was taken (not failed, not overtaken), so a caller can
	 * copy it into its own drafts.
	 */
	async load(): Promise<boolean> {
		const ticket = ++this.#latest;
		try {
			const value = await this.#read();
			if (ticket !== this.#latest) return false;
			this.#value = value;
			this.#error = null;
			this.#refused = false;
			return true;
		} catch (error) {
			if (ticket !== this.#latest) return false;
			this.#error = toLoadError(error);
			if (isRefusal(this.#error)) {
				this.#value = null;
				this.#refused = true;
			}
			return false;
		}
	}

	/** Forget what an earlier screen read, then read: for a module singleton's next visit. */
	open(): Promise<boolean> {
		this.#value = null;
		this.#error = null;
		this.#refused = false;
		return this.load();
	}

	/**
	 * The value on screen is known to be out of date (an operation changed it):
	 * drop it, then read. Unlike `open()`, a refusal stands until a read succeeds.
	 */
	renew(): Promise<boolean> {
		return this.#refused ? this.load() : this.open();
	}
}
