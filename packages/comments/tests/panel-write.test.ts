// @vitest-environment jsdom
/**
 * Writing: a new comment, an edit, a delete, and `ondirty`. The fake client
 * leaves every answer to the test, so each race is spelled out.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import CommentsPanel from '../src/CommentsPanel.svelte';
import type { CommentPage } from '../src/types';
import { fakeClient, flush, page, providerError, row } from './helpers';

afterEach(() => {
	cleanup();
	document.body.replaceChildren();
});

/** Mounted, with the first read answered by `first`. */
async function setup(first: CommentPage = page([2, 1]), props: Record<string, unknown> = {}) {
	const fake = fakeClient();
	const view = render(CommentsPanel, {
		client: fake.client,
		resource: 'items',
		resourceId: '1',
		canWrite: true,
		formatDateTime: () => 'when',
		...props
	});
	await flush();
	fake.list[0].resolve(first);
	await flush();
	return { ...fake, ...view };
}

const shownIds = () =>
	[...document.querySelectorAll('[data-comment-id]')].map((item) =>
		Number((item as HTMLElement).dataset.commentId)
	);
const item = (id: number) => document.querySelector(`[data-comment-id="${id}"]`) as HTMLElement;
const heading = () => screen.getByRole('heading', { name: 'コメント' });
const draft = () => screen.getByLabelText('コメントを書く') as HTMLTextAreaElement;
const submit = () => screen.getByRole('button', { name: /^書き込/ });
const editButton = (id: number) =>
	screen.getByRole('button', { name: `u${id} when のコメント: 編集` });
const deleteButton = (id: number) =>
	screen.getByRole('button', { name: `u${id} when のコメント: 削除` });
const editor = (id: number) =>
	screen.getByLabelText(`u${id} when のコメントを編集`) as HTMLTextAreaElement;
const save = () => screen.getByRole('button', { name: /^保存/ });
const alerts = () => screen.queryAllByRole('alert').map((alert) => alert.textContent);
const announced = () => document.querySelector('[aria-live="polite"]')?.textContent;

async function type(field: HTMLTextAreaElement, value: string) {
	await fireEvent.input(field, { target: { value } });
}

async function press(button: HTMLElement) {
	button.focus();
	await fireEvent.click(button);
	await flush();
}

describe('CommentsPanel new comment', () => {
	it('sends on the button with the text as it will be stored, and shows it on top', async () => {
		const { create } = await setup();
		await type(draft(), '  first\r\nsecond  ');
		await press(submit());
		expect(create[0].args).toEqual(['items', '1', 'first\nsecond']);
		create[0].resolve(row(3));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
		expect(draft().value).toBe('');
		expect(document.activeElement).toBe(draft());
		expect(announced()).toBe('コメントを書き込みました');
		expect(screen.getByText('3 件')).toBeTruthy();
	});

	it('sends on Ctrl+Enter and Meta+Enter, not on Enter', async () => {
		const { create } = await setup();
		await type(draft(), 'text');
		await fireEvent.keyDown(draft(), { key: 'Enter' });
		await fireEvent.keyDown(draft(), { key: 'Enter', shiftKey: true });
		expect(create).toHaveLength(0);
		await fireEvent.keyDown(draft(), { key: 'Enter', ctrlKey: true });
		expect(create).toHaveLength(1);
		create[0].resolve(row(3));
		await flush();
		await type(draft(), 'again');
		await fireEvent.keyDown(draft(), { key: 'Enter', metaKey: true });
		expect(create).toHaveLength(2);
	});

	it('does not send while an IME conversion is open', async () => {
		const { create } = await setup();
		await type(draft(), 'へんかん');
		await fireEvent.keyDown(draft(), { key: 'Enter', ctrlKey: true, isComposing: true });
		await fireEvent.keyDown(draft(), { key: 'Enter', ctrlKey: true, keyCode: 229 });
		expect(create).toHaveLength(0);
	});

	it('does not send whitespace only, and says why on the field', async () => {
		const { create } = await setup();
		expect(draft().getAttribute('aria-invalid')).toBeNull();
		await type(draft(), ' \n ');
		// Nothing is an error before a try.
		expect(alerts()).toEqual([]);
		await press(submit());
		expect(create).toHaveLength(0);
		const alert = screen.getByRole('alert');
		expect(alert.textContent).toBe('コメントを入力してください');
		expect(draft().getAttribute('aria-invalid')).toBe('true');
		expect(draft().getAttribute('aria-describedby')?.split(' ')).toContain(alert.id);
		expect(draft().value).toBe(' \n ');
	});

	it('counts characters, not UTF-16 units, against the limit', async () => {
		const { create } = await setup(page([]), { maxLength: 3 });
		await type(draft(), '😀😀😀😀');
		expect(screen.getByText('4 / 3')).toBeTruthy();
		expect(alerts()).toEqual(['3 文字以内で入力してください']);
		expect(draft().getAttribute('aria-invalid')).toBe('true');
		await press(submit());
		expect(create).toHaveLength(0);
		await type(draft(), '😀😀😀');
		expect(alerts()).toEqual([]);
		await press(submit());
		expect(create[0].args[2]).toBe('😀😀😀');
	});

	it('sends once while a send is on its way, and keeps what was typed meanwhile', async () => {
		const { create } = await setup();
		await type(draft(), 'sent');
		await press(submit());
		expect(submit().getAttribute('aria-disabled')).toBe('true');
		expect(document.activeElement).toBe(submit());
		await press(submit());
		await fireEvent.keyDown(draft(), { key: 'Enter', ctrlKey: true });
		expect(create).toHaveLength(1);
		await type(draft(), 'sent and more');
		create[0].resolve(row(3));
		await flush();
		expect(draft().value).toBe(' and more');
		expect(submit().getAttribute('aria-disabled')).toBe('false');
	});

	it('keeps the text and says why when the send failed', async () => {
		const { create } = await setup();
		await type(draft(), 'text');
		await press(submit());
		create[0].reject(new Error('offline'));
		await flush();
		expect(draft().value).toBe('text');
		expect(alerts()).toEqual(['offline']);
		expect(draft().getAttribute('aria-invalid')).toBe('true');
		expect(shownIds()).toEqual([2, 1]);
		// It can be sent again.
		await press(submit());
		expect(create).toHaveLength(2);
	});

	it('reads the list again when the write was refused', async () => {
		const { create, list } = await setup();
		await type(draft(), 'text');
		await press(submit());
		create[0].reject(providerError({ kind: 'not_found', resource: 'items', id: '1' }));
		await flush();
		expect(alerts()).toEqual(['書き込めませんでした。レコードが見つからないか、権限がありません']);
		expect(draft().value).toBe('text');
		list[1].reject(providerError({ kind: 'not_found', resource: 'items', id: '1' }));
		await flush();
		expect(shownIds()).toEqual([]);
	});

	it('does not carry the text, nor a late answer, over to another record', async () => {
		const { create, list, rerender } = await setup();
		await type(draft(), 'for record 1');
		await press(submit());
		await rerender({ resourceId: '2' });
		await flush();
		expect(draft().value).toBe('');
		list[1].resolve(page([9]));
		await flush();
		create[0].resolve(row(3));
		await flush();
		expect(shownIds()).toEqual([9]);
		expect(announced()).toBe('');

		// The next one goes to the record on screen, and is not held back.
		await type(draft(), 'for record 2');
		await press(submit());
		expect(create[1].args).toEqual(['items', '2', 'for record 2']);
	});

	it('does not show a late failure on another record', async () => {
		const { create, list, rerender } = await setup();
		await type(draft(), 'text');
		await press(submit());
		await rerender({ resourceId: '2' });
		await flush();
		list[1].resolve(page([9]));
		create[0].reject(new Error('offline'));
		await flush();
		expect(alerts()).toEqual([]);
	});

	it('does not send to the client used before', async () => {
		const { create, rerender } = await setup();
		const other = fakeClient();
		await type(draft(), 'text');
		await rerender({ client: other.client });
		await flush();
		expect(other.list).toHaveLength(1);
		other.list[0].resolve(page([]));
		await flush();
		expect(draft().value).toBe('');
		await type(draft(), 'new');
		await press(submit());
		expect(create).toHaveLength(0);
		expect(other.create).toHaveLength(1);
	});

	/** A read on its way, then a new comment: written, answered and shown. */
	async function postedDuringRead() {
		const view = await setup();
		await view.rerender({ revision: 1 });
		await flush();
		await type(draft(), 'text');
		await press(submit());
		view.create[0].resolve(row(3));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
		// The read ends without it: read before it existed, or after it was deleted.
		view.list[1].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(view.list).toHaveLength(3);
		return view;
	}

	it('shows a new comment again when a read missed it and the next one has it', async () => {
		const { list } = await postedDuringRead();
		list[2].resolve(page([3, 2, 1]));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
		expect(list).toHaveLength(3);
	});

	it('does not keep a new comment that a read does not have when the next one fails', async () => {
		const { list } = await postedDuringRead();
		list[2].reject(new Error('offline'));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
	});

	it('shows the new comment once when a read that has it answers first', async () => {
		const { create, list, rerender } = await setup();
		await type(draft(), 'text');
		await press(submit());
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve(page([3, 2, 1]));
		await flush();
		create[0].resolve(row(3));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
	});
});

describe('CommentsPanel late answer of a create', () => {
	async function sent() {
		const view = await setup();
		await type(draft(), 'new');
		await press(submit());
		await view.rerender({ revision: 1 });
		await flush();
		return view;
	}

	it('asks the list again when a list without the comment was shown meanwhile', async () => {
		const { list, create } = await sent();
		list[1].resolve(page([2, 1]));
		await flush();
		create[0].resolve(row(3, { body: 'new' }));
		await flush();
		// It may be deleted again: not shown before a read says that it is there.
		expect(shownIds()).toEqual([2, 1]);
		expect(list).toHaveLength(3);
		list[2].resolve(page([3, 2, 1]));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
	});

	it.each(['after that list', 'while that list is on its way'])(
		'does not show it when the read that should confirm it fails: answer %s',
		async (order) => {
			const { list, create } = await sent();
			if (order === 'after that list') {
				list[1].resolve(page([2, 1]));
				await flush();
				create[0].resolve(row(3, { body: 'new' }));
			} else {
				create[0].resolve(row(3, { body: 'new' }));
				await flush();
				list[1].resolve(page([2, 1]));
			}
			await flush();
			expect(list).toHaveLength(3);
			list[2].reject(new Error('offline'));
			await flush();
			expect(shownIds()).toEqual([2, 1]);
			expect(alerts()).toEqual(['最新のコメントを読み込めませんでした: offline']);
		}
	);

	it('does not bring it back when a later list no longer has it', async () => {
		const { list, create, rerender } = await sent();
		list[1].resolve(page([3, 2, 1]));
		await flush();
		await rerender({ revision: 2 });
		await flush();
		create[0].resolve(row(3, { body: 'new' }));
		await flush();
		list[2].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
	});

	it('does not ask again when the list already has the comment', async () => {
		const { list, create } = await sent();
		list[1].resolve(page([3, 2, 1]));
		await flush();
		create[0].resolve(row(3));
		await flush();
		expect(shownIds()).toEqual([3, 2, 1]);
		expect(list).toHaveLength(2);
	});

	it('shows nothing of a record that cannot be read any more', async () => {
		const { list, create } = await sent();
		list[1].reject(providerError({ kind: 'not_found' }));
		await flush();
		create[0].resolve(row(3, { body: 'new' }));
		await flush();
		expect(shownIds()).toEqual([]);
		list[2].reject(providerError({ kind: 'not_found' }));
		await flush();
		expect(shownIds()).toEqual([]);
	});
});

describe('CommentsPanel edit', () => {
	it('edits in place: the focus goes into the field and back to "edit"', async () => {
		const { update } = await setup();
		await press(editButton(2));
		expect(document.activeElement).toBe(editor(2));
		expect(editor(2).value).toBe('body 2');
		// One edit at a time.
		expect(editButton(1).getAttribute('aria-disabled')).toBe('true');
		await press(editButton(1));
		expect(screen.queryByLabelText('u1 when のコメントを編集')).toBeNull();

		await type(editor(2), ' changed ');
		editor(2).focus();
		await fireEvent.keyDown(editor(2), { key: 'Enter', ctrlKey: true });
		expect(update[0].args).toEqual([2, 'changed', 1]);
		expect(save().getAttribute('aria-disabled')).toBe('true');
		await fireEvent.click(save());
		expect(update).toHaveLength(1);
		update[0].resolve(row(2, { body: 'changed', version: 2, updatedAt: '2027-01-02T00:00:00Z' }));
		await flush();
		expect(item(2).querySelector('.body')?.textContent).toBe('changed');
		expect(item(2).textContent).toContain('編集済み');
		expect(document.activeElement).toBe(editButton(2));
		expect(announced()).toBe('コメントを保存しました');
	});

	it('gives the focus back to "edit" on cancel, and sends nothing', async () => {
		const { update } = await setup();
		await press(editButton(2));
		await type(editor(2), 'changed');
		await press(screen.getByRole('button', { name: '取り消し' }));
		expect(update).toHaveLength(0);
		expect(item(2).querySelector('.body')?.textContent).toBe('body 2');
		expect(document.activeElement).toBe(editButton(2));
	});

	it('closes on Escape at once when nothing was changed', async () => {
		await setup();
		await press(editButton(2));
		await fireEvent.keyDown(editor(2), { key: 'Escape' });
		await flush();
		expect(screen.queryByLabelText('u2 when のコメントを編集')).toBeNull();
		expect(document.activeElement).toBe(editButton(2));
	});

	it('does not drop changed text on one Escape', async () => {
		await setup();
		await press(editButton(2));
		await type(editor(2), 'changed');
		await fireEvent.keyDown(editor(2), { key: 'Escape' });
		await flush();
		expect(editor(2).value).toBe('changed');
		expect(announced()).toBe('書き換えた文があります。もう一度 Esc を押すと取り消します');
		// Typing on means the text is wanted: the next Escape asks again.
		await type(editor(2), 'changed more');
		await fireEvent.keyDown(editor(2), { key: 'Escape' });
		await flush();
		expect(editor(2).value).toBe('changed more');
		await fireEvent.keyDown(editor(2), { key: 'Escape' });
		await flush();
		expect(screen.queryByLabelText('u2 when のコメントを編集')).toBeNull();
		expect(item(2).querySelector('.body')?.textContent).toBe('body 2');
	});

	it('ignores the Escape that closes an IME conversion', async () => {
		await setup();
		await press(editButton(2));
		await fireEvent.keyDown(editor(2), { key: 'Escape', isComposing: true });
		await fireEvent.keyDown(editor(2), { key: 'Escape', keyCode: 229 });
		await flush();
		expect(editor(2)).toBeTruthy();
	});

	it('keeps the text and its version when the list is read again', async () => {
		const { list, update, rerender } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve({ rows: [row(2, { body: 'theirs', version: 3 }), row(1)], hasMore: false });
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(document.activeElement).toBe(editor(2));
		// Sent with the version the user saw, so that the server can refuse it.
		await fireEvent.click(save());
		expect(update[0].args).toEqual([2, 'mine', 1]);
	});

	it('on a conflict keeps the text, shows the present one, and saves with that version next', async () => {
		const { list, update } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		const current = row(2, { body: 'theirs', version: 4 });
		update[0].reject(providerError({ kind: 'conflict', message: 'changed', current }));
		await flush();
		// Read again to see what it is now.
		expect(list).toHaveLength(2);
		list[1].resolve({ rows: [row(2, { body: 'theirs now', version: 5 }), row(1)], hasMore: false });
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(alerts()).toEqual([
			'このコメントは、表示した後に変更されました。今の内容を確かめてから保存してください'
		]);
		expect(item(2).querySelector('.current .body')?.textContent).toBe('theirs now');
		expect(save().getAttribute('aria-disabled')).toBe('false');

		await fireEvent.click(save());
		expect(update[1].args).toEqual([2, 'mine', 5]);
	});

	it('does not move to a version it has not shown', async () => {
		const { list, update, rerender } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		update[0].reject(providerError({ kind: 'conflict', message: 'changed' }));
		await flush();
		list[1].resolve({ rows: [row(2, { body: 'second', version: 2 }), row(1)], hasMore: false });
		await flush();
		expect(item(2).querySelector('.current .body')?.textContent).toBe('second');
		// Changed once more, and read without being shown in the editor.
		await rerender({ revision: 1 });
		await flush();
		list[2].resolve({ rows: [row(2, { body: 'third', version: 3 }), row(1)], hasMore: false });
		await flush();
		expect(item(2).querySelector('.current .body')?.textContent).toBe('second');
		await fireEvent.click(save());
		expect(update[1].args).toEqual([2, 'mine', 2]);
	});

	it('uses what the conflict carries when the list cannot be read', async () => {
		const { list, update } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		const current = row(2, { body: 'theirs', version: 4 });
		update[0].reject(providerError({ kind: 'conflict', message: 'changed', current }));
		await flush();
		list[1].reject(new Error('offline'));
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(item(2).querySelector('.current .body')?.textContent).toBe('theirs');
		await fireEvent.click(save());
		expect(update[1].args).toEqual([2, 'mine', 4]);
	});

	it('keeps the text to be copied when the comment is gone, and cannot save it', async () => {
		const { list, update, rerender } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		editor(2).focus();
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve(page([1]));
		await flush();
		expect(shownIds()).toEqual([1]);
		expect(editor(2).value).toBe('mine');
		expect(editor(2).readOnly).toBe(true);
		// The editor left its row: the focus went with it.
		expect(document.activeElement).toBe(editor(2));
		expect(alerts()).toEqual([
			'このコメントは削除されました。保存はできません。書いた文はコピーできます'
		]);
		expect(save().getAttribute('aria-disabled')).toBe('true');
		await fireEvent.click(save());
		await fireEvent.keyDown(editor(2), { key: 'Enter', ctrlKey: true });
		expect(update).toHaveLength(0);
	});

	it('does not call a comment deleted that cannot be read now, nor one on an older page', async () => {
		const { list, update, rerender } = await setup(page([4, 3], true));
		await fireEvent.click(screen.getByRole('button', { name: '前のコメントを読む' }));
		await flush();
		list[1].resolve(page([2, 1]));
		await flush();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await rerender({ revision: 1 });
		await flush();
		list[2].reject(providerError({ kind: 'unauthorized' }));
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(alerts()).toContain(
			'コメントを表示できないため、保存できません。書いた文はコピーできます'
		);
		expect(save().getAttribute('aria-disabled')).toBe('true');

		await press(screen.getByRole('button', { name: '再試行' }));
		list[3].resolve(page([4, 3], true));
		await flush();
		// Read on to the comment being edited.
		expect(list[4].args).toEqual(['items', '1', 3]);
		list[4].resolve(page([2, 1]));
		await flush();
		expect(alerts()).toEqual([]);
		await fireEvent.click(save());
		expect(update[0].args).toEqual([2, 'mine', 1]);
	});

	it('keeps what was typed while a save was on its way, and saves it from there', async () => {
		const ondirty = vi.fn();
		const { update } = await setup(page([2, 1]), { ondirty });
		await press(editButton(2));
		await type(editor(2), 'first');
		await fireEvent.click(save());
		await type(editor(2), 'first and more');
		update[0].resolve(row(2, { body: 'first', version: 2, updatedAt: '2027-01-02T00:00:00Z' }));
		await flush();
		expect(editor(2).value).toBe('first and more');
		expect(announced()).toBe('コメントを保存しました');
		expect(ondirty.mock.calls).toEqual([[true]]);

		await fireEvent.click(save());
		expect(update[1].args).toEqual([2, 'first and more', 2]);
		update[1].resolve(row(2, { body: 'first and more', version: 3 }));
		await flush();
		expect(item(2).querySelector('.body')?.textContent).toBe('first and more');
		expect(ondirty.mock.calls).toEqual([[true], [false]]);
	});

	it.each(['the list read before the answer', 'a read still on its way'])(
		'does not bring a comment back that was deleted after the save: %s',
		async (order) => {
			const { list, update, rerender } = await setup();
			await press(editButton(2));
			await type(editor(2), 'mine');
			await fireEvent.click(save());
			// Saved on the server, then deleted by somebody else; the answer is late.
			await rerender({ revision: 1 });
			await flush();
			const answer = () => update[0].resolve(row(2, { body: 'mine', version: 2 }));
			if (order === 'a read still on its way') {
				answer();
				await flush();
				list[1].resolve(page([1]));
			} else {
				list[1].resolve(page([1]));
				await flush();
				answer();
			}
			await flush();
			expect(shownIds()).toEqual([1]);
			// Read once more, to be sure.
			expect(list).toHaveLength(3);
			list[2].resolve(page([1]));
			await flush();
			expect(shownIds()).toEqual([1]);
			expect(list).toHaveLength(3);
		}
	);

	it('does not call a save done whose comment is gone by then, and keeps its text', async () => {
		const { list, update, rerender } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve(page([1]));
		await flush();
		update[0].resolve(row(2, { body: 'mine', version: 2 }));
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(editor(2).readOnly).toBe(true);
		expect(alerts()).toEqual([
			'このコメントは削除されました。保存はできません。書いた文はコピーできます'
		]);
		expect(announced()).not.toBe('コメントを保存しました');
	});

	it('closes without sending when nothing was changed', async () => {
		const { update } = await setup();
		await press(editButton(2));
		await fireEvent.click(save());
		await flush();
		expect(update).toHaveLength(0);
		expect(document.activeElement).toBe(editButton(2));
	});

	it('finds out on a save that the comment is gone', async () => {
		const { list, update } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		update[0].reject(providerError({ kind: 'not_found', resource: 'comments', id: '2' }));
		await flush();
		list[1].resolve(page([1]));
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(save().getAttribute('aria-disabled')).toBe('true');
		expect(alerts()).toEqual([
			'このコメントは削除されました。保存はできません。書いた文はコピーできます'
		]);
	});

	it('keeps the editor open with the reason when the save failed', async () => {
		const { update } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		update[0].reject(new Error('offline'));
		await flush();
		expect(editor(2).value).toBe('mine');
		expect(alerts()).toEqual(['offline']);
		expect(save().getAttribute('aria-disabled')).toBe('false');
	});

	it('does not show a late answer of a save on another record', async () => {
		const { list, update, rerender } = await setup();
		await press(editButton(2));
		await type(editor(2), 'mine');
		await fireEvent.click(save());
		await rerender({ resourceId: '2' });
		await flush();
		list[1].resolve(page([2]));
		await flush();
		update[0].resolve(row(2, { body: 'mine', version: 2 }));
		await flush();
		// Record 2 has a comment of the same id: it is not the one that was saved.
		expect(item(2).querySelector('.body')?.textContent).toBe('body 2');
		expect(announced()).toBe('');
	});

	it('moves the focus to the heading when the right to write goes', async () => {
		const { rerender } = await setup();
		await press(editButton(2));
		await rerender({ canWrite: false });
		await flush();
		expect(document.activeElement).toBe(heading());
		expect(screen.queryByRole('textbox')).toBeNull();
		expect(item(2).querySelector('.body')?.textContent).toBe('body 2');
	});
});

describe('CommentsPanel delete', () => {
	it('asks, deletes with the version shown, and moves the focus to the next row', async () => {
		const confirmDelete = vi.fn(() => true);
		const { remove } = await setup(page([3, 2, 1]), { confirmDelete });
		await press(deleteButton(2));
		expect(confirmDelete).toHaveBeenCalledWith(
			'u2（when）のコメントを削除しますか？',
			expect.objectContaining({ id: 2 })
		);
		expect(remove[0].args).toEqual([2, 1]);
		expect(deleteButton(2).getAttribute('aria-disabled')).toBe('true');
		expect(document.activeElement).toBe(deleteButton(2));
		await fireEvent.click(deleteButton(2));
		await flush();
		expect(remove).toHaveLength(1);
		remove[0].resolve();
		await flush();
		expect(shownIds()).toEqual([3, 1]);
		expect(document.activeElement).toBe(item(1));
		expect(announced()).toBe('コメントを削除しました');
		expect(screen.getByText('2 件')).toBeTruthy();
	});

	it('moves the focus to the row before when the last row is deleted, else to the heading', async () => {
		const { remove } = await setup(page([2, 1]), { confirmDelete: () => true });
		await press(deleteButton(1));
		remove[0].resolve();
		await flush();
		expect(document.activeElement).toBe(item(2));
		await press(deleteButton(2));
		remove[1].resolve();
		await flush();
		expect(shownIds()).toEqual([]);
		expect(document.activeElement).toBe(heading());
	});

	it('does not delete when the answer is no', async () => {
		const { remove } = await setup(page([2, 1]), { confirmDelete: () => false });
		await press(deleteButton(2));
		expect(remove).toHaveLength(0);
		// It can be asked again.
		await press(deleteButton(2));
		expect(remove).toHaveLength(0);
	});

	function asking() {
		let answer: (confirmed: boolean) => void = () => {};
		const confirmDelete = vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve)));
		return { confirmDelete, answer: (confirmed: boolean) => answer(confirmed) };
	}

	it('asks once per comment while the question is open', async () => {
		const { confirmDelete, answer } = asking();
		const { remove } = await setup(page([2, 1]), { confirmDelete });
		await press(deleteButton(2));
		await press(deleteButton(2));
		expect(confirmDelete).toHaveBeenCalledTimes(1);
		answer(true);
		await flush();
		expect(remove).toHaveLength(1);
	});

	it('does not delete a comment that changed while the question was open', async () => {
		const { confirmDelete, answer } = asking();
		const { list, remove, rerender } = await setup(page([2, 1]), { confirmDelete });
		await press(deleteButton(2));
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve({ rows: [row(2, { body: 'other text', version: 2 }), row(1)], hasMore: false });
		await flush();
		answer(true);
		await flush();
		expect(remove).toHaveLength(0);
		expect(shownIds()).toEqual([2, 1]);
		expect(alerts()).toEqual([
			'このコメントは、表示した後に変更されました。内容を確かめて、もう一度削除してください'
		]);
		// Asked again, it goes with the version now shown.
		await press(deleteButton(2));
		answer(true);
		await flush();
		expect(remove[0].args).toEqual([2, 2]);
	});

	it.each([
		['another record', { resourceId: '2' }],
		['a reader', { canWrite: false }]
	])('does not delete when the panel became %s while the question was open', async (_, props) => {
		const { confirmDelete, answer } = asking();
		const { remove, rerender } = await setup(page([2, 1]), { confirmDelete });
		await press(deleteButton(2));
		await rerender(props);
		await flush();
		answer(true);
		await flush();
		expect(remove).toHaveLength(0);
	});

	it('does not delete when the right to write went and came back meanwhile', async () => {
		const { confirmDelete, answer } = asking();
		const { remove, rerender } = await setup(page([2, 1]), { confirmDelete });
		await press(deleteButton(2));
		await rerender({ canWrite: false });
		await rerender({ canWrite: true });
		await flush();
		answer(true);
		await flush();
		expect(remove).toHaveLength(0);
	});

	it('moves the focus to the heading when the asking button is gone after the question', async () => {
		const { confirmDelete, answer } = asking();
		const { list, rerender } = await setup(page([2, 1]), { confirmDelete });
		await press(deleteButton(2));
		// A dialog holds the focus while it asks.
		(document.activeElement as HTMLElement).blur();
		await rerender({ revision: 1 });
		await flush();
		list[1].resolve(page([1]));
		await flush();
		answer(true);
		await flush();
		// The focus is looked at after the dialog had its turn.
		await flush();
		expect(document.activeElement).toBe(heading());
	});

	it('on a conflict does not take the row away, reads again and says so', async () => {
		const { list, remove } = await setup(page([2, 1]), { confirmDelete: () => true });
		await press(deleteButton(2));
		remove[0].reject(providerError({ kind: 'conflict', message: 'changed' }));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(list).toHaveLength(2);
		list[1].resolve({ rows: [row(2, { body: 'theirs', version: 2 }), row(1)], hasMore: false });
		await flush();
		expect(item(2).querySelector('.body')?.textContent).toBe('theirs');
		expect(alerts()).toEqual([
			'このコメントは、表示した後に変更されました。内容を確かめて、もう一度削除してください'
		]);
		expect(deleteButton(2).getAttribute('aria-disabled')).toBe('false');
	});

	it('says that the comment was already gone', async () => {
		const { list, remove } = await setup(page([2, 1]), { confirmDelete: () => true });
		await press(deleteButton(2));
		remove[0].reject(providerError({ kind: 'not_found', resource: 'comments', id: '2' }));
		await flush();
		list[1].resolve(page([1]));
		await flush();
		expect(shownIds()).toEqual([1]);
		expect(alerts()).toEqual(['このコメントは、すでに削除されています']);
		expect(document.activeElement).toBe(heading());
	});

	it('does not call a comment deleted when the delete was refused', async () => {
		const { list, remove } = await setup(page([2, 1]), { confirmDelete: () => true });
		await press(deleteButton(2));
		remove[0].reject(providerError({ kind: 'forbidden' }));
		await flush();
		list[1].resolve(page([2, 1]));
		await flush();
		expect(alerts()).toEqual(['削除できませんでした。コメントが見つからないか、権限がありません']);
	});

	it('keeps the row and says why when the delete failed', async () => {
		const { remove } = await setup(page([2, 1]), { confirmDelete: () => true });
		await press(deleteButton(2));
		remove[0].reject(new Error('offline'));
		await flush();
		expect(shownIds()).toEqual([2, 1]);
		expect(alerts()).toEqual(['offline']);
		expect(document.activeElement).toBe(deleteButton(2));
	});

	it('does not bring a deleted comment back from a read that was on its way', async () => {
		const { list, remove, rerender } = await setup(page([2, 1]), { confirmDelete: () => true });
		await rerender({ revision: 1 });
		await flush();
		await press(deleteButton(2));
		remove[0].resolve();
		await flush();
		list[1].resolve(page([2, 1]));
		await flush();
		expect(shownIds()).toEqual([1]);
	});

	it('reads from the top when the last row shown is deleted and older ones exist', async () => {
		const { list, remove } = await setup(page([2], true), { confirmDelete: () => true });
		await press(deleteButton(2));
		remove[0].resolve();
		await flush();
		expect(list[1].args).toEqual(['items', '1', undefined]);
		list[1].resolve(page([1]));
		await flush();
		expect(shownIds()).toEqual([1]);
	});
});

describe('CommentsPanel onbusy', () => {
	it('tells while a new comment is on its way, also with an empty field', async () => {
		const onbusy = vi.fn();
		const { create } = await setup(page([2, 1]), { onbusy });
		await type(draft(), 'text');
		expect(onbusy).not.toHaveBeenCalled();
		await press(submit());
		expect(onbusy.mock.calls).toEqual([[true]]);
		await type(draft(), '');
		expect(onbusy.mock.calls).toEqual([[true]]);
		create[0].reject(new Error('offline'));
		await flush();
		expect(onbusy.mock.calls).toEqual([[true], [false]]);
	});

	it('tells while an edit is on its way, and false when the panel goes', async () => {
		const onbusy = vi.fn();
		const { update, unmount } = await setup(page([2, 1]), { onbusy });
		await press(editButton(2));
		await type(editor(2), 'changed');
		await press(save());
		expect(onbusy.mock.calls).toEqual([[true]]);
		update[0].resolve(row(2, { body: 'changed', version: 2 }));
		await flush();
		expect(onbusy.mock.calls).toEqual([[true], [false]]);
		await type(draft(), 'text');
		await press(submit());
		unmount();
		expect(onbusy.mock.calls).toEqual([[true], [false], [true], [false]]);
	});
});

describe('CommentsPanel ondirty', () => {
	it('tells when unsent text appears and goes, once per change', async () => {
		const ondirty = vi.fn();
		const { create } = await setup(page([2, 1]), { ondirty });
		expect(ondirty).not.toHaveBeenCalled();
		await type(draft(), ' ');
		expect(ondirty).not.toHaveBeenCalled();
		await type(draft(), 'a');
		await type(draft(), 'ab');
		expect(ondirty.mock.calls).toEqual([[true]]);
		await type(draft(), '');
		expect(ondirty.mock.calls).toEqual([[true], [false]]);
		await type(draft(), 'text');
		await press(submit());
		create[0].resolve(row(3));
		await flush();
		expect(ondirty.mock.calls).toEqual([[true], [false], [true], [false]]);
	});

	it('counts an edit only when its text differs', async () => {
		const ondirty = vi.fn();
		await setup(page([2, 1]), { ondirty });
		await press(editButton(2));
		expect(ondirty).not.toHaveBeenCalled();
		await type(editor(2), 'changed');
		expect(ondirty.mock.calls).toEqual([[true]]);
		await type(editor(2), 'body 2 ');
		expect(ondirty.mock.calls).toEqual([[true], [false]]);
		await type(editor(2), 'changed');
		await press(screen.getByRole('button', { name: '取り消し' }));
		expect(ondirty.mock.calls).toEqual([[true], [false], [true], [false]]);
	});

	it('tells false when the record changes and when the panel goes', async () => {
		const ondirty = vi.fn();
		const { rerender, unmount } = await setup(page([2, 1]), { ondirty });
		await type(draft(), 'text');
		await rerender({ resourceId: '2' });
		await flush();
		expect(ondirty.mock.calls).toEqual([[true], [false]]);
		await type(draft(), 'text');
		unmount();
		expect(ondirty.mock.calls).toEqual([[true], [false], [true], [false]]);
	});

	it('does not tell false again when a clean panel goes', async () => {
		const ondirty = vi.fn();
		const { unmount } = await setup(page([2, 1]), { ondirty });
		unmount();
		expect(ondirty).not.toHaveBeenCalled();
	});
});
