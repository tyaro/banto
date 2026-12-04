/**
 * The login session of a pop-out panel window (Issue #1128,
 * docs/design/panel-session-design.md).
 *
 * A panel window that `banto-tauri-panel` opens on an HTTP origin (a shell
 * whose main window was sent to a local service, `Builder::url_on_main_origin`)
 * has no IPC and a `sessionStorage` of its own, so the token the main window
 * keeps there (`createHttpAuthProvider`'s default) never reaches it. This
 * module hands the session over a same-origin `BroadcastChannel` - from the
 * document that OPENED the panel window, to that window, and to no one else:
 *
 * - the MAIN window calls {@link sharePanelSession} with its auth provider
 *   and gives the result to `createPanelPopOut` (`session`). Each pop-out
 *   mints a TICKET for the panel (`admit`), which the plugin puts into the
 *   fragment of the window's URL. The main window answers a request only
 *   when it carries the ticket it minted for that panel id, and announces
 *   every change of its token to the panels it admitted;
 * - a PANEL window reads the ticket from its URL
 *   ({@link panelSessionTicketFromFragment}) and uses
 *   {@link createPanelSessionAuthProvider} as its `AuthProvider`: a
 *   `createHttpAuthProvider({ storage: 'memory' })` whose token is the one
 *   the holder of that ticket handed over. It takes nothing from anyone
 *   else, however many logged-in documents the origin has.
 *
 * Off unless an app wires it: a document that never called
 * `sharePanelSession`, or never admitted a panel, sends nothing; a document
 * without a ticket in its URL asks for nothing.
 *
 * What holds (design §4):
 * - only a window that called `sharePanelSession` ever sends a token, and
 *   only to a panel it opened itself (the ticket). The panel provider has no
 *   code that sends one, so panels never answer each other;
 * - a panel never moves to another session by itself: when the document
 *   that opened it logs out, goes away or stops answering, the panel is
 *   "not logged in" and stays so until THAT document has a session again;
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
 * anywhere on the origin can read a ticket and a token off the channel. The
 * ticket ties a panel to the document that opened it among the app's OWN
 * documents; it is no defence against a hostile script on the origin. Use
 * this only where every page of the origin is the app's own (design §4.1).
 */
import { StaleAnswerError } from './errors';
import type { AuthOperationResult, AuthProvider, ResolvedAuth } from './provider';
import { buildHttpAuthProvider, type HttpAuthProviderOptions } from './providers/http';

/** The `BroadcastChannel` name both sides use unless `channelName` says otherwise. */
export const DEFAULT_PANEL_SESSION_CHANNEL = 'banto.auth.panel-session';
/** How long a new panel window waits for the window that opened it before it is "not logged in". */
export const DEFAULT_PANEL_SESSION_REQUEST_TIMEOUT_MS = 1_500;
/** How often a panel window asks again (is the window that opened it still there, is the token the same). */
export const DEFAULT_PANEL_SESSION_HEARTBEAT_MS = 5_000;
/** A panel window gives the token up after this long without a word from the window that opened it. */
export const DEFAULT_PANEL_SESSION_LIVENESS_TIMEOUT_MS = 15_000;
/**
 * The key of the ticket in the fragment of a panel window's URL:
 * `#panel-session=<ticket>` ({@link panelSessionFragment},
 * {@link panelSessionTicketFromFragment}).
 */
export const PANEL_SESSION_FRAGMENT_KEY = 'panel-session';

const MESSAGE_TAG = 'panel-session';
const MESSAGE_VERSION = 1;
/** A panel id as `banto-tauri-panel` accepts it (`validate_panel_id`). */
const PANEL_ID_PATTERN = /^[A-Za-z0-9_-]{1,64}$/;
/** A ticket: what `randomTicket` makes, and nothing a message or a URL could smuggle text in with. */
const TICKET_PATTERN = /^[A-Za-z0-9_-]{16,64}$/;
/** Far above any bearer token this framework issues; a longer string is not one. */
const MAX_TOKEN_LENGTH = 4096;

const PANEL_LOGIN_MESSAGE = 'この窓ではログインできません。メインの窓でログインしてください';
const PANEL_PASSWORD_MESSAGE = 'この窓ではパスワードを変更できません。メインの窓で変更してください';

/**
 * What goes over the channel. Two kinds only:
 * - `request` (panel -> the window that opened it): "send me the session".
 *   `panel` is the panel's id and `ticket` what that window minted for it;
 *   only the window that holds this very pair answers.
 * - `session` (that window -> the panel): the token it holds now, or `null`
 *   when it holds none (logged out, expired, the page is going away).
 *   `ticket` says which panel it is for; a panel takes only its own.
 */
export type PanelSessionMessage =
	| { banto: 'panel-session'; v: 1; type: 'request'; panel: string; ticket: string }
	| { banto: 'panel-session'; v: 1; type: 'session'; ticket: string; token: string | null };

/**
 * The checked form of a received message, or `null` for anything that is
 * not exactly one (another app's message on the same channel name, a newer
 * protocol, a malformed or oversized field). Extra fields are ignored.
 */
export function parsePanelSessionMessage(data: unknown): PanelSessionMessage | null {
	if (typeof data !== 'object' || data === null || Array.isArray(data)) return null;
	const m = data as Record<string, unknown>;
	if (m.banto !== MESSAGE_TAG || m.v !== MESSAGE_VERSION) return null;
	if (typeof m.ticket !== 'string' || !TICKET_PATTERN.test(m.ticket)) return null;
	if (m.type === 'request') {
		if (typeof m.panel !== 'string' || !PANEL_ID_PATTERN.test(m.panel)) return null;
		return {
			banto: MESSAGE_TAG,
			v: MESSAGE_VERSION,
			type: 'request',
			panel: m.panel,
			ticket: m.ticket
		};
	}
	if (m.type === 'session') {
		if (m.token !== null) {
			if (typeof m.token !== 'string') return null;
			if (m.token.length === 0 || m.token.length > MAX_TOKEN_LENGTH) return null;
		}
		return {
			banto: MESSAGE_TAG,
			v: MESSAGE_VERSION,
			type: 'session',
			ticket: m.ticket,
			token: m.token
		};
	}
	return null;
}

/**
 * The URL fragment (no `#`) that carries `ticket` to a panel window:
 * `panel-session=<ticket>`. `createPanelPopOut` hands it to the plugin's
 * `open` (`fragment`). A fragment is never sent to a server.
 */
export function panelSessionFragment(ticket: string): string {
	return `${PANEL_SESSION_FRAGMENT_KEY}=${ticket}`;
}

/**
 * The ticket in a panel window's URL fragment (`location.hash`, with or
 * without the `#`), or `null` when the fragment is not exactly
 * `panel-session=<a well-formed ticket>` - the window was not opened by a
 * pop-out that shares its session, so it has no one to ask.
 */
export function panelSessionTicketFromFragment(fragment: string): string | null {
	const text = fragment.startsWith('#') ? fragment.slice(1) : fragment;
	const prefix = `${PANEL_SESSION_FRAGMENT_KEY}=`;
	if (!text.startsWith(prefix)) return null;
	const ticket = text.slice(prefix.length);
	return TICKET_PATTERN.test(ticket) ? ticket : null;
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

/**
 * A ticket: 128 random bits as 32 hex characters, or `null` where there is
 * no cryptographic random source (a ticket is never made from `Math.random`).
 */
function randomTicket(): string | null {
	if (typeof crypto === 'undefined' || typeof crypto.getRandomValues !== 'function') return null;
	const bytes = new Uint8Array(16);
	crypto.getRandomValues(bytes);
	return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

function unrefTimer(timer: unknown): void {
	(timer as { unref?: () => void } | null)?.unref?.();
}

/**
 * Where {@link sharePanelSession} keeps its tickets across a reload of the
 * main window (panel id -> ticket). A ticket is not a credential - the
 * server knows nothing of it, and it only makes the window that minted it
 * answer - but it is what ties a panel window to the document that opened
 * it, so keep it where the main window's own token lives: its
 * `sessionStorage` (one window, gone with it). Never `localStorage`: every
 * document of the origin would then hold the tickets and answer for them.
 */
export interface PanelSessionTicketStorage {
	/** What was saved (anything else reads as "nothing"). May throw: treated as nothing. */
	load(): unknown;
	/** May throw: the tickets then live only as long as the document. */
	save(tickets: Record<string, string>): void;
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
	/**
	 * Keeps the tickets across a reload of this window, so the panel windows
	 * it opened get the session back afterwards. Omitted = the tickets die
	 * with the document: after a reload the open panel windows stay "not
	 * logged in" until they are closed and popped out again.
	 */
	ticketStorage?: PanelSessionTicketStorage;
}

/** What {@link sharePanelSession} returns. `admit` / `revoke` are what `createPanelPopOut`'s `session` takes. */
export interface PanelSessionShare {
	/**
	 * This window opens (or brings to the front) the window of panel
	 * `panelId`: the ticket that window must show to get the session. A new
	 * one is minted unless the panel is already admitted - an open window
	 * keeps the URL it was built with, so its ticket must stay valid.
	 * `undefined` when nothing is shared (no channel, no random source,
	 * stopped, an id the plugin would refuse).
	 */
	admit(panelId: string): string | undefined;
	/**
	 * The window of panel `panelId` is gone: its ticket is forgotten, and a
	 * window still holding it is told the session is gone.
	 */
	revoke(panelId: string): void;
	/** Stops sharing: the admitted panels are told the session is gone. The tickets stay in `ticketStorage`. */
	stop(): void;
}

/**
 * MAIN window: hand the login session to the panel windows THIS document
 * opened, and announce its changes to them (Issue #1128). Call it once, in
 * the main window only - never in a panel window (a panel must not hand a
 * token on) - and pass the result to `createPanelPopOut` as `session`.
 *
 * Nothing is sent until a panel is admitted: a request is answered only
 * when its `panel` and `ticket` are a pair this document minted
 * ({@link PanelSessionShare.admit}); any other request - another window's
 * panel, a panel route opened by hand, a stale ticket - gets silence.
 *
 * - A request with a valid pair is answered with the token
 *   `authProvider.getToken()` holds now, `null` when it holds none (the
 *   panel is then "not logged in" at once instead of waiting).
 * - Every change of the held token is announced to the admitted panels: a
 *   new token (login again, a grant), `null` on logout / expiry, and `null`
 *   when the page goes away (`pagehide`; announced again if the page comes
 *   back from the back/forward cache).
 */
export function sharePanelSession(options: SharePanelSessionOptions): PanelSessionShare {
	const name = options.channelName ?? DEFAULT_PANEL_SESSION_CHANNEL;
	const channel = (options.createChannel ?? broadcastChannel)(name);
	if (!channel) return { admit: () => undefined, revoke: () => {}, stop: () => {} };

	/** Panel id -> the ticket minted for its window. */
	const tickets = new Map<string, string>();
	try {
		const saved: unknown = options.ticketStorage?.load();
		if (typeof saved === 'object' && saved !== null && !Array.isArray(saved)) {
			for (const [panel, ticket] of Object.entries(saved)) {
				if (!PANEL_ID_PATTERN.test(panel)) continue;
				if (typeof ticket === 'string' && TICKET_PATTERN.test(ticket)) tickets.set(panel, ticket);
			}
		}
	} catch {
		// Unreadable: no panel is admitted until it is popped out again.
	}
	/** The token the admitted panels were last told (`null` = told nothing, or told it is gone). */
	let told: string | null = null;
	let stopped = false;

	function saveTickets(): void {
		try {
			options.ticketStorage?.save(Object.fromEntries(tickets));
		} catch {
			// Best effort: the tickets then last as long as this document.
		}
	}

	function post(ticket: string, token: string | null): void {
		channel?.post({ banto: MESSAGE_TAG, v: MESSAGE_VERSION, type: 'session', ticket, token });
	}

	function tellAll(token: string | null): void {
		told = token;
		for (const ticket of tickets.values()) post(ticket, token);
	}

	/** Announce the held token if it is not the one last told. */
	function announce(): void {
		if (stopped) return;
		const token = options.authProvider.getToken();
		if (token !== told) tellAll(token);
	}

	channel.listen((data) => {
		if (stopped) return;
		const message = parsePanelSessionMessage(data);
		if (message?.type !== 'request') return;
		// Only a panel this document opened, showing the ticket minted for it.
		if (tickets.get(message.panel) !== message.ticket) return;
		post(message.ticket, options.authProvider.getToken());
	});

	const unsubscribes = [options.authProvider.onCredentialChanged(announce)];
	if (options.sessionController) unsubscribes.push(options.sessionController.subscribe(announce));

	const onPageHide = (): void => {
		if (!stopped && told !== null) tellAll(null);
	};
	const onPageShow = (): void => announce();
	const page =
		typeof window !== 'undefined' && typeof window.addEventListener === 'function' ? window : null;
	page?.addEventListener('pagehide', onPageHide);
	page?.addEventListener('pageshow', onPageShow);

	// The panels this window opened before a reload (`ticketStorage`) get the
	// session back without waiting for their next request.
	announce();

	return {
		admit(panelId) {
			if (stopped || !PANEL_ID_PATTERN.test(panelId)) return undefined;
			const admitted = tickets.get(panelId);
			if (admitted !== undefined) return admitted;
			const ticket = randomTicket();
			if (ticket === null) return undefined;
			tickets.set(panelId, ticket);
			saveTickets();
			return ticket;
		},
		revoke(panelId) {
			const ticket = tickets.get(panelId);
			if (ticket === undefined) return;
			tickets.delete(panelId);
			saveTickets();
			if (!stopped && told !== null) post(ticket, null);
		},
		stop() {
			if (stopped) return;
			if (told !== null) tellAll(null);
			stopped = true;
			for (const unsubscribe of unsubscribes) unsubscribe();
			page?.removeEventListener('pagehide', onPageHide);
			page?.removeEventListener('pageshow', onPageShow);
			channel.close();
		}
	};
}

export interface PanelSessionAuthProviderOptions extends Omit<
	HttpAuthProviderOptions,
	'storage' | 'storageKey'
> {
	/** This window's panel id (the route parameter of `panel/{id}`). */
	panelId: string;
	/**
	 * The ticket this window was opened with:
	 * `panelSessionTicketFromFragment(location.hash)`. `null` (or anything
	 * that is not a well-formed ticket) = this window was not opened by a
	 * pop-out that shares its session: it asks no one and is never logged in.
	 */
	ticket: string | null;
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
 * PANEL window: an `AuthProvider` whose session is the one the window that
 * opened it hands over (Issue #1128). The token lives in a variable of the
 * provider (`createHttpAuthProvider`'s `storage: 'memory'`) and nowhere
 * else.
 *
 * - On creation it asks, showing its `panelId` and `ticket`. `resolve()`
 *   waits for the first answer - at most `requestTimeoutMs` - and then
 *   confirms whatever token it holds with the server like
 *   `createHttpAuthProvider` does; no answer means no token, i.e. `none`
 *   ("log in from the main window").
 * - It takes a session only from an answer that carries ITS ticket - the
 *   document that opened this window. A new token from it replaces the held
 *   one, `null` from it drops the token. What other documents of the origin
 *   send (other logged-in tabs, other main windows) is ignored, always: it
 *   never moves to another session by itself.
 * - Every `heartbeatMs` it asks again. When the opener has not been heard
 *   for `livenessTimeoutMs` (closed, crashed), the token is dropped. It
 *   keeps asking the same opener, so a login there (or its reload, with
 *   `ticketStorage`) brings a session back - whoever logged in there. The
 *   panel's `SessionController` then moves to another session generation,
 *   and what the window shows must be rebuilt for it (the template's
 *   `routes/panel/[id]` does).
 * - Each change reaches the `SessionController` through
 *   `onCredentialChanged`, like another tab's login / logout does.
 * - `login` / `enterGrant` / `changePassword` are refused (`status()`
 *   reports no grant), and `logout`
 *   only drops this window's copy (the main window owns the session; the
 *   server is not told).
 * - A token this window gave up itself (the server answered `401`, or
 *   `logout()`) is not taken back from the same announcement: only a
 *   different token, or the same one after the opener said `null`.
 */
export function createPanelSessionAuthProvider(
	options: PanelSessionAuthProviderOptions
): PanelSessionAuthProvider {
	const {
		panelId,
		ticket: givenTicket,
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
	// Without a well-formed pair there is no one to ask: no channel is opened.
	const ticket =
		typeof givenTicket === 'string' &&
		TICKET_PATTERN.test(givenTicket) &&
		typeof panelId === 'string' &&
		PANEL_ID_PATTERN.test(panelId)
			? givenTicket
			: null;
	const channel =
		ticket === null
			? null
			: (createChannel ?? broadcastChannel)(channelName ?? DEFAULT_PANEL_SESSION_CHANNEL);

	let lastHeardAt = 0;
	/** The token last taken from the opener (not re-taken once given up here). */
	let lastTaken: string | null = null;
	let disposed = false;

	let settleFirst: () => void = () => {};
	/** Settles at the first answer or `requestTimeoutMs`, whichever comes first. */
	const firstAnswer = new Promise<void>((resolve) => {
		settleFirst = resolve;
	});

	function drop(): void {
		lastTaken = null;
		adoptToken(null);
	}

	function ask(): void {
		if (ticket === null) return;
		channel?.post({
			banto: MESSAGE_TAG,
			v: MESSAGE_VERSION,
			type: 'request',
			panel: panelId,
			ticket
		});
	}

	channel?.listen((data) => {
		if (disposed) return;
		const message = parsePanelSessionMessage(data);
		if (message?.type !== 'session') return;
		// Only the document that opened this window: everyone else is ignored.
		if (message.ticket !== ticket) return;
		lastHeardAt = now();
		if (message.token === null) {
			drop();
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
			if (lastTaken !== null && now() - lastHeardAt >= livenessTimeoutMs) drop();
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
			drop();
		}
	};
}
