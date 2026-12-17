/**
 * Vite plugin: the build half of the runtime message overrides (Issue #1266,
 * ADR-0044 decisions 1 and 4). The runtime half is
 * `src/lib/banto/messageOverrides.ts`.
 *
 * It does two things:
 *
 * 1. **The hook.** Every message function Paraglide generates
 *    (`src/lib/paraglide/messages/<name>.js`) gets two lines right after its
 *    locale is resolved: "if the runtime has a text for this key and locale,
 *    return it". The hook also gets `options.locale`, so the runtime can tell
 *    a caller that named a locale from one that follows the display language
 *    (a language the administrator added is used only for the latter). Call sites, key types and the compiled standard texts stay
 *    as they are. A generated module that does not have the expected shape
 *    **fails the build** (and the dev server's request for it): a Paraglide
 *    update must not make the feature disappear without notice.
 * 2. **The fingerprint.** The value both sides compute from the base
 *    locale's catalog (keys and placeholder names, see
 *    `crates/banto-admin-services/src/message_overrides.rs`). It is handed to
 *    the app as the compile-time constant `__BANTO_MESSAGE_FINGERPRINT__`.
 *    Without this plugin the constant does not exist and the runtime neither
 *    reads nor applies overrides - that is how the feature is switched off.
 *
 * An app whose `package.json` says `"banto": { "i18n": "raw" }` (conventions
 * §13) gets neither (ADR-0044 decision 10): the plugin then does nothing.
 * To take the feature out of an app altogether, remove the plugin from
 * `vite.config.ts` (docs/recipes/message-overrides.md).
 *
 * Messages whose catalog value is not a string (variants) cannot be
 * overridden (the server leaves them out as well), so they are left alone.
 *
 * Node built-ins only. Playwright and Vitest import {@link catalogFingerprint}
 * from here, so the tests use the build's own computation.
 */
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import type { Plugin } from 'vite';

/** The compile-time constant the runtime reads. */
export const FINGERPRINT_DEFINE = '__BANTO_MESSAGE_FINGERPRINT__';

/** The runtime module, as seen from a generated message module. `#lib/...` does not resolve there. */
const RUNTIME_IMPORT = '../../banto/messageOverrides.ts';
const HOOK_NAME = '__bantoOverride';

const PARAGLIDE_DIR = /\/src\/lib\/paraglide\//;
const MESSAGE_MODULE = /\/src\/lib\/paraglide\/messages\/[^/]+\.js$/;
const MESSAGE_INDEX = /\/src\/lib\/paraglide\/(messages\.js|messages\/_index\.js)$/;

const EXPORT_LINE = /^export \{ (\w+) as ("(?:[^"\\]|\\.)*") \}[ \t]*;?[ \t]*$/gm;
const LOCALE_LINE =
	/^([ \t]*)const locale = experimentalStaticLocale \?\? options\.locale \?\? getLocale\(\);?[ \t]*$/gm;
const HEAD = /\(\((inputs = \{\}|i), options = \{\}\) => \{[ \t]*$/gm;
const PLACEHOLDER = /\{([A-Za-z_][A-Za-z0-9_]*)\}/g;

/** Order by Unicode code point (not UTF-16 unit), as the server sorts. */
function compareCodePoints(a: string, b: string): number {
	const x = Array.from(a);
	const y = Array.from(b);
	for (let i = 0; i < x.length && i < y.length; i++) {
		const d = (x[i].codePointAt(0) as number) - (y[i].codePointAt(0) as number);
		if (d !== 0) return d;
	}
	return x.length - y.length;
}

/** The placeholder names of `text`, without duplicates, sorted by code point. */
export function placeholderNames(text: string): string[] {
	const names = new Set<string>();
	for (const match of text.matchAll(PLACEHOLDER)) names.add(match[1]);
	return [...names].sort(compareCodePoints);
}

/** The keys of a catalog that can be overridden: not `$...`, and the value is a string. */
export function overridableKeys(catalog: Readonly<Record<string, unknown>>): string[] {
	return Object.keys(catalog)
		.filter((key) => !key.startsWith('$') && typeof catalog[key] === 'string')
		.sort(compareCodePoints);
}

/**
 * The fingerprint of a base-locale catalog: SHA-256 (lowercase hex) of one
 * line per overridable key, `<key>\t<placeholder names joined with ,>\n`,
 * keys and names sorted by code point. Must equal `catalog_fingerprint` in
 * `crates/banto-admin-services/src/message_overrides.rs`.
 */
export function catalogFingerprint(catalog: Readonly<Record<string, unknown>>): string {
	const hash = createHash('sha256');
	for (const key of overridableKeys(catalog)) {
		hash.update(`${key}\t${placeholderNames(catalog[key] as string).join(',')}\n`, 'utf8');
	}
	return hash.digest('hex');
}

/** Reads a JSON file (a leading BOM is tolerated). */
function readJson(path: string): unknown {
	return JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/** The base locale's catalog of the app at `root` (`project.inlang/settings.json` -> `messages/<baseLocale>.json`). */
export function readBaseCatalog(root: string): { path: string; catalog: Record<string, unknown> } {
	const settings = readJson(`${root}/project.inlang/settings.json`);
	const baseLocale = isRecord(settings) ? settings.baseLocale : undefined;
	if (typeof baseLocale !== 'string' || !/^[A-Za-z0-9-]+$/.test(baseLocale)) {
		throw new Error('[banto:message-overrides] project.inlang/settings.json has no baseLocale');
	}
	const path = `${root}/messages/${baseLocale}.json`;
	const catalog = readJson(path);
	if (!isRecord(catalog)) {
		throw new Error(`[banto:message-overrides] ${path} is not a JSON object`);
	}
	return { path, catalog };
}

function unexpected(file: string, what: string): Error {
	return new Error(
		`[banto:message-overrides] unexpected Paraglide output (${what}): ${file}\n` +
			'The generated code no longer has the shape apps/admin-template/vite/messageOverrides.ts ' +
			'expects (a Paraglide update?). Adapt the plugin; do not skip the file - the runtime ' +
			'message overrides (ADR-0044) would silently stop working.'
	);
}

function only<T>(matches: T[], file: string, what: string): T {
	if (matches.length !== 1) throw unexpected(file, `${matches.length} x ${what}, expected 1`);
	return matches[0];
}

/**
 * Adds the hook to one generated message module. Returns `null` when the
 * module's message cannot be overridden (its key is not one of `overridable`,
 * the base locale's overridable keys); throws when the module does not look as
 * expected.
 */
export function addOverrideHook(
	code: string,
	file: string,
	overridable: ReadonlySet<string>
): { key: string; code: string } | null {
	const exported = only([...code.matchAll(EXPORT_LINE)], file, 'export line');
	const fn = exported[1];
	let key: unknown;
	try {
		key = JSON.parse(exported[2]);
	} catch {
		key = undefined;
	}
	if (typeof key !== 'string') throw unexpected(file, 'export name');
	// A message with variants, or a key only another locale has: the server does
	// not accept an override of it either. A change in how Paraglide writes the
	// keys still fails the build - `buildEnd` counts the hooked messages.
	if (!overridable.has(key)) return null;
	if (code.includes(HOOK_NAME)) throw unexpected(file, `already contains ${HOOK_NAME}`);
	if (!code.includes(`\nconst ${fn} = `)) throw unexpected(file, `no "const ${fn} ="`);
	const head = only([...code.matchAll(HEAD)], file, 'message function head');
	const locale = only([...code.matchAll(LOCALE_LINE)], file, 'locale line');
	if ((head.index as number) > (locale.index as number)) {
		throw unexpected(file, 'locale line before the function head');
	}
	const inputs = head[1] === 'i' ? 'i' : 'undefined';
	const indent = locale[1];
	const at = (locale.index as number) + locale[0].length;
	const hook =
		`\n${indent}const custom = ${HOOK_NAME}(${JSON.stringify(key)}, locale, ${inputs}, options.locale);` +
		`\n${indent}if (custom !== undefined) return /** @type {LocalizedString} */ (custom);`;
	return {
		key,
		code:
			`import { overrideMessage as ${HOOK_NAME} } from '${RUNTIME_IMPORT}';\n` +
			code.slice(0, at) +
			hook +
			code.slice(at)
	};
}

interface Seen {
	entry: boolean;
	hooked: Set<string>;
}

/**
 * The plugin. `root` is the app's folder (default: Vite's `root`, else the
 * working directory). Put it after `paraglideVitePlugin` in `plugins`.
 */
export function messageOverrides(options: { root?: string } = {}): Plugin {
	const name = 'banto:message-overrides';
	let root = '';
	let catalogPath = '';
	let catalog: Record<string, unknown> = {};
	let overridable = new Set<string>();
	let fingerprint = '';
	let enabled = false;
	let building = false;
	/** Per build environment (client / ssr): what went through `transform`. */
	const seen = new Map<string, Seen>();
	const seenFor = (environment: string): Seen => {
		let entry = seen.get(environment);
		if (!entry) seen.set(environment, (entry = { entry: false, hooked: new Set() }));
		return entry;
	};
	const normalize = (id: string) => id.split('?')[0].replaceAll('\\', '/');

	return {
		name,
		config(config, env) {
			root = normalize(options.root ?? config.root ?? process.cwd()).replace(/\/$/, '');
			building = env.command === 'build';
			const pkg = readJson(`${root}/package.json`);
			const banto = isRecord(pkg) && isRecord(pkg.banto) ? pkg.banto : {};
			// ADR-0044 decision 10: not for apps that write their texts in the source.
			enabled = banto.i18n !== 'raw';
			if (!enabled) return;
			const base = readBaseCatalog(root);
			catalogPath = base.path;
			catalog = base.catalog;
			overridable = new Set(overridableKeys(catalog));
			fingerprint = catalogFingerprint(catalog);
			return { define: { [FINGERPRINT_DEFINE]: JSON.stringify(fingerprint) } };
		},
		configureServer(server) {
			if (!enabled) return;
			// The fingerprint and the key list are fixed when the server starts. A
			// catalog edit that changes them (a key or a placeholder name) restarts
			// the dev server; rewording a text does not.
			server.watcher.add(catalogPath);
			server.watcher.on('change', (changed) => {
				if (normalize(changed) !== catalogPath) return;
				let next: string;
				try {
					next = catalogFingerprint(readBaseCatalog(root).catalog);
				} catch {
					return; // Half-written file: the next change event settles it.
				}
				if (next !== fingerprint) void server.restart();
			});
		},
		transform: {
			filter: { id: /[\\/]src[\\/]lib[\\/]paraglide[\\/]/ },
			handler(code, id) {
				if (!enabled) return;
				const file = normalize(id);
				if (!PARAGLIDE_DIR.test(file)) return;
				const state = seenFor(this.environment?.name ?? '');
				if (MESSAGE_INDEX.test(file)) state.entry = true;
				if (!MESSAGE_MODULE.test(file) || file.endsWith('/_index.js')) return;
				const result = addOverrideHook(code, file, overridable);
				if (result === null) return;
				state.hooked.add(result.key);
				return { code: result.code, map: null };
			}
		},
		buildEnd(error) {
			if (!enabled || !building || error) return;
			// Every message module is reachable from the generated index, so a build
			// that loaded the index must have hooked every overridable key. This
			// catches what the per-file check cannot: files that moved or were renamed.
			const state = seen.get(this.environment?.name ?? '');
			if (!state?.entry) return;
			if (state.hooked.size !== overridable.size) {
				throw new Error(
					`[banto:message-overrides] hooked ${state.hooked.size} of ${overridable.size} messages. ` +
						'The layout of src/lib/paraglide/ is not what apps/admin-template/vite/messageOverrides.ts ' +
						'expects (a Paraglide update, or another --output-structure?).'
				);
			}
		}
	};
}

// The app has no `@types/node` of its own (conventions §3); this file needs
// just the working directory.
declare const process: { cwd(): string };
