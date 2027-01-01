// @vitest-environment jsdom
/** Every string comes from `messages` and `title`, and a swap of them shows at once. */
import { cleanup, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import CommentsPanel from '../src/CommentsPanel.svelte';
import { fakeClient, flush, page } from './helpers';

afterEach(() => {
	cleanup();
	document.body.replaceChildren();
});

describe('CommentsPanel messages', () => {
	it('uses the overrides and follows a later swap', async () => {
		const { client, list } = fakeClient();
		const { rerender } = render(CommentsPanel, {
			client,
			resource: 'items',
			resourceId: '1',
			canWrite: true,
			title: 'Comments',
			formatDateTime: () => 'when',
			messages: {
				submit: () => 'Post',
				composerLabel: () => 'Write a comment',
				count: (shown: number) => `${shown} shown`,
				actionLabel: (action: string, author: string) => `${action} ${author}`,
				edit: () => 'Edit'
			}
		});
		await flush();
		list[0].resolve(page([1]));
		await flush();
		expect(screen.getByRole('region', { name: 'Comments' })).toBeTruthy();
		expect(screen.getByLabelText('Write a comment')).toBeTruthy();
		expect(screen.getByRole('button', { name: 'Post' })).toBeTruthy();
		expect(screen.getByRole('button', { name: 'Edit u1' })).toBeTruthy();
		expect(screen.getByText('1 shown')).toBeTruthy();

		await rerender({ messages: { submit: () => 'Send' } });
		expect(screen.getByRole('button', { name: 'Send' })).toBeTruthy();
		expect(screen.getByLabelText('コメントを書く')).toBeTruthy();
		// A swap of the strings is not another record.
		expect(list).toHaveLength(1);
	});

	it('shows the date with the device format unless one is given', async () => {
		const { client, list } = fakeClient();
		render(CommentsPanel, { client, resource: 'items', resourceId: '1', canWrite: false });
		await flush();
		list[0].resolve(page([1]));
		await flush();
		const time = document.querySelector('time');
		expect(time?.getAttribute('datetime')).toBe('2027-01-01T00:00:00Z');
		expect(time?.textContent).toBe(
			new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(
				new Date('2027-01-01T00:00:00Z')
			)
		);
	});
});
