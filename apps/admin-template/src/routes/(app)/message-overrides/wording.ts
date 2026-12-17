/**
 * The words of the edit screen that depend on what is being edited (Issue
 * #1266, ADR-0044 "段階 4"): a standard language's texts are *changed* and go
 * back to the standard; an added language's are *translated*, and without a
 * translation the screens show its fallback language.
 */
import * as m from '#lib/paraglide/messages.js';
import type { EditorRowStatus } from '#lib/banto/messageOverridesRows.js';

/** An added language being edited: the names of its fallback language and of the base locale. */
export interface TranslationLanguages {
	readonly fallback: string;
	readonly base: string;
}

export interface OverrideWording {
	/** The column (and the editor's line) of the text to read. */
	colReference(): string;
	/** The column (and the text box) of the text that is saved. */
	colText(): string;
	statusLabel(status: EditorRowStatus): string;
	statusReason(status: EditorRowStatus): string | null;
	sourceWhenSaved(): string;
	sourceNow(): string;
	filterChanged(count: string): string;
	editorEmpty(): string;
	problemEmptyText(): string;
	reset(): string;
	resetConfirmTitle(): string;
	resetConfirmMessage(key: string): string;
	resetDone(): string;
	resetLocale(): string;
	resetLocaleConfirmTitle(): string;
	resetLocaleConfirmMessage(language: string, count: string): string;
	resetLocaleDone(count: string): string;
	resetNothing(): string;
}

const standardLabels: Record<EditorRowStatus, () => string> = {
	standard: m['messageOverrides.statusStandard'],
	active: m['messageOverrides.statusActive'],
	sourceChanged: m['messageOverrides.statusSourceChanged'],
	missingKey: m['messageOverrides.statusMissingKey'],
	placeholderMismatch: m['messageOverrides.statusPlaceholderMismatch'],
	excluded: m['messageOverrides.statusExcluded']
};
const standardReasons: Partial<Record<EditorRowStatus, () => string>> = {
	sourceChanged: m['messageOverrides.reasonSourceChanged'],
	missingKey: m['messageOverrides.reasonMissingKey'],
	placeholderMismatch: m['messageOverrides.reasonPlaceholderMismatch'],
	excluded: m['messageOverrides.reasonExcluded']
};

const standard: OverrideWording = {
	colReference: () => m['messageOverrides.colStandard'](),
	colText: () => m['messageOverrides.colOverride'](),
	statusLabel: (status) => standardLabels[status](),
	statusReason: (status) => standardReasons[status]?.() ?? null,
	sourceWhenSaved: () => m['messageOverrides.standardWhenSaved'](),
	sourceNow: () => m['messageOverrides.standardNow'](),
	filterChanged: (count) => m['messageOverrides.filterChanged']({ count }),
	editorEmpty: () => m['messageOverrides.editorEmpty'](),
	problemEmptyText: () => m['messageOverrides.problemEmptyText'](),
	reset: () => m['messageOverrides.reset'](),
	resetConfirmTitle: () => m['messageOverrides.resetConfirmTitle'](),
	resetConfirmMessage: (key) => m['messageOverrides.resetConfirmMessage']({ key }),
	resetDone: () => m['messageOverrides.resetDone'](),
	resetLocale: () => m['messageOverrides.resetLocale'](),
	resetLocaleConfirmTitle: () => m['messageOverrides.resetLocaleConfirmTitle'](),
	resetLocaleConfirmMessage: (language, count) =>
		m['messageOverrides.resetLocaleConfirmMessage']({ language, count }),
	resetLocaleDone: (count) => m['messageOverrides.resetLocaleDone']({ count }),
	resetNothing: () => m['messageOverrides.resetNothing']()
};

function translation({ fallback, base }: TranslationLanguages): OverrideWording {
	const labels: Partial<Record<EditorRowStatus, () => string>> = {
		standard: m['messageOverrides.trStatusUntranslated'],
		active: m['messageOverrides.trStatusTranslated']
	};
	const reasons: Partial<Record<EditorRowStatus, () => string>> = {
		sourceChanged: m['messageOverrides.trReasonSourceChanged'],
		missingKey: m['messageOverrides.trReasonMissingKey'],
		placeholderMismatch: () =>
			m['messageOverrides.trReasonPlaceholderMismatch']({ language: fallback }),
		excluded: m['messageOverrides.trReasonExcluded']
	};
	return {
		colReference: () => m['messageOverrides.trColReference']({ language: fallback }),
		colText: () => m['messageOverrides.trColText'](),
		statusLabel: (status) => (labels[status] ?? standardLabels[status])(),
		statusReason: (status) => reasons[status]?.() ?? null,
		// The server compares a stored text with the base locale's, whatever the fallback is.
		sourceWhenSaved: () => m['messageOverrides.trSourceWhenSaved']({ language: base }),
		sourceNow: () => m['messageOverrides.trSourceNow']({ language: base }),
		filterChanged: (count) => m['messageOverrides.trFilterTranslated']({ count }),
		editorEmpty: () => m['messageOverrides.trEditorEmpty'](),
		problemEmptyText: () => m['messageOverrides.trProblemEmptyText'](),
		reset: () => m['messageOverrides.trDelete'](),
		resetConfirmTitle: () => m['messageOverrides.trDeleteConfirmTitle'](),
		resetConfirmMessage: (key) =>
			m['messageOverrides.trDeleteConfirmMessage']({ key, language: fallback }),
		resetDone: () => m['messageOverrides.trDeleted'](),
		resetLocale: () => m['messageOverrides.trDeleteAll'](),
		resetLocaleConfirmTitle: () => m['messageOverrides.trDeleteAllConfirmTitle'](),
		resetLocaleConfirmMessage: (language, count) =>
			m['messageOverrides.trDeleteAllConfirmMessage']({ language, count }),
		resetLocaleDone: (count) => m['messageOverrides.trDeletedAll']({ count }),
		resetNothing: () => m['messageOverrides.trDeleteNothing']()
	};
}

/** The words for a standard language (`null`) or for an added one. */
export function overrideWording(added: TranslationLanguages | null): OverrideWording {
	return added === null ? standard : translation(added);
}
