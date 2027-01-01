# @banto/attachments

Banto の添付ファイル/画像管理 UI パッケージ（M20、オプション扱い）。
`AttachmentsPanel.svelte` が一覧・アップロード・削除・サムネイル/
ダウンロード表示を提供する（docs/design/attachments-plan.md §3.7）。トランスポート
非依存で、呼び出し側が `AttachmentsClient` を注入する
（アプリ固有 import は持たない、docs/conventions.md §5）。

## 使用例

```svelte
<script lang="ts">
	import { AttachmentsPanel, type AttachmentsClient } from '@banto/attachments';

	// アプリ側で REST/Tauri 実装を用意して注入する（package はトランスポートを知らない）
	declare const attachmentsClient: AttachmentsClient;
</script>

<AttachmentsPanel resource="items" resourceId="1" client={attachmentsClient} canWrite={true} />
```

## props（任意のもの）

- `canSave?: () => boolean` — ダウンロードの保存を始める直前（`client.downloadUrl` が解決した後）に呼ぶ。`false` を返すと保存せず、object URL を解放する。既定は常に保存。取得の間にセッションが終わった場合などに、保存だけを止めたいときに使う。
- `canOpen?: (item) => boolean` と `onOpen?: (item) => void` — 両方を渡すと、`canOpen` が `true` の行（サムネイルの無いファイルの一覧）に「開く」ボタンを出し、押すと `onOpen` に項目を渡す。何をどう開くかはアプリが決める（文言は `messages.open`）。片方でも無ければ出さない。

## 複数選択・ドラッグ&ドロップ・貼り付け

- `canWrite` のとき、ファイルは複数を選べる。パネルへのドロップ、パネルの中にフォーカスがあるときの画像の貼り付けでも追加できる（どれもすぐ送る。ボタンだけでも同じことができる）。ページ全体の貼り付けは拾わない。
- 1 件ずつ順に `client.upload` する。失敗はファイル名と理由を並べ、残りは送る。フォルダは送らない。
- 送っている間は次を受け付けない。`client`・`resource`・`resourceId` が替わる、`canWrite` が `false` になる、パネルが消える、のどれかで残りは送らない。すでに `client.upload` を呼んだ 1 件は止めず、元の宛先に届くことがある。
- 1 件の送信が 500ms を超えると進捗を出す（続けて送るときは、一度出たら次のファイルからは待たずに出す）。量は `client.upload` の第 4 引数 `onProgress(sentBytes, totalBytes)` で渡す（任意。呼ばないと量の無い動く棒になる。`sentBytes >= totalBytes` は「処理中…」）。
- 受け口の外に落としたファイルをブラウザが開かないようにするのはアプリの側（テンプレートは `lib/banto/fileDropGuard.ts`）。
- Tauri のアプリは、窓の `dragDropEnabled` を `false` にする（既定の `true` では、Windows の WebView2 にドロップが届かない）。

## `client` の差し替え

`client` が別のオブジェクトに替わると、`resource`・`resourceId` が同じでも一覧を読み直す（添付の ID が `client` をまたいで同じファイルを指すとは限らない）。読み直しを避けるには、同じオブジェクトを渡し続ける。

## 削除の確認

`confirmDelete` の答えは、尋ねたときに表示していたものにだけ効く。答える前に `client`・`resource`・`resourceId` が替わる、`canWrite` が `false` になる、パネルが消える、のどれかがあれば、`true` でも `client.remove` を呼ばない（答える前に元へ戻っても同じ。もう一度押す）。
すでに呼んだ 1 件は止めない。終わったときに別のレコードを表示していれば、その一覧・エラー・フォーカスは変えない。

## キーボードのフォーカス

フォーカスのあるボタンが消えるとき（一覧の読み直し、`canWrite` が `false` になる、表示するレコードが替わる）は、「アップロード」のボタンへ移す。
ボタンの無い閲覧専用では、パネルの見出し（`title`）へ移す。確認のダイアログが閉じたときに、元のボタンがもう無い場合も同じ。パネルの外にあるフォーカスは動かさない。

## 依存

`dependencies`/`peerDependencies` は空。`@banto/*` 間の import もゼロ
（オプションパッケージだが他オプションにも依存しない、docs/conventions.md §4・§5）。

## 導入方法

npm レジストリには公開していない。モノレポ内では `workspace:*`、
外部リポジトリからは git サブディレクトリ依存で消費する。詳細は
[../../docs/publishing.md](../../docs/publishing.md) を参照。

## 関連ドキュメント

- 本体リポジトリ: https://github.com/tyaro/banto
- 仕様: [docs/design/attachments-plan.md §3.7](../../docs/design/attachments-plan.md)（M20: 添付ファイル/画像管理 計画書、`@banto/attachments`）
