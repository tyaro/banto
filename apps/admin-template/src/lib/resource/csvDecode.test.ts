/**
 * Character encoding of an imported CSV (Issue #1327). The Shift_JIS inputs are
 * literal CP932 bytes, as Excel on Japanese Windows writes them.
 */
import { describe, expect, it } from 'vitest';
import { decodeCsvBytes } from './csvDecode';

const utf8 = (text: string) => new TextEncoder().encode(text);
const bytes = (hex: string) =>
	Uint8Array.from(hex.replaceAll(' ', '').match(/../g) ?? [], (byte) => parseInt(byte, 16));

describe('decodeCsvBytes', () => {
	it('reads UTF-8', () => {
		expect(decodeCsvBytes(utf8('name\n商品〜①髙'))).toEqual({
			text: 'name\n商品〜①髙',
			encoding: 'utf-8'
		});
	});

	it('drops the BOM of UTF-8', () => {
		expect(decodeCsvBytes(utf8('\uFEFFname\n商品'))).toEqual({
			text: 'name\n商品',
			encoding: 'utf-8'
		});
	});

	it('reads Shift_JIS, including the CP932 extensions', () => {
		// 商品名 CRLF, then ～ (0x8160) ① (NEC row 13) 髙 (IBM extension) ﾊﾟ.
		const input = bytes('8fa4 9569 96bc 0d0a 8160 8740 fbfc cadf');
		expect(decodeCsvBytes(input)).toEqual({
			text: '商品名\r\n\uFF5E①髙ﾊﾟ',
			encoding: 'shift_jis'
		});
	});

	it('reads half-width kana that happens to be valid UTF-8 as UTF-8 (known limit)', () => {
		// Shift_JIS ﾂｩ, which is also UTF-8 ©.
		expect(decodeCsvBytes(bytes('c2a9'))).toEqual({ text: '©', encoding: 'utf-8' });
	});

	it.each([
		['UTF-16 LE with a BOM', bytes('fffe 6e00 6100')],
		['UTF-16 BE with a BOM', bytes('feff 006e 0061')],
		['UTF-16 LE without a BOM', bytes('6e00 6100')],
		['a lead byte with no trail byte', bytes('6e61 0a 81')],
		['bytes used by neither encoding', bytes('fdfeff')]
	])('rejects %s', (_label, input) => {
		expect(decodeCsvBytes(input)).toBeNull();
	});

	it('reads an empty file as empty text', () => {
		expect(decodeCsvBytes(new Uint8Array())).toEqual({ text: '', encoding: 'utf-8' });
	});
});
