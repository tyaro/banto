/**
 * The check of a comment's text, the same as the server's
 * (`banto_comments::checked_body`): line ends become LF, outer whitespace
 * goes, then the rules apply to what would be stored.
 */

/** Mirrors `banto_comments::MAX_COMMENT_CHARS`. */
export const MAX_COMMENT_CHARS = 2000;

export type BodyProblem = 'empty' | 'tooLong' | 'invalidChar';

export interface BodyCheck {
	/** What would be stored. */
	body: string;
	/** Its length in characters (code points). */
	length: number;
	problem: BodyProblem | null;
}

// Rust's `str::trim` removes Unicode White_Space. JS's `trim` is another set
// (it removes U+FEFF and keeps U+0085), so the set is spelled out.
const WHITE_SPACE = new Set([
	0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x20, 0x85, 0xa0, 0x1680, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000
]);

function isWhiteSpace(code: number): boolean {
	return WHITE_SPACE.has(code) || (code >= 0x2000 && code <= 0x200a);
}

/** The text as the server would store it. */
export function normalizeBody(raw: string): string {
	const unified = raw.replace(/\r\n?/g, '\n');
	let start = 0;
	let end = unified.length;
	while (start < end && isWhiteSpace(unified.charCodeAt(start))) start++;
	while (end > start && isWhiteSpace(unified.charCodeAt(end - 1))) end--;
	return unified.slice(start, end);
}

/** Characters as Rust's `chars().count()` has them: a surrogate pair is one. */
export function countChars(text: string): number {
	let count = 0;
	for (const _ of text) count++;
	return count;
}

// Rust's `char::is_control` (category Cc) without LF and TAB. A lone
// surrogate is refused too: it cannot be sent as JSON the server accepts.
function hasRefusedChar(text: string): boolean {
	for (const char of text) {
		const code = char.codePointAt(0) ?? 0;
		if (code < 0x20 ? code !== 0x0a && code !== 0x09 : code >= 0x7f && code <= 0x9f) return true;
		if (code >= 0xd800 && code <= 0xdfff) return true;
	}
	return false;
}

export function checkBody(raw: string, maxLength: number = MAX_COMMENT_CHARS): BodyCheck {
	const body = normalizeBody(raw);
	const length = countChars(body);
	let problem: BodyProblem | null = null;
	if (length === 0) problem = 'empty';
	else if (length > maxLength) problem = 'tooLong';
	else if (hasRefusedChar(body)) problem = 'invalidChar';
	return { body, length, problem };
}
