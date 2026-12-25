/**
 * `@banto/theme`'s `banto.css` with its relative `@import`s expanded in place, for specs that
 * inline the stylesheet (`setContent` / a throwaway bundle has no base URL to resolve them
 * against). Every import is followed, so a preset that scaffold removed (#1379) needs no change
 * in the specs.
 */
import { readFileSync } from 'node:fs';

const cssDir = new URL('../../packages/theme/src/css/', import.meta.url);
const read = (file: string): string => readFileSync(new URL(file, cssDir), 'utf8');

export function bantoCss(): string {
	return read('banto.css').replace(/@import '\.\/([\w-]+\.css)';/g, (_, file: string) =>
		read(file)
	);
}
