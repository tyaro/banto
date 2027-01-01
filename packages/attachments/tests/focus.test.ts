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

function setup() {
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
	const client: AttachmentsClient = {
		list: async () => items,
		upload: async () => items[0],
		remove,
		thumbnailUrl: async () => 'blob:thumb',
		downloadUrl
	};
	vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => {});
	vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
	render(AttachmentsPanel, {
		client,
		resource: 'items',
		resourceId: '1',
		canWrite: true,
		confirmDelete: () => true
	});
	return { settle, remove, downloadUrl };
}

async function press(name: string) {
	const button = await screen.findByRole('button', { name });
	button.focus();
	await fireEvent.click(button);
	await tick();
	return button;
}

const upload = () => screen.getByRole('button', { name: 'アップロード' });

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
		expect(document.activeElement).toBe(upload());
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

	it('stays on the button when the delete fails', async () => {
		const { settle } = setup();
		const button = await press('a.txt: 削除');
		settle[0].reject(new Error('no'));
		await tick();
		expect(screen.getByRole('alert')).toBeTruthy();
		expect(document.activeElement).toBe(button);
	});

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
