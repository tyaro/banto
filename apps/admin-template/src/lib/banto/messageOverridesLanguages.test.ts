import { describe, expect, it } from 'vitest';
import {
	MAX_LANGUAGE_NAME_CHARS,
	MAX_MESSAGE_LANGUAGES,
	canonicalLanguageCode,
	checkLanguageSettings,
	checkNewLanguage,
	languageNameProblem,
	matchLanguageCode,
	untranslatedCount
} from './messageOverridesLanguages';

/**
 * The same cases as the server's tests of `canonical_language_code` and
 * `clean_name` (`crates/banto-admin-services/src/message_overrides/tests`):
 * the screen must refuse what the server refuses, for the same reason.
 */
const context = { standardLocales: ['en', 'ja'], existingCodes: ['fr'] };
const input = { code: 'de', name: 'Deutsch', fallbackLocale: 'en' };
const code = (value: string) => canonicalLanguageCode(value);

describe('canonicalLanguageCode', () => {
	it('puts a language, a script and a region into the canonical case', () => {
		expect(code('fr')).toEqual({ code: 'fr', problem: null });
		expect(code('FR')).toEqual({ code: 'fr', problem: null });
		expect(code('zh-hans')).toEqual({ code: 'zh-Hans', problem: null });
		expect(code('PT-br')).toEqual({ code: 'pt-BR', problem: null });
		expect(code('zh-HANT-tw')).toEqual({ code: 'zh-Hant-TW', problem: null });
		expect(code('es-419')).toEqual({ code: 'es-419', problem: null });
		expect(code('fil')).toEqual({ code: 'fil', problem: null });
	});

	it('refuses every other shape', () => {
		for (const value of [
			'',
			'f',
			'fren',
			'f1',
			'fr_FR',
			' fr',
			'fr-',
			'fr--FR',
			'fr-FR-FR',
			'fr-FR-Latn',
			'fr-Latn-Latn',
			'fr-1',
			'fr-12',
			'fr-1234',
			'de-1996',
			'de-DE-1996',
			'en-u-ca-gregory',
			'x-private',
			'en-x-private',
			'und',
			'mul',
			'zxx-Latn',
			'ｆｒ'
		]) {
			expect(code(value), value).toEqual({ code: null, problem: 'malformed_code' });
		}
	});

	it('refuses a language written right to left: by its script, else as the browser expects it', () => {
		for (const value of [
			'ar',
			'he',
			'fa',
			'ur',
			'ar-EG',
			'uz-Arab',
			'pa-PK',
			'az-IR',
			'dv',
			'yi'
		]) {
			expect(code(value), value).toEqual({ code: null, problem: 'right_to_left' });
		}
		// The script decides where it is written; a region can turn a language either way.
		for (const value of ['ar-Latn', 'uz', 'pa', 'pa-IN', 'az', 'sd-IN', 'ku']) {
			expect(code(value).problem, value).toBeNull();
		}
	});
});

describe('languageNameProblem', () => {
	it('takes a name of up to 60 characters, counted after trimming and by code point', () => {
		expect(languageNameProblem('Français')).toBeNull();
		expect(languageNameProblem(`  ${'あ'.repeat(MAX_LANGUAGE_NAME_CHARS)}  `)).toBeNull();
		expect(languageNameProblem('😀'.repeat(MAX_LANGUAGE_NAME_CHARS))).toBeNull();
		expect(languageNameProblem('a'.repeat(MAX_LANGUAGE_NAME_CHARS + 1))).toBe('name_too_long');
	});

	it('refuses an empty name and one with a control character or a line break', () => {
		expect(languageNameProblem('')).toBe('empty_name');
		expect(languageNameProblem(' \t　')).toBe('empty_name');
		for (const name of ['a\nb', 'a\tb', 'a\u0000b', 'a\u007fb', 'a\u0085b', 'a b', 'a b']) {
			expect(languageNameProblem(name), JSON.stringify(name)).toBe('invalid_name_character');
		}
		// Not control characters: they are shown as plain text.
		expect(languageNameProblem('<b>Français</b> & co')).toBeNull();
	});
});

describe('checkNewLanguage', () => {
	const problems = (over: Partial<typeof input>, ctx = context) =>
		checkNewLanguage({ ...input, ...over }, ctx);

	it('passes a language the server would take', () => {
		expect(problems({})).toEqual([]);
		expect(problems({ code: 'zh-hans', name: '简体中文', fallbackLocale: 'ja' })).toEqual([]);
	});

	it('names the field and the reason of each problem', () => {
		expect(problems({ code: 'french' })).toEqual([{ field: 'code', code: 'malformed_code' }]);
		expect(problems({ code: 'ar' })).toEqual([{ field: 'code', code: 'right_to_left' }]);
		expect(problems({ name: ' ' })).toEqual([{ field: 'name', code: 'empty_name' }]);
		expect(problems({ fallbackLocale: 'fr' })).toEqual([
			{ field: 'fallbackLocale', code: 'unknown_fallback' }
		]);
		expect(problems({ code: '', name: '', fallbackLocale: '' })).toEqual([
			{ field: 'code', code: 'malformed_code' },
			{ field: 'name', code: 'empty_name' },
			{ field: 'fallbackLocale', code: 'unknown_fallback' }
		]);
	});

	it('refuses a standard language, in any case', () => {
		expect(problems({ code: 'JA' })).toEqual([{ field: 'code', code: 'standard_language' }]);
		expect(
			problems({ code: 'pt-BR' }, { standardLocales: ['en', 'pt-br'], existingCodes: [] })
		).toEqual([{ field: 'code', code: 'standard_language' }]);
	});

	it('refuses a language that is already there, compared in the canonical case', () => {
		expect(problems({ code: 'FR' })).toEqual([{ field: 'code', code: 'already_exists' }]);
		expect(problems({ code: 'fr-CA' })).toEqual([]);
	});

	it('refuses the 21st language', () => {
		const codes = (count: number) =>
			Array.from({ length: count }, (_, index) => `a${String.fromCharCode(97 + index)}`);
		const at = (count: number) => ({ standardLocales: ['en', 'ja'], existingCodes: codes(count) });
		expect(problems({}, at(MAX_MESSAGE_LANGUAGES - 1))).toEqual([]);
		expect(problems({}, at(MAX_MESSAGE_LANGUAGES))).toEqual([{ field: 'code', code: 'too_many' }]);
	});
});

describe('checkLanguageSettings', () => {
	it('checks the name and the fallback language of a change', () => {
		const standard = { standardLocales: ['en', 'ja'] };
		expect(checkLanguageSettings({ name: 'Français', fallbackLocale: 'ja' }, standard)).toEqual([]);
		expect(checkLanguageSettings({ name: 'a\nb', fallbackLocale: 'fr' }, standard)).toEqual([
			{ field: 'name', code: 'invalid_name_character' },
			{ field: 'fallbackLocale', code: 'unknown_fallback' }
		]);
	});
});

describe('untranslatedCount', () => {
	it('is what is left to translate, never below 0', () => {
		expect(untranslatedCount({ translated: 3, translatable: 10 })).toBe(7);
		expect(untranslatedCount({ translated: 10, translatable: 10 })).toBe(0);
		// A stored text of a key that became excluded can make the count run over.
		expect(untranslatedCount({ translated: 11, translatable: 10 })).toBe(0);
	});
});

describe('matchLanguageCode', () => {
	it('finds the code of a `?locale=` among the languages on offer, in any case', () => {
		const codes = ['en', 'ja', 'fr', 'zh-Hans'];
		expect(matchLanguageCode('fr', codes)).toBe('fr');
		expect(matchLanguageCode('ZH-hans', codes)).toBe('zh-Hans');
		expect(matchLanguageCode('de', codes)).toBeNull();
		expect(matchLanguageCode('', codes)).toBeNull();
		expect(matchLanguageCode(null, codes)).toBeNull();
	});
});
