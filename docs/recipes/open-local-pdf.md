# レシピ: 手元の PDF をアプリの別窓で開く（`openLocalDocument`）

作成日: 2026-11-29（#1071 の後半。トラックB＝アプリ作者向け）

対策資料・手順書など、**PC の手元（または共有フォルダ）にある PDF** を、画面のボタンからアプリの別の窓で開く。
開けるのは**設定で決めた資料のフォルダの中の `.pdf` だけ**。デスクトップ版（Tauri）の機能で、ブラウザ版
（LAN 配信・デモ）では開かない（`unavailable`）。設計と判断は [ADR-0040](../adr/0040-local-pdf-document-window.md)。

> 外部の URL を開くのは別の関数（[open-external-url.md](open-external-url.md) の `openExternalUrl`）。あちらは
> `file:` を常に拒む。手元のファイルはこのレシピの口だけを使う。

## 1. 使い方

テンプレート（`apps/admin-template`）は配線を済ませてある。資料のフォルダを設定し（§3）、画面からは
`#lib/banto/openLocalDocument` を呼ぶ:

```svelte
<script lang="ts">
	import { openLocalDocument } from '#lib/banto/openLocalDocument';
	import * as m from '#lib/paraglide/messages.js';

	// 資料のフォルダからの相対パス（例: "pump/P-101-対策.pdf"）
	let { documentPath }: { documentPath: string } = $props();
	let failure = $state<string | null>(null);

	async function openDocument() {
		const result = await openLocalDocument(documentPath);
		failure = result.ok ? null : result.reason; // reason ごとに文言を分ける
	}
</script>

<button type="button" onclick={openDocument}>{m['equipment.openDocument']()}</button>
{#if failure}<p role="alert">{m['equipment.openDocumentFailed']()}</p>{/if}
```

- 渡すのは**資料のフォルダからの相対パス**。区切りは `/` でも `\` でもよい。絶対パス・`..` は渡せない（§2）。
- **例外は投げない**。戻り値は `{ ok: true, path }`（窓を開いた。同じ資料の窓が開いていれば、それを前に出して読み込み直した）か
  `{ ok: false, reason }`。文言はアプリのキーで出す（`@banto/admin-core` は文言を持たない）。
- 開いた窓は、**窓の閉じるボタン**で閉じる（タッチで押せる）。窓はメインの窓の上に出て、メインを閉じると一緒に閉じる。
- ボタンを出すかどうかを先に決めたいときは `checkLocalDocumentPath(path)`（文字列の検査だけ。ファイルがあるかは見ない）と
  `isTauri()`（`#lib/banto/environment`）を使う。ブラウザ版ではボタンを出さないのが素直。

`reason` の種類:

| `reason`           | 意味                                                                                                |
| ------------------ | --------------------------------------------------------------------------------------------------- |
| `invalid-path`     | 文字列でない・空・絶対パス・ドライブ名・UNC・`.` や `..` の区間・制御文字など（§2）                 |
| `not-pdf`          | 名前が `.pdf` で終わらない。または、ファイルの中身が PDF でない（先頭が `%PDF-` でない）            |
| `unavailable`      | デスクトップ版でない（ブラウザ）                                                                    |
| `not-configured`   | 資料のフォルダが設定されていない（機能は無効）                                                      |
| `root-unavailable` | 設定されたフォルダが使えない（無い・フォルダでない・共有に届かない）                                |
| `not-found`        | フォルダの中にそのファイルが無い（リンクでフォルダの外を指している場合も、同じ `not-found` になる） |
| `too-large`        | 256 MiB を超える                                                                                    |
| `open-failed`      | コマンドが失敗した（`error` に中身。ログインしていない、窓を作れなかった、など）                    |

## 2. 開ける範囲

**資料のフォルダの中にある、本物の PDF だけ**。検査は Rust の側（`banto-core` の `local_document`）が、窓が中身を
読むたびに行う。フロントの `checkLocalDocumentPath` は同じ規則で先に答えるだけで、守りの本体ではない。

- 相対パスだけ。先頭の `/`・`\`（絶対パス・UNC・`\\?\`）、`:`（`C:\...`・`C:a.pdf`・NTFS のストリーム）は拒む。
- `.`・`..` の区間、空の区間（`a//b.pdf`）、末尾が `.` や空白の区間、制御文字（NUL を含む）、`* ? " < > |`、
  Windows のデバイス名（`NUL.pdf`・`CON.pdf`・`COM1.pdf` など）は拒む。
- 名前は `.pdf` で終わる（`A.PDF` も可）。**中身も確かめる**: 先頭が `%PDF-` でないファイルは、名前が `.pdf` でも開かない。
- **リンクをたどった先がフォルダの外なら開かない**（シンボリックリンク・ジャンクション。`canonicalize` で解決して
  から、フォルダの下にあることをパスの要素の単位で確かめる。`docs` に対する `docs2` は外）。フォルダの中へ戻るリンクは開く。
- パーセントのデコードはしない（`%2e%2e` は、そういう名前のフォルダとして探す）。日本語・空白・`%` を含む名前はそのまま渡す。
- 1,024 バイト（UTF-8）を超えるパス、256 MiB を超えるファイルは開かない。
- どのロールでも開ける（ログインは要る）。読み取りなので監査ログには残らない。ログアウトした後は、開いたままの窓を
  再読み込みしても読めない。

## 3. 資料のフォルダを設定する

設定のキー **`documents.dir`** に、フォルダの**絶対パス**を入れる（例 `D:\banto-docs`、`\\fileserver\share\manuals`）。
無い・空白だけなら機能は無効（`not-configured`）。読むのは要求のたびなので、変えた後の再起動は要らない。

入れ方は 2 つ（既定は **b**。テンプレートの設定画面に欄がある）:

**a. 初回起動の seed**（置き場所が決まっている専用機向け）。`apps/admin-template/core/src/first_boot.rs`:

```rust
pub const FIRST_BOOT_SETTINGS: &[(&str, &str)] = &[("documents.dir", r"D:\banto-docs")];
```

新しい DB の最初の起動で 1 回だけ入る（既に起動した DB には入らない）。

**b. 管理者の画面から**。**設定 → データ管理 →「資料のフォルダ」**の欄に絶対パスを入れて保存する（管理者だけ・
デスクトップだけ。LAN のブラウザには出ない）。保存の前に、絶対パスで、存在するフォルダ（ファイルは不可）かを
確かめ、だめなら保存せず理由を画面に出す。空にして保存すると機能は無効になる。実体は `apps/admin-template/src-tauri/src/documents_setting.rs`
の `documents_dir_get` / `documents_dir_set`（監査は `settings_set` と同じ `settings_change` で、キーだけが残り、
パスは残らない）、画面は `src/routes/(app)/settings/DocumentsDirCard.svelte`、呼び出しは `src/lib/banto/documentsDir.ts`。

自分の画面から値を入れたいときは、これらをそのまま使うか、既存のコマンド `settings_set`（フォルダの検査は付かない）を
provider 層から呼ぶ:

```ts
// src/lib/banto/documentsAdmin.ts（アプリ側に作る）
import { invoke } from '@tauri-apps/api/core';

export const setDocumentsDir = (dir: string) =>
	invoke('settings_set', { key: 'documents.dir', value: dir });
export const getDocumentsDir = () =>
	invoke<string | null>('settings_get', { key: 'documents.dir' });
```

フォルダを選ぶダイアログ（`tauri-plugin-dialog`）は依存が増えるので持たない。パスは手入力。`settings` を書く REST の口は
無いので、LAN のクライアントからフォルダは変えられない。

**保存・印刷を出す**（Windows）。資料の窓のビューアは、既定で**保存・印刷を隠す**: ツールバーの保存・
名前を付けて保存・印刷のボタン、Ctrl+S・Ctrl+P などのキー、右クリックのメニューが出ない（拡大縮小・ページ・
検索・全画面のボタンは残る）。出したいときは、設定のキー **`documents.allow_save_and_print`** を `true` にする
（`documents.dir` と同じ入れ方。`true` 以外の値・未設定は隠す）:

```ts
export const setAllowSaveAndPrint = (allow: boolean) =>
	invoke('settings_set', {
		key: 'documents.allow_save_and_print',
		value: allow ? 'true' : 'false'
	});
```

読むのは資料を開く操作のたびなので、変えた後の再起動は要らない（次に開く資料から効く。開いたままの窓は、
その資料をもう一度開くと新しい設定になる）。**これは写しを取らせない保証ではない**: 画面は撮影でき、ファイル
そのものは資料のフォルダにある。見てよい資料を、うっかり保存・印刷しないための既定。

**フォルダの書き込み権限は絞る**。資料のフォルダに書ける人は、「アプリの利用者に見せる PDF」を決められる人になる
（中にリンクを置けば、検査と読み取りの間の差し替えで、同じ OS のユーザーが読める別の PDF を出せる余地が残る。
ADR-0040 §8）。利用者が自由に書けるフォルダ（ダウンロード・デスクトップなど）を資料のフォルダにしない。

## 4. 仕組み（守っている所）

| 段                 | 何をするか                                                                                                                     |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------ |
| フロントの検査     | `checkLocalDocumentPath`。通らないパスはコマンドを呼ばない                                                                     |
| コマンド           | `local_document_open`。セッションを確かめ、フォルダ・パス・中身の先頭を検査してから、ラベル `doc-<n>` の窓を作る               |
| scheme `banto-doc` | 窓の中身を返す口。**コマンドが開いた窓に、その窓の資料だけ**を返す。URL のパスは読まない                                       |
| 要求ごとの検査     | 窓が読むたびに、セッション・フォルダの設定・パス・リンク・拡張子・大きさ・`%PDF-` を全部やり直す                               |
| 応答の種類         | 200 は `application/pdf`（`nosniff`）だけ。断るときは `text/plain`。スクリプトが動く応答は出さない                             |
| 窓                 | capability を持たない（plugin のコマンドは呼べない）。ほかの URL へ移動しない・新しい窓を開かない                              |
| ビューアの設定     | Windows: 資料を読み込む前に、保存・印刷のボタン・キー・右クリックを隠す（`documents.allow_save_and_print` が `true` なら出す） |

CSP の変更は要らない（PDF は別の窓のトップレベルの文書で、メインの画面はこの scheme を枠にも `fetch` にも使わない）。

## 5. 制限

- **PDF だけ**。画像・Office の文書・HTML は開かない。
- **デスクトップ版だけ**。LAN の閲覧者（ブラウザ）にサーバーの手元の PDF を配る機能は無い。
- 表示は WebView の組み込みの PDF ビューア（Windows は WebView2）。**Linux（WebKitGTK）には PDF ビューアが無く、
  表示されない**。macOS は未確認。
- PDF の中のリンクは、押しても何も起きない（窓はほかの場所へ移動しない）。外部のページを案内したいときは、
  アプリの画面に `openExternalUrl` のボタンを別に置く。
- 256 MiB を超える PDF は開けない（全体をメモリに読んで返す）。
- 資料を差し替えた後は、窓を開き直すと新しい中身になる（キャッシュしない）。
- `documents.dir` を別のフォルダに変えると、開いたままの窓は前のフォルダの資料のまま（再読み込みすると `not-found`）。
  同じ相対パスをもう一度開くと、新しいフォルダの資料が新しい窓で開く。
- 窓の位置・大きさは覚えない（開くたびに既定の大きさ）。
- ビューアの保存・印刷は既定で隠れる（§3。Windows の WebView2）。隠している間は、資料の窓で Ctrl+F・F5 などの
  ブラウザのショートカットと右クリックのメニューも使えない（検索・拡大縮小はツールバーのボタンで行う）。
  macOS・Linux では隠さない。隠していても、画面の撮影と、フォルダにあるファイルのコピーは止められない。
- WebView2 のランタイムが古く、保存・印刷を隠す設定を入れられないときは、資料を開かずに `open-failed` を返す。

## 6. テンプレートを写さずに作ったアプリで使う

1. `src-tauri/src/local_documents.rs` をテンプレートから写す（`require_role`・`AppState`・`settings` の読み方を
   自分のアプリに合わせる）。`banto-core` は `local_document` を持つ版にする。`src-tauri/Cargo.toml` の
   `[target.'cfg(windows)'.dependencies]` に `webview2-com = "0.39"` と `windows-core = "0.62"` を足す（保存・印刷を
   隠す設定に使う。tauri が既に引いている版なので、crate は増えない）。
2. `src-tauri/src/lib.rs`: `mod local_documents;`、コマンド `local_document_open`、`run()` の
   `.manage(local_documents::LocalDocumentWindows::default())` と
   `.register_asynchronous_uri_scheme_protocol(local_documents::SCHEME, local_documents::handle_request)`、
   `generate_handler!` に `local_document_open`。
3. capability は**足さない**。`windows` に `doc-*` や `*` を書かない（資料の窓に capability を与えない）。
   フロントから窓を作る permission（`core:webview:allow-create-webview-window` など）も足さない。
   テンプレートの `src/lib/banto/openLocalDocument.test.ts` がこの 2 つを固定しているので、一緒に写す。
4. フロントは `@banto/admin-core` の `openLocalDocument(path, { isTauri, invoke })` に、アプリの `isTauri` と
   `@tauri-apps/api/core` の `invoke` を渡す（テンプレートの `src/lib/banto/openLocalDocument.ts` が見本）。
