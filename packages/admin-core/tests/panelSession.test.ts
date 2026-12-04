import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { isStaleAnswerError } from '../src/errors';
import {
	createPanelSessionAuthProvider,
	panelSessionFragment,
	panelSessionTicketFromFragment,
	parsePanelSessionMessage,
	sharePanelSession,
	DEFAULT_PANEL_SESSION_CHANNEL,
	type PanelSessionAuthProvider,
	type PanelSessionChannel,
	type PanelSessionShare,
	type SharePanelSessionOptions
} from '../src/panelSession';
import { createSessionController, resolveSettled } from '../src/sessionController.svelte';

/**
 * Issue #1128 (docs/design/panel-session-design.md): a panel window without
 * IPC gets its login session from the window that opened it - and from no
 * other - over a same-origin channel. These tests run both ends against a fake channel hub (messages
 * are delivered in a later microtask, never to the sender - like a
 * `BroadcastChannel`); the last one uses a real `BroadcastChannel`.
 */

type TestChannel = PanelSessionChannel & { kill(): void };

/** Channels that hear each other, plus a record of everything posted. */
function makeHub() {
	const members = new Set<{ handler: ((data: unknown) => void) | null }>();
	const posted: unknown[] = [];
	function deliver(from: object | null, data: unknown): void {
		for (const other of [...members]) {
			if (other === from) continue;
			queueMicrotask(() => {
				if (members.has(other)) other.handler?.(structuredClone(data));
			});
		}
	}
	return {
		posted,
		createChannel(): TestChannel {
			const me: { handler: ((data: unknown) => void) | null } = { handler: null };
			members.add(me);
			return {
				post(message) {
					if (!members.has(me)) return;
					posted.push(message);
					deliver(me, message);
				},
				listen(handler) {
					me.handler = handler;
				},
				close() {
					members.delete(me);
				},
				/** The window is gone without a word (a crash). */
				kill() {
					members.delete(me);
				}
			};
		},
		/** Something else on the origin posts `data` as it is. */
		inject(data: unknown): void {
			deliver(null, data);
		}
	};
}

/** The main window's provider, as far as `sharePanelSession` reads it. */
function mainAuth(initial: string | null) {
	let token = initial;
	const listeners = new Set<() => void>();
	return {
		getToken: () => token,
		onCredentialChanged(listener: () => void) {
			listeners.add(listener);
			return () => {
				listeners.delete(listener);
			};
		},
		/** A change the provider reports (login, logout). */
		set(next: string | null): void {
			token = next;
			for (const listener of [...listeners]) listener();
		},
		/** A change it does not report (`resolve()` cleared an expired token). */
		setSilently(next: string | null): void {
			token = next;
		}
	};
}

function json(status: number, body: unknown): Response {
	return new Response(JSON.stringify(body), {
		status,
		headers: { 'content-type': 'application/json' }
	});
}

/** A server that knows `valid` tokens; every call is recorded. */
function server(valid: Set<string>) {
	const calls: { path: string; token: string | null }[] = [];
	const fetchFn = vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
		const path = url.replace(/^.*?(\/api\/)/, '/api/');
		const token = init?.headers?.Authorization?.replace('Bearer ', '') ?? null;
		calls.push({ path, token });
		if (path === '/api/auth/identity') {
			return token !== null && valid.has(token)
				? json(200, { id: token, name: token, accountId: `uid-${token}`, role: 'admin' })
				: json(401, { kind: 'unauthorized', message: 'no' });
		}
		return json(500, { kind: 'other', message: 'unexpected' });
	});
	return { calls, fetchFn: fetchFn as unknown as typeof fetch };
}

/** Let queued messages and promise continuations run. */
const settle = () => vi.advanceTimersByTimeAsync(0);

const panels: PanelSessionAuthProvider[] = [];
const stops: (() => void)[] = [];

type Shared = PanelSessionShare & { channel: TestChannel };

/** A main window that shares its session (it has admitted no panel yet). */
function share(
	hub: ReturnType<typeof makeHub>,
	auth: ReturnType<typeof mainAuth>,
	extra: Partial<SharePanelSessionOptions> = {}
): Shared {
	const channel = hub.createChannel();
	const shared = sharePanelSession({ authProvider: auth, createChannel: () => channel, ...extra });
	stops.push(shared.stop);
	return { ...shared, channel };
}

/** The window of panel `id`, opened by `opener` (`null`: opened by nobody - no ticket). */
function panel(
	hub: ReturnType<typeof makeHub>,
	fetchFn: typeof fetch,
	opener: PanelSessionShare | null,
	id = 'memo',
	channel: TestChannel = hub.createChannel()
): PanelSessionAuthProvider {
	const provider = createPanelSessionAuthProvider({
		fetchFn,
		panelId: id,
		ticket: opener?.admit(id) ?? null,
		createChannel: () => channel
	});
	panels.push(provider);
	return provider;
}

const typesOf = (messages: unknown[]) => messages.map((m) => (m as { type: string }).type);

beforeEach(() => {
	vi.useFakeTimers();
});

afterEach(() => {
	for (const provider of panels.splice(0)) provider.dispose();
	for (const stop of stops.splice(0)) stop();
	vi.useRealTimers();
	vi.unstubAllGlobals();
});

describe('parsePanelSessionMessage', () => {
	const ticket = 'a'.repeat(32);

	it('accepts the two kinds and drops extra fields', () => {
		expect(
			parsePanelSessionMessage({
				banto: 'panel-session',
				v: 1,
				type: 'request',
				panel: 'memo',
				ticket,
				to: 'ignored'
			})
		).toEqual({ banto: 'panel-session', v: 1, type: 'request', panel: 'memo', ticket });
		expect(
			parsePanelSessionMessage({
				banto: 'panel-session',
				v: 1,
				type: 'session',
				ticket,
				token: 'tok',
				extra: 'ignored'
			})
		).toEqual({ banto: 'panel-session', v: 1, type: 'session', ticket, token: 'tok' });
		expect(
			parsePanelSessionMessage({
				banto: 'panel-session',
				v: 1,
				type: 'session',
				ticket,
				token: null
			})
		).toEqual({ banto: 'panel-session', v: 1, type: 'session', ticket, token: null });
	});

	it.each([
		['not an object', 'session'],
		['null', null],
		['an array', []],
		['another tag', { banto: 'other', v: 1, type: 'request', panel: 'memo', ticket }],
		['another version', { banto: 'panel-session', v: 2, type: 'request', panel: 'memo', ticket }],
		['an unknown type', { banto: 'panel-session', v: 1, type: 'token', ticket }],
		[
			'a request without a ticket',
			{ banto: 'panel-session', v: 1, type: 'request', panel: 'memo' }
		],
		['a request without a panel', { banto: 'panel-session', v: 1, type: 'request', ticket }],
		[
			'a request for a non-id',
			{ banto: 'panel-session', v: 1, type: 'request', panel: '../x', ticket }
		],
		[
			'a request with a short ticket',
			{ banto: 'panel-session', v: 1, type: 'request', panel: 'memo', ticket: 'abc' }
		],
		[
			'a request with a non-string ticket',
			{ banto: 'panel-session', v: 1, type: 'request', panel: 'memo', ticket: 1 }
		],
		['a session without a ticket', { banto: 'panel-session', v: 1, type: 'session', token: 't' }],
		[
			'a session with a malformed ticket',
			{ banto: 'panel-session', v: 1, type: 'session', ticket: '<script>'.repeat(3), token: 't' }
		],
		['a session without a token', { banto: 'panel-session', v: 1, type: 'session', ticket }],
		[
			'a session with an empty token',
			{ banto: 'panel-session', v: 1, type: 'session', ticket, token: '' }
		],
		[
			'a session with a non-string token',
			{ banto: 'panel-session', v: 1, type: 'session', ticket, token: { value: 't' } }
		],
		[
			'a session with an oversized token',
			{ banto: 'panel-session', v: 1, type: 'session', ticket, token: 'x'.repeat(4097) }
		]
	])('rejects %s', (_name, data) => {
		expect(parsePanelSessionMessage(data)).toBeNull();
	});
});

describe('the ticket in the URL fragment (#1128)', () => {
	const ticket = '0123456789abcdef0123456789abcdef';

	it('goes in as panel-session=<ticket> and comes out again', () => {
		expect(panelSessionFragment(ticket)).toBe(`panel-session=${ticket}`);
		expect(panelSessionTicketFromFragment(`#${panelSessionFragment(ticket)}`)).toBe(ticket);
		expect(panelSessionTicketFromFragment(panelSessionFragment(ticket))).toBe(ticket);
	});

	it.each(['', '#', '#other', `#session=${ticket}`, '#panel-session=', '#panel-session=short'])(
		'%j carries none',
		(fragment) => {
			expect(panelSessionTicketFromFragment(fragment)).toBeNull();
		}
	);

	it('a ticket with anything else in it is not one', () => {
		expect(panelSessionTicketFromFragment(`#panel-session=${ticket}&x=1`)).toBeNull();
		expect(panelSessionTicketFromFragment(`#panel-session=${ticket}/..`)).toBeNull();
	});
});

describe('the hand-over (#1128)', () => {
	it('a panel window gets the token of the window that opened it and confirms it with the server', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set(['tok-1']));
		const main = share(hub, mainAuth('tok-1'));
		const provider = panel(hub, fetchFn, main);
		await settle();

		expect(provider.getToken()).toBe('tok-1');
		const answer = await provider.resolve();
		expect(answer.status).toBe('active');
		expect(calls).toEqual([{ path: '/api/auth/identity', token: 'tok-1' }]);
	});

	it('never reads or writes web storage', async () => {
		const touched: string[] = [];
		const watched = (name: string) =>
			new Proxy({} as Storage, {
				get(_target, property) {
					touched.push(`${name}.${String(property)}`);
					return () => null;
				}
			});
		vi.stubGlobal('localStorage', watched('localStorage'));
		vi.stubGlobal('sessionStorage', watched('sessionStorage'));
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const auth = mainAuth('tok-1');
		const main = share(hub, auth);
		const provider = panel(hub, fetchFn, main);
		await settle();
		await provider.resolve();
		auth.set('tok-2');
		await settle();
		auth.set(null);
		await settle();
		await provider.logout();
		main.revoke('memo');

		expect(touched).toEqual([]);
	});

	it('a resolve() that was waiting when the token arrived answers "stale", and the controller ends up active', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = share(hub, mainAuth('tok-1'));
		const provider = panel(hub, fetchFn, main);

		// Asked before the opener's answer could arrive.
		const early = provider.resolve();
		const rejection = expect(early).rejects.toSatisfy(isStaleAnswerError);
		await settle();
		await rejection;

		// The same race through the controller: a load gets the confirmed session.
		const second = panel(hub, fetchFn, main, 'chart');
		const controller = createSessionController(second);
		const load = resolveSettled(controller);
		await settle();
		const result = await load;
		expect(result.outcome).toBe('confirmed');
		expect(result.snapshot.status).toBe('active');
		expect(result.snapshot.identity?.id).toBe('tok-1');
	});

	it('an opener that is not logged in says so at once: not logged in, no request to the server', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set());
		const main = share(hub, mainAuth(null));
		const provider = panel(hub, fetchFn, main);
		await settle();
		expect((await provider.resolve()).status).toBe('none');
		expect(calls).toEqual([]);
	});

	it('an opener that does not answer: it waits requestTimeoutMs, then is not logged in', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set());
		const main = share(hub, mainAuth('tok-1'));
		const ticketed = panel(hub, fetchFn, main);
		main.channel.kill();
		ticketed.dispose();
		const provider = panel(hub, fetchFn, main);
		let answered = false;
		const pending = provider.resolve().then((answer) => {
			answered = true;
			return answer;
		});

		await vi.advanceTimersByTimeAsync(1_499);
		expect(answered).toBe(false);
		await vi.advanceTimersByTimeAsync(1);
		expect((await pending).status).toBe('none');
		expect(calls).toEqual([]);
	});

	it('without a channel it is not logged in at once', async () => {
		const { calls, fetchFn } = server(new Set());
		const provider = createPanelSessionAuthProvider({
			fetchFn,
			panelId: 'memo',
			ticket: 'a'.repeat(32),
			createChannel: () => null
		});
		panels.push(provider);
		expect((await provider.resolve()).status).toBe('none');
		expect(calls).toEqual([]);
	});

	it.each([
		['no ticket', 'memo', null],
		['a malformed ticket', 'memo', 'not a ticket'],
		['a malformed panel id', '../memo', 'a'.repeat(32)]
	])('with %s it opens no channel, asks no one and is not logged in', async (_name, id, ticket) => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set(['tok-1']));
		const main = share(hub, mainAuth('tok-1'));
		main.admit('memo');
		const createChannel = vi.fn(() => hub.createChannel());
		const provider = createPanelSessionAuthProvider({
			fetchFn,
			panelId: id,
			ticket,
			createChannel
		});
		panels.push(provider);
		expect((await provider.resolve()).status).toBe('none');
		await vi.advanceTimersByTimeAsync(20_000);
		expect(createChannel).not.toHaveBeenCalled();
		expect(hub.posted).toEqual([]);
		expect(provider.getToken()).toBeNull();
		expect(calls).toEqual([]);
	});

	it('a login in the opener afterwards reaches the panel (onCredentialChanged)', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const auth = mainAuth(null);
		const main = share(hub, auth);
		const provider = panel(hub, fetchFn, main);
		const changed = vi.fn();
		provider.onCredentialChanged(changed);
		await settle();
		expect(provider.getToken()).toBeNull();

		auth.set('tok-1');
		await settle();
		expect(provider.getToken()).toBe('tok-1');
		expect(changed).toHaveBeenCalledTimes(1);
		expect((await provider.resolve()).status).toBe('active');
	});

	it('a token that appeared in the opener without a report is learnt by the next heartbeat', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const auth = mainAuth(null);
		const main = share(hub, auth);
		const provider = panel(hub, fetchFn, main);
		await settle();
		expect(provider.getToken()).toBeNull();

		auth.setSilently('tok-1');
		await vi.advanceTimersByTimeAsync(5_000);
		expect(provider.getToken()).toBe('tok-1');
	});
});

describe('only the window that opened the panel answers it (#1128 review P1)', () => {
	/** What a panel window would send. */
	const request = (panelId: string, ticket: string) => ({
		banto: 'panel-session',
		v: 1,
		type: 'request',
		panel: panelId,
		ticket
	});

	it('off by default: a sharing window that has admitted no panel answers nothing', async () => {
		const hub = makeHub();
		share(hub, mainAuth('tok-1'));
		await settle();
		hub.inject(request('memo', 'a'.repeat(32)));
		hub.inject({ banto: 'panel-session', v: 1, type: 'request' });
		await vi.advanceTimersByTimeAsync(20_000);
		expect(hub.posted).toEqual([]);
	});

	it('a panel id this window did not open is not answered, even with a ticket it minted', async () => {
		const hub = makeHub();
		const main = share(hub, mainAuth('tok-1'));
		const ticket = main.admit('memo');
		expect(ticket).toMatch(/^[0-9a-f]{32}$/);
		hub.inject(request('chart', ticket as string));
		await settle();
		expect(hub.posted).toEqual([]);
	});

	it('a ticket that is not the one minted for the panel is not answered', async () => {
		const hub = makeHub();
		const main = share(hub, mainAuth('tok-1'));
		main.admit('memo');
		hub.inject(request('memo', 'f'.repeat(32)));
		await settle();
		expect(hub.posted).toEqual([]);

		// The right pair is.
		hub.inject(request('memo', main.admit('memo') as string));
		await settle();
		expect(typesOf(hub.posted)).toEqual(['session']);
	});

	it('a panel route opened by hand (no ticket) gets nothing from a logged-in window', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = share(hub, mainAuth('tok-1'));
		main.admit('memo');
		const provider = panel(hub, fetchFn, null);
		await vi.advanceTimersByTimeAsync(20_000);
		expect(provider.getToken()).toBeNull();
		expect(hub.posted).toEqual([]);
	});

	it('admit() keeps the ticket of an open window, and mints another one after revoke()', async () => {
		const hub = makeHub();
		const main = share(hub, mainAuth('tok-1'));
		const first = main.admit('memo') as string;
		expect(main.admit('memo')).toBe(first);
		expect(main.admit('chart')).not.toBe(first);
		expect(main.admit('not an id')).toBeUndefined();

		main.revoke('memo');
		const second = main.admit('memo') as string;
		expect(second).not.toBe(first);
		hub.posted.length = 0;
		hub.inject(request('memo', first));
		await settle();
		expect(hub.posted).toEqual([]);
	});

	it('revoke() takes the session from the window that still holds the ticket', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = share(hub, mainAuth('tok-1'));
		const provider = panel(hub, fetchFn, main);
		const other = panel(hub, fetchFn, main, 'chart');
		await settle();
		expect(provider.getToken()).toBe('tok-1');

		main.revoke('memo');
		await settle();
		expect(provider.getToken()).toBeNull();
		await vi.advanceTimersByTimeAsync(20_000);
		expect(provider.getToken()).toBeNull();
		// The other panel of the same window is not touched.
		expect(other.getToken()).toBe('tok-1');
	});

	it('without a random source no ticket is minted', () => {
		vi.stubGlobal('crypto', {});
		const hub = makeHub();
		const main = share(hub, mainAuth('tok-1'));
		expect(main.admit('memo')).toBeUndefined();
	});

	it('without a channel, and after stop(), nothing is admitted', () => {
		const auth = mainAuth('tok-1');
		const off = sharePanelSession({ authProvider: auth, createChannel: () => null });
		expect(off.admit('memo')).toBeUndefined();

		const hub = makeHub();
		const main = share(hub, auth);
		main.stop();
		expect(main.admit('memo')).toBeUndefined();
	});
});

describe('a panel never moves to another session by itself (#1128 review P1)', () => {
	/** Two logged-in main windows (two accounts); the panel was opened by the first. */
	async function twoMains() {
		const hub = makeHub();
		const api = server(new Set(['tok-a', 'tok-a2', 'tok-b', 'tok-b2']));
		const authA = mainAuth('tok-a');
		const authB = mainAuth('tok-b');
		const mainA = share(hub, authA);
		const mainB = share(hub, authB);
		// The other window has a panel of the SAME id out in a window of its own.
		const panelOfB = panel(hub, api.fetchFn, mainB);
		const provider = panel(hub, api.fetchFn, mainA);
		await settle();
		return { hub, api, authA, authB, mainA, mainB, provider, panelOfB };
	}

	it('each panel gets the session of the window that opened it, whoever answers first', async () => {
		const { provider, panelOfB } = await twoMains();
		expect(provider.getToken()).toBe('tok-a');
		expect(panelOfB.getToken()).toBe('tok-b');
	});

	it("another window's announcements are ignored", async () => {
		const { authB, provider } = await twoMains();
		authB.set('tok-b2');
		await vi.advanceTimersByTimeAsync(20_000);
		expect(provider.getToken()).toBe('tok-a');
	});

	it("the opener's logout leaves the panel not logged in: it does not move to the other window", async () => {
		const { authA, authB, provider, panelOfB } = await twoMains();
		const controller = createSessionController(provider);
		const load = resolveSettled(controller);
		await settle();
		expect((await load).snapshot.identity?.id).toBe('tok-a');

		authA.set(null);
		await settle();
		expect(provider.getToken()).toBeNull();
		// Heartbeats, the other window's changes: nothing brings a session back.
		authB.set('tok-b2');
		await vi.advanceTimersByTimeAsync(60_000);
		expect(provider.getToken()).toBeNull();
		expect(controller.snapshot.status).toBe('none');
		expect(panelOfB.getToken()).toBe('tok-b2');
	});

	it('an opener that vanished: the token is dropped after livenessTimeoutMs, and no other window is taken', async () => {
		const { mainA, provider } = await twoMains();
		// Heard as long as it answers the heartbeat.
		await vi.advanceTimersByTimeAsync(60_000);
		expect(provider.getToken()).toBe('tok-a');

		mainA.channel.kill();
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBe('tok-a');
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBeNull();
		await vi.advanceTimersByTimeAsync(60_000);
		expect(provider.getToken()).toBeNull();
	});

	it('the opener going away (pagehide) does the same', async () => {
		const handlers = new Map<string, Set<() => void>>();
		vi.stubGlobal('window', {
			addEventListener: (type: string, handler: () => void) => {
				if (!handlers.has(type)) handlers.set(type, new Set());
				handlers.get(type)?.add(handler);
			},
			removeEventListener: (type: string, handler: () => void) =>
				handlers.get(type)?.delete(handler)
		});
		const { mainB, provider } = await twoMains();
		// Every share hears the stubbed event; the other window is stopped first
		// so that only the opener's goes away.
		mainB.stop();
		for (const handler of handlers.get('pagehide') ?? []) handler();
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it('a new login in the opener is taken: the panel belongs to that window, whoever is logged in there', async () => {
		const { authA, provider } = await twoMains();
		const controller = createSessionController(provider);
		const first = resolveSettled(controller);
		await settle();
		const before = (await first).snapshot;
		expect(before.identity?.id).toBe('tok-a');

		authA.set(null);
		await settle();
		authA.set('tok-a2');
		await settle();
		const second = resolveSettled(controller);
		await settle();
		const after = (await second).snapshot;
		expect(after.identity?.id).toBe('tok-a2');
		// Another account: another session generation, for the window to rebuild what it shows.
		expect(after.generation).not.toBe(before.generation);
	});
});

describe('a reload of the opener (ticketStorage, #1128)', () => {
	function storage(initial: unknown = undefined) {
		let saved: unknown = initial;
		return {
			load: () => saved,
			save: (tickets: Record<string, string>) => {
				saved = tickets;
			},
			peek: () => saved
		};
	}

	it('with it, the reloaded window answers the panels it opened before', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const auth = mainAuth('tok-1');
		const ticketStorage = storage();
		const before = share(hub, auth, { ticketStorage });
		const provider = panel(hub, fetchFn, before);
		await settle();
		const ticket = before.admit('memo');
		expect(ticketStorage.peek()).toEqual({ memo: ticket });

		// The document goes away (told `null`) and another one takes its place.
		before.stop();
		await settle();
		expect(provider.getToken()).toBeNull();
		const after = share(hub, auth, { ticketStorage });
		await settle();
		expect(provider.getToken()).toBe('tok-1');
		expect(after.admit('memo')).toBe(ticket);

		after.revoke('memo');
		expect(ticketStorage.peek()).toEqual({});
	});

	it('without it, the panel stays not logged in until it is popped out again', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const auth = mainAuth('tok-1');
		const before = share(hub, auth);
		const provider = panel(hub, fetchFn, before);
		await settle();
		before.stop();
		share(hub, auth);
		await vi.advanceTimersByTimeAsync(60_000);
		expect(provider.getToken()).toBeNull();
	});

	it('reads only well-formed pairs, and survives a storage that throws', async () => {
		const hub = makeHub();
		const good = 'a'.repeat(32);
		const main = share(hub, mainAuth('tok-1'), {
			ticketStorage: storage({ memo: good, chart: 'short', '../x': good, table: 7 })
		});
		expect(main.admit('memo')).toBe(good);
		expect(main.admit('chart')).not.toBe('short');

		const broken = share(hub, mainAuth('tok-1'), {
			ticketStorage: {
				load: () => {
					throw new Error('unreadable');
				},
				save: () => {
					throw new Error('full');
				}
			}
		});
		expect(broken.admit('memo')).toMatch(/^[0-9a-f]{32}$/);
	});
});

describe('following the window that opened it (#1128)', () => {
	async function handedOver(tokens: string[] = ['tok-1', 'tok-2']) {
		const hub = makeHub();
		const api = server(new Set(tokens));
		const main = mainAuth('tok-1');
		const shared = share(hub, main);
		const provider = panel(hub, api.fetchFn, shared);
		const changed = vi.fn();
		provider.onCredentialChanged(changed);
		await settle();
		expect(provider.getToken()).toBe('tok-1');
		changed.mockClear();
		return { hub, api, main, shared, provider, changed };
	}

	it("a replaced token replaces the panel's", async () => {
		const { main, provider, changed } = await handedOver();
		main.set('tok-2');
		await settle();
		expect(provider.getToken()).toBe('tok-2');
		expect(changed).toHaveBeenCalledTimes(1);
	});

	it("a logout in the main window drops the panel's token", async () => {
		const { main, provider, changed } = await handedOver();
		main.set(null);
		await settle();
		expect(provider.getToken()).toBeNull();
		expect(changed).toHaveBeenCalledTimes(1);
		expect((await provider.resolve()).status).toBe('none');
	});

	it("the controller of the panel follows: active -> none on the main window's logout", async () => {
		const { main, provider } = await handedOver();
		const controller = createSessionController(provider);
		const load = resolveSettled(controller);
		await settle();
		expect((await load).snapshot.status).toBe('active');

		main.set(null);
		await settle();
		const after = resolveSettled(controller);
		await settle();
		expect((await after).snapshot.status).toBe('none');
	});

	it('a token the main window lost without a report is announced when its controller commits', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		const listeners = new Set<() => void>();
		const shared = share(hub, main, {
			sessionController: {
				subscribe(listener) {
					listeners.add(listener);
					return () => {
						listeners.delete(listener);
					};
				}
			}
		});
		const provider = panel(hub, fetchFn, shared);
		await settle();
		expect(provider.getToken()).toBe('tok-1');

		main.setSilently(null);
		for (const listener of listeners) listener();
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it('without that, the next heartbeat learns it (the opener answers null)', async () => {
		const { main, provider } = await handedOver();
		main.setSilently(null);
		await vi.advanceTimersByTimeAsync(5_000);
		expect(provider.getToken()).toBeNull();
	});

	it('stopping the share tells the panels the session is gone', async () => {
		const { shared, provider } = await handedOver();
		shared.stop();
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it("pagehide in the main window drops the panel's token; pageshow brings it back", async () => {
		const handlers = new Map<string, () => void>();
		vi.stubGlobal('window', {
			addEventListener: (type: string, handler: () => void) => handlers.set(type, handler),
			removeEventListener: (type: string) => handlers.delete(type)
		});
		const { provider } = await handedOver();
		handlers.get('pagehide')?.();
		await settle();
		expect(provider.getToken()).toBeNull();

		handlers.get('pageshow')?.();
		await settle();
		expect(provider.getToken()).toBe('tok-1');
	});

	it('a token the server refused is not taken back from the same announcement', async () => {
		// The main window still holds tok-1; the server no longer accepts it.
		const { api, main, provider } = await handedOver(['tok-2']);
		expect((await provider.resolve()).status).toBe('none');
		expect(provider.getToken()).toBeNull();

		await vi.advanceTimersByTimeAsync(20_000);
		expect(provider.getToken()).toBeNull();
		expect(api.calls.filter((call) => call.path === '/api/auth/identity')).toHaveLength(1);

		main.set('tok-2');
		await settle();
		expect(provider.getToken()).toBe('tok-2');
	});
});

describe('what a panel window does not do (#1128)', () => {
	it('panel windows never answer each other', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const shared = share(hub, mainAuth('tok-1'));
		const first = panel(hub, fetchFn, shared);
		await settle();
		expect(first.getToken()).toBe('tok-1');

		// The main window is gone; only the first panel holds the token now. A
		// second window shows the very same pair.
		shared.channel.kill();
		const sent = hub.posted.length;
		const second = panel(hub, fetchFn, shared);
		await vi.advanceTimersByTimeAsync(4_000);
		expect(second.getToken()).toBeNull();
		expect((await second.resolve()).status).toBe('none');
		expect(typesOf(hub.posted.slice(sent)).every((type) => type === 'request')).toBe(true);
	});

	it('does not log in, obtain a grant or change the password, and its logout does not reach the server', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		const provider = panel(hub, fetchFn, share(hub, main));
		await settle();

		expect(await provider.login({ username: 'a', password: 'b' })).toMatchObject({
			success: false
		});
		expect(await provider.enterGrant?.('publicViewer')).toEqual({ success: false });
		expect(await provider.status?.()).toEqual({ grants: {} });
		expect(await provider.changePassword?.('a', 'b')).toMatchObject({ success: false });
		expect(provider.getToken()).toBe('tok-1');

		await provider.logout();
		expect(provider.getToken()).toBeNull();
		expect(calls).toEqual([]);
		// The main window keeps its session, and the panel does not take the token back.
		expect(main.getToken()).toBe('tok-1');
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBeNull();
	});

	it('ignores anything on the channel that is not a well-formed session message for its ticket', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set());
		const main = share(hub, mainAuth(null));
		const ticket = main.admit('memo') as string;
		main.channel.kill();
		const provider = panel(hub, fetchFn, main);
		for (const data of [
			'tok',
			{ type: 'session', ticket, token: 'tok' },
			{ banto: 'panel-session', v: 1, type: 'session', ticket, token: 42 },
			{ banto: 'panel-session', v: 1, type: 'session', ticket: 'b'.repeat(32), token: 'tok' },
			{ banto: 'panel-session', v: 1, type: 'session', source: ticket, token: 'tok' },
			{ banto: 'panel-session', v: 1, type: 'request', panel: 'memo', ticket }
		]) {
			hub.inject(data);
		}
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it('a main window ignores session messages', async () => {
		const hub = makeHub();
		const auth = mainAuth('tok-1');
		const main = share(hub, auth);
		const ticket = main.admit('memo') as string;
		await settle();
		const sent = hub.posted.length;
		hub.inject({ banto: 'panel-session', v: 1, type: 'session', ticket, token: 'x' });
		hub.inject({ banto: 'panel-session', v: 1, type: 'session', ticket, token: null });
		await settle();
		expect(hub.posted.length).toBe(sent);
		expect(auth.getToken()).toBe('tok-1');
	});

	it('after dispose() the token is gone and nothing more is taken', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		const provider = panel(hub, fetchFn, share(hub, main));
		await settle();
		provider.dispose();
		expect(provider.getToken()).toBeNull();
		main.set('tok-2');
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBeNull();
	});
});

describe('over a real BroadcastChannel (#1128)', () => {
	it.skipIf(typeof BroadcastChannel !== 'function')('hands the token over', async () => {
		vi.useRealTimers();
		const channelName = `${DEFAULT_PANEL_SESSION_CHANNEL}.test-${Date.now()}`;
		const { fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		const shared = sharePanelSession({ authProvider: main, channelName });
		stops.push(shared.stop);
		const provider = createPanelSessionAuthProvider({
			fetchFn,
			channelName,
			panelId: 'memo',
			ticket: shared.admit('memo') ?? null
		});
		panels.push(provider);
		// A window nobody opened, on the same channel: it gets nothing.
		const stranger = createPanelSessionAuthProvider({
			fetchFn,
			channelName,
			panelId: 'memo',
			ticket: 'f'.repeat(32)
		});
		panels.push(stranger);

		await vi.waitFor(() => expect(provider.getToken()).toBe('tok-1'), { timeout: 2_000 });
		expect(stranger.getToken()).toBeNull();
		main.set(null);
		await vi.waitFor(() => expect(provider.getToken()).toBeNull(), { timeout: 2_000 });
	});
});
