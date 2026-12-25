/**
 * Character encoding of a CSV file selected for import (spec M15, Issue #1327).
 * UTF-8 first (the BOM is dropped), then Shift_JIS (CP932): what Excel on
 * Japanese Windows writes for "CSV (comma delimited)". Anything else is
 * rejected rather than imported garbled.
 *
 * Limitation: a short Shift_JIS file whose only non-ASCII text is half-width
 * kana can also be valid UTF-8, and is then read as UTF-8 (nothing is guessed).
 */

export type CsvEncoding = 'utf-8' | 'shift_jis';

export interface DecodedCsv {
	text: string;
	encoding: CsvEncoding;
}

/** `null` when `bytes` is not a text file in one of the supported encodings. */
export function decodeCsvBytes(bytes: Uint8Array): DecodedCsv | null {
	// A UTF-16 BOM (either byte order). Checked first so it never reaches a fallback.
	if ((bytes[0] === 0xff && bytes[1] === 0xfe) || (bytes[0] === 0xfe && bytes[1] === 0xff)) {
		return null;
	}
	for (const encoding of ['utf-8', 'shift_jis'] as const) {
		let text: string;
		try {
			// `ignoreBOM` is left false, so a UTF-8 BOM is not part of the text.
			text = new TextDecoder(encoding, { fatal: true }).decode(bytes);
		} catch {
			continue;
		}
		// NUL decodes fine but no text CSV has it: UTF-16 without a BOM, or a binary file.
		return text.includes('\0') ? null : { text, encoding };
	}
	return null;
}
