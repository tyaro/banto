import { describe, expect, it } from 'vitest';
import {
	buildEditorRows,
	buildStandardCatalog,
	countEditorRows,
	editorLocales,
	filterEditorRows,
	isAddedLanguage,
	isUntranslated,
	needsAttention,
	referenceText,
	standardText,
	withAddedLanguages,
	type MessageOverrideRow
} from './messageOverridesRows';

const sources = {
	en: {
		$schema: 'https://inlang.com/schema/inlang-message-format',
		'nav.home': 'Home',
		'nav.count': '{count} rows',
		'only.en': 'Only here',
		plural: [{ match: {}, declarations: [] }],
		'messageOverrides.nav': 'Screen texts'
	},
	ja: {
		$schema: 'https://inlang.com/schema/inlang-message-format',
		'nav.home': 'ホーム',
		'nav.count': '{count} 件',
		'only.ja': 'ここだけ',
		'messageOverrides.nav': '画面の文言'
	}
};
const catalog = buildStandardCatalog('en', sources);

const stored = (over: Partial<MessageOverrideRow>): MessageOverrideRow => ({
	locale: 'ja',
	key: 'nav.home',
	text: 'トップ',
	sourceText: 'ホーム',
	standardText: 'ホーム',
	status: 'active',
	updatedAt: '2026-12-16 00:00:00',
	updatedBy: 'admin',
	revision: '0123456789abcdef',
	...over
});

describe('buildStandardCatalog', () => {
	it('lists the keys of the base locale that can be overridden, in the order of the file', () => {
		// No `$schema`, no message with variants, no key of the edit screen itself.
		expect(catalog.keys).toEqual(['nav.home', 'nav.count', 'only.en']);
		expect(catalog.locales).toEqual(['en', 'ja']);
	});

	it('ignores a key only another locale has', () => {
		expect(catalog.texts.get('ja')?.has('only.ja')).toBe(false);
		expect(standardText(catalog, 'ja', 'only.ja')).toBeNull();
	});

	it('falls back to the base locale for a key or a locale without a text of its own', () => {
		expect(standardText(catalog, 'ja', 'nav.home')).toBe('ホーム');
		expect(standardText(catalog, 'ja', 'only.en')).toBe('Only here');
		expect(standardText(catalog, 'fr', 'nav.home')).toBe('Home');
	});

	it('gives the rules of a save: every key of the base locale with its placeholders', () => {
		expect(catalog.rules.placeholders.get('nav.count')).toEqual(['count']);
		// The excluded key is known (so a save of it is "excluded", not "unknown").
		expect(catalog.rules.placeholders.has('messageOverrides.nav')).toBe(true);
		expect(catalog.rules.placeholders.has('plural')).toBe(false);
		expect(catalog.rules.acceptedLocales).toEqual(['en', 'ja']);
		expect(catalog.rules.excludedPrefixes).toEqual(['messageOverrides.']);
	});

	it('throws without the base locale', () => {
		expect(() => buildStandardCatalog('en', { ja: sources.ja })).toThrow();
	});
});

describe('buildEditorRows', () => {
	it('joins the standard texts with the stored rows of the locale', () => {
		const rows = buildEditorRows(
			catalog,
			[stored({}), stored({ locale: 'en', text: 'Top', sourceText: 'Home', standardText: 'Home' })],
			'ja'
		);
		expect(rows.map((row) => [row.key, row.standardText, row.override, row.status])).toEqual([
			['nav.home', 'ホーム', 'トップ', 'active'],
			['nav.count', '{count} 件', null, 'standard'],
			['only.en', 'Only here', null, 'standard']
		]);
		expect(rows[1].placeholders).toEqual(['count']);
		expect(rows.every((row) => row.editable)).toBe(true);
	});

	it('lists the stored rows the catalog has no line for, at the end, not editable', () => {
		const rows = buildEditorRows(
			catalog,
			[
				stored({ key: 'old.key', status: 'missingKey', standardText: null }),
				stored({
					key: 'messageOverrides.nav',
					status: 'excluded',
					standardText: '画面の文言'
				})
			],
			'ja'
		);
		expect(
			rows.slice(3).map((row) => [row.key, row.standardText, row.status, row.editable])
		).toEqual([
			['messageOverrides.nav', '画面の文言', 'excluded', false],
			['old.key', null, 'missingKey', false]
		]);
	});

	it('keeps the state the server gave a stored row', () => {
		const rows = buildEditorRows(
			catalog,
			[
				stored({ status: 'sourceChanged', sourceText: 'ホーム画面' }),
				stored({ key: 'nav.count', text: '件数', status: 'placeholderMismatch' })
			],
			'ja'
		);
		expect(rows[0]).toMatchObject({ status: 'sourceChanged', sourceText: 'ホーム画面' });
		expect(rows[1]).toMatchObject({ status: 'placeholderMismatch', editable: true });
	});
});

describe('editorLocales', () => {
	it('offers the locales of the catalog, then any other the stored rows have', () => {
		expect(
			editorLocales(catalog, [stored({ locale: 'zh-Hans' }), stored({ locale: 'de' })])
		).toEqual(['en', 'ja', 'de', 'zh-Hans']);
	});
});

describe('filterEditorRows', () => {
	const rows = buildEditorRows(
		catalog,
		[
			stored({}),
			stored({ key: 'nav.count', text: '{count} 行', status: 'sourceChanged' }),
			stored({ key: 'old.key', text: '古い', status: 'missingKey', standardText: null })
		],
		'ja'
	);
	const keys = (...args: Parameters<typeof filterEditorRows>) =>
		filterEditorRows(...args).map((row) => row.key);

	it('counts what each filter shows', () => {
		expect(countEditorRows(rows)).toEqual({ all: 4, untranslated: 1, changed: 3, attention: 2 });
	});

	it('filters by "changed" and by "needs a look"', () => {
		expect(keys(rows, 'all', '')).toEqual(['nav.home', 'nav.count', 'only.en', 'old.key']);
		expect(keys(rows, 'changed', '')).toEqual(['nav.home', 'nav.count', 'old.key']);
		expect(keys(rows, 'attention', '')).toEqual(['nav.count', 'old.key']);
	});

	it('searches a part of the key, the standard text or the override, without regard to case', () => {
		expect(keys(rows, 'all', 'NAV.')).toEqual(['nav.home', 'nav.count']);
		expect(keys(rows, 'all', 'ホーム')).toEqual(['nav.home']);
		expect(keys(rows, 'all', 'トップ')).toEqual(['nav.home']);
		expect(keys(rows, 'all', 'only HERE')).toEqual(['only.en']);
		expect(keys(rows, 'all', '  ')).toHaveLength(4);
		expect(keys(rows, 'all', 'nothing like this')).toEqual([]);
	});

	it('applies the filter and the search together', () => {
		expect(keys(rows, 'attention', 'nav')).toEqual(['nav.count']);
	});
});

describe('needsAttention', () => {
	it('is true for the four states the administrator should look at', () => {
		expect(
			(
				[
					'standard',
					'active',
					'sourceChanged',
					'missingKey',
					'placeholderMismatch',
					'excluded'
				] as const
			).filter(needsAttention)
		).toEqual(['sourceChanged', 'missingKey', 'placeholderMismatch', 'excluded']);
	});
});

describe('a language the administrator added', () => {
	// French falls back to Japanese, Italian to the base locale; `de` names a locale the build has not.
	const withFrench = withAddedLanguages(catalog, [
		{ code: 'fr', fallbackLocale: 'ja' },
		{ code: 'it', fallbackLocale: 'en' },
		{ code: 'pt-BR', fallbackLocale: 'de' },
		{ code: 'ja', fallbackLocale: 'en' }
	]);
	const french = (over: Partial<MessageOverrideRow>): MessageOverrideRow =>
		// The server compares an added language's row with the base locale's text.
		stored({ locale: 'fr', text: 'Accueil', sourceText: 'Home', standardText: 'Home', ...over });

	it('is accepted by the check, without touching the catalog it was made from', () => {
		expect(withFrench.rules.acceptedLocales).toEqual(['en', 'ja', 'fr', 'it', 'pt-BR']);
		expect(catalog.rules.acceptedLocales).toEqual(['en', 'ja']);
		expect(isAddedLanguage(withFrench, 'fr')).toBe(true);
		// A standard language stays one, whatever the list says.
		expect(isAddedLanguage(withFrench, 'ja')).toBe(false);
		expect(isAddedLanguage(catalog, 'fr')).toBe(false);
		expect(withAddedLanguages(catalog, []).rules.acceptedLocales).toEqual(['en', 'ja']);
	});

	it('is offered after the standard languages, also before it has any text', () => {
		expect(editorLocales(withFrench, [])).toEqual(['en', 'ja', 'fr', 'it', 'pt-BR']);
		expect(editorLocales(withFrench, [stored({ locale: 'de' }), french({})])).toEqual([
			'en',
			'ja',
			'de',
			'fr',
			'it',
			'pt-BR'
		]);
	});

	it('reads the text of its fallback language, the base locale where that has none', () => {
		expect(referenceText(withFrench, 'fr', 'nav.home')).toBe('ホーム');
		expect(referenceText(withFrench, 'fr', 'only.en')).toBe('Only here');
		expect(referenceText(withFrench, 'it', 'nav.home')).toBe('Home');
		// A fallback this build does not have counts as the base locale.
		expect(referenceText(withFrench, 'pt-BR', 'nav.home')).toBe('Home');
		expect(referenceText(withFrench, 'fr', 'gone')).toBeNull();
		// A standard language reads its own, as before.
		expect(referenceText(withFrench, 'ja', 'nav.home')).toBe('ホーム');
		// What the server compares a stored row with stays the base locale's.
		expect(standardText(withFrench, 'fr', 'nav.home')).toBe('Home');
	});

	const rows = buildEditorRows(
		withFrench,
		[
			french({}),
			french({ key: 'nav.count', text: 'lignes', status: 'placeholderMismatch' }),
			french({ key: 'old.key', text: 'vieux', status: 'missingKey', standardText: null }),
			stored({})
		],
		'fr'
	);

	it('lists every key with the fallback text beside the translation', () => {
		expect(
			rows.map(({ key, standardText, referenceText, override, status }) => ({
				key,
				standardText,
				referenceText,
				override,
				status
			}))
		).toEqual([
			{
				key: 'nav.home',
				standardText: 'Home',
				referenceText: 'ホーム',
				override: 'Accueil',
				status: 'active'
			},
			{
				key: 'nav.count',
				standardText: '{count} rows',
				referenceText: '{count} 件',
				override: 'lignes',
				status: 'placeholderMismatch'
			},
			{
				key: 'only.en',
				standardText: 'Only here',
				referenceText: 'Only here',
				override: null,
				status: 'standard'
			},
			{
				key: 'old.key',
				standardText: null,
				referenceText: null,
				override: 'vieux',
				status: 'missingKey'
			}
		]);
	});

	it('for a standard language the text to read is the standard text', () => {
		for (const row of buildEditorRows(withFrench, [stored({})], 'ja')) {
			expect(row.referenceText).toBe(row.standardText);
		}
	});

	it('counts and filters what is not translated: no text, or one that is not served', () => {
		expect(rows.filter(isUntranslated).map((row) => row.key)).toEqual(['nav.count', 'only.en']);
		expect(countEditorRows(rows)).toEqual({ all: 4, untranslated: 2, changed: 3, attention: 2 });
		expect(filterEditorRows(rows, 'untranslated', '').map((row) => row.key)).toEqual([
			'nav.count',
			'only.en'
		]);
		// The search reads the fallback text, not the base locale's.
		expect(filterEditorRows(rows, 'all', 'ホーム').map((row) => row.key)).toEqual(['nav.home']);
		expect(filterEditorRows(rows, 'all', 'rows')).toEqual([]);
		expect(filterEditorRows(rows, 'untranslated', '件').map((row) => row.key)).toEqual([
			'nav.count'
		]);
	});
});
