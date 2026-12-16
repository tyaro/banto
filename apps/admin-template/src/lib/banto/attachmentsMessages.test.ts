import { afterEach, describe, expect, it } from 'vitest';
import { defaultAttachmentsMessages, type AttachmentsMessages } from '@banto/attachments';
import { overwriteGetLocale, type Locale } from '#lib/paraglide/runtime.js';
import { attachmentsMessages } from './attachmentsMessages.js';

const use = (l: Locale) => overwriteGetLocale(() => l);

/** Calls every message with sample arguments; returns key -> string. */
function render(t: AttachmentsMessages): Record<string, string> {
	return Object.fromEntries(
		(Object.entries(t) as [string, (...args: string[]) => string][]).map(([key, text]) => [
			key,
			text('A')
		])
	);
}

describe('attachmentsMessages', () => {
	afterEach(() => use('ja'));

	it('ja keeps the package defaults (no visual change)', () => {
		use('ja');
		expect(render(attachmentsMessages())).toEqual(render(defaultAttachmentsMessages));
	});

	it('en has no Japanese left and fills every key', () => {
		use('en');
		const en = render(attachmentsMessages());
		expect(Object.keys(en).sort()).toEqual(Object.keys(defaultAttachmentsMessages).sort());
		for (const [key, text] of Object.entries(en)) {
			expect(text, key).not.toMatch(/[\u3000-\u30ff\u4e00-\u9fff\uff00-\uffef]/);
			expect(text, key).not.toBe('');
		}
	});
});
