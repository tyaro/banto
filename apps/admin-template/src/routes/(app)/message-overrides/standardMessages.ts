/**
 * Reads the app's standard texts (`messages/<locale>.json`) for the
 * message-overrides edit screen (Issue #1266, ADR-0044).
 *
 * The files are loaded on demand (`import.meta.glob` without `eager`), so
 * they are chunks of their own that only this screen fetches: no other screen
 * carries the catalogs. Keep this module imported by this route only.
 */
import { baseLocale, locales } from '#lib/paraglide/runtime.js';
import { buildStandardCatalog, type StandardCatalog } from '#lib/banto/messageOverridesRows.js';

const files = import.meta.glob<unknown>('../../../../messages/*.json', { import: 'default' });

/** `../../../../messages/ja.json` -> `ja`. */
function localeOf(path: string): string {
	return path.slice(path.lastIndexOf('/') + 1, -'.json'.length);
}

/** The catalog of this build: Paraglide's locales, the base locale deciding the keys. */
export async function loadStandardCatalog(): Promise<StandardCatalog> {
	const known = new Set<string>(locales);
	const sources: Record<string, unknown> = {};
	await Promise.all(
		Object.entries(files).map(async ([path, load]) => {
			const locale = localeOf(path);
			if (known.has(locale)) sources[locale] = await load();
		})
	);
	// In Paraglide's order of locales, whatever order the files answered in.
	const ordered: Record<string, unknown> = {};
	for (const locale of locales) if (locale in sources) ordered[locale] = sources[locale];
	return buildStandardCatalog(baseLocale, ordered);
}
