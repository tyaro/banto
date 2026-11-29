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
- 新しい crate は増えない（Tauri の本体の機能と `std`。決定 §9 の保存・印刷の設定のために、既に入っている
  `webview2-com`・`windows-core` を Windows 限定の直接の依存にする）。**アプリの CSP（`tauri.conf.json`・`security_headers.rs`）は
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
- **オーナーの承認（2026-11-29）**: この前提（フォルダの書き込み権限は運用で絞る）で良い。TOCTOU を閉じるための
  OS ごとの API は足さない。再検討の合図は上のまま。

### 9. ビューアの保存・印刷は既定で隠す。設定 `documents.allow_save_and_print` で出す（2026-11-29 の改訂）

オーナーの決定（2026-11-29）: 資料の窓の保存・印刷は**既定で隠し**、設定で表示に切り替えられるようにする。
対象は Windows（WebView2）だけで、macOS・Linux では何もしない（設定も読まれない）。

- **設定**: `settings` 表のキー `documents.allow_save_and_print`（conventions §6 のキーの規則どおり）。値が `true` の
  ときだけ出す。無い・空白・`false`・それ以外の値は隠す（読めない値で、既定より緩くしない）。書くのは
  `documents.dir` と同じ `settings_set`（管理者だけ・デスクトップだけ）。
- **隠すときに、資料の窓の WebView2 に入れる設定は 3 つ**（`with_webview` で受け取る controller から）:
  1. `ICoreWebView2Settings7::put_HiddenPdfToolbarItems` に `SAVE | SAVE_AS | PRINT`。ツールバーから保存・
     名前を付けて保存・印刷のボタンが消える。拡大縮小・ページ・回転・検索・全画面は残る。
  2. `ICoreWebView2Settings3::put_AreBrowserAcceleratorKeysEnabled(false)`。Ctrl+S・Ctrl+P（と Ctrl+Shift+P）が
     効かなくなる。ブラウザのほかのショートカット（Ctrl+F・F5・Ctrl+R・F12・Ctrl と `+`/`-`）も一緒に効かなくなる。
     検索と拡大縮小はツールバーのボタンで、スクロール・矢印・PageUp / PageDown はそのまま使える。
  3. `ICoreWebView2Settings::put_AreDefaultContextMenusEnabled(false)`。右クリックのメニュー（「印刷」
     「名前を付けて保存」がある）を出さない。

  出すとき（`true`）は、3 つとも既定に戻す（`NONE`・`true`・`true`）。

- **入れるのは資料の窓だけ**。メインの窓・パネルの窓のキーと右クリックは変わらない。
- **資料を読み込む前に入れる**。ツールバーの設定は「次の移動から」効き、Tauri が WebView2 を渡すのは窓が
  できた後になる。そこで Windows では、窓を**非表示のまま**、scheme が断る URL `banto-doc://localhost/blank`
  （404 の `text/plain`。フォルダは読まない）で作り、設定を入れてから資料へ移動して表示する。資料が既定の
  ツールバーで一瞬でも出ることは無く、ファイルを 2 度読むことも無い。Windows 以外は今までどおり資料の URL で作る。
- **設定を入れられなかったら開かない**（古い WebView2 のランタイムで `ICoreWebView2Settings7` が無い、など）。
  窓を壊し、コマンドはエラーを返す（フロントでは `open-failed`）。既定が「隠す」なので、失敗は閉じる側に倒す。
- **前に出す既存の窓も同じ規則に従う。** 設定を先に適用し、次に資料を読み直し、両方が通ってから最小化を戻して前面に出す。どちらかが失敗したら（Windows）、窓を壊して登録も消し、同じエラーを返す。前の設定のままの窓を前面に残さない。
- **設定を読むのは、資料を開く操作のたび**（新しい窓を作るとき、開いている窓を前に出して読み込み直すとき）。
  設定を変えると、次に開く資料から効く。開いたままの窓のキーと右クリックは、その資料をもう一度開くまで
  開いたときのまま。ツールバーのボタンだけは、WebView2 が同じプロファイルのほかの webview にも「次の読み込み
  から」伝える（下の「確かめたこと」）ので、別の資料を開いた後で読み込み直した窓は、新しい設定のボタンになる。
- **これは「写しを取らせない」保証ではない**。画面は撮影でき、ファイルそのものは資料のフォルダにある
  （フォルダを読める人はコピーできる）。見てよい資料を、うっかり保存・印刷しないための既定。
- **依存**（conventions §3 の「足す」側の例外、9 件目）: `webview2-com` 0.39 と `windows-core` 0.62 を、
  `apps/admin-template/src-tauri` の Windows 限定（`cfg(windows)`）の直接の依存にする。Tauri の `with_webview` が
  渡す controller は `webview2-com` の型で、`ICoreWebView2Settings3`・`7` へは `windows_core::Interface::cast` で
  たどる。どちらも tauri・wry が既に引いている版（0.39.1・0.62.2）に揃え、**`Cargo.lock` の crate は増えない**
  （558 のまま。増えるのは `admin-template` からの依存の辺 2 本）。`windows` crate は足さない（`windows-core` で
  足りる）。`unsafe` は COM の呼び出しの 1 か所（`local_documents.rs` の `apply_viewer_settings`）。
- capability と CSP は変えない。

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

保存・印刷を隠す方法（決定 §9）:

- **案 1（採用）**: WebView2 の設定（`HiddenPdfToolbarItems`・`AreBrowserAcceleratorKeysEnabled`・
  `AreDefaultContextMenusEnabled`）を資料の窓だけに入れる。保存・印刷だけを隠せて、拡大縮小・ページ・検索は
  残る。キーと右クリックの道も塞げる。欠点: `webview2-com`・`windows-core` を直接の依存にする（crate は
  増えない）、`unsafe` が 1 か所、Ctrl+F などほかのショートカットも一緒に効かなくなる。tauri 2 の
  `WebviewWindow::with_webview` で実現できた。
- **案 2（不採用）**: URL の断片 `#toolbar=0`。依存は要らないが、ツールバーが丸ごと消える（拡大縮小・ページの
  移動・検索も）。タッチパネルでは、ボタンが無いと拡大もページの指定もできない。キーと右クリックは残るので、
  Ctrl+P・Ctrl+S・右クリックから保存・印刷できる（隠したことにならない）。
- **キーを 1 つずつ塞ぐ案（不採用）**: controller の `AcceleratorKeyPressed` で Ctrl+S・Ctrl+P だけを止める。
  ほかのショートカットは残せるが、ハンドラーの登録と解除のコードが増え、塞ぐキーの一覧を自分で持つ（印刷は
  Ctrl+Shift+P もある。WebView2 が増やすと漏れる）。
- **右クリックのメニューから保存・印刷の項目だけを抜く案（不採用）**: `ContextMenuRequested` で項目を選んで
  消す。項目の並びは WebView2 の版で変わり、抜けを試験で固定できない。メニューごと出さない。
- **設定せず、既定で出したままにする案（不採用）**: #1081 の時点の形。オーナーの決定で既定を隠す側にした。

## 帰結

- テンプレートを写したアプリは、`src-tauri` の 3 か所（`src/local_documents.rs`・`lib.rs` のコマンドと
  `run()` の登録）と `src/lib/banto/openLocalDocument.ts` を取り込むと使える。規則は `banto-core`・
  `@banto/admin-core` の版を上げると付いてくる。フォルダを設定しないアプリでは何も開かない。
- PDF 以外（画像・Office の文書）は開かない。足すなら、種類ごとに「WebView が実行しない応答か」を決定 §4 に
  照らして判断する（HTML・SVG は不可）。
- 256 MiB を超える PDF は開けない（応答のために全体をメモリに読む）。
- Linux（WebKitGTK）では PDF が表示されない。macOS（WKWebView）は表示できる見込みだが未確認。
- ビューアの保存・印刷は既定で隠れる（決定 §9。Windows）。出すには `documents.allow_save_and_print` を `true` にする。
  隠している間は、資料の窓で Ctrl+F・F5 などブラウザのショートカットと右クリックのメニューも使えない。
  macOS・Linux では何も隠さない。
- **あわせて直したこと**: #1081 の時点では、開いている窓を前に出すときの「読み込み直し」が Windows で効いて
  いなかった。`WebviewWindow::navigate` は URL をそのまま WebView2 に渡し（窓を作るときの URL と違い、wry が
  書き換えない）、WebView2 は `banto-doc:` を知らないので、移動が起きない。Windows では
  `http://banto-doc.localhost/<n>/<名前>` の綴りで渡すようにした（決定 §9 の「設定してから資料へ移動」も同じ道）。
- **確かめたこと**（2026-11-29、開発機の Windows 11・WebView2。同じ作りの窓だけを開く使い捨ての試し書きで）:
  独自 scheme が `application/pdf`・`nosniff`・`inline` で返した PDF が、持ち物の窓のトップレベルで組み込みの
  ビューアに表示される。最初の移動は `http://banto-doc.localhost/<n>/<名前>` で `on_navigation` を通る。
  ハンドラーに届く要求は、その窓のラベルで、`banto-doc://localhost/<n>/<名前>` と `/favicon.ico` の 2 つ。
- **決定 §9 で確かめたこと**（2026-11-29、同じ開発機。本体と同じ順（非表示で作る → 設定 → 移動 → 表示）で窓だけを
  開く使い捨ての試し書きで、その窓だけを画像に取り、キーとクリックは OS から送って）:
  - 隠す設定: ツールバーに保存・印刷が出ない（検索・全画面・歯車は残る。歯車の中は「ツール バーをピン留めする」
    「ドキュメント プロパティの表示」だけ）。Ctrl+P で印刷の画面が、Ctrl+Shift+P で OS の印刷のダイアログが出ない。
    Ctrl+S・右クリックで、ダイアログもメニューも出ない。
  - 出す設定: 保存・印刷のボタンが出る。Ctrl+P で印刷の画面が、Ctrl+Shift+P で OS の印刷のダイアログが出る。
    右クリックでメニューが出る。
  - 設定を入れずに作った窓は既定（出る）。隠した窓 A の後に、出す設定の窓 B を開き、A を設定し直さずに
    読み込み直すと、A にもボタンが出る（ツールバーの設定はプロファイルに伝わる）。
  - `navigate` に `banto-doc://localhost/<n>/<名前>` を渡すと移動しない（ハンドラーに要求が来ない）。
    `http://banto-doc.localhost/<n>/<名前>` なら読み込む。窓を `/blank` で作ったときの要求は `/blank`・
    資料・`/favicon.ico` の順。
- **実機でまだ確かめていないこと**（CI はコンパイルと単体試験まで）: アプリ本体からボタンで開く一連の流れ、窓の
  閉じるボタンをタッチで押して閉じられる、メインの窓の devtools から `fetch('http://banto-doc.localhost/1/x.pdf')` や
  `location` の書き換えで何も読めない、PDF の中のリンクで窓が移動しない、ログアウト後に資料の窓を再読み込みすると
  401 になる、日本語の名前の PDF。決定 §9 では: アプリ本体で設定を切り替えて開く一連の流れ、開いている窓を
  前に出したときの読み込み直し（本体で）、タッチの長押しでメニューが出ないこと、`ICoreWebView2Settings7` の無い
  古いランタイムで開かずにエラーになること。
