/**
 * The sentences of the languages screen (Issue #1266, ADR-0044 "段階 4"):
 * why an input is refused, how far a language is translated, and what each
 * confirmation says before a language is published, unpublished or deleted.
 * No UI and no network, so they can be tested (`languageTexts.test.ts`).
 */
import type { ConfirmOptions } from '@banto/ui';
import * as m from '#lib/paraglide/messages.js';
import { formatCount } from '#lib/banto/i18n.js';
import { countChars } from '#lib/banto/messageOverridesCheck.js';
import {
	MAX_LANGUAGE_NAME_CHARS,
	MAX_MESSAGE_LANGUAGES,
	untranslatedCount,
	type MessageLanguageProblem
} from '#lib/banto/messageOverridesLanguages.js';

/** The language as the sentences need it. */
export interface LanguageSummary {
	readonly name: string;
	readonly published: boolean;
	readonly translated: number;
	readonly translatable: number;
}

/** Why the input is refused, in the display language. `name` is the name as it was typed. */
export function problemText(problem: MessageLanguageProblem, name: string): string {
	switch (problem.code) {
		case 'malformed_code':
			return m['messageOverrides.langProblemMalformedCode']();
		case 'standard_language':
			return m['messageOverrides.langProblemStandardLanguage']();
		case 'right_to_left':
			return m['messageOverrides.langProblemRightToLeft']();
		case 'already_exists':
			return m['messageOverrides.langProblemAlreadyExists']();
		case 'too_many':
			return m['messageOverrides.langProblemTooMany']({ max: formatCount(MAX_MESSAGE_LANGUAGES) });
		case 'empty_name':
			return m['messageOverrides.langProblemEmptyName']();
		case 'name_too_long':
			return m['messageOverrides.langProblemNameTooLong']({
				max: formatCount(MAX_LANGUAGE_NAME_CHARS),
				count: formatCount(countChars(name.trim()))
			});
		case 'invalid_name_character':
			return m['messageOverrides.langProblemInvalidNameCharacter']();
		case 'unknown_fallback':
			return m['messageOverrides.langProblemUnknownFallback']();
	}
}

/** `1,234 / 1,300 (not translated: 66)`. */
export function progressText(row: Pick<LanguageSummary, 'translated' | 'translatable'>): string {
	const untranslated = untranslatedCount(row);
	const counts = {
		translated: formatCount(row.translated),
		total: formatCount(row.translatable)
	};
	return untranslated === 0
		? m['messageOverrides.langProgressDone'](counts)
		: m['messageOverrides.langProgressValue']({
				...counts,
				untranslated: formatCount(untranslated)
			});
}

/**
 * Before publishing: what publishing does, and - when texts are left - how
 * many, and that they show in the fallback language. It never stops the
 * publishing.
 */
export function publishConfirm(row: LanguageSummary, fallback: string): ConfirmOptions {
	const untranslated = untranslatedCount(row);
	return {
		title: m['messageOverrides.langPublishConfirmTitle']({ name: row.name }),
		message: [
			m['messageOverrides.langPublishConfirmMessage'](),
			...(untranslated > 0
				? [
						m['messageOverrides.langPublishUntranslated']({
							count: formatCount(untranslated),
							language: fallback
						})
					]
				: [])
		].join('\n'),
		confirmLabel: m['messageOverrides.langPublish'](),
		cancelLabel: m['messageOverrides.cancel']()
	};
}

/** Before unpublishing: what the people who use the language see, and that publishing brings it back. */
export function unpublishConfirm(row: LanguageSummary, fallback: string): ConfirmOptions {
	return {
		title: m['messageOverrides.langUnpublishConfirmTitle']({ name: row.name }),
		message: m['messageOverrides.langUnpublishConfirmMessage']({ language: fallback }),
		confirmLabel: m['messageOverrides.langUnpublish'](),
		cancelLabel: m['messageOverrides.cancel']()
	};
}

/**
 * How many stored texts of `locale` the CSV file of the languages screen does
 * NOT hold. The file has the lines a new text can be saved for (`csvKeys`), so
 * that it can be imported again; a stored text of a key this build no longer
 * has, or of a key that cannot be changed, is not one of them - and still
 * goes with a removal.
 */
export function textsOutsideCsv(
	stored: readonly { readonly locale: string; readonly key: string }[],
	locale: string,
	csvKeys: Iterable<string>
): number {
	const inCsv = new Set(csvKeys);
	return stored.filter((row) => row.locale === locale && !inCsv.has(row.key)).length;
}

/** That `count` stored texts are not in the CSV file just written; `null` when all of them are. */
export function csvExportNote(count: number): string | null {
	return count > 0
		? m['messageOverrides.csvExportedNotIncluded']({ count: formatCount(count) })
		: null;
}

/** What a deletion removes, as counted when it is confirmed. */
export interface DeleteCounts {
	/** Every stored text of the language, also those no screen shows. */
	readonly texts: number;
	/** How many of them the CSV file does not hold ({@link textsOutsideCsv}). */
	readonly outsideCsv: number;
	/** The texts are not the ones that were exported on this page a while ago. */
	readonly changedSinceExport: boolean;
}

/**
 * Before deleting: how many stored texts go with the language, that it cannot
 * be undone, and that they can be exported first - with how many of them an
 * export does not hold, and that they changed after the last export, when so.
 */
export function deleteConfirm(
	row: LanguageSummary,
	counts: DeleteCounts,
	fallback: string
): ConfirmOptions {
	const { texts, outsideCsv, changedSinceExport } = counts;
	return {
		title: m['messageOverrides.langDeleteConfirmTitle']({ name: row.name }),
		message: [
			...(texts > 0
				? [
						m['messageOverrides.langDeleteConfirmMessage']({ count: formatCount(texts) }),
						m['messageOverrides.langDeleteConfirmExport']()
					]
				: [m['messageOverrides.langDeleteConfirmNoTexts']()]),
			...(outsideCsv > 0
				? [m['messageOverrides.langDeleteConfirmNotInCsv']({ count: formatCount(outsideCsv) })]
				: []),
			...(changedSinceExport ? [m['messageOverrides.langDeleteConfirmChangedSinceExport']()] : []),
			...(row.published
				? [m['messageOverrides.langDeleteConfirmPublished']({ language: fallback })]
				: [])
		].join('\n'),
		confirmLabel: m['messageOverrides.langDelete'](),
		cancelLabel: m['messageOverrides.cancel'](),
		danger: true
	};
}
