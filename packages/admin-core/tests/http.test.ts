import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { isProviderError, ProviderError, StaleAnswerError } from '../src/errors';
import {
	createHttpAuthProvider,
	createHttpDataProvider,
	DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS
} from '../src/providers/http';

interface Item {
	id: number;
	name: string;
	price: number;
}

function jsonResponse(status: number, body: unknown, statusText = ''): Response {
	return new Response(JSON.stringify(body), {
		status,
		statusText,
		headers: { 'content-type': 'application/json' }
	});
}

function noContentResponse(): Response {
	return new Response(null, { status: 204 });
}

/** In-memory Storage stand-in: Node has no global sessionStorage. */
function makeMemoryStorage(): Storage {
	const map = new Map<string, string>();
	return {
		getItem: (key) => map.get(key) ?? null,
		setItem: (key, value) => void map.set(key, value),
		removeItem: (key) => void map.delete(key),
		clear: () => map.clear(),
		key: () => null,
		get length() {
			return map.size;
		}
	} as Storage;
}

beforeEach(() => {
	vi.stubGlobal('sessionStorage', makeMemoryStorage());
	vi.stubGlobal('localStorage', makeMemoryStorage());
});

describe('createHttpDataProvider', () => {
	it('getList POSTs {base}/api/{resource}/list with the ListParams body', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(
				jsonResponse(200, { rows: [{ id: 1, name: 'a', price: 10 }], totalCount: 1 })
			);
		const provider = createHttpDataProvider({
			baseUrl: 'http://h:8721',
			getToken: () => 'tok',
			fetchFn
		});

		const params = { sort: [], filters: [], pagination: { offset: 0, limit: 10 } };
		const result = await provider.getList<Item>('items', params);

		expect(fetchFn).toHaveBeenCalledWith('http://h:8721/api/items/list', {
			method: 'POST',
			headers: {
				'X-Banto-Client': 'banto',
				'Content-Type': 'application/json',
				Authorization: 'Bearer tok'
			},
			body: JSON.stringify(params),
			// Issue #637: every data request carries its deadline signal.
			signal: expect.any(AbortSignal)
		});
		expect(result).toEqual({ rows: [{ id: 1, name: 'a', price: 10 }], totalCount: 1 });
	});

	it('getOne GETs {base}/api/{resource}/{id} with no body/Content-Type', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { id: 1, name: 'a', price: 10 }));
		const provider = createHttpDataProvider({ baseUrl: 'http://h', getToken: () => null, fetchFn });

		await provider.getOne<Item>('items', 1);

		expect(fetchFn).toHaveBeenCalledWith('http://h/api/items/1', {
			method: 'GET',
			headers: { 'X-Banto-Client': 'banto' },
			body: undefined,
			// Issue #637: every data request carries its deadline signal.
			signal: expect.any(AbortSignal)
		});
	});

	it('omits Authorization when getToken() returns null', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, {}));
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });
		await provider.getOne('items', 1);
		const [, init] = fetchFn.mock.calls[0];
		expect(init.headers.Authorization).toBeUndefined();
	});

	it('create POSTs {base}/api/{resource} with the values body', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { id: 2, name: 'b', price: 20 }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		await provider.create<Item>('items', { name: 'b', price: 20 });

		expect(fetchFn).toHaveBeenCalledWith('/api/items', {
			method: 'POST',
			headers: {
				'X-Banto-Client': 'banto',
				'Content-Type': 'application/json',
				Authorization: 'Bearer tok'
			},
			body: JSON.stringify({ name: 'b', price: 20 }),
			// Issue #637: every data request carries its deadline signal.
			signal: expect.any(AbortSignal)
		});
	});

	it('update PUTs {base}/api/{resource}/{id} with the values body', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { id: 1, name: 'a', price: 30 }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		await provider.update<Item>('items', 1, { price: 30 });

		expect(fetchFn).toHaveBeenCalledWith('/api/items/1', {
			method: 'PUT',
			headers: {
				'X-Banto-Client': 'banto',
				'Content-Type': 'application/json',
				Authorization: 'Bearer tok'
			},
			body: JSON.stringify({ price: 30 }),
			// Issue #637: every data request carries its deadline signal.
			signal: expect.any(AbortSignal)
		});
	});

	it('deleteOne DELETEs {base}/api/{resource}/{id} and resolves on 204 without parsing a body', async () => {
		const fetchFn = vi.fn().mockResolvedValue(noContentResponse());
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		await expect(provider.deleteOne('items', 1)).resolves.toBeUndefined();
		expect(fetchFn).toHaveBeenCalledWith('/api/items/1', {
			method: 'DELETE',
			headers: { 'X-Banto-Client': 'banto', Authorization: 'Bearer tok' },
			body: undefined,
			// Issue #637: every data request carries its deadline signal.
			signal: expect.any(AbortSignal)
		});
	});

	it('maps a non-2xx ErrorBody JSON response to a matching ProviderError', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(404, { kind: 'not_found', resource: 'items', id: '42' }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.getOne('items', 42);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err))
				expect(err.body).toEqual({ kind: 'not_found', resource: 'items', id: '42' });
		}
	});

	it('maps a 401 unauthorized ErrorBody the same way as any other error kind', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(401, { kind: 'unauthorized' }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body).toEqual({ kind: 'unauthorized' });
		}
	});

	it('deleteOne with options.version adds ?version= (Issue #638)', async () => {
		const fetchFn = vi.fn().mockResolvedValue(noContentResponse());
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		await provider.deleteOne('items', 1, { version: 3 });
		expect(fetchFn.mock.calls[0][0]).toBe('/api/items/1?version=3');
	});

	it('deleteMany POSTs the target to {base}/api/{resource}/bulk-delete and returns { deleted } (Issue #713)', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { deleted: 2 }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });
		const target = {
			kind: 'ids' as const,
			items: [
				{ id: 1, version: 3 },
				{ id: 2, version: 1 }
			]
		};

		await expect(provider.deleteMany?.('items', target)).resolves.toEqual({ deleted: 2 });
		expect(fetchFn).toHaveBeenCalledWith('/api/items/bulk-delete', {
			method: 'POST',
			headers: {
				'X-Banto-Client': 'banto',
				Authorization: 'Bearer tok',
				'Content-Type': 'application/json'
			},
			body: JSON.stringify(target),
			signal: expect.any(AbortSignal)
		});
	});

	it('deleteMany keeps a 409 conflict with its current record (Issue #713)', async () => {
		const body = { kind: 'conflict', message: 'changed', current: { id: 2, version: 5 } };
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(409, body));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });
		const target = {
			kind: 'ids' as const,
			items: [
				{ id: 1, version: 3 },
				{ id: 2, version: 1 }
			]
		};

		try {
			await provider.deleteMany?.('items', target);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body).toEqual(body);
		}
		expect(JSON.parse(fetchFn.mock.calls[0][1].body)).toEqual(target);
	});

	it('maps a 409 conflict ErrorBody with its current record instead of falling to "other" (Issue #638)', async () => {
		const body = { kind: 'conflict', message: 'changed', current: { id: 1, version: 2 } };
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(409, body));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.update('items', 1, { price: 1, version: 1 });
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) expect(err.body).toEqual(body);
		}
	});

	it('maps a 403 forbidden ErrorBody (spec M10 RBAC) the same way as any other error kind', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(403, { kind: 'forbidden' }));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body).toEqual({ kind: 'forbidden' });
				expect(err.message).toBe('この操作を行う権限がありません');
			}
		}
	});

	it('maps an unparseable non-2xx body to kind "other" with the HTTP status text', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(
				new Response('not json', { status: 500, statusText: 'Internal Server Error' })
			);
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body.kind).toBe('other');
				expect(err.body).toMatchObject({ kind: 'other', message: '500 Internal Server Error' });
			}
		}
	});

	it('maps a network failure to kind "other" with a Japanese message', async () => {
		const fetchFn = vi.fn().mockRejectedValue(new TypeError('fetch failed'));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });

		try {
			await provider.getOne('items', 1);
			expect.unreachable('expected a ProviderError to be thrown');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err))
				expect(err.body).toEqual({ kind: 'other', message: 'サーバーに接続できません' });
		}
	});
});

describe('createHttpAuthProvider', () => {
	it('login stores the returned token in sessionStorage on success', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(200, { success: true, token: 'abc123' }));
		const provider = createHttpAuthProvider({ fetchFn });

		const result = await provider.login({ username: 'admin', password: 'admin' });

		expect(result).toEqual({ success: true });
		expect(provider.getToken()).toBe('abc123');
	});

	it('login does not store a token when the server rejects credentials', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(
				jsonResponse(200, { success: false, error: 'ユーザー名またはパスワードが違います' })
			);
		const provider = createHttpAuthProvider({ fetchFn });

		const result = await provider.login({ username: 'admin', password: 'wrong' });

		expect(result).toEqual({ success: false, error: 'ユーザー名またはパスワードが違います' });
		expect(provider.getToken()).toBeNull();
	});

	it('login shows the message of a refusal, also when its kind is not an ErrorBody kind (ADR-0042 段 B5a)', async () => {
		const refusals: [number, unknown, string, string?][] = [
			// The own account 503 (Issue #204) and the lockout: as before.
			[
				503,
				{ kind: 'other', message: 'アカウントの状態を確認できませんでした。' },
				'アカウントの状態を確認できませんでした。'
			],
			[
				429,
				{ kind: 'other', message: '一時的にロックされています。' },
				'一時的にロックされています。'
			],
			// A joining app's two kinds: unknown to `ErrorBody`, the message still
			// shows, and the kind is handed on as `errorKind` (段 B5c).
			[
				503,
				{ kind: 'identity_unreachable', message: '利用者管理につながりません。' },
				'利用者管理につながりません。',
				'identity_unreachable'
			],
			[
				503,
				{ kind: 'identity_unverified', message: '利用者管理の応答を確かめられません。' },
				'利用者管理の応答を確かめられません。',
				'identity_unverified'
			],
			// Any other unknown kind: its words, no `errorKind`.
			[503, { kind: 'something_new', message: '別の理由です。' }, '別の理由です。'],
			// Nothing to show: the status line, as before.
			[503, { kind: 'identity_unreachable' }, '503 Service Unavailable'],
			[503, { message: 'no kind' }, '503 Service Unavailable'],
			[503, 'plain text', '503 Service Unavailable']
		];
		for (const [status, body, error, errorKind] of refusals) {
			const fetchFn = vi.fn().mockResolvedValue(jsonResponse(status, body, 'Service Unavailable'));
			const provider = createHttpAuthProvider({ fetchFn });

			const result = await provider.login({ username: 'admin', password: 'admin' });

			expect(result).toEqual(
				errorKind ? { success: false, error, errorKind } : { success: false, error }
			);
			expect(provider.getToken()).toBeNull();
		}
	});

	it('status hands on userManagement only when it is a name and a plain http(s) URL (ADR-0042 段 B5c)', async () => {
		const cases: [unknown, unknown][] = [
			[{ grants: {} }, { grants: {} }],
			[
				{
					grants: { publicViewer: true },
					userManagement: { name: '基幹', url: 'https://id.test/' }
				},
				{
					grants: { publicViewer: true },
					userManagement: { name: '基幹', url: 'https://id.test/' }
				}
			],
			[{ userManagement: { name: '基幹' } }, { grants: {}, userManagement: { name: '基幹' } }],
			// A URL that must not become a link is dropped; the name stays.
			[
				{ userManagement: { name: '基幹', url: 'javascript:alert(1)' } },
				{ grants: {}, userManagement: { name: '基幹' } }
			],
			[
				{ userManagement: { name: '基幹', url: 'https://u:p@id.test/' } },
				{ grants: {}, userManagement: { name: '基幹' } }
			],
			[{ userManagement: { name: ' ' } }, { grants: {} }],
			[{ userManagement: 'x' }, { grants: {} }]
		];
		for (const [body, expected] of cases) {
			const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, body));
			expect(await createHttpAuthProvider({ fetchFn }).status?.()).toEqual(expected);
		}
	});

	describe('identityLink (ADR-0042 段 B5c)', () => {
		const identity = { id: '1', name: 'tanaka', role: 'editor', kind: 'account', permissions: [] };
		const read = (response: Response | Error) => {
			const fetchFn =
				response instanceof Error
					? vi.fn().mockRejectedValue(response)
					: vi.fn().mockResolvedValue(response);
			const provider = createHttpAuthProvider({ fetchFn });
			return { provider, fetchFn };
		};

		it('sends nothing without a token', async () => {
			const { provider, fetchFn } = read(jsonResponse(200, null));
			expect(await provider.identityLink()).toEqual({ status: 'none' });
			expect(fetchFn).not.toHaveBeenCalled();
		});

		it('reads the link of the identity answer, and clears nothing', async () => {
			const answers: [Response, unknown][] = [
				[
					jsonResponse(200, {
						...identity,
						identityLink: { state: 'verified', verifiedSecondsAgo: 12 }
					}),
					{ status: 'verified', verifiedSecondsAgo: 12 }
				],
				[
					jsonResponse(200, {
						...identity,
						identityLink: { state: 'unreachable', verifiedSecondsAgo: 300 }
					}),
					{ status: 'unreachable', verifiedSecondsAgo: 300 }
				],
				// An own account, a grant: no link.
				[jsonResponse(200, identity), { status: 'none' }],
				[jsonResponse(200, null), { status: 'none' }],
				[jsonResponse(401, { kind: 'unauthorized' }), { status: 'none' }],
				[
					jsonResponse(503, { kind: 'identity_unverified', message: '確かめられません。' }),
					{ status: 'unverified' }
				]
			];
			for (const [response, expected] of answers) {
				sessionStorage.setItem('banto.auth.token', 'tok');
				const { provider, fetchFn } = read(response);
				expect(await provider.identityLink()).toEqual(expected);
				expect(fetchFn.mock.calls[0][0]).toBe('/api/auth/identity');
				// Ending a session stays `resolve`'s.
				expect(provider.getToken()).toBe('tok');
			}
		});

		it('rejects what is not an answer about the link', async () => {
			const failures: (Response | Error)[] = [
				new TypeError('failed to fetch'),
				jsonResponse(500, { kind: 'other', message: 'busy' }),
				jsonResponse(503, { kind: 'other', message: 'own account' }),
				jsonResponse(200, { ...identity, identityLink: { state: 'new', verifiedSecondsAgo: 1 } }),
				jsonResponse(200, { ...identity, identityLink: { state: 'verified' } }),
				jsonResponse(200, { nonsense: true })
			];
			for (const failure of failures) {
				sessionStorage.setItem('banto.auth.token', 'tok');
				const { provider } = read(failure);
				await expect(provider.identityLink()).rejects.toBeInstanceOf(Error);
				expect(provider.getToken()).toBe('tok');
			}
		});

		it('rejects an answer about a token that was replaced meanwhile', async () => {
			sessionStorage.setItem('banto.auth.token', 'old');
			const fetchFn = vi.fn().mockImplementation(async () => {
				sessionStorage.setItem('banto.auth.token', 'new');
				return jsonResponse(200, {
					...identity,
					identityLink: { state: 'unreachable', verifiedSecondsAgo: 1 }
				});
			});
			const provider = createHttpAuthProvider({ fetchFn });
			await expect(provider.identityLink()).rejects.toBeInstanceOf(StaleAnswerError);
		});

		describe('deadline and signal', () => {
			/** A `fetch` that never answers, but honours the signal it was given. */
			const stalledFetch = () =>
				vi.fn(
					(_url: string, init?: RequestInit) =>
						new Promise<Response>((_, reject) => {
							init?.signal?.addEventListener('abort', () =>
								reject(new DOMException('aborted', 'AbortError'))
							);
						})
				);
			/** Headers arrive, the body never does (until the signal aborts it). */
			const stalledBody = () =>
				vi.fn(async (_url: string, init?: RequestInit) => {
					const response = jsonResponse(200, null);
					response.json = () =>
						new Promise((_, reject) => {
							init?.signal?.addEventListener('abort', () =>
								reject(new DOMException('aborted', 'AbortError'))
							);
						});
					return response;
				});
			const outcome = (promise: Promise<unknown>) => {
				const seen: { error?: unknown; value?: unknown; settled: boolean } = { settled: false };
				promise.then(
					(value) => Object.assign(seen, { value, settled: true }),
					(error) => Object.assign(seen, { error, settled: true })
				);
				return seen;
			};

			beforeEach(() => {
				vi.useFakeTimers();
				sessionStorage.setItem('banto.auth.token', 'tok');
			});
			afterEach(() => {
				vi.useRealTimers();
			});

			it('a connection that stalls rejects at the deadline, and keeps the token', async () => {
				const fetchFn = stalledFetch();
				const provider = createHttpAuthProvider({ fetchFn: fetchFn as unknown as typeof fetch });
				const seen = outcome(provider.identityLink());
				await vi.advanceTimersByTimeAsync(DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS - 1);
				expect(seen.settled).toBe(false);
				await vi.advanceTimersByTimeAsync(1);
				expect(seen.error).toBeInstanceOf(ProviderError);
				expect((seen.error as ProviderError).networkFailure).toBe('timeout');
				expect((fetchFn.mock.calls[0][1]?.signal as AbortSignal).aborted).toBe(true);
				expect(provider.getToken()).toBe('tok');
				expect(vi.getTimerCount()).toBe(0);
			});

			it('the default deadline lets through an answer the server gives at its own 40 s limit', async () => {
				// request_timeout 10 s x 4 round trips; the default must sit above it.
				expect(DEFAULT_IDENTITY_LINK_HTTP_TIMEOUT_MS).toBeGreaterThan(40_000);
				const fetchFn = vi.fn(
					() =>
						new Promise<Response>((resolve) => {
							setTimeout(
								() =>
									resolve(
										jsonResponse(200, {
											...identity,
											identityLink: { state: 'verified', verifiedSecondsAgo: 1 }
										})
									),
								39_000
							);
						})
				);
				const provider = createHttpAuthProvider({ fetchFn: fetchFn as unknown as typeof fetch });
				const seen = outcome(provider.identityLink());
				await vi.advanceTimersByTimeAsync(39_000);
				expect(seen.settled).toBe(true);
				expect(seen.error).toBeUndefined();
				expect(seen.value).toEqual({ status: 'verified', verifiedSecondsAgo: 1 });
			});

			it('a body that stalls rejects at the deadline too', async () => {
				const provider = createHttpAuthProvider({
					fetchFn: stalledBody() as unknown as typeof fetch,
					identityLinkTimeoutMs: 2_000
				});
				const seen = outcome(provider.identityLink());
				await vi.advanceTimersByTimeAsync(1_999);
				expect(seen.settled).toBe(false);
				await vi.advanceTimersByTimeAsync(1);
				expect((seen.error as ProviderError).networkFailure).toBe('timeout');
			});

			it("the caller's signal reaches the request, in flight and in the body, with the deadline on or off", async () => {
				for (const identityLinkTimeoutMs of [undefined, 0]) {
					for (const make of [stalledFetch, stalledBody]) {
						const fetchFn = make();
						const provider = createHttpAuthProvider({
							fetchFn: fetchFn as unknown as typeof fetch,
							identityLinkTimeoutMs
						});
						const controller = new AbortController();
						const seen = outcome(provider.identityLink({ signal: controller.signal }));
						await vi.advanceTimersByTimeAsync(5);
						expect(seen.settled).toBe(false);
						controller.abort();
						await vi.advanceTimersByTimeAsync(0);
						expect(seen.error).toBeInstanceOf(Error);
						expect((fetchFn.mock.calls[0][1]?.signal as AbortSignal).aborted).toBe(true);
						expect(vi.getTimerCount()).toBe(0);
					}
				}
			});

			it('an answer in time leaves no timer behind', async () => {
				const { provider } = read(
					jsonResponse(200, {
						...identity,
						identityLink: { state: 'verified', verifiedSecondsAgo: 3 }
					})
				);
				expect(await provider.identityLink()).toEqual({
					status: 'verified',
					verifiedSecondsAgo: 3
				});
				expect(vi.getTimerCount()).toBe(0);
			});
		});
	});

	it('login posts to /api/auth/login with the CSRF header and JSON credentials', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { success: true, token: 't' }));
		const provider = createHttpAuthProvider({ baseUrl: 'http://h', fetchFn });

		await provider.login({ username: 'admin', password: 'admin' });

		expect(fetchFn).toHaveBeenCalledWith('http://h/api/auth/login', {
			method: 'POST',
			headers: { 'X-Banto-Client': 'banto', 'Content-Type': 'application/json' },
			body: JSON.stringify({ username: 'admin', password: 'admin' })
		});
	});

	it('logout POSTs to /api/auth/logout and clears the stored token', async () => {
		const fetchFn = vi.fn().mockResolvedValue(new Response(null, { status: 200 }));
		const provider = createHttpAuthProvider({ fetchFn });
		sessionStorage.setItem('banto.auth.token', 'tok');

		await provider.logout();

		expect(fetchFn).toHaveBeenCalledWith('/api/auth/logout', {
			method: 'POST',
			headers: { 'X-Banto-Client': 'banto', Authorization: 'Bearer tok' },
			body: undefined
		});
		expect(provider.getToken()).toBeNull();
	});

	it('logout clears the local token even if the network request fails', async () => {
		const fetchFn = vi.fn().mockRejectedValue(new TypeError('fetch failed'));
		const provider = createHttpAuthProvider({ fetchFn });
		sessionStorage.setItem('banto.auth.token', 'tok');

		await provider.logout();

		expect(provider.getToken()).toBeNull();
	});

	// v2.0.0 (design §5.4): no check()/getIdentity() any more - resolve() is
	// the one question (its cases are in httpRevision.test.ts). The identity
	// it answers with is the server's, role included.
	it('has no check()/getIdentity(); resolve() passes the role through unchanged (spec M10 RBAC)', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(200, { id: 'owner', name: 'オーナー', role: 'admin' }));
		const provider = createHttpAuthProvider({ fetchFn });
		sessionStorage.setItem('banto.auth.token', 'tok');

		expect('check' in provider).toBe(false);
		expect('getIdentity' in provider).toBe(false);
		await expect(provider.resolve()).resolves.toMatchObject({
			status: 'active',
			identity: { id: 'owner', name: 'オーナー', role: 'admin' }
		});
	});

	it('uses a custom storageKey when provided', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { success: true, token: 'xyz' }));
		const provider = createHttpAuthProvider({ fetchFn, storageKey: 'custom.key' });

		await provider.login({ username: 'admin', password: 'admin' });

		expect(sessionStorage.getItem('custom.key')).toBe('xyz');
		expect(sessionStorage.getItem('banto.auth.token')).toBeNull();
	});

	it('login without remember stores the token in sessionStorage, not localStorage (spec M11)', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(200, { success: true, token: 'sess-tok' }));
		const provider = createHttpAuthProvider({ fetchFn });

		await provider.login({ username: 'admin', password: 'admin' });

		expect(sessionStorage.getItem('banto.auth.token')).toBe('sess-tok');
		expect(localStorage.getItem('banto.auth.token')).toBeNull();
		expect(provider.getToken()).toBe('sess-tok');
	});

	it('login with remember:true stores the token in localStorage, not sessionStorage (spec M11)', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(200, { success: true, token: 'remember-tok' }));
		const provider = createHttpAuthProvider({ fetchFn });

		await provider.login({ username: 'admin', password: 'admin', remember: true });

		expect(localStorage.getItem('banto.auth.token')).toBe('remember-tok');
		expect(sessionStorage.getItem('banto.auth.token')).toBeNull();
		expect(provider.getToken()).toBe('remember-tok');
	});

	it('getToken prefers a localStorage token over a sessionStorage one', async () => {
		const provider = createHttpAuthProvider({});
		localStorage.setItem('banto.auth.token', 'from-local');
		sessionStorage.setItem('banto.auth.token', 'from-session');

		expect(provider.getToken()).toBe('from-local');
	});

	it('logging in again without remember after a remembered login clears the stale localStorage token (spec M11)', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValueOnce(jsonResponse(200, { success: true, token: 'remember-tok' }))
			.mockResolvedValueOnce(jsonResponse(200, { success: true, token: 'sess-tok' }));
		const provider = createHttpAuthProvider({ fetchFn });

		await provider.login({ username: 'admin', password: 'admin', remember: true });
		expect(localStorage.getItem('banto.auth.token')).toBe('remember-tok');

		await provider.login({ username: 'admin', password: 'admin' });
		expect(localStorage.getItem('banto.auth.token')).toBeNull();
		expect(sessionStorage.getItem('banto.auth.token')).toBe('sess-tok');
	});

	it('logout clears both localStorage and sessionStorage (spec M11)', async () => {
		const fetchFn = vi.fn().mockResolvedValue(new Response(null, { status: 200 }));
		const provider = createHttpAuthProvider({ fetchFn });
		localStorage.setItem('banto.auth.token', 'remembered');
		sessionStorage.setItem('banto.auth.token', 'not-remembered');

		await provider.logout();

		expect(localStorage.getItem('banto.auth.token')).toBeNull();
		expect(sessionStorage.getItem('banto.auth.token')).toBeNull();
		expect(provider.getToken()).toBeNull();
	});

	it('status calls GET /api/auth/status and returns its body', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, {}));
		const provider = createHttpAuthProvider({ fetchFn });

		await expect(provider.status?.()).resolves.toEqual({ grants: {} });
		expect(fetchFn).toHaveBeenCalledWith('/api/auth/status', {
			method: 'GET',
			headers: { 'X-Banto-Client': 'banto' },
			body: undefined
		});
	});

	it('status answers no grants on a network failure', async () => {
		const fetchFn = vi.fn().mockRejectedValue(new TypeError('fetch failed'));
		const provider = createHttpAuthProvider({ fetchFn });

		await expect(provider.status?.()).resolves.toEqual({ grants: {} });
	});

	it('status passes grants through unchanged (ADR-0017)', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(200, { grants: { publicViewer: true } }));
		const provider = createHttpAuthProvider({ fetchFn });

		await expect(provider.status?.()).resolves.toEqual({
			grants: { publicViewer: true }
		});
	});

	it('status fills grants: {} when the backend omits the field', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, {}));
		const provider = createHttpAuthProvider({ fetchFn });

		await expect(provider.status?.()).resolves.toEqual({ grants: {} });
	});

	it('changePassword POSTs to /api/auth/change-password with the bearer token and camelCase body', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { success: true }));
		const provider = createHttpAuthProvider({ fetchFn });
		sessionStorage.setItem('banto.auth.token', 'tok');

		const result = await provider.changePassword?.('old-password', 'new-password1');

		expect(fetchFn).toHaveBeenCalledWith('/api/auth/change-password', {
			method: 'POST',
			headers: {
				'X-Banto-Client': 'banto',
				'Content-Type': 'application/json',
				Authorization: 'Bearer tok'
			},
			body: JSON.stringify({ currentPassword: 'old-password', newPassword: 'new-password1' })
		});
		expect(result).toEqual({ success: true });
	});

	it('changePassword maps a 422 validation ErrorBody to { success: false, error: <first field message> }', async () => {
		const fetchFn = vi.fn().mockResolvedValue(
			jsonResponse(422, {
				kind: 'validation',
				field_errors: [{ field: 'currentPassword', message: '現在のパスワードが違います' }]
			})
		);
		const provider = createHttpAuthProvider({ fetchFn });

		const result = await provider.changePassword?.('wrong', 'new-password1');

		expect(result).toEqual({ success: false, error: '現在のパスワードが違います' });
	});

	describe('enterGrant (ADR-0017; viewer-public-plan §2.1, ADR-0012)', () => {
		it('POSTs /api/auth/grant/publicViewer with the CSRF header and no Authorization, and stores the token in sessionStorage on success', async () => {
			const fetchFn = vi
				.fn()
				.mockResolvedValue(jsonResponse(200, { success: true, token: 'viewer-tok' }));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('publicViewer')).resolves.toEqual({ success: true });

			expect(fetchFn).toHaveBeenCalledWith('/api/auth/grant/publicViewer', {
				method: 'POST',
				headers: { 'X-Banto-Client': 'banto' },
				body: undefined
			});
			expect(sessionStorage.getItem('banto.auth.token')).toBe('viewer-tok');
			expect(localStorage.getItem('banto.auth.token')).toBeNull();
			expect(provider.getToken()).toBe('viewer-tok');
		});

		it('POSTs /api/auth/grant/{kind} for another kind', async () => {
			const fetchFn = vi
				.fn()
				.mockResolvedValue(jsonResponse(200, { success: true, token: 'commissioning-tok' }));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('commissioning')).resolves.toEqual({ success: true });

			expect(fetchFn).toHaveBeenCalledWith('/api/auth/grant/commissioning', {
				method: 'POST',
				headers: { 'X-Banto-Client': 'banto' },
				body: undefined
			});
			expect(provider.getToken()).toBe('commissioning-tok');
		});

		it('resolves { success: false } on a 404 (a kind the server does not register)', async () => {
			const fetchFn = vi.fn().mockResolvedValue(jsonResponse(404, { kind: 'not_found' }));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('nope')).resolves.toEqual({ success: false });
			expect(provider.getToken()).toBeNull();
		});

		it('resolves { success: false } on a 403 (the condition does not hold) without storing a token', async () => {
			const fetchFn = vi.fn().mockResolvedValue(jsonResponse(403, { kind: 'forbidden' }));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('publicViewer')).resolves.toEqual({ success: false });
			expect(provider.getToken()).toBeNull();
		});

		it('resolves { success: false } on a network failure without throwing', async () => {
			const fetchFn = vi.fn().mockRejectedValue(new TypeError('fetch failed'));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('publicViewer')).resolves.toEqual({ success: false });
			expect(provider.getToken()).toBeNull();
		});

		it('resolves { success: false } when the response body has success:false', async () => {
			const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { success: false }));
			const provider = createHttpAuthProvider({ fetchFn });

			await expect(provider.enterGrant?.('publicViewer')).resolves.toEqual({ success: false });
			expect(provider.getToken()).toBeNull();
		});
	});
});

describe('passwordChangeRequired (Issue #1351)', () => {
	it('resolve() keeps the mark on the identity', async () => {
		const identity = { id: 'u', name: 'U', permissions: [], passwordChangeRequired: true };
		const fetchFn = vi
			.fn()
			.mockResolvedValueOnce(jsonResponse(200, { success: true, token: 't' }))
			.mockResolvedValueOnce(jsonResponse(200, identity));
		const provider = createHttpAuthProvider({ fetchFn, storage: 'memory' });
		await provider.login({ username: 'u', password: 'password1' });
		await expect(provider.resolve()).resolves.toMatchObject({ status: 'active', identity });
	});
});

describe('createHttpDataProvider trash (Issue #1361)', () => {
	function trashedResponse(value: string): Response {
		return new Response(null, { status: 204, headers: { 'X-Banto-Trash-Id': value } });
	}

	it('deleteOne hands the X-Banto-Trash-Id of the 204 to onTrashed and still resolves undefined', async () => {
		const fetchFn = vi.fn().mockResolvedValue(trashedResponse('42'));
		const provider = createHttpDataProvider({ getToken: () => 'tok', fetchFn });
		const onTrashed = vi.fn();

		await expect(
			provider.deleteOne('items', 1, { version: 3, onTrashed })
		).resolves.toBeUndefined();

		expect(onTrashed).toHaveBeenCalledTimes(1);
		expect(onTrashed).toHaveBeenCalledWith(42);
		// The listener is not part of the request.
		expect(fetchFn).toHaveBeenCalledWith('/api/items/1?version=3', {
			method: 'DELETE',
			headers: { 'X-Banto-Client': 'banto', Authorization: 'Bearer tok' },
			body: undefined,
			signal: expect.any(AbortSignal)
		});
	});

	it.each([
		['no header', () => noContentResponse()],
		['not a number', () => trashedResponse('abc')],
		['zero', () => trashedResponse('0')],
		['negative', () => trashedResponse('-3')],
		['a fraction', () => trashedResponse('1.5')],
		['an exponent', () => trashedResponse('1e3')],
		['beyond a safe integer', () => trashedResponse('99999999999999999999')],
		['empty', () => trashedResponse('')]
	])('deleteOne succeeds without calling onTrashed: %s', async (_name, response) => {
		const fetchFn = vi.fn().mockResolvedValue(response());
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });
		const onTrashed = vi.fn();

		await expect(provider.deleteOne('items', 1, { onTrashed })).resolves.toBeUndefined();
		expect(onTrashed).not.toHaveBeenCalled();
	});

	it('a throw from onTrashed does not fail the delete', async () => {
		const fetchFn = vi.fn().mockResolvedValue(trashedResponse('7'));
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });

		await expect(
			provider.deleteOne('items', 1, {
				onTrashed: () => {
					throw new Error('listener');
				}
			})
		).resolves.toBeUndefined();
	});

	it('a failed delete does not call onTrashed', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(404, { kind: 'not_found', resource: 'items', id: '1' }));
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });
		const onTrashed = vi.fn();

		await expect(provider.deleteOne('items', 1, { onTrashed })).rejects.toBeInstanceOf(
			ProviderError
		);
		expect(onTrashed).not.toHaveBeenCalled();
	});

	it('deleteMany passes trashIds on', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { deleted: 2, trashIds: [5, 6] }));
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });

		await expect(
			provider.deleteMany?.('items', { kind: 'ids', items: [{ id: 1 }, { id: 2 }] })
		).resolves.toEqual({ deleted: 2, trashIds: [5, 6] });
	});

	it('restoreMany POSTs { trashIds } to {base}/api/{resource}/restore and returns { restored }', async () => {
		const fetchFn = vi.fn().mockResolvedValue(jsonResponse(200, { restored: 2 }));
		const provider = createHttpDataProvider({
			baseUrl: 'http://host:1',
			getToken: () => 'tok',
			fetchFn
		});

		await expect(provider.restoreMany?.('items', [5, 6])).resolves.toEqual({ restored: 2 });
		expect(fetchFn).toHaveBeenCalledWith('http://host:1/api/items/restore', {
			method: 'POST',
			headers: {
				'X-Banto-Client': 'banto',
				'Content-Type': 'application/json',
				Authorization: 'Bearer tok'
			},
			body: JSON.stringify({ trashIds: [5, 6] }),
			signal: expect.any(AbortSignal)
		});
	});

	it('restoreMany keeps the 404 of an id that is no longer in the trash', async () => {
		const fetchFn = vi
			.fn()
			.mockResolvedValue(jsonResponse(404, { kind: 'not_found', resource: 'trash', id: '5' }));
		const provider = createHttpDataProvider({ getToken: () => null, fetchFn });

		try {
			await provider.restoreMany?.('items', [5]);
			expect.unreachable('expected a ProviderError');
		} catch (err) {
			expect(isProviderError(err)).toBe(true);
			if (isProviderError(err)) {
				expect(err.body).toEqual({ kind: 'not_found', resource: 'trash', id: '5' });
			}
		}
	});
});
