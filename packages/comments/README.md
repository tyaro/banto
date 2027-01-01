# @banto/comments

Banto のレコードのコメント（経過メモ）の画面のパッケージ（#1365、オプション扱い）。
`CommentsPanel.svelte` が、1 件のレコードのコメントの一覧・書き込み・編集・削除を提供する
（[docs/design/record-comments-design.md](../../docs/design/record-comments-design.md) §4.5）。トランスポート
非依存で、呼び出し側が `CommentsClient` を注入する（アプリ固有 import は持たない、docs/conventions.md §5）。
サーバー側は `crates/banto-comments` と、テンプレートの `/api/comments`（Tauri は `comments_*`）。

## 使用例

```svelte
<script lang="ts">
	import { CommentsPanel, type CommentsClient } from '@banto/comments';

	// アプリ側で REST/Tauri 実装を用意して注入する（package はトランスポートを知らない）
	declare const commentsClient: CommentsClient;
	let revision = $state(0); // コメントが変わった知らせ（SSE）を受けたら増やす
	let dirty = $state(false); // 離れるときの確認に使う
</script>

<CommentsPanel
	resource="items"
	resourceId="1"
	client={commentsClient}
	canWrite={true}
	{revision}
	ondirty={(value) => (dirty = value)}
/>
```

## `CommentsClient`

```ts
interface CommentsClient {
	list(resource: string, resourceId: string, before?: number): Promise<CommentPage>; // { rows, hasMore }
	create(resource: string, resourceId: string, body: string): Promise<CommentRow>;
	update(id: number, body: string, version: number): Promise<CommentRow>;
	remove(id: number, version: number): Promise<void>;
}
```

`CommentRow` はサーバーの応答そのまま（`id`・`body`・`authorUsername`・`authorName`・`createdAt`・`updatedAt`（編集するまで
`null`）・`version`・`canEdit`・`canDelete` など）。失敗は形で読む: `{ body: { kind } }`（`@banto/admin-core` の `ProviderError`）の
`kind` が `not_found`・`forbidden`・`unauthorized` なら「読めない・書けない」、`conflict` なら「表示した後に変更された」
（`body.current` に今のコメントがあれば使う）、ほかは `message` をそのまま出す。

## props（任意のもの）

- `title`（既定「コメント」）、`messages`（全部の文言。`defaultCommentsMessages` が既定）。
- `confirmDelete?: (message, row) => boolean | Promise<boolean>` — 削除の確認。既定は `window.confirm`。
- `formatDateTime?: (iso) => string` — 日時の出し方。既定は端末の書式（`Intl.DateTimeFormat`）。
- `maxLength`（既定 2000。サーバーの上限と同じ）。
- `revision?: unknown` — 値が変わると、読み込み中の表示を出さずに読み直す。
- `ondirty?: (dirty: boolean) => void` — 送っていない文（新規の文か、元と違う編集中の文）があるかどうかが変わったときに呼ぶ。
  レコードが替わるとき・パネルが消えるときは `false`。離れるときの確認はアプリが出す。
- `onbusy?: (busy: boolean) => void` — 書き込み・編集の保存を送って、返事を待っているかどうかが変わったときに呼ぶ。送った物は
  離れても取り消せないので、「破棄する」確認ではなく、終わるまで待たせるのに使う。

## 書き込み

- Enter は改行。送るのは「書き込む」か Ctrl+Enter（Meta+Enter）。日本語の変換中は送らない。
- 空白だけ・`maxLength` 超え・使えない文字（改行とタブを除く制御文字）は送らず、理由を入力欄の下に出す
  （`aria-invalid`・`aria-describedby`）。文字数は、改行を LF に揃えて前後の空白を除いた後の文字（コードポイント）で数える
  （サーバーの検査と同じ）。
- 送っている間はもう 1 回送らない。その間に打ち足した文字は、成功しても消さない。失敗したら文を残して理由を出す。

## 読み直し（`revision`）

- 出ている一覧・フォーカス・スクロール・入力中の文・編集中の文とその `version` は残す。
- 「前のコメントを読む」で読んであれば、表示していたいちばん古いコメントまで読んでから、一度に入れ替える。
- 読めなくなっていた（`not_found`・`forbidden`・`unauthorized`）ら一覧を消して理由を出す。通信の失敗なら一覧を残して知らせる。
- 一覧の読み込み（最初・読み直し・「前のコメント」）は 1 つずつ順に行う。途中に来た `revision` は、次の 1 回にまとめて読む。
- 件数は表示している件数で、続きがある間は「50 件以上」の形で出す（サーバーは全件数を返さない）。

## 編集と削除

- 編集は 1 件ずつ、その場で行う。Esc は取り消しで、書き換えた文があるときは 1 回目で知らせるだけにし、2 回目で取り消す。
- 保存が 409 のときは、自分の文を残して今の本文を下に出す。次の「保存」は、そこに出した版の `version` で送る。
- 編集中のコメントが無くなっていたら、文を読み取り専用で残し（コピーできる）、保存はできない。
- 削除は `confirmDelete` で確かめる。答える前に `client`・`resource`・`resourceId` が替わる、`canWrite` が `false` になる、
  コメントの版が変わる、のどれかがあれば、`true` でも `client.remove` を呼ばない。409 のときは消さずに読み直して知らせる。

## `client`・レコードの差し替え

`client`・`resource`・`resourceId` のどれかが替わると、一覧を読み直し、書きかけの文と編集は持ち越さない。前の宛先へ
送った分の答えは、新しい画面に出さない。同じ値を渡し直しただけなら、何も起きない。

## キーボードのフォーカス

- 書き込んだ後は入力欄に残す。編集を始めると編集欄へ入り、終わると「編集」のボタンへ戻る。
- 削除の後は隣のコメントへ、「前のコメントを読む」の後は足された最初のコメントへ移す。
- フォーカスのある物が消えるとき（読み直しで行が無くなる、`canWrite` が `false` になる、レコードが替わる、確認の
  ダイアログが閉じたときに元のボタンが無い）は、パネルの見出し（`title`）へ移す。パネルの外にあるフォーカスは動かさない。

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（オプションパッケージだが他オプションにも依存しない、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。
