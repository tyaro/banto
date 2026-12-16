/**
 * The build half of the runtime message overrides (ADR-0044): the fingerprint
 * must equal the server's (`catalog_fingerprint` in
 * `crates/banto-admin-services/src/message_overrides.rs`), and a generated
 * module of an unexpected shape must fail instead of passing unhooked.
 */
import { mkdtempSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { afterEach, describe, expect, it } from 'vitest';
import {
	addOverrideHook,
	catalogFingerprint,
	FINGERPRINT_DEFINE,
	messageOverrides,
	overridableKeys,
	placeholderNames,
	readBaseCatalog
} from './messageOverrides.ts';

const APP = fileURLToPath(new URL('..', import.meta.url))
	.replaceAll('\\', '/')
	.replace(/\/$/, '');
const GENERATED = `${APP}/src/lib/paraglide/messages`;

/** What Paraglide 3.5 writes for a message without / with inputs (shortened doc comments). */
const PLAIN = `/* eslint-disable */
import { getLocale, experimentalStaticLocale } from '../runtime.js';

/** @typedef {import('../runtime.js').LocalizedString} LocalizedString */

const common_save1 = /** @type {((inputs?: {}, options?: { locale?: "en" | "ja" }) => LocalizedString)} */ ((inputs = {}, options = {}) => {
	void inputs;
	const locale = experimentalStaticLocale ?? options.locale ?? getLocale()
	if (locale === "ja") return /** @type {LocalizedString} */ ("保存")
	return /** @type {LocalizedString} */ ("Save")
});
export { common_save1 as "common.save" }`;
const WITH_INPUTS = `/* eslint-disable */
import { getLocale, experimentalStaticLocale } from '../runtime.js';

const rows_count2 = /** @type {((inputs: { count: NonNullable<unknown> }, options?: { locale?: "en" | "ja" }) => LocalizedString)} */ ((i, options = {}) => {
	const locale = experimentalStaticLocale ?? options.locale ?? getLocale()
	if (locale === "ja") return /** @type {LocalizedString} */ (\`\${i?.count} 件\`)
	return /** @type {LocalizedString} */ (\`\${i?.count} rows\`)
});
export { rows_count2 as "rows.count" }`;

const CATALOG = { 'common.save': 'Save', 'rows.count': '{count} rows', variants: [{}] };
const KEYS = new Set(overridableKeys(CATALOG));
const hook = (code: string) => addOverrideHook(code, 'x/common_save1.js', CATALOG, KEYS);

describe('catalogFingerprint', () => {
	it('equals the server for the shared example', () => {
		expect(
			catalogFingerprint({
				$schema: 'x',
				'b.two': '{count} of {total} ({count})',
				'a.one': 'Save',
				'c.three': '{ not } {1x} {_ok} {{inner}}',
				'a.zeta': 'Hello {name}'
			})
		).toBe('81433a1dcc7b173c66c6a0817967d8cab16275bb1494825b58143324ec2a4dec');
	});

	it('finds placeholders like the server: ASCII names, no leading digit, left to right', () => {
		expect(placeholderNames('{ not } {1x} {_ok} {{inner}}')).toEqual(['_ok', 'inner']);
		expect(placeholderNames('{b} {a} {b} {é} {a-b} {}')).toEqual(['a', 'b']);
		expect(placeholderNames('no braces')).toEqual([]);
	});

	it('leaves out `$` keys and values that are not strings', () => {
		const base = { a: 'x {n}', b: 'y' };
		const fingerprint = catalogFingerprint(base);
		expect(catalogFingerprint({ ...base, $schema: 's', c: [{ match: {} }], d: 1, e: null })).toBe(
			fingerprint
		);
		expect(catalogFingerprint({ ...base, c: 'z' })).not.toBe(fingerprint);
	});

	it('does not depend on the texts or the order of the file, only on keys and placeholder names', () => {
		const one = catalogFingerprint({ a: 'Hello {name}, {count}', b: 'Save' });
		expect(catalogFingerprint({ b: 'Store', a: '{count} for {name} ({name})' })).toBe(one);
		expect(catalogFingerprint({ a: 'Hello {name}', b: 'Save' })).not.toBe(one);
		expect(catalogFingerprint({ a: 'Hello {name}, {count}', c: 'Save' })).not.toBe(one);
	});

	it('sorts by code point, not by UTF-16 unit', () => {
		// U+FF5E sorts before U+1F600 by code point, after its surrogates by UTF-16 unit.
		expect(overridableKeys({ '\u{1F600}': 'a', '～': 'b', a: 'c' })).toEqual([
			'a',
			'～',
			'\u{1F600}'
		]);
		expect(placeholderNames('{b} {B} {_} {a1} {a}')).toEqual(['B', '_', 'a', 'a1', 'b']);
	});
});

describe('addOverrideHook', () => {
	it('adds the hook after the locale line and keeps the standard texts', () => {
		const result = hook(PLAIN);
		expect(result?.key).toBe('common.save');
		const code = result?.code ?? '';
		expect(
			code.startsWith(
				"import { overrideMessage as __bantoOverride } from '../../banto/messageOverrides.ts';\n"
			)
		).toBe(true);
		const lines = code.split('\n');
		const at = lines.findIndex((line) => line.includes('const locale = '));
		expect(lines[at + 1]).toBe(
			'\tconst custom = __bantoOverride("common.save", locale, undefined);'
		);
		expect(lines[at + 2]).toBe(
			'\tif (custom !== undefined) return /** @type {LocalizedString} */ (custom);'
		);
		expect(lines[at + 3]).toContain('("保存")');
		// Nothing of the original is lost.
		expect(code.replace(/^import[^\n]*\n/, '').replace(/\n\tconst custom[^\n]*\n[^\n]*/, '')).toBe(
			PLAIN
		);
	});

	it('passes the inputs of a message that has them', () => {
		expect(hook(WITH_INPUTS)?.code).toContain('__bantoOverride("rows.count", locale, i);');
	});

	it('leaves a message with variants alone', () => {
		expect(hook(PLAIN.replace('"common.save"', '"variants"'))).toBeNull();
	});

	it.each([
		['no locale line', PLAIN.replace('?? getLocale()', '?? currentLocale()')],
		['two locale lines', PLAIN.replace(/(\tconst locale[^\n]*\n)/, '$1$1')],
		[
			'another function head',
			PLAIN.replace('((inputs = {}, options = {}) => {', '((inputs, options) => {')
		],
		['another inputs name', WITH_INPUTS.replace('((i, options', '((input, options')],
		['no export line', PLAIN.replace(/export \{[^\n]*/, 'export default common_save1')],
		['two export lines', `${PLAIN}\nexport { common_save1 as "rows.count" }`],
		['a key the catalog does not have', PLAIN.replace('"common.save"', '"common.gone"')],
		['a `$` key', PLAIN.replace('"common.save"', '"$schema"')],
		['another declaration', PLAIN.replace('const common_save1 =', 'let common_save1 =')],
		['already hooked', PLAIN.replace('void inputs;', 'void __bantoOverride;')]
	])('fails for %s', (_name, code) => {
		expect(() =>
			addOverrideHook(code, 'x/common_save1.js', { ...CATALOG, $schema: 's' }, KEYS)
		).toThrow(/\[banto:message-overrides\] unexpected Paraglide output/);
	});

	// Reads about 1,750 small files: slow on a cold disk.
	it(
		'accepts every module the installed Paraglide generated for this app',
		{ timeout: 60_000 },
		() => {
			const { catalog } = readBaseCatalog(APP);
			const keys = new Set(overridableKeys(catalog));
			const hooked = new Set<string>();
			for (const name of readdirSync(GENERATED)) {
				if (!name.endsWith('.js') || name === '_index.js') continue;
				const file = `${GENERATED}/${name}`;
				const result = addOverrideHook(readFileSync(file, 'utf8'), file, catalog, keys);
				if (result) hooked.add(result.key);
			}
			expect(hooked.size).toBeGreaterThan(0);
			expect([...keys].filter((key) => !hooked.has(key))).toEqual([]);
		}
	);
});

describe('the plugin', () => {
	type Hooks = {
		config(config: { root?: string }, env: { command: 'build' | 'serve' }): unknown;
		transform: { handler(this: unknown, code: string, id: string): unknown };
		buildEnd(this: unknown, error?: Error): void;
	};
	const dirs: string[] = [];
	afterEach(() => {
		for (const dir of dirs.splice(0)) rmSync(dir, { recursive: true, force: true });
	});

	function app(pkg: unknown, catalog: unknown = CATALOG): { root: string; hooks: Hooks } {
		const root = mkdtempSync(join(tmpdir(), 'banto-overrides-'));
		dirs.push(root);
		mkdirSync(join(root, 'project.inlang'));
		mkdirSync(join(root, 'messages'));
		writeFileSync(join(root, 'package.json'), JSON.stringify(pkg));
		writeFileSync(join(root, 'project.inlang/settings.json'), JSON.stringify({ baseLocale: 'en' }));
		// With a BOM, as some editors write it.
		writeFileSync(join(root, 'messages/en.json'), '﻿' + JSON.stringify(catalog));
		return { root, hooks: messageOverrides({ root }) as unknown as Hooks };
	}
	const self = { environment: { name: 'client' } };
	const moduleId = (root: string, name: string) =>
		join(root, 'src/lib/paraglide/messages', name) + '?v=1';

	it('defines the fingerprint of the base catalog', () => {
		const { hooks } = app({ banto: { i18n: 'keys' } });
		expect(hooks.config({}, { command: 'build' })).toEqual({
			define: { [FINGERPRINT_DEFINE]: JSON.stringify(catalogFingerprint(CATALOG)) }
		});
	});

	it('hooks message modules only (Windows paths and queries included)', () => {
		const { root, hooks } = app({});
		hooks.config({}, { command: 'build' });
		const transform = (name: string, code: string) =>
			hooks.transform.handler.call(self, code, moduleId(root, name)) as
				{ code: string } | undefined;
		expect(transform('common_save1.js', PLAIN)?.code).toContain('__bantoOverride("common.save"');
		expect(transform('_index.js', "export * from './common_save1.js'")).toBeUndefined();
		expect(
			hooks.transform.handler.call(self, 'export {}', join(root, 'src/lib/paraglide/runtime.js'))
		).toBeUndefined();
		expect(() => transform('rows_count2.js', 'export const x = 1')).toThrow(
			/unexpected Paraglide output/
		);
	});

	it('fails the build when the index was loaded but not every message was hooked', () => {
		const { root, hooks } = app({});
		hooks.config({}, { command: 'build' });
		hooks.transform.handler.call(
			self,
			"export * from './common_save1.js'",
			moduleId(root, '_index.js')
		);
		hooks.transform.handler.call(self, PLAIN, moduleId(root, 'common_save1.js'));
		expect(() => hooks.buildEnd.call(self)).toThrow(/hooked 1 of 2 messages/);
		// Another build environment that never loaded the messages is not judged.
		expect(() => hooks.buildEnd.call({ environment: { name: 'other' } })).not.toThrow();
		hooks.transform.handler.call(self, WITH_INPUTS, moduleId(root, 'rows_count2.js'));
		expect(() => hooks.buildEnd.call(self)).not.toThrow();
	});

	it('does nothing for an app with `banto.i18n: "raw"` (ADR-0044 decision 10)', () => {
		const { root, hooks } = app({ banto: { i18n: 'raw' } });
		expect(hooks.config({}, { command: 'build' })).toBeUndefined();
		expect(
			hooks.transform.handler.call(self, PLAIN, moduleId(root, 'common_save1.js'))
		).toBeUndefined();
		hooks.transform.handler.call(self, '', moduleId(root, '_index.js'));
		expect(() => hooks.buildEnd.call(self)).not.toThrow();
	});

	it('reads this app: its fingerprint, or nothing when the app is `banto.i18n: "raw"`', () => {
		const pkg = JSON.parse(readFileSync(`${APP}/package.json`, 'utf8')) as {
			banto?: { i18n?: string };
		};
		const hooks = messageOverrides() as unknown as Hooks;
		const result = hooks.config({ root: APP }, { command: 'serve' });
		if (pkg.banto?.i18n === 'raw') {
			expect(result).toBeUndefined();
		} else {
			const { catalog } = readBaseCatalog(APP);
			expect(result).toEqual({
				define: { [FINGERPRINT_DEFINE]: JSON.stringify(catalogFingerprint(catalog)) }
			});
		}
	});
});
