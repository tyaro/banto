import { initBanto, type CredentialRevision, type DataProvider } from '@banto/admin-core';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * The comments go to the `comments_*` commands in the desktop window and to
 * `/api/comments` in a LAN browser; the demo has neither
 * (record-comments-design §4.3). The shapes are the server's
 * (`core/src/rest/comments.rs`, `src-tauri/src/lib.rs`).
 */
const setupMock = vi.hoisted(() => ({ mode: 'server' as 'demo' | 'server' | 'tauri' }));
const invokeMock = vi.hoisted(() => vi.fn());

vi.mock('./setup', () => ({
	CSRF_HEADER: { 'X-Banto-Client': 'banto' },
	getBantoMode: () => setupMock.mode
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }));

import { networkErrorMessage } from './clientText';
import { commentsClient, followComments, isCommentsAvailable } from './commentsAdmin';

const row = {
	id: 7,
	resource: 'items',
	resourceId: '3',
	body: 'now',
	authorUsername: 'editor',
	authorName: 'Editor',
	createdAt: '2027-01-01T00:00:00Z',
	updatedAt: null,
	version: 2,
	canEdit: true,
	canDelete: true
};
const conflict = { kind: 'conflict', message: 'x', current: row };

function fetchAnswering(body: unknown, status = 200) {
	const fetchMock = vi.fn(
		async () => new Response(status === 204 ? null : JSON.stringify(body), { status })
	);
	vi.stubGlobal('fetch', fetchMock);
	return fetchMock;
}
const call = (fetchMock: ReturnType<typeof fetchAnswering>) =>
	fetchMock.mock.calls[0] as unknown as [string, RequestInit];

beforeEach(() => {
	initBanto({
		dataProvider: {} as DataProvider,
		authProvider: {
			login: async () => ({ success: true }),
			logout: async () => {},
			resolve: async () => ({
				status: 'none',
				checked: '0.0' as CredentialRevision,
				current: '0.0' as CredentialRevision
			}),
			credentialRevision: () => '0.0' as CredentialRevision,
			onCredentialChanged: () => () => {},
			getToken: () => 'token-1'
		} as never,
		resources: []
	});
	setupMock.mode = 'server';
});
afterEach(() => {
	vi.unstubAllGlobals();
	invokeMock.mockReset();
});

describe('LAN browser', () => {
	it('reads the newest page with the token', async () => {
		const fetchMock = fetchAnswering({ rows: [row], hasMore: true });
		await expect(commentsClient.list('items', '3')).resolves.toEqual({
			rows: [row],
			hasMore: true
		});
		const [url, init] = call(fetchMock);
		expect(url).toBe('/api/comments?resource=items&resourceId=3');
		expect(init.method).toBe('GET');
		expect(init.headers).toMatchObject({ Authorization: 'Bearer token-1' });
	});

	it('reads the page before a comment, with the ids encoded', async () => {
		const fetchMock = fetchAnswering({ rows: [], hasMore: false });
		await commentsClient.list('items', 'a b&c', 41);
		expect(call(fetchMock)[0]).toBe('/api/comments?resource=items&resourceId=a+b%26c&before=41');
	});

	it('writes, edits and deletes in the shapes the routes take', async () => {
		let fetchMock = fetchAnswering(row);
		await expect(commentsClient.create('items', '3', 'text')).resolves.toEqual(row);
		let [url, init] = call(fetchMock);
		expect([url, init.method]).toEqual(['/api/comments', 'POST']);
		expect(JSON.parse(init.body as string)).toEqual({
			resource: 'items',
			resourceId: '3',
			body: 'text'
		});
		expect(init.headers).toMatchObject({ 'X-Banto-Client': 'banto' });

		fetchMock = fetchAnswering(row);
		await commentsClient.update(7, 'text', 2);
		[url, init] = call(fetchMock);
		expect([url, init.method]).toEqual(['/api/comments/7', 'PUT']);
		expect(JSON.parse(init.body as string)).toEqual({ version: 2, body: 'text' });

		fetchMock = fetchAnswering(null, 204);
		await expect(commentsClient.remove(7, 2)).resolves.toBeUndefined();
		[url, init] = call(fetchMock);
		expect([url, init.method]).toEqual(['/api/comments/7?version=2', 'DELETE']);
		expect(init.body).toBeUndefined();
	});

	it('keeps the current comment of a conflict as the panel reads it', async () => {
		fetchAnswering(conflict, 409);
		const error = await commentsClient.update(7, 'mine', 1).catch((e: unknown) => e);
		// `{ body: { kind, current } }` is the shape `CommentsPanel` reads.
		expect(error).toMatchObject({ body: { kind: 'conflict', current: row } });
	});

	it('answers a refusal without a body, and a lost connection, as errors with a text', async () => {
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => new Response('', { status: 502, statusText: 'Bad Gateway' }))
		);
		await expect(commentsClient.list('items', '3')).rejects.toMatchObject({
			body: { kind: 'other', message: '502 Bad Gateway' }
		});
		vi.stubGlobal(
			'fetch',
			vi.fn(async () => {
				throw new TypeError('failed');
			})
		);
		await expect(commentsClient.list('items', '3')).rejects.toMatchObject({
			body: { kind: 'other', message: networkErrorMessage() }
		});
	});
});

describe('desktop', () => {
	it('calls the four commands with their argument names', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockResolvedValue(row);
		await commentsClient.list('items', '3');
		await commentsClient.list('items', '3', 41);
		await commentsClient.create('items', '3', 'text');
		await commentsClient.update(7, 'text', 2);
		await commentsClient.remove(7, 2);
		expect(invokeMock.mock.calls).toEqual([
			['comments_list', { resource: 'items', resourceId: '3', before: null }],
			['comments_list', { resource: 'items', resourceId: '3', before: 41 }],
			['comments_create', { resource: 'items', resourceId: '3', body: 'text' }],
			['comments_update', { id: 7, version: 2, body: 'text' }],
			['comments_delete', { id: 7, version: 2 }]
		]);
	});

	it('keeps the current comment of a conflict', async () => {
		setupMock.mode = 'tauri';
		invokeMock.mockRejectedValue(conflict);
		const error = await commentsClient.remove(7, 1).catch((e: unknown) => e);
		expect(error).toMatchObject({ body: { kind: 'conflict', current: row } });
	});
});

describe('demo', () => {
	it('is not available and refuses every call without sending', async () => {
		setupMock.mode = 'demo';
		const fetchMock = fetchAnswering({});
		expect(isCommentsAvailable()).toBe(false);
		await expect(commentsClient.list('items', '3')).rejects.toMatchObject({
			body: { kind: 'other' }
		});
		await expect(commentsClient.create('items', '3', 'x')).rejects.toBeDefined();
		await expect(commentsClient.update(1, 'x', 1)).rejects.toBeDefined();
		await expect(commentsClient.remove(1, 1)).rejects.toBeDefined();
		expect(fetchMock).not.toHaveBeenCalled();
		expect(invokeMock).not.toHaveBeenCalled();
	});

	it('is available with a server', () => {
		expect(isCommentsAvailable()).toBe(true);
		setupMock.mode = 'tauri';
		expect(isCommentsAvailable()).toBe(true);
	});
});

describe('followComments', () => {
	it('hears the comments and the parent resource, changes and resyncs alike', () => {
		const heard = new Map<string, (resource: string, reason: 'change' | 'resync') => void>();
		const changed = vi.fn();
		followComments('items', changed, (name, cb) => {
			heard.set(name, cb);
			return () => heard.delete(name);
		});
		expect([...heard.keys()].sort()).toEqual(['comments', 'items']);
		heard.get('comments')!('comments', 'change');
		heard.get('comments')!('comments', 'resync');
		heard.get('items')!('items', 'change');
		expect(changed).toHaveBeenCalledTimes(3);
	});

	it('stops both when it is stopped', () => {
		const heard = new Set<string>();
		const stop = followComments(
			'items',
			() => {},
			(name) => {
				heard.add(name);
				return () => heard.delete(name);
			}
		);
		expect(heard.size).toBe(2);
		stop();
		expect(heard.size).toBe(0);
	});
});
