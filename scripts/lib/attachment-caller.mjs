/**
 * 添付のフックに渡す `AttachmentCaller` を、各経路が 1 つの関数でだけ作ること
 * （conventions §1、Issue #1140）。
 *
 * `scripts/verify-architecture.mjs` の rule `attachment-guard` が使う小さな純粋関数。
 * `AttachmentCaller` は「経路が認可したセッション」の名前・ロール・権限キーを運ぶ。
 * REST は `rest/attachments.rs` の `fn attachment_caller`、Tauri は `src-tauri/src/lib.rs` の
 * `fn attachment_caller` だけがこの構造体リテラルを書く。ハンドラやコマンドがその場で
 * `AttachmentCaller { … }` を書くと、欄（権限キーなど）の渡し方が口ごとにずれ、片方の経路や
 * 1 つの口だけが別のセッションの値・空の権限を渡す事故を型では止められない。
 *
 * 入力はコメントを除いた Rust のソース（呼ぶ側が除く）。依存を足さない文化（conventions §3）に
 * 従い Node 標準のみ（ここでは何も import しない）。
 */

/** 経路ごとに 1 つだけ置く、`AttachmentCaller` を作る関数の名前。 */
export const ATTACHMENT_CALLER_BUILDER = 'attachment_caller';

/** 構造体リテラル `AttachmentCaller {`（パス付きも可）。定義 `struct AttachmentCaller<'a> {` は当たらない。 */
const LITERAL = /\bAttachmentCaller\s*\{/g;

/** 末尾の `#[cfg(test)] mod <name> { … }` より前（試験は自分で作ってよい）。 */
export function withoutTestModules(src) {
	return src.split(/\n#\[cfg\(test\)\]\s*\nmod \w+ \{/)[0];
}

/** `src` を `fn` ごとに分ける: `[{ name, body }]`。最初の `fn` より前は `name: null`。 */
function functionSegments(src) {
	const [head, ...rest] = src.split(/\bfn /);
	return [
		{ name: null, body: head },
		...rest.map((body) => ({ name: body.match(/^\w+/)?.[0] ?? '?', body }))
	];
}

/**
 * `AttachmentCaller { … }` を書いている場所を返す。戻り値は関数名（関数の外なら `null`）の配列。
 * リテラル 1 つにつき 1 要素。`allowBuilder` が真のとき（REST の `rest/attachments.rs` と Tauri の
 * `src-tauri/src/lib.rs` だけが渡す）は `fn attachment_caller` の中を除く。既定は偽で、
 * 他のファイルでは同名の関数の中でも違反にする（別の REST モジュールのローカル関数のすり抜けを防ぐ）。
 */
export function attachmentCallerLiteralsOutsideBuilder(src, { allowBuilder = false } = {}) {
	const out = [];
	for (const { name, body } of functionSegments(src)) {
		if (allowBuilder && name === ATTACHMENT_CALLER_BUILDER) continue;
		for (const _ of body.matchAll(LITERAL)) out.push(name);
	}
	return out;
}

/** `AttachmentCaller { … }` を書いている `fn attachment_caller` の数（経路ごとに 1 のはず）。 */
export function countAttachmentCallerBuilders(src) {
	return functionSegments(src).filter(
		({ name, body }) => name === ATTACHMENT_CALLER_BUILDER && body.search(LITERAL) >= 0
	).length;
}

/**
 * 経路から `AttachmentsService::delete` を直接呼んでいる箇所の数（Issue #1141）。
 * 削除は `attachment_wiring::delete_attachment`（delete → 監査の detail → 削除後のフック
 * `after_attachment_delete`）だけを通す。直接呼ぶと、派生アプリがフックに足した親の側の後始末が
 * その経路でだけ走らない。`delete_for_record`（親の削除に伴う sweep）は別のメソッドで、当たらない。
 * 入力はコメントと試験のモジュールを除いたソース。
 */
export function directAttachmentDeleteCalls(src) {
	return (src.match(/\battachments\s*\.\s*delete\s*\(/g) ?? []).length;
}

/**
 * 経路から `AttachmentsService::upload` を直接呼んでいる箇所の数（Issue #1361）。
 * upload は `attachment_wiring::upload_attachment`（保存 → 親をもう一度見る → 親が無ければ取り消す）
 * だけを通す。直接呼ぶと、保存の間に親が消された（ごみ箱へ入った）添付がその経路でだけ残る。
 * 入力はコメントと試験のモジュールを除いたソース。
 */
export function directAttachmentUploadCalls(src) {
	return (src.match(/\battachments\s*\.\s*upload\s*\(/g) ?? []).length;
}
