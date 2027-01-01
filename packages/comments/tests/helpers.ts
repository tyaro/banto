import type { CommentPage, CommentRow, CommentsClient } from '../src/types';

export function row(id: number, over: Partial<CommentRow> = {}): CommentRow {
	return {
		id,
		resource: 'items',
		resourceId: '1',
		body: `body ${id}`,
		authorUsername: `user${id}`,
		authorName: `u${id}`,
		createdAt: '2027-01-01T00:00:00Z',
		updatedAt: null,
		version: 1,
		canEdit: true,
		canDelete: true,
		...over
	};
}

export function page(ids: number[], hasMore = false): CommentPage {
	return { rows: ids.map((id) => row(id)), hasMore };
}

export interface Call<A extends unknown[], T> {
	args: A;
	resolve: (value: T) => void;
	reject: (error: unknown) => void;
}

/** Records every call and leaves its answer to the test: the order is the test's. */
function recorder<A extends unknown[], T>() {
	const calls: Call<A, T>[] = [];
	const fn = (...args: A) =>
		new Promise<T>((resolve, reject) => {
			calls.push({ args, resolve, reject });
		});
	return { calls, fn };
}

export function fakeClient() {
	const list = recorder<[string, string, number?], CommentPage>();
	const create = recorder<[string, string, string], CommentRow>();
	const update = recorder<[number, string, number], CommentRow>();
	const remove = recorder<[number, number], void>();
	const client: CommentsClient = {
		list: list.fn,
		create: create.fn,
		update: update.fn,
		remove: remove.fn
	};
	return {
		client,
		list: list.calls,
		create: create.calls,
		update: update.calls,
		remove: remove.calls
	};
}

/** `@banto/admin-core`'s `ProviderError`, by shape. */
export function providerError(body: Record<string, unknown>, message = 'provider error'): Error {
	return Object.assign(new Error(message), { body });
}

/** Lets everything that is ready run; nothing here waits for a time. */
export const flush = () => new Promise((resolve) => setTimeout(resolve));
