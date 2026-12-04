/**
 * The login session of a pop-out panel window (Issue #1128,
 * docs/design/panel-session-design.md).
 *
 * A panel window that `banto-tauri-panel` opens on an HTTP origin (a shell
 * whose main window was sent to a local service, `Builder::url_on_main_origin`)
 * has no IPC and a `sessionStorage` of its own, so the token the main window
 * keeps there (`createHttpAuthProvider`'s default) never reaches it. This
 * module hands the session over a same-origin `BroadcastChannel`:
 *
 * - the MAIN window calls {@link sharePanelSession} with its auth provider.
 *   It answers a panel's request with the token it holds and announces every
 *   change of it (a new token, logout, the page going away);
 * - a PANEL window uses {@link createPanelSessionAuthProvider} as its
 *   `AuthProvider`: a `createHttpAuthProvider({ storage: 'memory' })` whose
 *   token is the one the main window handed over. It asks when it is
 *   created, follows the main window's announcements, and gives the token up
 *   when the main window says so or stops answering.
 *
 * What holds (design §4):
 * - only a window that called `sharePanelSession` ever sends a token. The
 *   panel provider has no code that sends one, so panels never answer each
 *   other;
 * - the panel keeps the token in a variable only - never in `localStorage`
 *   or `sessionStorage` - and it does not log in, log out on the server,
 *   change the password or obtain a grant of its own;
 * - every message is checked ({@link parsePanelSessionMessage}); anything
 *   else on the channel is ignored;
 * - the server stays the judge: the panel confirms the token it was handed
 *   with its own `GET /api/auth/identity`, like any other.
 *
 * What this relies on: a `BroadcastChannel` reaches EVERY document and
 * worker of the same origin (in the same browser profile), so a script
 * anywhere on the origin can ask for the token and read the answer. Use this
 * only where every page of the origin is the app's own (design §4.1).
 */
import { StaleAnswerError } from './errors';
import type { AuthOperationResult, AuthProvider, ResolvedAuth } from './provider';
import { buildHttpAuthProvider, type HttpAuthProviderOptions } from './providers/http';

/** The `BroadcastChannel` name both sides use unless `channelName` says otherwise. */
export const DEFAULT_PANEL_SESSION_CHANNEL = 'banto.auth.panel-session';
/** How long a new panel window waits for the main window's answer before it is "not logged in". */
export const DEFAULT_PANEL_SESSION_REQUEST_TIMEOUT_MS = 1_500;
/** How often a panel window asks the main window again (is it still there, is the token the same). */
export const DEFAULT_PANEL_SESSION_HEARTBEAT_MS = 5_000;
/** A panel window gives the token up after this long without a word from the main window. */
export const DEFAULT_PANEL_SESSION_LIVENESS_TIMEOUT_MS = 15_000;

const MESSAGE_TAG = 'panel-session';
const MESSAGE_VERSION = 1;
/** A sender id: what `randomId` makes, and nothing a message could smuggle text in with. */
const ID_PATTERN = /^[A-Za-z0-9_-]{8,64}$/;
/** Far above any bearer token this framework issues; a longer string is not one. */
const MAX_TOKEN_LENGTH = 4096;

const PANEL_LOGIN_MESSAGE = 'この窓ではログインできません。メインの窓でログインしてください';
const PANEL_PASSWORD_MESSAGE = 'この窓ではパスワードを変更できません。メインの窓で変更してください';

/**
 * What goes over the channel. Two kinds only:
 * - `request` (panel -> main): "send me the session". `to` names the one
 *   main window the panel already follows (it must answer even when it has
 *   no token any more); without `to`, any logged-in main window may answer.
 * - `session` (main -> panels): the token `source` holds now, or `null`
 *   when it holds none (logged out, expired, the page is going away).
 */
export type PanelSessionMessage =
	| { banto: 'panel-session'; v: 1; type: 'request'; to?: string }
	| { banto: 'panel-session'; v: 1; type: 'session'; source: string; token: string | null };

/**
 * The checked form of a received message, or `null` for anything that is
 * not exactly one (another app's message on the same channel name, a newer
 * protocol, a malformed or oversized field). Extra fields are ignored.
 */
export function parsePanelSessionMessage(data: unknown): PanelSessionMessage | null {
	if (typeof data !== 'object' || data === null || Array.isArray(data)) return null;
	const m = data as Record<string, unknown>;
	if (m.banto !== MESSAGE_TAG || m.v !== MESSAGE_VERSION) return null;
	if (m.type === 'request') {
		if (m.to === undefined) return { banto: MESSAGE_TAG, v: MESSAGE_VERSION, type: 'request' };
		if (typeof m.to !== 'string' || !ID_PATTERN.test(m.to)) return null;
		return { banto: MESSAGE_TAG, v: MESSAGE_VERSION, type: 'request', to: m.to };
	}
	if (m.type === 'session') {
		if (typeof m.source !== 'string' || !ID_PATTERN.test(m.source)) return null;
		if (m.token !== null) {
			if (typeof m.token !== 'string') return null;
			if (m.token.length === 0 || m.token.length > MAX_TOKEN_LENGTH) return null;
		}
		return {
			banto: MESSAGE_TAG,
			v: MESSAGE_VERSION,
			type: 'session',
			source: m.source,
			token: m.token
		};
	}
	return null;
}

/**
 * The channel as this module uses it - what a test (or an app with its own
 * transport between its windows) supplies through `createChannel`. `listen`
 * is called once; `post` must not deliver to the same channel object.
 */
export interface PanelSessionChannel {
	post(message: PanelSessionMessage): void;
	listen(handler: (data: unknown) => void): void;
	close(): void;
}

/** A same-origin `BroadcastChannel`, or `null` where there is none (the hand-over is then off). */
function broadcastChannel(name: string): PanelSessionChannel | null {
	if (typeof BroadcastChannel !== 'function') return null;
	const channel = new BroadcastChannel(name);
	// Node only (unit tests, SSR): do not keep the process alive for it.
	(channel as { unref?: () => void }).unref?.();
	return {
		post: (message) => channel.postMessage(message),
		listen: (handler) => {
			channel.onmessage = (event) => handler(event.data);
		},
		close: () => channel.close()
	};
}

/** An id for one sender. Not a secret: it only tells two main windows apart. */
function randomId(): string {
	const bytes = new Uint8Array(16);
	if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
		crypto.getRandomValues(bytes);
	} else {
		for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(Math.random() * 256);
	}
	return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

function unrefTimer(timer: unknown): void {
	(timer as { unref?: () => void } | null)?.unref?.();
}

export interface SharePanelSessionOptions {
	/**
	 * The main window's auth provider: `createHttpAuthProvider(...)`. Only
	 * `getToken` and `onCredentialChanged` are used.
	 */
	authProvider: {
		getToken(): string | null;
		onCredentialChanged(listener: () => void): () => void;
	};
	/**
	 * The main window's `SessionController` (`getSessionController()`).
	 * Recommended: a token the provider cleared while confirming the session
	 * (an expired or revoked one - `resolve()` does not report that through
	 * `onCredentialChanged`) is then announced as soon as the controller
	 * commits it, not only at the panel's next request.
	 */
	sessionController?: { subscribe(listener: () => void): () => void };
	/** Default {@link DEFAULT_PANEL_SESSION_CHANNEL}. Apps that share an origin need a name each. */
	channelName?: string;
	/** Default: a `BroadcastChannel`. `null` = no channel here (nothing is shared). */
	createChannel?: (name: string) => PanelSessionChannel | null;
}

/**
 * MAIN window: answer panel windows' requests for the session and announce
 * its changes (Issue #1128). Call it once, in the main window only - never
 * in a panel window (a panel must not hand a token on). Returns the function
 * that stops it (the panels are told the session is gone).
 *
 * - A request is answered with the token `authProvider.getToken()` holds
 *   now. Without a token nothing is answered (a window that is not logged in
 *   stays silent) - except to a panel that already follows THIS window,
 *   which is told `null` so it gives the token up at once.
 * - Every change of the held token is announced: a new token (login again,
 *   a grant), `null` on logout / expiry, and `null` when the page goes away
 *   (`pagehide`; announced again if the page comes back from the
 *   back/forward cache).
 */
export function sharePanelSession(options: SharePanelSessionOptions): () => void {
	const name = options.channelName ?? DEFAULT_PANEL_SESSION_CHANNEL;
	const channel = (options.createChannel ?? broadcastChannel)(name);
	if (!channel) return () => {};

	const source = randomId();
	/** The token the panels were last told (`null` = told nothing, or told it is gone). */
	let told: string | null = null;
	let stopped = false;

	function tell(token: string | null): void {
		told = token;
		channel?.post({ banto: MESSAGE_TAG, v: MESSAGE_VERSION, type: 'session', source, token });
	}

	/** Announce the held token if it is not the one last told. */
	function announce(): void {
		if (stopped) return;
		const token = options.authProvider.getToken();
		if (token !== told) tell(token);
	}

	channel.listen((data) => {
		if (stopped) return;
		const message = parsePanelSessionMessage(data);
		if (message?.type !== 'request') return;
		if (message.to !== undefined && message.to !== source) return;
		const token = options.authProvider.getToken();
		// Not logged in: silent, unless this panel follows this very window.
		if (token === null && message.to === undefined) return;
		tell(token);
	});

	const unsubscribes = [options.authProvider.onCredentialChanged(announce)];
	if (options.sessionController) unsubscribes.push(options.sessionController.subscribe(announce));

	const onPageHide = (): void => {
		if (!stopped && told !== null) tell(null);
	};
	const onPageShow = (): void => announce();
	const page =
		typeof window !== 'undefined' && typeof window.addEventListener === 'function' ? window : null;
	page?.addEventListener('pagehide', onPageHide);
	page?.addEventListener('pageshow', onPageShow);

	// A panel that lost this window over a reload gets the session back
	// without waiting for its next request.
	announce();

	return () => {
		if (stopped) return;
		if (told !== null) tell(null);
		stopped = true;
		for (const unsubscribe of unsubscribes) unsubscribe();
		page?.removeEventListener('pagehide', onPageHide);
		page?.removeEventListener('pageshow', onPageShow);
		channel.close();
	};
}

export interface PanelSessionAuthProviderOptions extends Omit<
	HttpAuthProviderOptions,
	'storage' | 'storageKey'
> {
	/** Default {@link DEFAULT_PANEL_SESSION_CHANNEL}. The same name as the main window's. */
	channelName?: string;
	/** Default: a `BroadcastChannel`. `null` = no channel here (the panel is never logged in). */
	createChannel?: (name: string) => PanelSessionChannel | null;
	/** Default {@link DEFAULT_PANEL_SESSION_REQUEST_TIMEOUT_MS}. */
	requestTimeoutMs?: number;
	/** Default {@link DEFAULT_PANEL_SESSION_HEARTBEAT_MS}. */
	heartbeatMs?: number;
	/** Default {@link DEFAULT_PANEL_SESSION_LIVENESS_TIMEOUT_MS}. */
	livenessTimeoutMs?: number;
	/** The clock the liveness check reads. Default `Date.now`. */
	now?: () => number;
}

export type PanelSessionAuthProvider = AuthProvider & {
	getToken(): string | null;
	/** Stop asking and listening and drop the token (the window is going away; tests). */
	dispose(): void;
};

/**
 * PANEL window: an `AuthProvider` whose session is the one the main window
 * hands over (Issue #1128). The token lives in a variable of the provider
 * (`createHttpAuthProvider`'s `storage: 'memory'`) and nowhere else.
 *
 * - On creation it asks the main window. `resolve()` waits for the first
 *   answer - at most `requestTimeoutMs` - and then confirms whatever token
 *   it holds with the server like `createHttpAuthProvider` does; no answer
 *   means no token, i.e. `none` ("log in from the main window").
 * - It follows ONE main window (the first that answered): a new token from
 *   it replaces the held one, `null` from it drops the token. Other
 *   senders are ignored while that window is followed.
 * - Every `heartbeatMs` it asks again. When the followed window has not
 *   been heard for `livenessTimeoutMs` (closed, crashed), the token is
 *   dropped. While it follows no one, the request goes to any main window,
 *   so a login in the main window (or its reload) brings the session back.
 * - Each change reaches the `SessionController` through
 *   `onCredentialChanged`, like another tab's login / logout does.
 * - `login` / `enterGrant` / `changePassword` are refused (`status()`
 *   reports no grant), and `logout`
 *   only drops this window's copy (the main window owns the session; the
 *   server is not told).
 * - A token this window gave up itself (the server answered `401`, or
 *   `logout()`) is not taken back from the same announcement: only a
 *   different token, or the same one after the main window said `null`.
 */
export function createPanelSessionAuthProvider(
	options: PanelSessionAuthProviderOptions = {}
): PanelSessionAuthProvider {
	const {
		channelName,
		createChannel,
		requestTimeoutMs = DEFAULT_PANEL_SESSION_REQUEST_TIMEOUT_MS,
		heartbeatMs = DEFAULT_PANEL_SESSION_HEARTBEAT_MS,
		livenessTimeoutMs = DEFAULT_PANEL_SESSION_LIVENESS_TIMEOUT_MS,
		now = Date.now,
		...httpOptions
	} = options;
	// Spread first: an untyped caller's `storage` / `storageKey` cannot win.
	const { provider: inner, adoptToken } = buildHttpAuthProvider({
		...httpOptions,
		storage: 'memory'
	});
	const channel = (createChannel ?? broadcastChannel)(channelName ?? DEFAULT_PANEL_SESSION_CHANNEL);

	/** The main window this panel follows, or `null`. */
	let followed: string | null = null;
	let lastHeardAt = 0;
	/** The token last taken from the followed window (not re-taken once given up here). */
	let lastTaken: string | null = null;
	let disposed = false;

	let settleFirst: () => void = () => {};
	/** Settles at the first hand-over or `requestTimeoutMs`, whichever comes first. */
	const firstAnswer = new Promise<void>((resolve) => {
		settleFirst = resolve;
	});

	function unfollow(): void {
		followed = null;
		lastTaken = null;
		adoptToken(null);
	}

	function ask(): void {
		const message: PanelSessionMessage = {
			banto: MESSAGE_TAG,
			v: MESSAGE_VERSION,
			type: 'request'
		};
		if (followed !== null) message.to = followed;
		channel?.post(message);
	}

	channel?.listen((data) => {
		if (disposed) return;
		const message = parsePanelSessionMessage(data);
		if (message?.type !== 'session') return;
		if (followed === null) {
			// Following no one: a main window WITH a session is what is looked for.
			if (message.token === null) return;
			followed = message.source;
		} else if (message.source !== followed) {
			return;
		}
		lastHeardAt = now();
		if (message.token === null) {
			unfollow();
		} else if (message.token !== lastTaken) {
			lastTaken = message.token;
			adoptToken(message.token);
		}
		settleFirst();
	});

	let firstTimer: ReturnType<typeof setTimeout> | null = null;
	let heartbeat: ReturnType<typeof setInterval> | null = null;
	if (channel) {
		firstTimer = setTimeout(settleFirst, requestTimeoutMs);
		unrefTimer(firstTimer);
		heartbeat = setInterval(() => {
			if (followed !== null && now() - lastHeardAt >= livenessTimeoutMs) unfollow();
			ask();
		}, heartbeatMs);
		unrefTimer(heartbeat);
		ask();
	} else {
		settleFirst();
	}

	return {
		async login(): Promise<AuthOperationResult> {
			return { success: false, error: PANEL_LOGIN_MESSAGE };
		},

		/** Drops this window's copy only: the session is the main window's to end. */
		async logout(): Promise<void> {
			adoptToken(null);
		},

		async resolve(resolveOptions?: { signal?: AbortSignal }): Promise<ResolvedAuth> {
			const before = inner.credentialRevision();
			await firstAnswer;
			// The hand-over arrived while this call waited: the caller's question
			// was about the state before it. The controller asks again (the
			// provider's stale answer, as for any credential change in flight).
			if (inner.credentialRevision() !== before) throw new StaleAnswerError();
			return inner.resolve(resolveOptions);
		},

		credentialRevision: () => inner.credentialRevision(),
		onCredentialChanged: (listener) => inner.onCredentialChanged(listener),

		/** No grant is offered here (`enterGrant` refuses), so none is reported. */
		async status(): Promise<{ grants: Record<string, boolean> }> {
			return { grants: {} };
		},

		async changePassword(): Promise<{ success: boolean; error?: string }> {
			return { success: false, error: PANEL_PASSWORD_MESSAGE };
		},

		async enterGrant(): Promise<{ success: boolean; superseded?: boolean }> {
			return { success: false };
		},

		getToken: () => inner.getToken(),

		dispose(): void {
			if (disposed) return;
			disposed = true;
			if (firstTimer !== null) clearTimeout(firstTimer);
			if (heartbeat !== null) clearInterval(heartbeat);
			settleFirst();
			channel?.close();
			unfollow();
		}
	};
}
