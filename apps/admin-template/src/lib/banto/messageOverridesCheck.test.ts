import { describe, expect, it } from 'vitest';
import {
	MAX_OVERRIDE_TEXT_CHARS,
	checkOverrides,
	countChars,
	isWellFormedLocale,
	placeholderNames,
	problemOf,
	type MessageOverrideRules
} from './messageOverridesCheck';

/**
 * The same rules as the server's `MessageOverridesService::check`
 * (`crates/banto-admin-services/src/message_overrides.rs`): one problem per
 * entry, the first that applies, named by the server's `code()`.
 */
const rules: MessageOverrideRules = {
	placeholders: new Map([
		['plain', []],
		['greeting', ['count', 'name']],
		['messageOverrides.nav', []]
	]),
	acceptedLocales: ['en', 'ja'],
	excludedPrefixes: ['messageOverrides.']
};
const entry = (text: string, key = 'plain', locale = 'ja') => ({ locale, key, text });
const code = (text: string, key?: string, locale?: string) =>
	problemOf(entry(text, key, locale), rules)?.code ?? null;

describe('placeholderNames', () => {
	it('reads {name} with an ASCII name, once each, sorted', () => {
		expect(placeholderNames('{b} {a} {b} {_x1}')).toEqual(['_x1', 'a', 'b']);
	});

	it('leaves out what the server does not read as a placeholder', () => {
		expect(placeholderNames('{1a} {} { a } {a-b} {名前} {a')).toEqual([]);
		// The brace of a failed start does not hide the next one.
		expect(placeholderNames('{{a}}')).toEqual(['a']);
	});
});

describe('isWellFormedLocale', () => {
	it.each(['ja', 'en', 'pt-BR', 'zh-Hans', 'de-CH-1996'])('accepts %s', (locale) => {
		expect(isWellFormedLocale(locale)).toBe(true);
	});

	it.each([
		'',
		'j',
		'ja_JP',
		'ja-',
		'1a',
		'ja-toolongsubtag',
		'abcdefghi',
		`aa${'-bbbbbbbb'.repeat(4)}`
	])('refuses %s', (locale) => {
		expect(isWellFormedLocale(locale)).toBe(false);
	});
});

describe('countChars', () => {
	it('counts code points: a surrogate pair is one character', () => {
		expect(countChars('a😀𠮷')).toBe(3);
		expect('a😀𠮷'.length).toBe(5);
	});
});

describe('problemOf', () => {
	it('accepts a text with the same placeholders, in any order and number', () => {
		expect(code('こんにちは')).toBeNull();
		expect(code('{name} {count} {name}', 'greeting')).toBeNull();
	});

	it('names each problem with the word of the server', () => {
		expect(code('x', 'plain', 'ja_JP')).toBe('malformed_locale');
		expect(code('x', 'plain', 'fr')).toBe('locale_not_accepted');
		expect(code('x', 'gone')).toBe('unknown_key');
		expect(code('x', 'messageOverrides.nav')).toBe('excluded_key');
		expect(code('')).toBe('empty_text');
		expect(code('x\0y')).toBe('invalid_character');
		expect(code('{name}', 'greeting')).toBe('placeholder_mismatch');
	});

	it('accepts any well-formed locale when the list is null', () => {
		const open = { ...rules, acceptedLocales: null };
		expect(problemOf(entry('x', 'plain', 'zh-Hans'), open)).toBeNull();
		expect(problemOf(entry('x', 'plain', 'zh_Hans'), open)?.code).toBe('malformed_locale');
	});

	it('takes a text of only white space as empty, by the set Rust trims', () => {
		// NEL (U+0085) is white space for Rust, not for JS `trim`.
		expect(code(' \t\r\n\u0085 　 ')).toBe('empty_text');
		// A zero-width no-break space (U+FEFF) is the other way round: JS trims it, Rust does not.
		expect(code('﻿')).toBeNull();
	});

	it('limits the length in code points, not UTF-16 units', () => {
		expect(code('😀'.repeat(MAX_OVERRIDE_TEXT_CHARS))).toBeNull();
		expect(code('😀'.repeat(MAX_OVERRIDE_TEXT_CHARS + 1))).toBe('text_too_long');
		expect(code('a'.repeat(MAX_OVERRIDE_TEXT_CHARS + 1))).toBe('text_too_long');
	});

	it('lists the missing and the extra placeholder names', () => {
		expect(problemOf(entry('{name} {total} {extra}', 'greeting'), rules)).toEqual({
			code: 'placeholder_mismatch',
			missing: ['count'],
			extra: ['extra', 'total']
		});
		expect(problemOf(entry('{name}', 'plain'), rules)).toEqual({
			code: 'placeholder_mismatch',
			missing: [],
			extra: ['name']
		});
	});

	it('reports the first problem in the order of the server', () => {
		// Unknown key before an empty text; too long before a NUL; a NUL before the placeholders.
		expect(code('', 'gone')).toBe('unknown_key');
		expect(code(`\0${'a'.repeat(MAX_OVERRIDE_TEXT_CHARS)}`)).toBe('text_too_long');
		expect(code('\0', 'greeting')).toBe('invalid_character');
	});
});

describe('checkOverrides', () => {
	it('checks many entries and keeps their place in the list', () => {
		const issues = checkOverrides(
			[entry('ok'), entry(''), entry('{name}', 'greeting'), entry('ok', 'plain', 'en')],
			rules
		);
		expect(issues.map((issue) => [issue.index, issue.key, issue.problem.code])).toEqual([
			[1, 'plain', 'empty_text'],
			[2, 'greeting', 'placeholder_mismatch']
		]);
	});

	it('refuses the second entry of the same locale and key, unless it has a problem of its own', () => {
		const issues = checkOverrides(
			[entry('a'), entry('b'), entry(''), entry('c', 'plain', 'en')],
			rules
		);
		expect(issues.map((issue) => [issue.index, issue.problem.code])).toEqual([
			[1, 'duplicate'],
			[2, 'empty_text']
		]);
	});

	it('does not count a refused entry as the first of a pair', () => {
		const issues = checkOverrides([entry(''), entry('a')], rules);
		expect(issues.map((issue) => [issue.index, issue.problem.code])).toEqual([[0, 'empty_text']]);
	});
});
