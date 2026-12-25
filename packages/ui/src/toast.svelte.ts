/**
 * Toast store (ADR-0018 §8, phase 2c; owner decision 9). Svelte 5 runes, so
 * this is a `.svelte.ts` source: consumers must list `@banto/ui` in Vite's
 * `optimizeDeps.exclude` (ADR-0007, docs/conventions.md §14).
 *
 * One store shared by admin-template, ChronoGazer and banto-hub: the three
 * copies differed only in banto-hub's action button (e.g. "undo") and its
 * `id` return value, both of which are standard here. The app keeps only the
 * wiring from admin-core's `Notifier` to the store:
 *
 *     export const toastStore = createToastStore();
 *     const notifier = { notify: (kind, message) => toastStore.push(kind, message) };
 *
 * `ToastKind` is structurally the same union as admin-core's
 * `NotificationKind` (this package imports nothing but `svelte`).
 */

export type ToastKind = 'success' | 'error' | 'info' | 'warning';

export interface ToastAction {
	/** The action button's text. */
	label: string;
	/** Runs on click; the toast is dismissed afterwards even if this throws (the error propagates). */
	onAction: () => void;
}

export interface Toast {
	id: string;
	kind: ToastKind;
	message: string;
	/** Already wrapped by the store: calling `onAction` runs the caller's handler, then dismisses the toast. */
	action?: ToastAction;
}

export interface ToastPushOptions {
	/** Adds an action button (e.g. an undo). */
	action?: ToastAction;
	/** Milliseconds until the toast dismisses itself. Default: the store's `autoDismissMs`; when the store sets none, 4000, except `error`, which stays until dismissed (#1326). `0`, a negative number or `Infinity`: stays until dismissed. */
	durationMs?: number;
	/** Identifies the toast. Pushing an id that is already shown replaces that toast in place (and restarts its timer). Explicit ids are for intentional replacement. Default: a generated id (`toast-N`), unique among the toasts currently shown (it never collides with a caller's id). */
	id?: string;
}

export interface ToastStoreOptions {
	/** Default `durationMs` for toasts that do not set one, `error` included. Default: 4000, and `error` stays until dismissed. */
	autoDismissMs?: number;
	/** Most toasts shown at once; pushing past it dismisses the oldest that would time out, or, when none would, the oldest. The toast just pushed is never the one dropped, so with `maxToasts: 1` a new `success` does replace an unread `error`. Default: no limit. */
	maxToasts?: number;
}

export interface ToastStore {
	readonly toasts: readonly Toast[];
	/** Shows a toast and returns its id (usable with `dismiss`). */
	push(kind: ToastKind, message: string, options?: ToastPushOptions): string;
	/** Removes a toast and cancels its timer. Unknown ids are ignored. */
	dismiss(id: string): void;
}

export const DEFAULT_TOAST_DURATION_MS = 4000;

class ToastStoreImpl implements ToastStore {
	toasts: Toast[] = $state([]);
	#nextId = 1;
	#timers = new Map<string, ReturnType<typeof setTimeout>>();
	/** id -> generation token of the instance currently shown (internal; a replacement or re-push of the same id gets a new token). */
	#live = new Map<string, symbol>();
	/** Ids of the shown toasts an identical later push replaces (they stay until dismissed). */
	#mergeable = new Set<string>();
	/** `undefined`: the built-in default, which differs by kind. */
	#autoDismissMs: number | undefined;
	#maxToasts: number;

	constructor(options: ToastStoreOptions = {}) {
		this.#autoDismissMs = options.autoDismissMs;
		this.#maxToasts = options.maxToasts !== undefined ? Math.max(1, options.maxToasts) : Infinity;
	}

	push(kind: ToastKind, message: string, options?: ToastPushOptions): string {
		const id = options?.id ?? this.#generateId();
		const source = options?.action;
		const token = Symbol(id);
		const action: ToastAction | undefined = source
			? {
					label: source.label,
					onAction: () => {
						// Dismissed or replaced since this instance was pushed (timer, a
						// fast second click, a stale reference after id reuse): the
						// handler must not run, and must not touch the newer toast.
						if (this.#live.get(id) !== token) return;
						try {
							source.onAction();
						} finally {
							// Only this instance: a handler that re-pushed the same id
							// keeps its updated toast.
							this.#dismissInstance(id, token);
						}
					}
				}
			: undefined;
		const toast: Toast = { id, kind, message, action };

		const duration =
			options?.durationMs ??
			this.#autoDismissMs ??
			(kind === 'error' ? 0 : DEFAULT_TOAST_DURATION_MS);
		const timed = duration > 0 && Number.isFinite(duration);
		// Toasts that stay would pile up when the same failure repeats: keep one.
		// The newer one is a new toast (new id), so it is announced again. Not for
		// a caller's own id or a toast with an action: each of those means something.
		const mergeable = !timed && options?.id === undefined && !action;
		if (mergeable) {
			for (const shown of this.toasts) {
				if (shown.kind === kind && shown.message === message && this.#mergeable.has(shown.id))
					this.dismiss(shown.id);
			}
		}

		this.#clearTimer(id);
		this.#live.set(id, token);
		if (mergeable) this.#mergeable.add(id);
		else this.#mergeable.delete(id);
		if (timed) {
			this.#timers.set(
				id,
				setTimeout(() => this.#dismissInstance(id, token), duration)
			);
		}
		const index = this.toasts.findIndex((t) => t.id === id);
		if (index >= 0) {
			this.toasts = this.toasts.map((t, i) => (i === index ? toast : t));
		} else {
			this.toasts = [...this.toasts, toast];
			while (this.toasts.length > this.#maxToasts) this.#evict(id);
		}
		return id;
	}

	dismiss(id: string): void {
		this.#clearTimer(id);
		this.#live.delete(id);
		this.#mergeable.delete(id);
		this.toasts = this.toasts.filter((toast) => toast.id !== id);
	}

	/**
	 * Over `maxToasts`: drop the oldest toast that would have timed out anyway,
	 * so one that stays (an unread error) goes only when nothing else can.
	 */
	#evict(newest: string): void {
		const timed = this.toasts.find((t) => t.id !== newest && this.#timers.has(t.id));
		this.dismiss((timed ?? this.toasts[0]).id);
	}

	/** Dismisses `id` only if the instance identified by `token` is still the one shown. */
	#dismissInstance(id: string, token: symbol): void {
		if (this.#live.get(id) === token) this.dismiss(id);
	}

	/** `toast-N`, skipping any id a caller already put on screen so a generated id never replaces a toast. */
	#generateId(): string {
		let id: string;
		do {
			id = `toast-${this.#nextId++}`;
		} while (this.toasts.some((toast) => toast.id === id));
		return id;
	}

	#clearTimer(id: string): void {
		const timer = this.#timers.get(id);
		if (timer !== undefined) {
			clearTimeout(timer);
			this.#timers.delete(id);
		}
	}
}

export function createToastStore(options?: ToastStoreOptions): ToastStore {
	return new ToastStoreImpl(options);
}
