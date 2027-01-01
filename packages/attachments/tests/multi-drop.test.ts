// @vitest-environment jsdom
/**
 * Several files, drop and paste (#1355): sent one after another, one failure
 * does not stop the rest, the list is read once, and nothing is sent to (or
 * shown on) a record other than the one the files were given to.
 */
import { cleanup, createEvent, fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AttachmentsPanel from '../src/AttachmentsPanel.svelte';
import { pastedImages } from '../src/core/intake';
import type { AttachmentMeta, AttachmentsClient } from '../src/types';

afterEach(cleanup);

const file = (name: string, type = 'text/plain') => new File(['x'], name, { type });

interface Call {
	resourceId: string;
	name: string;
	resolve: () => void;
	reject: (error: Error) => void;
}

/** Every `upload` waits until the test settles it. */
function fakeClient() {
	const calls: Call[] = [];
	const list = vi.fn(async (): Promise<AttachmentMeta[]> => []);
	const client: AttachmentsClient = {
		list,
		upload: (_resource, resourceId, f) =>
			new Promise<AttachmentMeta>((resolve, reject) => {
				calls.push({
					resourceId,
					name: f.name,
					resolve: () => resolve({} as AttachmentMeta),
					reject
				});
			}),
		remove: async () => {},
		thumbnailUrl: async () => '',
		downloadUrl: async () => ''
	};
	return { client, calls, list };
}

async function setup(canWrite = true) {
	const fake = fakeClient();
	const props = { client: fake.client, resource: 'items', resourceId: '1', canWrite };
	const view = render(AttachmentsPanel, props);
	await screen.findByText('添付ファイルはありません');
	return { ...fake, ...view, props, panel: view.container.querySelector('section')! };
}

const input = () => screen.getByLabelText<HTMLInputElement>('添付ファイルをアップロード');
const choose = (files: File[]) => fireEvent.change(input(), { target: { files } });
const tick = () => new Promise((resolve) => setTimeout(resolve));

function transfer(files: File[], folders: string[] = []) {
	const items = [
		...folders.map((name) => ({
			kind: 'file',
			webkitGetAsEntry: () => ({ name, isDirectory: true }),
			getAsFile: () => file(name)
		})),
		...files.map((f) => ({ kind: 'file', getAsFile: () => f }))
	];
	return { types: ['Files'], files, items, dropEffect: 'copy' };
}

/** Fires a drag event and says whether it was marked handled. */
async function drag(target: Element, type: 'dragOver' | 'drop', dataTransfer: object) {
	const event = createEvent[type](target, { dataTransfer });
	await fireEvent(target, event);
	return event.defaultPrevented;
}

async function paste(target: Element, files: File[]) {
	const event = createEvent.paste(target, { clipboardData: { files } });
	await fireEvent(target, event);
	return event.defaultPrevented;
}

const alerts = () => screen.queryAllByRole('alert').map((el) => el.textContent?.trim());

describe('AttachmentsPanel several files', () => {
	it('sends them in order, goes on after a failure and reads the list once', async () => {
		const { calls, list } = await setup();
		list.mockClear();
		await choose([file('a.txt'), file('b.txt'), file('c.txt')]);
		expect(calls.map((c) => c.name)).toEqual(['a.txt']);
		expect(screen.getByRole('button').textContent?.replace(/\s+/g, ' ').trim()).toBe(
			'アップロード中… (1/3)'
		);
		calls[0].resolve();
		await tick();
		calls[1].reject(new Error('大きすぎます'));
		await tick();
		expect(list).not.toHaveBeenCalled();
		calls[2].resolve();
		await tick();
		expect(calls.map((c) => c.name)).toEqual(['a.txt', 'b.txt', 'c.txt']);
		expect(list).toHaveBeenCalledTimes(1);
		expect(alerts()).toEqual(['b.txt: 大きすぎます']);

		// The next batch starts with a clean list.
		await choose([file('d.txt')]);
		expect(alerts()).toEqual([]);
		expect(screen.getByRole('button').textContent?.trim()).toBe('アップロード中…');
	});

	it('keeps the focus while sending, then reads out how many arrived', async () => {
		const { calls } = await setup();
		const button = screen.getByRole('button');
		const live = () => document.querySelector('.announcement')?.textContent;
		button.focus();
		await choose([file('a.txt'), file('b.txt')]);
		expect(button.getAttribute('aria-disabled')).toBe('true');
		expect((button as HTMLButtonElement).disabled).toBe(false);
		expect(document.activeElement).toBe(button);
		const input = screen.getByLabelText<HTMLInputElement>('添付ファイルをアップロード');
		expect(input.disabled).toBe(false);
		// A press opens no picker: the click of the input is cancelled.
		expect(await fireEvent.click(input)).toBe(false);
		expect(live()).toBe('');
		calls[0].reject(new Error('大きすぎます'));
		await tick();
		calls[1].resolve();
		await tick();
		expect(live()).toBe('1 件を追加しました');
		expect(button.getAttribute('aria-disabled')).toBe('false');
		expect(document.activeElement).toBe(button);

		await choose([file('c.txt')]);
		expect(live()).toBe('');
	});

	it('takes nothing new while sending', async () => {
		const { calls, panel } = await setup();
		await choose([file('a.txt')]);
		const data = transfer([file('b.txt')]);
		expect(await drag(panel, 'dragOver', data)).toBe(true);
		expect(data.dropEffect).toBe('none');
		await drag(panel, 'drop', data);
		await paste(panel, [file('image.png', 'image/png')]);
		expect(calls).toHaveLength(1);
	});

	it('does not send the rest to, or show anything on, another record', async () => {
		const { calls, list, rerender, props } = await setup();
		await choose([file('a.txt'), file('b.txt')]);
		await rerender({ ...props, resourceId: '2' });
		await tick();
		expect(screen.getByRole('button').textContent?.trim()).toBe('アップロード');

		// The new record can send at once; the late failure of the old one does not show.
		await choose([file('c.txt')]);
		list.mockClear();
		calls[0].reject(new Error('late'));
		await tick();
		expect(document.querySelector('.announcement')?.textContent).toBe('');
		expect(calls.map((c) => [c.resourceId, c.name])).toEqual([
			['1', 'a.txt'],
			['2', 'c.txt']
		]);
		expect(alerts()).toEqual([]);
		expect(list).not.toHaveBeenCalled();
		expect(screen.getByRole('button').textContent?.trim()).toBe('アップロード中…');
	});

	it('does not send the rest once the panel is gone', async () => {
		const { calls, unmount } = await setup();
		await choose([file('a.txt'), file('b.txt')]);
		unmount();
		calls[0].resolve();
		await tick();
		expect(calls).toHaveLength(1);
	});

	it('does not send the rest once it may not write, and lists what did arrive', async () => {
		const { calls, list, rerender, props } = await setup();
		await choose([file('a.txt'), file('b.txt')]);
		await rerender({ ...props, canWrite: false });
		list.mockClear();
		calls[0].resolve();
		await tick();
		expect(calls).toHaveLength(1);
		expect(list).toHaveBeenCalledTimes(1);
	});
});

describe('AttachmentsPanel drop and paste', () => {
	it('sends dropped files, naming a folder instead of sending it', async () => {
		const { calls, panel } = await setup();
		const data = transfer([file('a.txt')], ['photos']);
		expect(await drag(panel, 'dragOver', data)).toBe(true);
		expect(data.dropEffect).toBe('copy');
		expect(within(panel).getByText('ここにドロップして追加')).toBeTruthy();
		await drag(panel, 'drop', data);
		expect(within(panel).queryByText('ここにドロップして追加')).toBeNull();
		expect(calls.map((c) => c.name)).toEqual(['a.txt']);
		expect(alerts()).toEqual(['photos: フォルダは追加できません']);
	});

	it('leaves a text drag and a text paste alone', async () => {
		const { calls, panel } = await setup();
		expect(await drag(panel, 'dragOver', { types: ['text/plain'] })).toBe(false);
		expect(await paste(panel, [])).toBe(false);
		expect(calls).toHaveLength(0);
	});

	it('without canWrite sends nothing, but still keeps the browser from opening the file', async () => {
		const { calls, panel } = await setup(false);
		const data = transfer([file('a.txt')]);
		expect(await drag(panel, 'dragOver', data)).toBe(true);
		expect(data.dropEffect).toBe('none');
		expect(await drag(panel, 'drop', data)).toBe(true);
		await paste(panel, [file('image.png', 'image/png')]);
		expect(calls).toHaveLength(0);
	});

	it('sends a pasted screenshot under a name of its own', async () => {
		const { calls, panel } = await setup();
		expect(await paste(screen.getByRole('button'), [file('image.png', 'image/png')])).toBe(true);
		expect(panel).toBeTruthy();
		expect(calls[0].name).toMatch(/^貼り付け-\d{8}-\d{6}\.png$/);
	});

	it('names pasted images from the local time and the type, keeping real names', () => {
		const at = new Date(2026, 11, 28, 15, 30, 45);
		const files = [
			file('image.png', 'image/png'),
			file('chart.png', 'image/png'),
			file('image.jpeg', 'image/jpeg'),
			file('a.txt')
		];
		const data = { files } as unknown as DataTransfer;
		expect(pastedImages(data, 'p', at).map((f) => f.name)).toEqual([
			'p-20261228-153045-1.png',
			'chart.png',
			'p-20261228-153045-2.jpg'
		]);
	});
});
