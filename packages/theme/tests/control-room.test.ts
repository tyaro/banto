/**
 * control-room preset (Issue #1000): the colours of banto-control-room.css
 * keep the contrast the dark theme promises, the preset is dark whatever
 * `data-theme` says, and its default corners are variant B.
 */
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { isThemePreset } from '../src/index';

const css = readFileSync(new URL('../src/css/banto-control-room.css', import.meta.url), 'utf8');
const base = readFileSync(new URL('../src/css/banto.css', import.meta.url), 'utf8');

function block(source: string, selector: string): string {
	const start = source.indexOf(`\n${selector} {`);
	if (start < 0) throw new Error(`css: no rule "${selector}"`);
	const open = source.indexOf('{', start);
	return source.slice(open + 1, source.indexOf('\n}', open));
}

const PRESET = block(css, ":is(:root, [data-theme])[data-banto-preset='control-room']");
const DARK = block(base, "[data-theme='dark']");

function raw(rules: string, name: string): string {
	const m = new RegExp(`${name}:\\s*([^;]+);`).exec(rules);
	if (!m) throw new Error(`css: no ${name}`);
	return m[1].replace(/\s+/g, ' ').trim();
}

/** A hue written as a number, `var(--x)` or `calc(var(--x) +/- n)`, resolved inside the preset block. */
function hue(expr: string): number {
	const e = expr.trim();
	if (/^-?[\d.]+$/.test(e)) return Number(e);
	const v = /^var\((--[\w-]+)\)$/.exec(e);
	if (v) return hue(raw(PRESET, v[1]));
	const c = /^calc\(var\((--[\w-]+)\) ([+-]) ([\d.]+)\)$/.exec(e);
	if (c) return hue(raw(PRESET, c[1])) + (c[2] === '+' ? 1 : -1) * Number(c[3]);
	throw new Error(`css: cannot read the hue "${expr}"`);
}

interface Lch {
	l: number;
	c: number;
	h: number;
}

function lch(value: string, fallbackHue = 0): Lch {
	const m = /^oklch\(\s*([\d.]+) ([\d.]+) (.+)\)$/.exec(value);
	if (!m) throw new Error(`css: not an oklch colour: ${value}`);
	const h = m[3].trim();
	return {
		l: Number(m[1]),
		c: Number(m[2]),
		h: h.includes('--banto-brand-hue') ? fallbackHue : hue(h)
	};
}

/** Relative luminance (WCAG) of an OKLCH colour, clipped to sRGB. */
function luminance({ l, c, h }: Lch): number {
	const a = c * Math.cos((h * Math.PI) / 180);
	const b = c * Math.sin((h * Math.PI) / 180);
	const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3;
	const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3;
	const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3;
	const clip = (x: number) => Math.min(1, Math.max(0, x));
	const r = clip(4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_);
	const g = clip(-1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_);
	const bl = clip(-0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_);
	return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
}

function contrast(a: Lch, b: Lch): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

const token = (name: string) => lch(raw(PRESET, `--banto-${name}`));
const step = (n: number) => token(`neutral-${n}`);

/** bg / surface / subtle / raised (= overlay) / hover: every ground text can sit on. */
const GROUNDS = [1, 2, 3, 4, 5];

describe('control-room: contrast on the navy surfaces', () => {
	it.each(GROUNDS)('text and muted text are >= 4.5:1 on step %i', (n) => {
		expect(contrast(step(12), step(n))).toBeGreaterThanOrEqual(4.5);
		expect(contrast(step(11), step(n))).toBeGreaterThanOrEqual(4.5);
	});

	it.each(GROUNDS)('the cyan text colours are >= 4.5:1 on step %i', (n) => {
		for (const name of ['primary', 'primary-hover', 'primary-text', 'control-room-accent'])
			expect(contrast(token(name), step(n))).toBeGreaterThanOrEqual(4.5);
	});

	it('the title plate and the selected / primary control keep 4.5:1 for their text', () => {
		expect(
			contrast(token('control-room-plate-text'), token('control-room-plate'))
		).toBeGreaterThanOrEqual(4.5);
		for (const bg of ['control-room-active-bg', 'control-room-active-bg-hover'])
			expect(contrast(token('control-room-active-text'), token(bg))).toBeGreaterThanOrEqual(4.5);
	});

	it('the dark text of the bright primary solid keeps 4.5:1 (--banto-on-solid = step 1)', () => {
		expect(contrast(step(1), token('primary'))).toBeGreaterThanOrEqual(4.5);
		expect(contrast(step(1), token('primary-hover'))).toBeGreaterThanOrEqual(4.5);
	});

	it.each(GROUNDS)('the focus ring, input border and neutral fill are >= 3:1 on step %i', (n) => {
		expect(contrast(token('control-room-accent'), step(n))).toBeGreaterThanOrEqual(3);
		// --banto-border-strong = step 9, --banto-neutral-fill = step 10 (banto.css)
		expect(contrast(step(9), step(n))).toBeGreaterThanOrEqual(3);
		expect(contrast(step(10), step(n))).toBeGreaterThanOrEqual(3);
	});

	it('the selected control stands out from the surfaces by its cyan edge (>= 3:1 on its own fill)', () => {
		expect(
			contrast(token('control-room-accent'), token('control-room-active-bg'))
		).toBeGreaterThanOrEqual(3);
	});

	// The state colours, tints and fills are the dark theme's (contrast.test.ts
	// checks them on the dark surfaces). They carry over as long as these
	// surfaces are no brighter and the text steps no darker than the dark ones.
	it('surfaces are no brighter, text steps no darker, than the dark theme', () => {
		const dark = (n: number) => lch(raw(DARK, `--banto-neutral-${n}`), 258);
		for (const n of GROUNDS)
			expect(luminance(step(n))).toBeLessThanOrEqual(luminance(dark(n)) + 0.002);
		for (const n of [11, 12]) expect(luminance(step(n))).toBeGreaterThanOrEqual(luminance(dark(n)));
	});
});

describe('control-room: public title plate classes', () => {
	const rules = [...css.matchAll(/^([^\n{}@/*\s][^{}]*?)\{/gm)].map((x) => x[1].trim());

	it('defines .banto-title-plate, --rule and __text', () => {
		for (const cls of [
			'.banto-title-plate',
			'.banto-title-plate--rule',
			'.banto-title-plate__text'
		])
			expect(css).toContain(cls);
	});

	it('every plate rule is scoped to the control-room preset (inert elsewhere)', () => {
		const plate = rules.filter((r) => r.includes('banto-title-plate'));
		expect(plate.length).toBeGreaterThanOrEqual(3);
		for (const r of plate) expect(r.startsWith("[data-banto-preset='control-room']")).toBe(true);
	});

	it('the other presets and the base define no plate class', () => {
		expect(base).not.toContain('banto-title-plate');
		expect(
			readFileSync(new URL('../src/css/banto-glass.css', import.meta.url), 'utf8')
		).not.toContain('banto-title-plate');
	});
});

// A nested element with another preset ends this one: every descendant rule
// (also the ones inside @media) closes its subject with the boundary, written
// with :where() so the specificity stays that of "[preset] .class".
describe('control-room: a nested preset is a boundary', () => {
	const OWN = "[data-banto-preset='control-room']";
	const OTHER = `${OWN} [data-banto-preset]:not(${OWN})`;
	const BOUNDARY = `:not(:where(${OTHER}, ${OTHER} *))`;
	const flat = (s: string) =>
		s.replace(/\s+/g, ' ').replace(/\( /g, '(').replace(/ \)/g, ')').trim();
	const selectors = [...css.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{};]+)\{/g)]
		.map((x) => flat(x[1]))
		.filter((s) => s.includes(OWN) && !s.startsWith(':is(:root'));

	it('covers every rule that matches through an ancestor with the preset', () => {
		expect(selectors.length).toBe(14);
		for (const s of selectors) {
			expect(s.startsWith(`${OWN} .`)).toBe(true);
			expect(s.replace(/::[a-z-]+$/, '').endsWith(BOUNDARY)).toBe(true);
			// one boundary, and nothing else that would raise the specificity
			expect(s.split(BOUNDARY).length).toBe(2);
		}
	});

	it('the glass grid opt-out stops at the same boundary', () => {
		const glass = readFileSync(new URL('../src/css/banto-glass.css', import.meta.url), 'utf8');
		const own = "[data-banto-preset='glass']";
		const other = `${own} [data-banto-preset]:not(${own})`;
		const grid = [...glass.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{};]+)\{/g)]
			.map((x) => flat(x[1]))
			.filter((s) => s.includes('.banto-grid'));
		expect(grid).toEqual([
			`${own} .banto-grid:not(:where(${other}, ${other} *))`,
			`[data-theme='dark']${own} .banto-grid:not(:where(${other}, ${other} *))`
		]);
	});
});

// The tokens of the preset axis are declared on :root only, so a nested
// data-theme does not re-derive them: glass puts them back on the boundary
// element (#1092 review, P3). One attribute of specificity, like [data-theme].
describe('glass: a nested preset gets the preset-axis tokens back', () => {
	const glass = readFileSync(new URL('../src/css/banto-glass.css', import.meta.url), 'utf8');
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

	it('control-room needs no such rule: it sets both on its own element', () => {
		expect(raw(PRESET, '--banto-backdrop')).toBe('none');
		expect(raw(PRESET, '--banto-bg-image')).toBe('none');
	});
});

describe('control-room: always dark, corners B by default', () => {
	it('banto.css lists the preset on its dark block and on color-scheme', () => {
		expect(base).toContain("\n[data-banto-preset='control-room'],\n[data-theme='dark'] {");
		expect(base).toContain(
			"html[data-theme='dark'],\nhtml[data-banto-preset='control-room'] {\n\tcolor-scheme: dark;"
		);
		expect(raw(PRESET, 'color-scheme')).toBe('dark');
	});

	it('does not redefine the state colours (their meaning stays the dark theme’s)', () => {
		for (const name of ['danger', 'warning', 'caution', 'success', 'info'])
			expect(PRESET).not.toMatch(new RegExp(`--banto-${name}(-[a-z-]+)?:`));
	});

	it('surfaces are opaque: no backdrop, no page image, no transparent surface', () => {
		expect(raw(PRESET, '--banto-backdrop')).toBe('none');
		expect(raw(PRESET, '--banto-bg-image')).toBe('none');
		expect(PRESET).not.toMatch(/--banto-(surface[\w-]*|bg):/);
	});

	it('default corners are variant B (panels 12px, buttons and inputs 8px)', () => {
		expect(raw(PRESET, '--banto-radius-sm')).toBe('8px');
		expect(raw(PRESET, '--banto-radius-md')).toBe('8px');
		expect(raw(PRESET, '--banto-radius-lg')).toBe('12px');
	});

	it('isThemePreset accepts it', () => {
		expect(isThemePreset('control-room')).toBe(true);
		expect(isThemePreset('control_room')).toBe(false);
	});
});
