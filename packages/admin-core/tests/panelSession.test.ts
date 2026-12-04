import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { isStaleAnswerError } from '../src/errors';
import {
	createPanelSessionAuthProvider,
	parsePanelSessionMessage,
	sharePanelSession,
	DEFAULT_PANEL_SESSION_CHANNEL,
	type PanelSessionAuthProvider,
	type PanelSessionChannel
} from '../src/panelSession';
import { createSessionController, resolveSettled } from '../src/sessionController.svelte';

/**
 * Issue #1128 (docs/design/panel-session-design.md): a panel window without
 * IPC gets its login session from the main window over a same-origin
 * channel. These tests run both ends against a fake channel hub (messages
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

function panel(
	hub: ReturnType<typeof makeHub>,
	fetchFn: typeof fetch,
	channel: TestChannel = hub.createChannel()
): PanelSessionAuthProvider {
	const provider = createPanelSessionAuthProvider({ fetchFn, createChannel: () => channel });
	panels.push(provider);
	return provider;
}

function share(
	hub: ReturnType<typeof makeHub>,
	auth: ReturnType<typeof mainAuth>,
	extra: { sessionController?: { subscribe(listener: () => void): () => void } } = {}
): { stop: () => void; channel: TestChannel } {
	const channel = hub.createChannel();
	const stop = sharePanelSession({ authProvider: auth, createChannel: () => channel, ...extra });
	stops.push(stop);
	return { stop, channel };
}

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
	const source = 'a'.repeat(32);

	it('accepts the two kinds and drops extra fields', () => {
		expect(parsePanelSessionMessage({ banto: 'panel-session', v: 1, type: 'request' })).toEqual({
			banto: 'panel-session',
			v: 1,
			type: 'request'
		});
		expect(
			parsePanelSessionMessage({ banto: 'panel-session', v: 1, type: 'request', to: source })
		).toEqual({ banto: 'panel-session', v: 1, type: 'request', to: source });
		expect(
			parsePanelSessionMessage({
				banto: 'panel-session',
				v: 1,
				type: 'session',
				source,
				token: 'tok',
				extra: 'ignored'
			})
		).toEqual({ banto: 'panel-session', v: 1, type: 'session', source, token: 'tok' });
		expect(
			parsePanelSessionMessage({
				banto: 'panel-session',
				v: 1,
				type: 'session',
				source,
				token: null
			})
		).toEqual({ banto: 'panel-session', v: 1, type: 'session', source, token: null });
	});

	it.each([
		['not an object', 'session'],
		['null', null],
		['an array', []],
		['another tag', { banto: 'other', v: 1, type: 'request' }],
		['another version', { banto: 'panel-session', v: 2, type: 'request' }],
		['an unknown type', { banto: 'panel-session', v: 1, type: 'token' }],
		['a request to a non-id', { banto: 'panel-session', v: 1, type: 'request', to: 'x y' }],
		['a request to a number', { banto: 'panel-session', v: 1, type: 'request', to: 1 }],
		['a session without a source', { banto: 'panel-session', v: 1, type: 'session', token: 't' }],
		[
			'a session with a short source',
			{ banto: 'panel-session', v: 1, type: 'session', source: 'abc', token: 't' }
		],
		['a session without a token', { banto: 'panel-session', v: 1, type: 'session', source }],
		[
			'a session with an empty token',
			{ banto: 'panel-session', v: 1, type: 'session', source, token: '' }
		],
		[
			'a session with a non-string token',
			{ banto: 'panel-session', v: 1, type: 'session', source, token: { value: 't' } }
		],
		[
			'a session with an oversized token',
			{ banto: 'panel-session', v: 1, type: 'session', source, token: 'x'.repeat(4097) }
		]
	])('rejects %s', (_name, data) => {
		expect(parsePanelSessionMessage(data)).toBeNull();
	});
});

describe('the hand-over (#1128)', () => {
	it('a panel window gets the token of a logged-in main window and confirms it with the server', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set(['tok-1']));
		share(hub, mainAuth('tok-1'));
		const provider = panel(hub, fetchFn);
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
		const main = mainAuth('tok-1');
		share(hub, main);
		const provider = panel(hub, fetchFn);
		await settle();
		await provider.resolve();
		main.set('tok-2');
		await settle();
		main.set(null);
		await settle();
		await provider.logout();

		expect(touched).toEqual([]);
	});

	it('a resolve() that was waiting when the token arrived answers "stale", and the controller ends up active', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		share(hub, mainAuth('tok-1'));
		const provider = panel(hub, fetchFn);

		// Asked before the main window's answer could arrive.
		const early = provider.resolve();
		const rejection = expect(early).rejects.toSatisfy(isStaleAnswerError);
		await settle();
		await rejection;

		// The same race through the controller: a load gets the confirmed session.
		const second = panel(hub, fetchFn);
		const controller = createSessionController(second);
		const load = resolveSettled(controller);
		await settle();
		const result = await load;
		expect(result.outcome).toBe('confirmed');
		expect(result.snapshot.status).toBe('active');
		expect(result.snapshot.identity?.id).toBe('tok-1');
	});

	it('without a logged-in main window it waits requestTimeoutMs, then is not logged in (no request to the server)', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set());
		// A main window that is not logged in stays silent.
		share(hub, mainAuth(null));
		const provider = panel(hub, fetchFn);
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
		expect(hub.posted.every((m) => (m as { type: string }).type === 'request')).toBe(true);
	});

	it('without a channel it is not logged in at once', async () => {
		const { calls, fetchFn } = server(new Set());
		const provider = createPanelSessionAuthProvider({ fetchFn, createChannel: () => null });
		panels.push(provider);
		expect((await provider.resolve()).status).toBe('none');
		expect(calls).toEqual([]);
	});

	it('a login in the main window afterwards reaches the panel (onCredentialChanged)', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth(null);
		share(hub, main);
		const provider = panel(hub, fetchFn);
		const changed = vi.fn();
		provider.onCredentialChanged(changed);
		await vi.advanceTimersByTimeAsync(1_500);
		expect(provider.getToken()).toBeNull();

		main.set('tok-1');
		await settle();
		expect(provider.getToken()).toBe('tok-1');
		expect(changed).toHaveBeenCalledTimes(1);
		expect((await provider.resolve()).status).toBe('active');
	});

	it('a main window opened later is found by the next heartbeat', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const provider = panel(hub, fetchFn);
		await vi.advanceTimersByTimeAsync(1_500);
		expect(provider.getToken()).toBeNull();

		// A share that announces nothing at start (its token appears unreported).
		const main = mainAuth(null);
		share(hub, main);
		main.setSilently('tok-1');
		await vi.advanceTimersByTimeAsync(5_000);
		expect(provider.getToken()).toBe('tok-1');
	});
});

describe('following the main window (#1128)', () => {
	async function handedOver(tokens: string[] = ['tok-1', 'tok-2']) {
		const hub = makeHub();
		const api = server(new Set(tokens));
		const main = mainAuth('tok-1');
		const shared = share(hub, main);
		const provider = panel(hub, api.fetchFn);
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
		share(hub, main, {
			sessionController: {
				subscribe(listener) {
					listeners.add(listener);
					return () => {
						listeners.delete(listener);
					};
				}
			}
		});
		const provider = panel(hub, fetchFn);
		await settle();
		expect(provider.getToken()).toBe('tok-1');

		main.setSilently(null);
		for (const listener of listeners) listener();
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it('without that, the next heartbeat learns it (the followed window answers null)', async () => {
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

	it('a main window that vanished without a word: the token is dropped after livenessTimeoutMs', async () => {
		const { shared, provider } = await handedOver();
		// Heard as long as it answers the heartbeat.
		await vi.advanceTimersByTimeAsync(60_000);
		expect(provider.getToken()).toBe('tok-1');

		shared.channel.kill();
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBe('tok-1');
		await vi.advanceTimersByTimeAsync(10_000);
		expect(provider.getToken()).toBeNull();
	});

	it('follows one main window: another one is ignored until the first says it has no session', async () => {
		const { hub, main, provider } = await handedOver();
		const other = mainAuth('tok-2');
		share(hub, other);
		await settle();
		other.set('tok-2b');
		await vi.advanceTimersByTimeAsync(5_000);
		expect(provider.getToken()).toBe('tok-1');

		main.set(null);
		await settle();
		expect(provider.getToken()).toBeNull();
		await vi.advanceTimersByTimeAsync(5_000);
		expect(provider.getToken()).toBe('tok-2b');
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
		const first = panel(hub, fetchFn);
		await settle();
		expect(first.getToken()).toBe('tok-1');

		// The main window is gone; only the first panel holds the token now.
		shared.channel.kill();
		const sent = hub.posted.length;
		const second = panel(hub, fetchFn);
		await vi.advanceTimersByTimeAsync(4_000);
		expect(second.getToken()).toBeNull();
		expect((await second.resolve()).status).toBe('none');
		expect(
			hub.posted.slice(sent).every((message) => (message as { type: string }).type === 'request')
		).toBe(true);
	});

	it('does not log in, obtain a grant or change the password, and its logout does not reach the server', async () => {
		const hub = makeHub();
		const { calls, fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		share(hub, main);
		const provider = panel(hub, fetchFn);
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

	it('ignores anything on the channel that is not a well-formed session message', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set());
		const provider = panel(hub, fetchFn);
		const source = 'b'.repeat(32);
		for (const data of [
			'tok',
			{ type: 'session', source, token: 'tok' },
			{ banto: 'panel-session', v: 1, type: 'session', source, token: 42 },
			{ banto: 'panel-session', v: 1, type: 'session', source: '<script>', token: 'tok' },
			{ banto: 'panel-session', v: 1, type: 'request' }
		]) {
			hub.inject(data);
		}
		await settle();
		expect(provider.getToken()).toBeNull();
	});

	it('a main window ignores session messages and requests meant for another window', async () => {
		const hub = makeHub();
		const main = mainAuth('tok-1');
		share(hub, main);
		await settle();
		const sent = hub.posted.length;
		hub.inject({
			banto: 'panel-session',
			v: 1,
			type: 'session',
			source: 'c'.repeat(32),
			token: 'x'
		});
		hub.inject({ banto: 'panel-session', v: 1, type: 'request', to: 'd'.repeat(32) });
		hub.inject({ banto: 'panel-session', v: 1, type: 'request', to: 7 });
		await settle();
		expect(hub.posted.length).toBe(sent);
		expect(main.getToken()).toBe('tok-1');
	});

	it('after dispose() the token is gone and nothing more is taken', async () => {
		const hub = makeHub();
		const { fetchFn } = server(new Set(['tok-1']));
		const main = mainAuth('tok-1');
		share(hub, main);
		const provider = panel(hub, fetchFn);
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
		stops.push(sharePanelSession({ authProvider: main, channelName }));
		const provider = createPanelSessionAuthProvider({ fetchFn, channelName });
		panels.push(provider);

		await vi.waitFor(() => expect(provider.getToken()).toBe('tok-1'), { timeout: 2_000 });
		main.set(null);
		await vi.waitFor(() => expect(provider.getToken()).toBeNull(), { timeout: 2_000 });
	});
});
