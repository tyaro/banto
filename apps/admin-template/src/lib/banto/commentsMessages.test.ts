import { afterEach, describe, expect, it } from 'vitest';
import { defaultCommentsMessages, type CommentsMessages } from '@banto/comments';
import { overwriteGetLocale, type Locale } from '#lib/paraglide/runtime.js';
import { commentsMessages } from './commentsMessages.js';

const use = (l: Locale) => overwriteGetLocale(() => l);

/** Calls every message with sample arguments; returns key -> string. */
function render(t: CommentsMessages): Record<string, string> {
	return Object.fromEntries(
		(Object.entries(t) as [string, (...args: string[]) => string][]).map(([key, text]) => [
			key,
			text('A', 'B', 'C')
		])
	);
}

describe('commentsMessages', () => {
	afterEach(() => use('ja'));

	it('ja keeps the package defaults', () => {
		use('ja');
		expect(render(commentsMessages())).toEqual(render(defaultCommentsMessages));
	});

	it('en has no Japanese left and fills every key', () => {
		use('en');
		const en = render(commentsMessages());
		expect(Object.keys(en).sort()).toEqual(Object.keys(defaultCommentsMessages).sort());
		for (const [key, text] of Object.entries(en)) {
			expect(text, key).not.toMatch(/[\u3000-\u30ff\u4e00-\u9fff\uff00-\uffef]/);
			expect(text, key).not.toBe('');
		}
	});
});
