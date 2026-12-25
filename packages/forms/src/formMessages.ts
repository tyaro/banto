/**
 * The texts `BantoForm` itself says (Issue #1349), for assistive technology
 * only. i18n layer 1 (docs/conventions.md §13): functions with Japanese
 * defaults; the app passes its own through `formMessages`.
 */
export interface BantoFormMessages {
	/** Read out when a submit stops on invalid fields; `count` is the number of fields. */
	invalidCount: (count: number) => string;
	/** Description of a required group that cannot carry `aria-required` (multiselect, file). */
	requiredHint: () => string;
}

export const defaultBantoFormMessages: BantoFormMessages = {
	invalidCount: (count) => `入力内容の誤りが${count}件あります`,
	requiredHint: () => '入力必須'
};
