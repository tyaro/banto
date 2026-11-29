# ADR-0040: 手元の PDF は、資料のフォルダの中だけを、アプリの別窓で開く

> English: [0040-local-pdf-document-window.en.md](0040-local-pdf-document-window.en.md)

- 状態: Accepted
- 日付: 2026-11-29
- 関連: Issue #1071（後半。前半は [ADR-0039](0039-external-url-opener.md)）/
  [conventions.md](../conventions.md) §1・§3・§5・§6・§10・§13 / [ADR-0037](0037-tauri-panel-plugin.md) /
  [レシピ](../recipes/open-local-pdf.md)

## コンテキスト

デスクトップ版（Tauri）の業務画面には、対策資料・手順書など**手元の PDF をアプリから開く**操作がある
（下流の設備監視画面は、タッチパネルで開いて閉じる）。テンプレートには、手元のファイルを画面に出す口が無い。
下流がアプリごとに足すと、**開いてよい場所の制限**（任意のパスを開かせない、`..` やシンボリックリンクで外へ出ない）を
アプリごとに作ることになる。conventions §6 は「ファイルパスにユーザー入力を使わない」で、これはパスが呼び出し側から
来る唯一の口になるので、境界を 1 か所に置いて試験で固定する。

[ADR-0039](0039-external-url-opener.md) は「`file:` は常に拒む。手元のファイルは別の口と別の範囲の決め方」と決めた。
この ADR がその別の口。

## 決定

### 1. 表示はアプリの別窓。独自の URI scheme `banto-doc` が PDF を返し、WebView の組み込みのビューアが描く

- 画面は相対パスで `local_document_open` コマンドを呼ぶ。コマンドがセッションを認可し、検査を通ったら
  ラベル `doc-<n>` の窓を作る。窓のトップレベルの URL は `banto-doc://localhost/<n>/<ファイル名>`
  （Windows の WebView2 では `http://banto-doc.localhost/...` に写る）。
- scheme のハンドラー（`register_asynchronous_uri_scheme_protocol`）が `Content-Type: application/pdf` で中身を返し、
  WebView2 の組み込みの PDF ビューアが表示する。**閉じるのは窓の閉じるボタン**（OS の部品なのでタッチで押せる）。
- 窓は呼び出した窓の持ち物（owned）にする。全画面・キオスクのメインの窓の後ろに隠れず、メインを閉じれば一緒に閉じる。
  同じ資料をもう一度開くと、新しい窓は作らず、開いている窓を前に出し、その窓の資料を読み込み直す。「同じ」は相対パスの文字列ではなく、
  **解決した後の正規化したファイル**で比べる（設定のフォルダを変えた後の同じ名前は、別の資料として新しい窓になる）。
  窓は開いたときのファイルだけを出す: 名前の解決先が変わった後の再読み込みは、新しいファイルに切り替わらず `not-found`。
- 新しい依存は無い（Tauri の本体の機能と `std` だけ）。**アプリの CSP（`tauri.conf.json`・`security_headers.rs`）は
  変えない**: PDF は別の窓のトップレベルの文書で、メインの画面はこの scheme を枠にも `fetch` にも使わない。

### 2. URL にパスを載せない。scheme は「コマンドが開いた窓」に「その窓の資料」だけを返す

当初の案は「URL のパスを、要求ごとに資料のフォルダの下へ解決する」だった。調べた結果、次の形に変えた。

- コマンドが、窓のラベル → 相対パスの対応を Rust の側の表（`LocalDocumentWindows`）に記録する。
- ハンドラーは**要求した webview のラベル**（`UriSchemeContext::webview_label`）で表を引き、その窓の相対パスだけを
  読む。**要求の URL からファイルのパスを作らない**。URL は `/<n>/<ファイル名>` で、`<n>` はその窓の番号と
  比べるだけ（WebView が同じ窓から出す `/favicon.ico` の要求に、PDF をもう一度返さないため）、`<ファイル名>` は
  ビューアの題名と保存の名前のための飾りで、読まない。
- だから、URL のデコード（`%2e%2e`・`%5c`）がパスに届く道が無い。メインの窓・パネルの窓がこの scheme に何を
  要求しても 404。資料の窓が別の資料を要求することもできない。認可（コマンドの `require_role`）を通らずに
  scheme から読む道も無い。

### 3. 検査は 2 段。本命は Rust の、要求ごとの検査

**Rust（本命）**: `banto-core` の `local_document`（Tauri を知らない純粋な関数。`cargo test -p banto-core` で、
`src-tauri` をコンパイルしない CI のジョブでも走る）。ハンドラーは要求のたびに、セッション・フォルダの設定・
次の 4 段を全部やり直す。コマンドの時点の検査は、画面に理由を返すためだけにある。

1. **文字列**（ファイルに触る前）: 空でない、1024 バイト以下、制御文字（NUL を含む）なし、`:`（ドライブ・
   ドライブ相対 `C:a.pdf`・NTFS のストリーム）なし、`* ? " < > |` なし、先頭が `/`・`\` でない（絶対パス・UNC・
   `\\?\`）。区切りは**どの OS でも `/` と `\` の両方**。各区間は空・`.`・`..` でなく、末尾が `.`・空白でなく
   （Windows は末尾の `.` と空白を落とすので、`.. ` が `..` になる）、Windows のデバイス名（`NUL.pdf` など）でない。
   最後の区間は `.pdf`（ASCII の大文字小文字は問わない）。**パーセントのデコードはしない**。
2. **フォルダ**: 設定の値は絶対パスで、`canonicalize` できて、ディレクトリである。
3. **ファイル**: 検査済みの区間を 1 つずつ正規化したフォルダに足し、`canonicalize`（シンボリックリンク・
   ジャンクション・大文字小文字を OS が解決）。結果が正規化したフォルダの下にあることを **パスの要素の単位**で
   確かめる（`Path::starts_with`。文字列の前方一致ではないので、`docs` に対する兄弟の `docs2` は外）。
   リンクを解決した後の本当の名前も `.pdf` であること。
4. **中身**: 普通のファイルで、256 MiB 以下で、先頭が `%PDF-`（マジックバイト。conventions §6 の添付と同じ考え）。

**フロント（事前の検査）**: `@banto/admin-core` の `checkLocalDocumentPath` が 1. と同じ規則を持ち、通らない物は
コマンドを呼ばずに理由を返す。2 つの規則は 1 つの fixture（`crates/banto-core/testdata/local-document-paths.json`）を
両方の試験が読んで揃える。フロントの検査を通らずにコマンドを直に呼んでも、得る物は無い。

フォルダの外を指すリンクは、理由を「見つからない」と同じ `not-found` で返す（区別すると、フォルダの外に
ファイルがあるかどうかが分かる）。

### 4. scheme は、WebView が実行する種類の応答を返さない（capability を与えないだけでは足りない）

資料の窓のラベル `doc-*` は、どの capability にも入れない（`capabilities/default.json` は `main` と `panel-*`）。
これで plugin のコマンド（パネルの窓・opener・`core:*`）は断られる。

ただし、**これだけではアプリのコマンドは守れない**。Tauri 2 は、登録した独自 scheme のページをアプリ自身の
origin と同じ「ローカル」として扱い、アプリのコマンド（`invoke_handler` の物）は、アプリの ACL のマニフェストを
作っていない限り capability で絞られない（`tauri` 2.12 の `webview/mod.rs` で確かめた）。つまり、この origin で
スクリプトが動けば、ログイン中のセッションの権限でコマンドを呼べる。そこで、**この origin でスクリプトが
動く応答を出さない**ことを境界にする。

- 200 で返すのは 1 種類だけ: `Content-Type: application/pdf`・`X-Content-Type-Options: nosniff`・
  `Content-Disposition: inline` で、中身の先頭が `%PDF-` の物。
- 断るときは全部 `text/plain`（理由のコードだけ）で、`Content-Security-Policy: default-src 'none'; sandbox` を付ける。
- 資料の窓は、この scheme の外へ移動しない（`on_navigation`）、新しい窓を開かない（`on_new_window` は `Deny`）。
  PDF の中のリンクは押しても何も起きない。
- コマンドは、資料の窓から呼ばれたら断る（念のため）。
- PDF の応答に CSP は付けない（`sandbox`・`object-src` は Chromium の PDF ビューア自体を止める）。

### 5. 資料のフォルダは設定 `documents.dir`。未設定なら機能は無効

- `settings` 表のキー `documents.dir`（conventions §6 のキーの規則どおり）に絶対パスを入れる。無い・空白だけなら
  機能は無効で、`not-configured` を返す。フォルダが無い・ディレクトリでない・届かない共有は `root-unavailable`。
- 書くのは、管理者だけ・デスクトップだけ（`settings_set`、または設定画面の `documents_dir_set`。監査はどちらもキーだけで、
  パスは監査に入れない）。
  **`settings` を書く REST の口は無い**ので、LAN のクライアントはフォルダを動かせない。
- 読むのは要求のたび。設定を変えると、再起動なしで次の要求から効く。
- 設定の画面（設定 → データ管理 →「資料のフォルダ」）は、管理者のデスクトップにだけ出す。保存の前に、絶対パスで存在する
  フォルダかを `banto_core::local_document::check_document_root` で確かめ、だめなら保存せず理由を返す（空 = 無効）。
  フォルダを選ぶダイアログは新しい依存（`tauri-plugin-dialog`）になるので持たず、手入力にする。
  この検査は管理者への案内で、守りは要求ごとの検査のまま（設定を `settings_set` で直接書いても、開くときに確かめ直す）。

### 6. 認可と監査

- `local_document_open` はどのロールでも呼べる（`require_role(Viewer)`。セッションが無ければ `Unauthorized`）。
  読み取りなので監査しない（conventions §1）。デスクトップだけの操作で、REST の対は無い（`verify:architecture` の
  rule 8 は desktop-only に分類）。
- ハンドラーも要求のたびに**今のセッション**を確かめる。ログアウト・アカウントの削除の後は、開いたままの窓の
  読み込み・再読み込みは 401 になる（表示済みの内容は、窓を閉じるまで残る）。

### 7. フロントの口は `@banto/admin-core` の `openLocalDocument`。ブラウザでは `unavailable`

`packages/admin-core/src/localDocument.ts`。`checkLocalDocumentPath`（検査だけ）と `openLocalDocument`（検査して開く）。
[ADR-0039](0039-external-url-opener.md) と同じ流儀: **例外を投げず** `{ ok: true, path }` か `{ ok: false, reason }`、
`isTauri`・`invoke` は注入（conventions §5）、文言はアプリが持つ（§13）。テンプレートの
`src/lib/banto/openLocalDocument.ts` が配線する。`openExternalUrl` とは別の口のまま（あちらは `file:` を常に拒む）。

ブラウザ（LAN 配信・デモ）では `unavailable` を返す。**LAN の閲覧者にサーバーの手元のファイルを配るのは、
この PR の範囲の外**（別の境界になる: REST の口・認可・監査・ストリーム・CSP。必要になったら別の判断）。

### 8. TOCTOU と、閉じていない穴

- 3. の `canonicalize` と読み取りの間に、**資料のフォルダに書ける人**が途中の要素をリンクに差し替えると、
     フォルダの外を開ける。`std` には「このパスを、リンクをたどらずに開く」が無く、閉じるには OS ごとのハンドルの
     API（`windows-sys`・`libc` の `unsafe`）が要る。今は足さない。差し替えても、4. の `%PDF-` は**実際に読んだ中身**に
     掛かるので、出せるのは「同じ OS のユーザーが読める別の PDF」まで。大きさは開いたハンドルから読み、
     読む量も上限で切る。
- フォルダの中のハードリンクは、外のファイルと見分けられない。作るにはフォルダへの書き込みが要る。
- つまり前提は「**資料のフォルダに書ける人は、アプリの利用者に見せる PDF を決められる人**」。フォルダの
  書き込み権限は運用で絞る（レシピに書く）。再検討の合図: 利用者が書けるフォルダを資料のフォルダにしたい、
  という要請が出たとき。

## 検討した代替案

- **案 A（採用）**: アプリの別窓 + 独自 scheme + 組み込みの PDF ビューア。アプリの中で完結し、タッチで閉じられ、
  依存が増えず、範囲の検査を自前の 1 か所で持てる。欠点: WebView に PDF ビューアが無い環境（Linux の
  WebKitGTK）では表示できない。scheme の origin がローカル扱いになる点を、応答の種類で守る必要がある（決定 §4）。
- **案 B（不採用）**: OS の既定のアプリで開く（導入済みの `tauri-plugin-opener` の `open_path`）。capability の
  path の scope は静的な glob で、設定で決まるフォルダに合わないので、結局は自前のコマンドで同じ検査をしてから
  Rust の側で開くことになる。そのうえで、アプリの外に出る（キオスク・全画面から抜ける）、タッチでの操作と閉じ方が
  外部のアプリ次第、既定のアプリが PDF ビューアとは限らない（検査と起動の間の差し替えで、PDF でない物を OS に
  渡しうる。案 A は読んだ中身を自分で確かめて自分で描く）。
- **`banto-tauri-panel` の pop-out の窓を流用する案（不採用）**: パネルの窓はアプリのルート（`panel/{id}`）を
  描く窓で、既定の capability（IPC）を持つ。そこに PDF を出すには `<iframe>`・`<embed>` で枠に入れることになり、
  CSP に `frame-src`・`object-src` を足す（デスクトップと LAN の 2 つの定義は connect-src 以外を一致させる規約なので、
  LAN の応答も緩む）。IPC を持つページと PDF が同じ窓に入る。位置の記憶・「閉じた」の通知などパネルの機能は
  資料には要らない。
- **URL にパスを載せ、要求ごとに解決する案（当初の案、不採用）**: 決定 §2。デコードの扱いという攻撃面が増え、
  認可を通らずにフォルダの中の別の PDF を読める道が残る。
- **Tauri の asset protocol（`convertFileSrc`）を使う案（不採用）**: scope は設定ファイルの静的な glob で、
  実行時に決まるフォルダには `allow_directory` で広げることになり、拡張子・中身の検査も、要求ごとの
  セッションの確かめも入らない。CSP に `asset:` を足す必要もある。
- **フォルダを固定（`<データフォルダ>/documents`）にする案（不採用）**: 設定が要らず単純だが、資料は共有フォルダや
  別のドライブに置く運用が普通で、Issue も「設定で決めたフォルダ」を求めている。
- **フォルダを環境変数で渡す案（不採用）**: デスクトップのアプリは利用者がアイコンから起動するので、環境変数は
  運用に合わない（`banto-serve` の `BANTO_*` は headless の話）。
- **PDF.js を同梱して自前で描く案（不採用）**: どの WebView でも同じ見た目になるが、大きな依存が増え（conventions §3）、
  描画のページにスクリプトと PDF が同居する。
- **例外を投げる案（不採用）**: ADR-0039 と同じ理由。

## 帰結

- テンプレートを写したアプリは、`src-tauri` の 3 か所（`src/local_documents.rs`・`lib.rs` のコマンドと
  `run()` の登録）と `src/lib/banto/openLocalDocument.ts` を取り込むと使える。規則は `banto-core`・
  `@banto/admin-core` の版を上げると付いてくる。フォルダを設定しないアプリでは何も開かない。
- PDF 以外（画像・Office の文書）は開かない。足すなら、種類ごとに「WebView が実行しない応答か」を決定 §4 に
  照らして判断する（HTML・SVG は不可）。
- 256 MiB を超える PDF は開けない（応答のために全体をメモリに読む）。
- Linux（WebKitGTK）では PDF が表示されない。macOS（WKWebView）は表示できる見込みだが未確認。
- ビューアのツールバーには保存と印刷のボタンがある（WebView2 の組み込みの物）。見てよい資料の写しを保存・印刷できる。
  止めたいという要請が出たら、ビューアの設定（WebView2 の `HiddenPdfToolbarItems`）を別に検討する。
- **確かめたこと**（2026-11-29、開発機の Windows 11・WebView2。同じ作りの窓だけを開く使い捨ての試し書きで）:
  独自 scheme が `application/pdf`・`nosniff`・`inline` で返した PDF が、持ち物の窓のトップレベルで組み込みの
  ビューアに表示される。最初の移動は `http://banto-doc.localhost/<n>/<名前>` で `on_navigation` を通る。
  ハンドラーに届く要求は、その窓のラベルで、`banto-doc://localhost/<n>/<名前>` と `/favicon.ico` の 2 つ。
- **実機でまだ確かめていないこと**（CI はコンパイルと単体試験まで）: アプリ本体からボタンで開く一連の流れ、窓の
  閉じるボタンをタッチで押して閉じられる、メインの窓の devtools から `fetch('http://banto-doc.localhost/1/x.pdf')` や
  `location` の書き換えで何も読めない、PDF の中のリンクで窓が移動しない、ログアウト後に資料の窓を再読み込みすると
  401 になる、日本語の名前の PDF。
