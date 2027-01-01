/**
 * i18n layer 1 (docs/conventions.md §13): every string `CommentsPanel` shows
 * or reads out, as overridable functions (the convention of
 * `@banto/attachments`' `messages.ts`). The defaults are the Japanese texts.
 * The panel's `title` and `formatDateTime` are props of their own.
 */

export interface CommentsMessages {
	/** Number of comments shown, all of them loaded. */
	count?: (shown: number) => string;
	/** Number of comments shown while older ones are not loaded. */
	countOrMore?: (shown: number) => string;
	loading?: () => string;
	retry?: () => string;
	empty?: () => string;
	/** The comments cannot be read: the record is gone, or this session may not see it. */
	unavailable?: () => string;
	/** A later read failed; the list on screen is the earlier one. */
	refreshFailed?: (reason: string) => string;

	/** Label of the field for a new comment. */
	composerLabel?: () => string;
	/** Note under that field: how to send from the keyboard. */
	submitHint?: () => string;
	submit?: () => string;
	submitting?: () => string;
	/** Characters written and allowed. */
	counter?: (length: number, max: number) => string;
	required?: () => string;
	tooLong?: (max: number) => string;
	invalidChar?: () => string;
	/** A write was refused: the record is gone, or this session may not write. */
	writeRefused?: () => string;
	/** Read out after a comment was written. */
	posted?: () => string;

	/** Mark of a comment that was edited. */
	edited?: () => string;
	edit?: () => string;
	remove?: () => string;
	/** Accessible name of a comment's button: the action, who wrote it and when. */
	actionLabel?: (action: string, author: string, when: string) => string;
	/** Label of the field a comment is edited in. */
	editLabel?: (author: string, when: string) => string;
	save?: () => string;
	saving?: () => string;
	cancel?: () => string;
	/** Read out after an edit was saved. */
	saved?: () => string;
	/** Read out when Escape was pressed with changed text: once more discards it. */
	discardHint?: () => string;
	/** The comment was changed after it was shown; the text of the editor is kept. */
	editConflict?: () => string;
	/** Heading of the comment's present text, shown with `editConflict`. */
	currentBody?: () => string;
	/** The comment being edited is gone; its text is kept to be copied. */
	editGone?: () => string;
	/** The comments cannot be read now, so the edit cannot be saved; its text is kept to be copied. */
	editUnavailable?: () => string;

	deleteConfirm?: (author: string, when: string) => string;
	/** Read out after a comment was deleted. */
	deleted?: () => string;
	/** The comment was changed after it was shown: it was not deleted. */
	deleteConflict?: () => string;
	/** The comment was already gone. */
	deleteGone?: () => string;
	/** A delete was refused, and the comment is still shown. */
	deleteRefused?: () => string;

	older?: () => string;
	olderLoading?: () => string;
	/** Read out after older comments were added. */
	olderLoaded?: (count: number) => string;
	/** Read out when there were no older comments after all. */
	noOlder?: () => string;

	/** Used when a rejection has no text. */
	unknownError?: () => string;
}

export const defaultCommentsMessages: Required<CommentsMessages> = {
	count: (shown) => `${shown} 件`,
	countOrMore: (shown) => `${shown} 件以上`,
	loading: () => '読み込み中…',
	retry: () => '再試行',
	empty: () => 'コメントはありません',
	unavailable: () => 'コメントを表示できません。レコードが見つからないか、権限がありません',
	refreshFailed: (reason) => `最新のコメントを読み込めませんでした: ${reason}`,

	composerLabel: () => 'コメントを書く',
	submitHint: () => 'Ctrl+Enter でも書き込めます',
	submit: () => '書き込む',
	submitting: () => '書き込み中…',
	counter: (length, max) => `${length} / ${max}`,
	required: () => 'コメントを入力してください',
	tooLong: (max) => `${max} 文字以内で入力してください`,
	invalidChar: () => '使えない文字が含まれています',
	writeRefused: () => '書き込めませんでした。レコードが見つからないか、権限がありません',
	posted: () => 'コメントを書き込みました',

	edited: () => '編集済み',
	edit: () => '編集',
	remove: () => '削除',
	actionLabel: (action, author, when) => `${author} ${when} のコメント: ${action}`,
	editLabel: (author, when) => `${author} ${when} のコメントを編集`,
	save: () => '保存',
	saving: () => '保存中…',
	cancel: () => '取り消し',
	saved: () => 'コメントを保存しました',
	discardHint: () => '書き換えた文があります。もう一度 Esc を押すと取り消します',
	editConflict: () =>
		'このコメントは、表示した後に変更されました。今の内容を確かめてから保存してください',
	currentBody: () => '今の内容',
	editGone: () => 'このコメントは削除されました。保存はできません。書いた文はコピーできます',
	editUnavailable: () => 'コメントを表示できないため、保存できません。書いた文はコピーできます',

	deleteConfirm: (author, when) => `${author}（${when}）のコメントを削除しますか？`,
	deleted: () => 'コメントを削除しました',
	deleteConflict: () =>
		'このコメントは、表示した後に変更されました。内容を確かめて、もう一度削除してください',
	deleteGone: () => 'このコメントは、すでに削除されています',
	deleteRefused: () => '削除できませんでした。コメントが見つからないか、権限がありません',

	older: () => '前のコメントを読む',
	olderLoading: () => '読み込み中…',
	olderLoaded: (count) => `前のコメントを ${count} 件読み込みました`,
	noOlder: () => 'これより前のコメントはありません',

	unknownError: () => '不明なエラーが発生しました'
};
