import { describe, expect, it } from 'vitest';
import { MAX_COMMENT_CHARS, checkBody, countChars, normalizeBody } from '../src/core/body';

describe('normalizeBody', () => {
	it('turns every line end into LF and keeps inner line breaks', () => {
		expect(normalizeBody('a\r\nb\rc\n\nd')).toBe('a\nb\nc\n\nd');
	});

	it("removes the outer whitespace Rust's trim removes", () => {
		expect(normalizeBody(' \t\n\u3000\u00a0\u0085a b\u2003\u2028\r\n')).toBe('a b');
	});

	it('keeps U+FEFF, which Rust does not count as whitespace', () => {
		expect(normalizeBody('\ufeffa\ufeff')).toBe('\ufeffa\ufeff');
	});
});

describe('countChars', () => {
	it('counts a surrogate pair as one character', () => {
		expect(countChars('a😀𠮷')).toBe(3);
		expect('a😀𠮷'.length).toBe(5);
	});
});

describe('checkBody', () => {
	it('refuses an empty text and one of whitespace only', () => {
		expect(checkBody('').problem).toBe('empty');
		expect(checkBody(' \n\u3000\r\n').problem).toBe('empty');
	});

	it('answers the text as it would be stored', () => {
		expect(checkBody('  a\r\nb  ')).toEqual({ body: 'a\nb', length: 3, problem: null });
	});

	it('counts the limit in characters, after the trim', () => {
		expect(MAX_COMMENT_CHARS).toBe(2000);
		expect(checkBody(`  ${'😀'.repeat(2000)}\n`).problem).toBeNull();
		expect(checkBody('😀'.repeat(2001)).problem).toBe('tooLong');
		expect(checkBody('abcd', 3).problem).toBe('tooLong');
		// CRLF is one character once unified.
		expect(checkBody('a\r\nb', 3).problem).toBeNull();
	});

	it('refuses control characters but LF and TAB', () => {
		expect(checkBody('a\tb\nc').problem).toBeNull();
		expect(checkBody('a\u0000b').problem).toBe('invalidChar');
		expect(checkBody('a\u001bb').problem).toBe('invalidChar');
		expect(checkBody('a\u007fb').problem).toBe('invalidChar');
		expect(checkBody('a\u0085b').problem).toBe('invalidChar');
	});

	it('refuses a lone surrogate', () => {
		expect(checkBody('a\ud83db').problem).toBe('invalidChar');
	});
});
