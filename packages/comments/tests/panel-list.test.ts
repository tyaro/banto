// @vitest-environment jsdom
/**
 * The list: what a row shows, reading it again without a loading state
 * (`revision`), older pages, and the order of answers. The fake client leaves
 * every answer to the test, so each race is spelled out.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import CommentsPanel from '../src/CommentsPanel.svelte';
import { fakeClient, flush, page, providerError, row } from './helpers';

afterEach(() => {
	cleanup();
	document.body.replaceChildren();
});

async function setup(props: Record<string, unknown> = {}) {
	const fake = fakeClient();
	const view = render(CommentsPanel, {
		client: fake.client,
		resource: 'items',
		resourceId: '1',
		canWrite: true,
		formatDateTime: () => 'when',
		...props
	});
	// The first read is asked for by now.
	await flush();
	return { ...fake, ...view };
}

const shownIds = () =>
	[...document.querySelectorAll('[data-comment-id]')].map((item) =>
		Number((item as HTMLElement).dataset.commentId)
	);
const heading = () => screen.getByRole('heading', { name: 'コメント' });
const draft = () => screen.getByLabelText('コメントを書く') as HTMLTextAreaElement;
const older = () => screen.getByRole('button', { name: '前のコメントを読む' });

describe('CommentsPanel list', () => {
	it('shows the rows newest first with the count of what is shown', async () => {
		const { list } = await setup();
		expect(screen.getByRole('status').textContent).toBe('読み込み中…');
		expect(list[0].args).toEqual(['items', '1', undefined]);
		list[0].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(screen.getByText('2 件')).toBeTruthy();
		expect(screen.getByRole('region', { name: 'コメント' })).toBeTruthy();
		expect(screen.queryByRole('button', { name: '前のコメントを読む' })).toBeNull();
	});

	it('says "or more" while older comments are not loaded', async () => {
		const { list } = await setup();
		list[0].resolve(page([3, 2], true));
		await flush();
		expect(screen.getByText('2 件以上')).toBeTruthy();
	});

	it('shows the text as text, with its line breaks, and marks an edited comment', async () => {
		const { list } = await setup();
		const body = '<b>bold</b>\nsecond line';
		list[0].resolve({
			rows: [row(2, { body, updatedAt: '2027-01-02T00:00:00Z' }), row(1)],
			hasMore: false
		});
		await flush();
		const [edited, plain] = [...document.querySelectorAll('[data-comment-id]')];
		expect(edited.querySelector('.body')?.textContent).toBe(body);
		expect(edited.querySelector('b')).toBeNull();
		expect(edited.querySelector('time')?.getAttribute('datetime')).toBe('2027-01-01T00:00:00Z');
		expect(edited.textContent).toContain('編集済み');
		expect(plain.textContent).not.toContain('編集済み');
	});

	it('gives buttons only to the rows the server allows, named after the comment', async () => {
		const { list } = await setup();
		list[0].resolve({
			rows: [row(3), row(2, { canEdit: false }), row(1, { canEdit: false, canDelete: false })],
			hasMore: false
		});
		await flush();
		const names = screen
			.getAllByRole('button')
			.map((button) => button.getAttribute('aria-label'))
			.filter(Boolean);
		expect(names).toEqual([
			'u3 when のコメント: 編集',
			'u3 when のコメント: 削除',
			'u2 when のコメント: 削除'
		]);
	});

	it('has no field and no row buttons for a reader', async () => {
		const { list } = await setup({ canWrite: false });
		list[0].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(screen.queryByRole('textbox')).toBeNull();
		expect(screen.queryAllByRole('button')).toEqual([]);
	});

	it('shows why the first read failed and reads again on "retry"', async () => {
		const { list } = await setup();
		list[0].reject(new Error('offline'));
		await flush();
		expect(screen.getByRole('alert').textContent).toBe('offline');
		const retry = screen.getByRole('button', { name: '再試行' });
		retry.focus();
		await fireEvent.click(retry);
		await flush();
		// The button went away with the focus on it.
		expect(document.activeElement).toBe(heading());
		list[1].resolve(page([1]));
		await flush();
		expect(shownIds()).toEqual([1]);
	});

	it('reads another record from the start and forgets the rows of the one before', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([2, 1]));
		await flush();
		await rerender({ resourceId: '2' });
		await flush();
		expect(shownIds()).toEqual([]);
		expect(list[1].args).toEqual(['items', '2', undefined]);
		list[1].resolve(page([7]));
		await flush();
		expect(shownIds()).toEqual([7]);
	});

	it('does not read again when the parent passes the same record again', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([1]));
		await flush();
		await rerender({ resourceId: '1', canWrite: false });
		await flush();
		expect(list).toHaveLength(1);
	});

	it('ignores an answer for the record shown before', async () => {
		const { list, rerender } = await setup();
		await rerender({ resourceId: '2' });
		await flush();
		list[1].resolve(page([7]));
		await flush();
		list[0].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([7]);
	});
});

describe('CommentsPanel revision', () => {
	it('reads again without a loading state, keeping the list, the focus and the text', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([2, 1]));
		await flush();
		await fireEvent.input(draft(), { target: { value: 'half written' } });
		const button = screen.getByRole('button', { name: 'u1 when のコメント: 削除' });
		button.focus();

		await rerender({ revision: 1 });
		await flush();
		expect(list).toHaveLength(2);
		expect(shownIds()).toEqual([2, 1]);
		expect(screen.queryByRole('status')).toBeNull();

		list[1].resolve(page([3, 2, 1]));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
		expect(document.activeElement).toBe(button);
		expect(draft().value).toBe('half written');
	});

	it('does not read again when the same revision is passed again', async () => {
		const { list, rerender } = await setup({ revision: 1 });
		list[0].resolve(page([1]));
		await flush();
		await rerender({ revision: 1 });
		await flush();
		expect(list).toHaveLength(1);
	});

	it('moves the focus to the heading when the focused row is gone', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([2, 1]));
		await flush();
		screen.getByRole('button', { name: 'u1 when のコメント: 削除' }).focus();
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve(page([2]));
		await flush();
		expect(document.activeElement).toBe(heading());
	});

	it('reads as far down as the older pages on screen, then replaces the list in one step', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		await fireEvent.click(older());
		await flush();
		expect(list[1].args).toEqual(['items', '1', 3]);
		list[1].resolve(page([2, 1], true));
		await flush();
		expect(shownIds()).toEqual([4, 3, 2, 1]);

		await rerender({ revision: 1 });
		await flush();
		expect(list[2].args).toEqual(['items', '1', undefined]);
		list[2].resolve(page([5, 4], true));
		await flush();
		// Not yet: the first page alone would drop the rows below it.
		expect(shownIds()).toEqual([4, 3, 2, 1]);
		expect(list[3].args).toEqual(['items', '1', 4]);
		list[3].resolve(page([3, 2], true));
		await flush();
		expect(shownIds()).toEqual([4, 3, 2, 1]);
		expect(list[4].args).toEqual(['items', '1', 2]);
		list[4].resolve(page([1], true));
		await flush();
		expect(shownIds()).toEqual([5, 4, 3, 2, 1]);
		expect(screen.getByText('5 件以上')).toBeTruthy();
	});

	it.each(['not_found', 'forbidden', 'unauthorized'])(
		'takes the list off the screen when the read answers %s',
		async (kind) => {
			const { list, rerender } = await setup();
			list[0].resolve(page([2, 1]));
			await flush();
			await rerender({ revision: 1 });
			await flush();
			list[1].reject(providerError({ kind }));
			await flush();
			expect(shownIds()).toEqual([]);
			expect(screen.getByRole('alert').textContent).toBe(
				'コメントを表示できません。レコードが見つからないか、権限がありません'
			);
			expect(screen.queryByText('2 件')).toBeNull();
		}
	);

	it('keeps the list when the connection failed, and says so', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([2, 1]));
		await flush();
		await rerender({ revision: 1 });
		await flush();
		list[1].reject(new Error('offline'));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(screen.getByRole('alert').textContent).toBe(
			'最新のコメントを読み込めませんでした: offline'
		);

		// The next read that works takes the notice away.
		await rerender({ revision: 2 });
		await flush();
		list[2].resolve(page([2, 1]));
		await flush();
		expect(screen.queryByRole('alert')).toBeNull();
	});

	it('reads once more for a revision that came while a read was on its way', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([1]));
		await flush();
		await rerender({ revision: 1 });
		await flush();
		await rerender({ revision: 2 });
		await rerender({ revision: 3 });
		await flush();
		// One read at a time; the two that came meanwhile share the next one.
		expect(list).toHaveLength(2);
		list[1].resolve(page([2, 1]));
		await flush();
		expect(list).toHaveLength(3);
		list[2].resolve(page([3, 2, 1]));
		await flush();
		expect(list).toHaveLength(3);
		expect(shownIds()).toEqual([3, 2, 1]);
	});

	it('reads again for a revision that came during the first read', async () => {
		const { list, rerender } = await setup();
		await rerender({ revision: 1 });
		await flush();
		expect(list).toHaveLength(1);
		list[0].resolve(page([1]));
		await flush();
		expect(list).toHaveLength(2);
	});
});

describe('CommentsPanel older comments', () => {
	it('adds the page and moves the focus to the first row it added', async () => {
		const { list } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		older().focus();
		await fireEvent.click(older());
		await flush();
		const reading = screen.getByRole('button', { name: '読み込み中…' });
		expect(reading.getAttribute('aria-disabled')).toBe('true');
		expect(document.activeElement).toBe(reading);
		// A second press while it reads asks nothing.
		await fireEvent.click(reading);
		await flush();
		expect(list).toHaveLength(2);
		list[1].resolve(page([2, 1], false));
		await flush();
		expect(shownIds()).toEqual([4, 3, 2, 1]);
		expect(document.activeElement).toBe(document.querySelector('[data-comment-id="2"]'));
		expect(screen.queryByRole('button', { name: '前のコメントを読む' })).toBeNull();
		expect(screen.getByText('4 件')).toBeTruthy();
		expect(document.querySelector('[aria-live="polite"]')?.textContent).toBe(
			'前のコメントを 2 件読み込みました'
		);
	});

	it('takes an empty page as the end and does not lose the focus', async () => {
		const { list } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		older().focus();
		await fireEvent.click(older());
		await flush();
		list[1].resolve(page([], false));
		await flush();
		expect(shownIds()).toEqual([4, 3]);
		expect(screen.queryByRole('button', { name: '前のコメントを読む' })).toBeNull();
		expect(document.activeElement).toBe(heading());
		expect(screen.getByText('2 件')).toBeTruthy();
		expect(document.querySelector('[aria-live="polite"]')?.textContent).toBe(
			'これより前のコメントはありません'
		);
	});

	it('leaves the focus alone when it moved elsewhere meanwhile', async () => {
		const { list } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		await fireEvent.click(older());
		await flush();
		draft().focus();
		list[1].resolve(page([2], false));
		await flush();
		expect(document.activeElement).toBe(draft());
	});

	it('keeps the list and the button when the page could not be read', async () => {
		const { list } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		await fireEvent.click(older());
		await flush();
		list[1].reject(new Error('offline'));
		await flush();
		expect(shownIds()).toEqual([4, 3]);
		expect(screen.getByRole('alert').textContent).toBe('offline');
		expect(older().getAttribute('aria-disabled')).toBe('false');
	});

	it('lets a read that was asked for meanwhile wait, so that the page is not lost', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		await fireEvent.click(older());
		await flush();
		await rerender({ revision: 1 });
		await flush();
		// The read of the whole list starts after the page arrived.
		expect(list).toHaveLength(2);
		list[1].resolve(page([2, 1], false));
		await flush();
		expect(shownIds()).toEqual([4, 3, 2, 1]);
		expect(list[2].args).toEqual(['items', '1', undefined]);
		list[2].resolve(page([5, 4], true));
		await flush();
		expect(list[3].args).toEqual(['items', '1', 4]);
		list[3].resolve(page([3, 2], true));
		await flush();
		list[4].resolve(page([1], false));
		await flush();
		expect(shownIds()).toEqual([5, 4, 3, 2, 1]);
	});

	it('asks for the page only after a read that was already on its way', async () => {
		const { list, rerender } = await setup();
		list[0].resolve(page([4, 3], true));
		await flush();
		await rerender({ revision: 1 });
		await flush();
		await fireEvent.click(older());
		await flush();
		expect(list).toHaveLength(2);
		// The newer list has another oldest row: the page is asked from there.
		list[1].resolve(page([6, 5], true));
		await flush();
		expect(list[2].args).toEqual(['items', '1', 5]);
		list[2].resolve(page([4, 3], false));
		await flush();
		expect(shownIds()).toEqual([6, 5, 4, 3]);
	});
});
