/**
 * i18n layer 1 (docs/conventions.md §13): package-level overridable UI string
 * bundle for @banto/attachments' `AttachmentsPanel.svelte`. Mirrors
 * @banto/grid-svelte's `messages.ts` convention - every message is a function
 * (parameterized ones take the relevant arguments, static ones take none) so
 * callers always call `t.key(...)` uniformly; `defaultAttachmentsMessages`
 * holds the current Japanese literals verbatim, so passing nothing
 * reproduces today's output exactly.
 *
 * NOTE: `AttachmentsPanel`'s `title` prop (default '添付ファイル') is a
 * separate, already-existing prop - it is NOT part of this bundle.
 */

export interface AttachmentsMessages {
	/** Delete confirmation dialog text, given the attachment's file name. */
	deleteConfirm?: (fileName: string) => string;
	/** Upload button label while an upload is in flight. */
	uploading?: () => string;
	/** Read out (not shown) when files arrived: how many. */
	uploaded?: (count: number) => string;
	/** Accessible name of a file's button: the button's label and the file name. */
	actionLabel?: (action: string, fileName: string) => string;
	/** Amount under the progress bar; both sizes are already formatted. */
	uploadAmount?: (sent: string, total: string) => string;
	/** All bytes sent, waiting for the server's answer. */
	uploadProcessing?: () => string;
	/** A file that was not uploaded: its name and why. */
	uploadFailed?: (fileName: string, reason: string) => string;
	/** Why a dropped folder was not uploaded. */
	folderRefused?: () => string;
	/** Shown over the panel while files are dragged over it. */
	dropHint?: () => string;
	/** Note under the upload button: the other ways to add a file. */
	addHint?: () => string;
	/** Start of the file name given to a pasted screenshot. */
	pastedName?: () => string;
	/** Upload button label while idle. */
	upload?: () => string;
	/** Hidden file `<input>`'s aria-label, given the panel's `title`. */
	uploadAriaLabel?: (title: string) => string;
	/** Loading status message. */
	loading?: () => string;
	/** Retry button label (shown alongside a load error). */
	retry?: () => string;
	/** Empty-state message when there are zero attachments. */
	empty?: () => string;
	/** Delete button label (thumbnail tile and file-row list). */
	remove?: () => string;
	/** Download button label (file-row list). */
	download?: () => string;
	/** "Open" button label (file-row list, rows the app can open: `canOpen`). */
	open?: () => string;
	/** Fallback error message (core/errors.ts's `errorMessage`) when the thrown value has no usable message. */
	unknownError?: () => string;
}

export const defaultAttachmentsMessages: Required<AttachmentsMessages> = {
	deleteConfirm: (fileName) => `「${fileName}」を削除しますか？`,
	uploading: () => 'アップロード中…',
	uploaded: (count) => `${count} 件を追加しました`,
	actionLabel: (action, fileName) => `${fileName}: ${action}`,
	upload: () => 'アップロード',
	uploadAriaLabel: (title) => `${title}をアップロード`,
	uploadFailed: (fileName, reason) => `${fileName}: ${reason}`,
	uploadAmount: (sent, total) => `${sent} / ${total}`,
	uploadProcessing: () => '処理中…',
	folderRefused: () => 'フォルダは追加できません',
	dropHint: () => 'ここにドロップして追加',
	addHint: () => 'ドラッグ&ドロップ、または画像の貼り付けでも追加できます',
	pastedName: () => '貼り付け',
	loading: () => '読み込み中…',
	retry: () => '再試行',
	empty: () => '添付ファイルはありません',
	remove: () => '削除',
	download: () => 'ダウンロード',
	open: () => '開く',
	unknownError: () => '不明なエラーが発生しました'
};
