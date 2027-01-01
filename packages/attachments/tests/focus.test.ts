// @vitest-environment jsdom
/**
 * A download or a delete must not drop the keyboard focus (#1355): a pressed
 * button stays focusable while it waits, and when the list is read again the
 * focus goes to the upload button, unless it was somewhere else.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AttachmentsPanel from '../src/AttachmentsPanel.svelte';
import type { AttachmentMeta, AttachmentsClient } from '../src/types';

afterEach(() => {
	cleanup();
	document.body.replaceChildren();
	vi.restoreAllMocks();
});

const tick = () => new Promise((resolve) => setTimeout(resolve));

function setup(confirmDelete: () => boolean | Promise<boolean> = () => true, canWrite = true) {
	let items = ['a.txt', 'b.png'].map(
		(fileName, index) =>
			({ id: index + 1, fileName, sizeBytes: 1, hasThumbnail: index === 1 }) as AttachmentMeta
	);
	const settle: { resolve: () => void; reject: (error: Error) => void }[] = [];
	const wait = () => new Promise<void>((resolve, reject) => settle.push({ resolve, reject }));
	const remove = vi.fn(async (id: number) => {
		await wait();
		items = items.filter((item) => item.id !== id);
	});
	const downloadUrl = vi.fn(async () => {
		await wait();
		return 'blob:test';
	});
	const upload = vi.fn(async () => items[0]);
	const client: AttachmentsClient = {
		list: () => list(),
		upload,
		remove,
		thumbnailUrl: async () => 'blob:thumb',
		downloadUrl
	};
	vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
	vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
	const list = vi.fn(async () => items);
	const { rerender } = render(AttachmentsPanel, {
		client,
		resource: 'items',
		resourceId: '1',
		canWrite,
		confirmDelete
	});
	return { settle, remove, downloadUrl, upload, list, rerender };
}

async function press(name: string) {
	const button = await screen.findByRole('button', { name });
	button.focus();
	await fireEvent.click(button);
	await tick();
	return button;
}

const heading = () => screen.getByRole('heading', { name: '添付ファイル' });
const uploadButton = () => screen.getByRole('button', { name: 'アップロード' });

describe('AttachmentsPanel focus', () => {
	it.each(['a.txt: ダウンロード', 'b.png: ダウンロード'])(
		'stays on "%s" while it waits, and a second press does nothing',
		async (name) => {
			const { settle, downloadUrl } = setup();
			const button = await press(name);
			expect(button.getAttribute('aria-disabled')).toBe('true');
			expect((button as HTMLButtonElement).disabled).toBe(false);
			await fireEvent.click(button);
			expect(downloadUrl).toHaveBeenCalledTimes(1);
			settle[0].resolve();
			await tick();
			expect(button.getAttribute('aria-disabled')).toBe('false');
			expect(document.activeElement).toBe(button);
		}
	);

	it.each(['a.txt', 'b.png'])('moves to the upload button once %s is deleted', async (file) => {
		const { settle, remove } = setup();
		const button = await press(`${file}: 削除`);
		expect((button as HTMLButtonElement).disabled).toBe(false);
		expect(document.activeElement).toBe(button);
		await fireEvent.click(button);
		expect(remove).toHaveBeenCalledTimes(1);
		settle[0].resolve();
		await tick();
		expect(screen.queryByText(file)).toBeNull();
		expect(document.activeElement).toBe(uploadButton());
	});

	it('does not leave "files added" to be read out after a delete', async () => {
		const { settle } = setup();
		await screen.findByText('a.txt');
		await fireEvent.change(screen.getByLabelText('添付ファイルをアップロード'), {
			target: { files: [new File(['x'], 'c.txt')] }
		});
		await tick();
		const live = document.querySelector('.announcement')!;
		expect(live.textContent).toBe('1 件を追加しました');
		await press('a.txt: 削除');
		expect(live.textContent).toBe('');
		settle[0].resolve();
		await tick();
		expect(live.textContent).toBe('');
	});

	it('clears "files added" of an upload that ended while the delete was waiting', async () => {
		const { settle, upload } = setup();
		await screen.findByText('a.txt');
		let sent = () => {};
		upload.mockImplementation(
			() => new Promise((resolve) => (sent = () => resolve({} as AttachmentMeta)))
		);
		const live = document.querySelector('.announcement')!;
		await fireEvent.change(screen.getByLabelText('添付ファイルをアップロード'), {
			target: { files: [new File(['x'], 'c.txt')] }
		});
		await press('a.txt: 削除');
		sent();
		await tick();
		expect(live.textContent).toBe('1 件を追加しました');
		settle[0].resolve();
		await tick();
		expect(live.textContent).toBe('');
	});

	it.each(['ダウンロード', '削除'])('keeps each file busy on its own (%s)', async (action) => {
		const { settle, remove, downloadUrl } = setup();
		const a = await press(`a.txt: ${action}`);
		const b = await press(`b.png: ${action}`);
		const busy = () => [a, b].map((button) => button.getAttribute('aria-disabled'));
		await fireEvent.click(a);
		expect((action === '削除' ? remove : downloadUrl).mock.calls.length).toBe(2);
		expect(busy()).toEqual(['true', 'true']);
		// The second one ends first.
		if (action === '削除') settle[1].reject(new Error('no'));
		else settle[1].resolve();
		await tick();
		expect(busy()).toEqual(['true', 'false']);
		await fireEvent.click(a);
		expect(settle.length).toBe(2);
	});

	it('asks about a file once, and again after a "no"', async () => {
		let answer = (_yes: boolean) => {};
		const ask = vi.fn(() => new Promise<boolean>((resolve) => (answer = resolve)));
		const { remove } = setup(ask);
		const button = await press('a.txt: 削除');
		await fireEvent.click(button);
		expect(ask).toHaveBeenCalledTimes(1);
		expect(button.getAttribute('aria-disabled')).toBe('false');
		answer(false);
		await tick();
		await fireEvent.click(button);
		expect(ask).toHaveBeenCalledTimes(2);
		expect(remove).not.toHaveBeenCalled();
	});

	it('stays on the button when the delete fails', async () => {
		const { settle } = setup();
		const button = await press('a.txt: 削除');
		settle[0].reject(new Error('no'));
		await tick();
		expect(screen.getByRole('alert')).toBeTruthy();
		expect(document.activeElement).toBe(button);
	});

	it.each(['a.txt: 削除', 'b.png: 削除', 'アップロード'])(
		'moves from "%s" to the heading when the right to write goes away',
		async (name) => {
			const { rerender } = setup();
			(await screen.findByRole('button', { name })).focus();
			await rerender({ canWrite: false });
			expect(screen.queryByRole('button', { name })).toBeNull();
			expect(document.activeElement).toBe(heading());
		}
	);

	it('keeps a focus that the change of rights does not remove', async () => {
		const { list, rerender } = setup();
		const button = await screen.findByRole('button', { name: 'a.txt: ダウンロード' });
		button.focus();
		await rerender({ canWrite: false });
		expect(document.activeElement).toBe(button);
		// The same record: its list is not read again.
		expect(list).toHaveBeenCalledTimes(1);
	});

	it('stays on the heading when the right goes away while a delete is waiting', async () => {
		const { settle, rerender } = setup();
		await press('a.txt: 削除');
		await rerender({ canWrite: false });
		expect(document.activeElement).toBe(heading());
		settle[0].resolve();
		await tick();
		expect(screen.queryByText('a.txt')).toBeNull();
		expect(document.activeElement).toBe(heading());
	});

	it.each([
		['read-only', false],
		['writable, then read-only', true]
	])('moves to the heading when another record is shown (%s)', async (_, before) => {
		const { rerender } = setup(undefined, before);
		(await screen.findByRole('button', { name: 'a.txt: ダウンロード' })).focus();
		await rerender({ resourceId: '2', canWrite: false });
		await tick();
		expect(document.activeElement).toBe(heading());
	});

	it.each([
		['the upload button', true],
		['the heading', false]
	])('moves from "retry" to %s', async (_, canWrite) => {
		const { list, rerender } = setup(undefined, canWrite);
		await screen.findByText('a.txt');
		list.mockRejectedValueOnce(new Error('no'));
		await rerender({ resourceId: '2' });
		await press('再試行');
		await screen.findByText('a.txt');
		expect(document.activeElement).toBe(canWrite ? uploadButton() : heading());
	});

	describe('while the delete is being asked about', () => {
		/** Like a dialog: takes the focus, closes with the answer, and returns the focus if it can. */
		function dialog() {
			const button = document.createElement('button');
			let answer = (_yes: boolean) => {};
			const ask = () => {
				const opener = document.activeElement as HTMLElement;
				document.body.append(button);
				button.focus();
				return new Promise<boolean>((resolve) => {
					answer = (yes) => {
						button.remove();
						resolve(yes);
						void Promise.resolve().then(() => opener.focus());
					};
				});
			};
			return { ask, answer: (yes: boolean) => answer(yes) };
		}
		const otherClient = { list: async () => [] } as unknown as AttachmentsClient;

		it.each([
			['the right to write goes away', { canWrite: false }, true],
			['the right to write goes away', { canWrite: false }, false],
			['another record is shown', { resourceId: '2' }, true],
			['another record is shown', { resourceId: '2' }, false],
			['the client is replaced', { client: otherClient }, true]
		])('deletes nothing and keeps the focus when %s (%o, answer: %s)', async (_, props, yes) => {
			const { ask, answer } = dialog();
			const { remove, rerender } = setup(ask);
			await press('a.txt: 削除');
			await rerender(props);
			await tick();
			answer(yes);
			await tick();
			await tick();
			expect(remove).not.toHaveBeenCalled();
			expect(document.activeElement).toBe('canWrite' in props ? heading() : uploadButton());
		});

		it.each([
			['the right to write', { canWrite: false }, { canWrite: true }],
			['the record', { resourceId: '2' }, { resourceId: '1' }]
		])('deletes nothing when %s changed and changed back', async (_, away, back) => {
			const { ask, answer } = dialog();
			const { remove, rerender } = setup(ask);
			await press('a.txt: 削除');
			await rerender(away);
			await rerender(back);
			await tick();
			answer(true);
			await tick();
			await tick();
			expect(remove).not.toHaveBeenCalled();
			// Asked again, it is deleted.
			await press('a.txt: 削除');
			answer(true);
			await tick();
			expect(remove).toHaveBeenCalledTimes(1);
		});

		it('does not take the focus from where it went in the meantime', async () => {
			const { ask, answer } = dialog();
			const { rerender } = setup(ask);
			await press('a.txt: 削除');
			await rerender({ canWrite: false });
			const other = document.body.appendChild(document.createElement('input'));
			other.focus();
			answer(false);
			await tick();
			await tick();
			expect(document.activeElement).toBe(other);
		});
	});

	it.each(['ダウンロード', '削除'])(
		'shows the files of a new client before anything can be done with them (%s waiting)',
		async (action) => {
			const { settle, remove, rerender } = setup();
			await press(`a.txt: ${action}`);
			let listed = (_items: AttachmentMeta[]) => {};
			const removeOther = vi.fn(async () => {});
			await rerender({
				client: {
					list: () => new Promise((resolve) => (listed = resolve)),
					remove: removeOther
				} as unknown as AttachmentsClient
			});
			expect(screen.queryByRole('button', { name: /削除|ダウンロード/ })).toBeNull();
			expect(document.activeElement).toBe(uploadButton());
			// The same id, another file: not busy with what the old client is doing.
			listed([
				{ id: 1, fileName: 'other.txt', sizeBytes: 1, hasThumbnail: false } as AttachmentMeta
			]);
			await tick();
			const button = screen.getByRole('button', { name: `other.txt: ${action}` });
			expect(button.getAttribute('aria-disabled')).toBe('false');
			settle[0].reject(new Error('no'));
			await tick();
			expect(screen.queryByRole('alert')).toBeNull();
			const before = remove.mock.calls.length;
			await press('other.txt: 削除');
			expect(removeOther).toHaveBeenCalledWith(1);
			expect(remove).toHaveBeenCalledTimes(before);
		}
	);

	it.each(['succeeds', 'fails'])(
		'leaves the record shown now alone when a delete of the one before %s',
		async (outcome) => {
			const { settle, list, rerender } = setup();
			await press('a.txt: 削除');
			await rerender({ resourceId: '2' });
			const button = await screen.findByRole('button', { name: 'b.png: ダウンロード' });
			button.focus();
			const reads = list.mock.calls.length;
			if (outcome === 'succeeds') settle[0].resolve();
			else settle[0].reject(new Error('no'));
			await tick();
			expect(list).toHaveBeenCalledTimes(reads);
			expect(screen.queryByRole('alert')).toBeNull();
			expect(document.activeElement).toBe(button);
		}
	);

	it('leaves a focus outside the list alone', async () => {
		const { settle } = setup();
		const other = document.body.appendChild(document.createElement('input'));
		await press('a.txt: 削除');
		other.focus();
		settle[0].resolve();
		await tick();
		expect(screen.queryByText('a.txt')).toBeNull();
		expect(document.activeElement).toBe(other);
	});
});
