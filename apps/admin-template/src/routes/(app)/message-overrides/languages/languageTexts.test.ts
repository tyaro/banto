import { describe, expect, it } from 'vitest';
import {
	deleteConfirm,
	problemText,
	progressText,
	publishConfirm,
	unpublishConfirm
} from './languageTexts';

/**
 * What the confirmations of the languages screen have to say (Issue #1266,
 * ADR-0044 "段階 4"). The sentences are the catalog's (English here, the base
 * locale); the checks are on what must be in them.
 */
const french = { name: 'Français', published: false, translated: 1200, translatable: 1234 };

describe('progressText', () => {
	it('says how many are translated and how many are left', () => {
		expect(progressText(french)).toBe('1,200 of 1,234 (not translated: 34)');
		expect(progressText({ translated: 5, translatable: 5 })).toBe(
			'5 of 5 (everything is translated)'
		);
	});
});

describe('publishConfirm', () => {
	it('warns how many texts are left and where they show, without making it a danger', () => {
		const options = publishConfirm(french, 'English');
		expect(options.title).toBe('Publish “Français”?');
		expect(options.message).toContain('Texts not translated yet: 34.');
		expect(options.message).toContain('fallback language (English)');
		expect(options.confirmLabel).toBe('Publish');
		expect(options.danger).toBeUndefined();
	});

	it('has no warning when everything is translated', () => {
		const options = publishConfirm({ ...french, translated: 1234 }, 'English');
		expect(options.message).not.toContain('not translated');
		expect(options.message?.split('\n')).toHaveLength(1);
	});
});

describe('unpublishConfirm', () => {
	it('says what its users see and that publishing brings it back', () => {
		const { message } = unpublishConfirm({ ...french, published: true }, 'Japanese');
		expect(message).toContain('fallback language (Japanese)');
		expect(message).toContain('Publishing it again brings the language back');
		expect(message).toContain('No translation is deleted');
	});
});

describe('deleteConfirm', () => {
	it('says how many translations go, that it cannot be undone, and that they can be exported first', () => {
		const options = deleteConfirm(french, 1203, 'English');
		expect(options.title).toBe('Delete “Français”?');
		expect(options.message).toContain('every translation of it (1,203)');
		expect(options.message).toContain('cannot be undone');
		expect(options.message).toContain('Export translations to CSV');
		expect(options.danger).toBe(true);
		// Not published: nobody's screen changes.
		expect(options.message).not.toContain('people who chose this language');
	});

	it('does not offer an export of nothing, and tells what a published language leaves behind', () => {
		const options = deleteConfirm({ ...french, published: true }, 0, 'English');
		expect(options.message).toContain('no translations yet');
		expect(options.message).not.toContain('Export translations to CSV');
		expect(options.message).toContain('people who chose this language');
	});
});

describe('problemText', () => {
	it('gives the numbers of a name that is too long', () => {
		expect(problemText({ field: 'name', code: 'name_too_long' }, ` ${'a'.repeat(61)} `)).toBe(
			"Keep the language's name within 60 characters (it has 61 now)."
		);
		expect(problemText({ field: 'code', code: 'too_many' }, '')).toContain('20');
	});
});
