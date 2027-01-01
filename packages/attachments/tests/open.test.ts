// @vitest-environment jsdom
/**
 * `canOpen` / `onOpen`: the "open" button of a file row. Without both, the
 * panel has none.
 */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AttachmentsPanel from '../src/AttachmentsPanel.svelte';
import type { AttachmentMeta, AttachmentsClient } from '../src/types';

afterEach(cleanup);

const items = ['a.pdf', 'b.txt'].map(
	(fileName, index) => ({ id: index + 1, fileName, sizeBytes: 3 }) as AttachmentMeta
);

const client: AttachmentsClient = {
	list: async () => items,
	upload: async () => {
		throw new Error('unused');
	},
	remove: async () => {},
	thumbnailUrl: async () => '',
	downloadUrl: async () => 'blob:test'
};

const isPdf = (item: AttachmentMeta) => item.fileName.endsWith('.pdf');

async function setup(props: {
	canOpen?: (item: AttachmentMeta) => boolean;
	onOpen?: (item: AttachmentMeta) => void;
}) {
	render(AttachmentsPanel, {
		client,
		resource: 'items',
		resourceId: '1',
		canWrite: false,
		...props
	});
	await screen.findByText('b.txt');
}

const openButtons = () => screen.queryAllByRole('button', { name: /開く/ });

describe('AttachmentsPanel thumbnails', () => {
	it('names the download button after the file, with and without its picture', async () => {
		const images = ['ok.png', 'bad.png'].map(
			(fileName, index) =>
				({ id: index + 1, fileName, sizeBytes: 3, hasThumbnail: true }) as AttachmentMeta
		);
		render(AttachmentsPanel, {
			client: {
				...client,
				list: async () => images,
				thumbnailUrl: async (item) => {
					if (item.fileName === 'bad.png') throw new Error('gone');
					return 'blob:ok';
				}
			},
			resource: 'items',
			resourceId: '1',
			canWrite: false
		});
		await screen.findByAltText('ok.png');
		const names = ['ok.png: ダウンロード', 'bad.png: ダウンロード'];
		for (const name of names) expect(screen.getByRole('button', { name })).toBeTruthy();
		expect(screen.getByRole('button', { name: names[1] }).querySelector('img')).toBeNull();
	});
});

describe('AttachmentsPanel open', () => {
	it('offers "open" on the rows canOpen accepts, and passes the item to onOpen', async () => {
		const onOpen = vi.fn();
		await setup({ canOpen: isPdf, onOpen });
		expect(openButtons()).toHaveLength(1);
		const [button] = openButtons();
		// Every button of a row says whose it is (NVDA reads the name alone).
		expect(screen.getAllByRole('button').map((b) => b.getAttribute('aria-label'))).toEqual([
			'a.pdf: 開く',
			'a.pdf: ダウンロード',
			'b.txt: ダウンロード'
		]);
		expect(button.closest('li')?.textContent).toContain('a.pdf');
		await fireEvent.click(button);
		expect(onOpen).toHaveBeenCalledExactlyOnceWith(items[0]);
	});

	it.each([
		['neither', {}],
		['only canOpen', { canOpen: isPdf }],
		['only onOpen', { onOpen: () => {} }]
	])('has no "open" with %s', async (_name, props) => {
		await setup(props);
		expect(openButtons()).toHaveLength(0);
	});
});
