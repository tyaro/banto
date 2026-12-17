import { describe, expect, it } from 'vitest';
import {
	csvExportNote,
	deleteConfirm,
	problemText,
	progressText,
	publishConfirm,
	textsOutsideCsv,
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
		const options = deleteConfirm(
			french,
			{ texts: 1203, outsideCsv: 0, changedSinceExport: false },
			'English'
		);
		expect(options.title).toBe('Delete “Français”?');
		expect(options.message).toContain('every translation of it (1,203)');
		expect(options.message).toContain('cannot be undone');
		expect(options.message).toContain('Export translations to CSV');
		expect(options.danger).toBe(true);
		// Not published: nobody's screen changes.
		expect(options.message).not.toContain('people who chose this language');
		// Every text is in an export, and none was made on this page.
		expect(options.message).not.toContain('not in the CSV file');
		expect(options.message).not.toContain('since you exported');
	});

	it('says how many of the translations an export does not hold, and that they changed after the export', () => {
		const options = deleteConfirm(
			french,
			{ texts: 1203, outsideCsv: 1002, changedSinceExport: true },
			'English'
		);
		const lines = (options.message ?? '').split('\n');
		expect(lines).toHaveLength(4);
		expect(lines[0]).toContain('(1,203)');
		expect(lines[2]).toBe(
			'1,002 of them are translations of keys that this app no longer has or that cannot be changed. They are not in the CSV file.'
		);
		expect(lines[3]).toBe('The translations have changed since you exported them to CSV.');
	});

	it('does not offer an export of nothing, and tells what a published language leaves behind', () => {
		const options = deleteConfirm(
			{ ...french, published: true },
			{ texts: 0, outsideCsv: 0, changedSinceExport: false },
			'English'
		);
		expect(options.message).toContain('no translations yet');
		expect(options.message).not.toContain('Export translations to CSV');
		expect(options.message).toContain('people who chose this language');
	});
});

describe('textsOutsideCsv', () => {
	const stored = [
		{ locale: 'fr', key: 'a.kept' },
		{ locale: 'fr', key: 'b.gone' },
		{ locale: 'fr', key: 'c.excluded' },
		{ locale: 'de', key: 'b.gone' }
	];

	it("counts the language's stored texts whose key is not a line of the file", () => {
		expect(textsOutsideCsv(stored, 'fr', ['a.kept', 'd.untranslated'])).toBe(2);
		expect(textsOutsideCsv(stored, 'de', ['a.kept'])).toBe(1);
		expect(textsOutsideCsv(stored, 'fr', ['a.kept', 'b.gone', 'c.excluded'])).toBe(0);
		expect(textsOutsideCsv(stored, 'it', [])).toBe(0);
	});
});

describe('csvExportNote', () => {
	it('is there only when a stored text is not in the file', () => {
		expect(csvExportNote(0)).toBeNull();
		expect(csvExportNote(1002)).toBe(
			'1,002 stored translations are not in the file: their keys are no longer in this app or cannot be changed.'
		);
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
