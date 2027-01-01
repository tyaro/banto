// @vitest-environment jsdom
/** The progress of a file on its way (#1355). */
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import AttachmentsPanel from '../src/AttachmentsPanel.svelte';
import type { AttachmentMeta, AttachmentsClient } from '../src/types';

afterEach(() => {
	cleanup();
	vi.useRealTimers();
});

type Report = (sent: number, total: number) => void;

/** Every `upload` waits until the test settles it. */
async function setup() {
	const calls: { report: Report; resolve: () => void; reject: (error: Error) => void }[] = [];
	const client: AttachmentsClient = {
		list: async () => [],
		upload: (_resource, _resourceId, _file, onProgress) =>
			new Promise<AttachmentMeta>((resolve, reject) => {
				calls.push({
					report: onProgress!,
					resolve: () => resolve({} as AttachmentMeta),
					reject
				});
			}),
		remove: async () => {},
		thumbnailUrl: async () => '',
		downloadUrl: async () => ''
	};
	const view = render(AttachmentsPanel, {
		client,
		resource: 'items',
		resourceId: '1',
		canWrite: true
	});
	await screen.findByText('添付ファイルはありません');
	vi.useFakeTimers();
	const choose = (...names: string[]) =>
		fireEvent.change(screen.getByLabelText('添付ファイルをアップロード'), {
			target: { files: names.map((name) => new File(['x'], name)) }
		});
	return { ...view, calls, choose };
}

const bars = () => screen.queryAllByRole('progressbar');
const bar = () => screen.getByRole('progressbar');
const later = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const MB = 1024 * 1024;

describe('AttachmentsPanel upload progress', () => {
	it('shows nothing for a file that is sent within 500ms', async () => {
		const { calls, choose } = await setup();
		await choose('a.txt');
		calls[0].report(1, 2);
		await later(499);
		expect(bars()).toEqual([]);
		calls[0].resolve();
		await later(1000);
		expect(bars()).toEqual([]);
	});

	it('shows the amount and a bar, then processing while the answer is awaited', async () => {
		const { calls, choose } = await setup();
		await choose('a.txt');
		calls[0].report(3.2 * MB, 18 * MB);
		await later(500);
		expect(screen.getByText('3.2 MB / 18 MB')).toBeTruthy();
		expect(bar().getAttribute('aria-label')).toBe('a.txt');
		expect(bar().getAttribute('value')).toBe(String(3.2 * MB));
		expect(bar().closest('[aria-live]')).toBeNull();

		calls[0].report(18 * MB, 18 * MB);
		await later(0);
		expect(screen.getByText('処理中…')).toBeTruthy();
		expect(bar().hasAttribute('value')).toBe(false);
	});

	it('reads out the start of a long batch even when every file is quick', async () => {
		const { calls, choose } = await setup();
		const live = () => document.querySelector('.announcement')?.textContent;
		await choose('a.txt', 'b.txt', 'c.txt');
		await later(300);
		calls[0].resolve();
		await later(199);
		expect(live()).toBe('');
		await later(1);
		expect(live()).toBe('アップロード中…');
		expect(bars()).toEqual([]);
		calls[1].resolve();
		await later(100);
		calls[2].resolve();
		await later(0);
		expect(live()).toBe('3 件を追加しました');
		await later(1000);
		expect(live()).toBe('3 件を追加しました');
	});

	it('shows a moving bar without an amount when the client reports nothing', async () => {
		const { calls, choose } = await setup();
		await choose('a.txt');
		const live = () => document.querySelector('.announcement')?.textContent;
		expect(live()).toBe('');
		await later(500);
		expect(live()).toBe('アップロード中…');
		expect(bar().hasAttribute('value')).toBe(false);
		expect(screen.queryByText(/ \/ /)).toBeNull();
		calls[0].resolve();
		await later(0);
		expect(bars()).toEqual([]);
	});

	it('after a failure, goes on with the next file, shown at once', async () => {
		const { calls, choose } = await setup();
		await choose('a.txt', 'b.txt');
		await later(500);
		calls[0].reject(new Error('no'));
		await later(0);
		expect(bar().getAttribute('aria-label')).toBe('b.txt');
		// What the settled upload still reports is not the next file's.
		calls[0].report(1, 2);
		await later(0);
		expect(bar().hasAttribute('value')).toBe(false);
		calls[1].reject(new Error('no'));
		await later(0);
		expect(bars()).toEqual([]);
	});

	it('ignores what the file of another record still reports', async () => {
		const { calls, choose, rerender } = await setup();
		await choose('a.txt');
		await later(500);
		await rerender({ resourceId: '2' });
		await later(0);
		expect(bars()).toEqual([]);
		await choose('b.txt');
		await later(500);
		calls[0].report(1, 2);
		await later(0);
		expect(bar().getAttribute('aria-label')).toBe('b.txt');
		expect(bar().hasAttribute('value')).toBe(false);
	});

	it('leaves no timer behind when unmounted', async () => {
		const { choose, unmount } = await setup();
		await choose('a.txt');
		// Lets Svelte's own 0ms timer run; the two of 500ms (the bar, the announcement) are left.
		await later(0);
		expect(vi.getTimerCount()).toBe(2);
		unmount();
		expect(vi.getTimerCount()).toBe(0);
	});
});
