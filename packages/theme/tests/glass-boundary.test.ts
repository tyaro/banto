/**
 * glass preset boundary (#1092 review, P3): the tokens of the preset axis are
 * declared on :root only, so a nested data-theme does not re-derive them. A
 * Standard preview in a glass shell would inherit the blur; glass puts them
 * back on the boundary element. Own file so that the asset which owns
 * banto-glass.css owns this test (control-room.test.ts does not read it).
 */
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const glass = readFileSync(new URL('../src/css/banto-glass.css', import.meta.url), 'utf8');
const base = readFileSync(new URL('../src/css/banto.css', import.meta.url), 'utf8');

function block(source: string, selector: string): string {
	const start = source.indexOf(`\n${selector} {`);
	if (start < 0) throw new Error(`css: no rule "${selector}"`);
	const open = source.indexOf('{', start);
	return source.slice(open + 1, source.indexOf('\n}', open));
}

function raw(rules: string, name: string): string {
	const m = new RegExp(`${name}:\\s*([^;]+);`).exec(rules);
	if (!m) throw new Error(`css: no ${name}`);
	return m[1].replace(/\s+/g, ' ').trim();
}

describe('glass: a nested preset gets the preset-axis tokens back', () => {
	const own = "[data-banto-preset='glass']";
	const reset = block(glass, `:where(${own}) [data-banto-preset]:where(:not(${own}))`);
	const root = block(base, ':root');

	it('with the values of banto.css :root', () => {
		for (const name of ['--banto-backdrop', '--banto-bg-image']) {
			expect(raw(root, name)).toBe('none');
			expect(raw(reset, name)).toBe(raw(root, name));
		}
	});

	it('and nothing else (the role colours are the nested data-theme’s job)', () => {
		expect(reset.match(/--banto-[\w-]+:/g)).toEqual(['--banto-backdrop:', '--banto-bg-image:']);
	});
});
