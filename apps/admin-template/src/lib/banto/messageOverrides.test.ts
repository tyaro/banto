/** The runtime half of the message overrides (ADR-0044 decision 2: a text is a plain string). */
import { afterEach, describe, expect, it } from 'vitest';
import {
	BUILD_FINGERPRINT,
	fillPlaceholders,
	hasMessageOverrides,
	overrideMessage,
	parseDelivery,
	setMessageOverrides
} from './messageOverrides';

const FP = 'a'.repeat(64);

afterEach(() => setMessageOverrides(null));

describe('fillPlaceholders', () => {
	it('fills the names the inputs have and leaves the others as written', () => {
		expect(fillPlaceholders('{count} of {total} ({count}) {nope}', { count: 2, total: 5 })).toBe(
			'2 of 5 (2) {nope}'
		);
		expect(fillPlaceholders('{a}', undefined)).toBe('{a}');
		expect(fillPlaceholders('no braces', { a: 1 })).toBe('no braces');
	});

	it('inserts values as they are: no second pass, no `$` patterns', () => {
		expect(fillPlaceholders('{a} {b}', { a: '{b}', b: "$& $1 $` $' $$" })).toBe(
			"{b} $& $1 $` $' $$"
		);
		expect(fillPlaceholders('<b>{a}</b>', { a: '<i>x</i>' })).toBe('<b><i>x</i></b>');
	});

	it('does not read names from the prototype', () => {
		expect(fillPlaceholders('{constructor} {toString} {__proto__} {hasOwnProperty}', {})).toBe(
			'{constructor} {toString} {__proto__} {hasOwnProperty}'
		);
		expect(fillPlaceholders('{constructor}', { constructor: 'own' })).toBe('own');
		expect(fillPlaceholders('{a}', Object.create({ a: 'inherited' }))).toBe('{a}');
	});

	it("only treats the server's placeholder syntax as one", () => {
		expect(fillPlaceholders('{ a } {1a} {a-b} {{a}} {}', { a: 'X', '1a': 'Y', 'a-b': 'Z' })).toBe(
			'{ a } {1a} {a-b} {X} {}'
		);
	});

	it('prints values like the compiled text does', () => {
		expect(fillPlaceholders('{a}|{b}|{c}', { a: undefined, b: null, c: 0 })).toBe(
			'undefined|null|0'
		);
	});
});

describe('overrideMessage', () => {
	it('answers nothing until overrides are set, then per locale and key', () => {
		expect(overrideMessage('common.save', 'ja')).toBeUndefined();
		expect(hasMessageOverrides()).toBe(false);
		setMessageOverrides({ ja: { 'common.save': '保管', 'rows.count': '全 {count} 件' } });
		expect(hasMessageOverrides()).toBe(true);
		expect(overrideMessage('common.save', 'ja')).toBe('保管');
		expect(overrideMessage('rows.count', 'ja', { count: 3 })).toBe('全 3 件');
		expect(overrideMessage('common.save', 'en')).toBeUndefined();
		expect(overrideMessage('common.cancel', 'ja')).toBeUndefined();
		setMessageOverrides(null);
		expect(overrideMessage('common.save', 'ja')).toBeUndefined();
	});

	it('an empty delivery means the standard texts', () => {
		setMessageOverrides({ ja: { a: 'x' } });
		setMessageOverrides({});
		expect(hasMessageOverrides()).toBe(false);
		setMessageOverrides({ ja: {} });
		expect(hasMessageOverrides()).toBe(false);
	});

	it('is not confused by keys and locales named like Object.prototype members', () => {
		setMessageOverrides({ ja: { a: 'x' } });
		for (const name of ['constructor', 'toString', '__proto__', 'hasOwnProperty', 'valueOf']) {
			expect(overrideMessage(name, 'ja')).toBeUndefined();
			expect(overrideMessage('a', name)).toBeUndefined();
		}
		const parsed = parseDelivery(
			JSON.parse(
				`{"fingerprint":"${FP}","overrides":{"__proto__":{"a":"p"},"ja":{"__proto__":"q","constructor":"c"}}}`
			)
		);
		setMessageOverrides(parsed?.overrides ?? null);
		expect(overrideMessage('constructor', 'ja')).toBe('c');
		expect(overrideMessage('__proto__', 'ja')).toBe('q');
		expect(overrideMessage('a', '__proto__')).toBe('p');
		expect(overrideMessage('a', 'ja')).toBeUndefined();
		expect(({} as Record<string, unknown>).a).toBeUndefined();
	});
});

describe('parseDelivery', () => {
	it("accepts the server's answer", () => {
		const delivery = { fingerprint: FP, overrides: { ja: { 'common.save': '保管' }, en: {} } };
		expect(parseDelivery(delivery)).toEqual(delivery);
		expect(parseDelivery({ fingerprint: FP, overrides: {} })).toEqual({
			fingerprint: FP,
			overrides: {}
		});
	});

	it.each([
		['null', null],
		['a string', 'x'],
		['an array', []],
		['no fingerprint', { overrides: {} }],
		['a fingerprint that is not 64 hex digits', { fingerprint: 'abc', overrides: {} }],
		['an uppercase fingerprint', { fingerprint: 'A'.repeat(64), overrides: {} }],
		['no overrides', { fingerprint: FP }],
		['overrides as an array', { fingerprint: FP, overrides: [] }],
		['a locale that is not an object', { fingerprint: FP, overrides: { ja: 'x' } }],
		['a locale that is an array', { fingerprint: FP, overrides: { ja: ['x'] } }],
		['a text that is not a string', { fingerprint: FP, overrides: { ja: { a: 1 } } }],
		['a text that is null', { fingerprint: FP, overrides: { ja: { a: null } } }]
	])('refuses %s', (_name, value) => {
		expect(parseDelivery(value)).toBeNull();
	});
});

it('a build without the plugin (Vitest) has no fingerprint', () => {
	expect(BUILD_FINGERPRINT).toBeNull();
});
