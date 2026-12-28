# ADR-0041: 画面の中の PDF の表示は、pdf.js に依存する新しいオプションのパッケージ `@banto/pdf-viewer-svelte` に置く

> English: [0041-pdf-viewer-package.en.md](0041-pdf-viewer-package.en.md)

- 状態: Accepted
- 日付: 2026-12-10（オーナー決定: オプションのパッケージにし、依存を足す例外を ADR に残す）
- 関連: Issue #1189 / [conventions.md](../conventions.md) §3・§4・§5・§9・§13 /
  [template-scope.md](../template-scope.md) §1・§3・§3.1 /
  [ADR-0040](0040-local-pdf-document-window.md)（手元の PDF の別窓）・[ADR-0036](0036-touch-keys-package.md)・
  [ADR-0020](0020-image-assets-package.md)・[ADR-0005](0005-i18n-paraglide.md)・
  [ADR-0013](0013-sysinfo-system-metrics-feature.md)

## コンテキスト

業務画面で、サーバーに置いた PDF（手順書・資料）を**画面の中のダイアログで**読ませたい場面が、複数の下流にある
（Issue #1189）。ブラウザーの PDF の表示に頼る形は、banto の画面では使えない。

- 画面の CSP は `default-src 'self'` で、`frame-src`・`object-src` もそれに従う。blob の URL は iframe・object に
  出せない。
- API は bearer token を要る。PDF の URL をそのまま iframe や新しいタブに渡せない。
- キオスク（全画面・タッチ）では、ブラウザーの PDF のツールバーは押しにくい。見た目と操作も WebView2 と
  ブラウザーで違う。

下流の 1 つは、pdf.js（`pdfjs-dist`）で canvas に描く部品を、利用側の名前や仕様を入れない形で既に持っている。
ほかの下流でも同じものが要る。一方で banto は依存を足さない（conventions §3）。`@banto/*` のパッケージは
`dependencies` が空で、素の import は `svelte` だけ、という決まりを機械検査で守ってきた（§4・§5）。
PDF を描くには、この決まりに例外が要る。

## 決定

### 1. 新しいオプションのパッケージ `@banto/pdf-viewer-svelte`（`packages/pdf-viewer-svelte`）に置く

- 部品は `PdfViewer`（Svelte 5）1 つ。PDF のバイト列（`ArrayBuffer`）を受け取り、1 ページずつ canvas に描く。
  **読み出しと認証は呼び出し側が持つ**（`apiFetch` などで読んだバイト列を渡す。conventions §5 の注入の形）。
- ページ送りと、「幅に合わせる」を基準にした倍率の段（既定 0.5〜3 倍）。数値の入力は持たない。ボタンの 1 辺は
  CSS 変数 `--banto-pdf-viewer-button-size`（既定 48px。theme には足さない。touch-keys と同じ扱い）。
- `devicePixelRatio` を掛けた大きさで描き、置き場所の幅が変わったら描き直す。canvas の面積には上限を置き、
  超えるときは密度を落とす（画面上の大きさは変えない）。
- 中身が替わる・`null` になる・部品が外れると、前の文書を `destroy` する。追い越された読み込みと描画の結果は
  捨てる（ページは画面の外の canvas に描き、今の実行のものだけを見えている canvas に写す）。
- 開けない（壊れている・PDF でない・パスワードつき）ときと、ページを描けないときは、部品の中で知らせる
  （状態は部品が持つ。conventions §5）。
- 文言は関数の束 `PdfViewerMessages`（日本語の既定つき）を `messages` で受ける。辞書も Paraglide も持たない
  （conventions §13）。
- ページの範囲と倍率の段・canvas の大きさの計算は、IO も DOM も無い関数（`src/core/`）にして単体試験する。
- `@banto/ui`（コア）には足さない。コアに依存が入ると、PDF を使わないアプリも全部が継承する。

### 2. `pdfjs-dist` を実行時の依存にする（conventions §3 の「足す」側の例外、10 件目）

- `packages/pdf-viewer-svelte/package.json` の `dependencies` に `pdfjs-dist`（6.5 系、Apache-2.0）を 1 つ。
  **`@banto/*` で実行時の依存を持つのは、このパッケージだけ**。
- **使うときに読む**。`pdfjs-dist` に触るのは `src/pdfjs.ts` の 1 ファイルで、動的 `import()` にする。PDF を
  開かないかぎり、アプリは pdf.js を読まない（バンドラーは別のチャンクに分ける）。
- **URL は全部、呼び出し側が渡す**。worker（`pdf.worker.min.mjs`）・CMap・標準フォントの置き場所を、パッケージは
  推測しない。アプリが自分の配信元に置いたファイルを指せる（CSP の `script-src 'self'` のまま。CDN は使わない）。
- **WebAssembly は既定で使わない**（`wasmUrl` を渡したときだけ）。banto の CSP は `'wasm-unsafe-eval'` を許して
  いない。JPEG 2000・JBIG2 の画像は遅くなるか、出ないことがある。
- **使うのは描画だけ**。pdf.js のビューア（`web/`）・文字のレイヤー・注釈のレイヤー・フォーム・PDF の中の
  スクリプトの実行（`pdf.sandbox`）は読まない。PDF の中のリンクは押せない。
- `peerDependencies` にはしない。Git のタグで入れる下流（[ADR-0011](0011-git-tag-distribution.md)）で、
  `dependencies` なら pnpm が一緒に入れ、版を決める場所が 1 つで済む。
- ルートの `package.json` の `pnpm.ignoredOptionalDependencies` に `@napi-rs/canvas` を足す。`pdfjs-dist` の
  optionalDependencies で、Node で描くときにだけ使うネイティブのバイナリ。ブラウザーでは要らないので、
  banto の lockfile には入れない（lockfile に増えるのは `pdfjs-dist` の 1 つ）。

### 3. 機械検査の例外は、名前を挙げた 1 件だけ

`scripts/verify-architecture.mjs` に `PACKAGE_DEPENDENCY_ALLOWLIST` を置く。rule `empty-deps` と
`package-bare-imports` がここを見る。

- `packages/pdf-viewer-svelte` の `dependencies` は、ちょうど `pdfjs-dist` だけ（増えても、消えたのに項目が
  残っても落ちる）。`peerDependencies` は例外なく空。
- `pdfjs-dist` を import できるのは `packages/pdf-viewer-svelte/src/pdfjs.ts` だけ。
- ほかのパッケージの決まりは変わらない（依存は空、素の import は `svelte`・`svelte/*` だけ）。

### 4. テンプレートのアプリには、今は配線しない（PR1 の時点。PR2 で `/ui-demo` に配線した。§6）

この ADR の PR（PR1）は、パッケージ本体・単体試験・登録まで。admin-template は依存しない。scaffold は
どのプリセットでも触れず、基準画像も変わらない（image-assets と同じ形、template-scope §3.1）。

次の PR（PR2）で、`/ui-demo` への配線（scaffold の remover つき。touch-keys と同じ形）、CSP の下での e2e
（フォントを埋め込んでいない CJK の PDF を fixture にする）、worker と CMap の配り方のレシピを足す。

### 5. 外部利用 fixture（rule `external-consumer-fixture`）の扱い

`.svelte.ts` を持たないので、rule の対象外（`optimizeDeps.exclude` も要らない）。fixture の ref は直近のタグ
（v11.6.0）で、このパッケージはそのタグに無いので、準備の PR では fixture に足さなかった（ADR-0036 §3 と同じ）。
依存を持つ初めてのパッケージなので、このパッケージを含むタグ v11.7.0 を切った後（後片付けの PR）、fixture の依存と
import に足した。外から入れたときに `pdfjs-dist` が付いてくること、`PdfViewer`・`pdfjsAssetUrls` の型の確認と、
`vite.config` の `pdfjsAssets()`（`@banto/pdf-viewer-svelte/vite`）を含むビルドが通ることを確かめる。fixture の
`package.json` には、レシピの勧めどおり `pnpm.ignoredOptionalDependencies: ["@napi-rs/canvas"]` も置いた。

### 6. `/ui-demo` への配線と、worker・CMap・標準フォントの配り方（PR2、2026-12-10 追記）

**配線**: テンプレートの配線は `/ui-demo` のカード 1 枚だけ（touch-keys と同じ形）。同梱の見本の PDF を `fetch` で
読み、`@banto/ui` の Modal の中の `PdfViewer` に渡す。scaffold は remover `pdfViewer` を持ち、`minimal`・`standard`・
`display` で外す（`full` は残す）。取得中に別の PDF へ切り替えた・閉じた後に届いた応答は、**呼び出し側が世代番号で
照合して捨てる**（部品は渡された `data` の追い越しは捨てるが、アプリの取得の順番は知らない）。レシピも同じ形で書く。

**配り方**: パッケージが Vite のプラグイン `pdfjsAssets()`（`@banto/pdf-viewer-svelte/vite`）を持つ。

- `vite dev` では、`/pdfjs/<版>/...` への要求に `pdfjs-dist` のファイルを返す。`vite build` では、同じファイルを
  クライアントの出力に `pdfjs/<版>/...`（ハッシュなしの名前）で出す。`adapter-static` の出力・`banto-serve`
  （`embed-ui`）・Tauri のバンドルに、ほかの静的なファイルと同じように入る。
- **URL に `pdfjs-dist` の版を入れる**（`/pdfjs/6.5.438/pdf.worker.min.mjs`。PR #1192 のレビュー）。アプリを更新しても、
  更新の前から開いている画面は古い版の本体を持ったままでいる。版の入らない固定の URL で配ると、その画面が次に PDF を
  開いたとき、新しい版の worker と組み合わさって開けない。版をフォルダの名前にすれば、古い画面は古い版の URL を指す。
  サーバーにその版が無ければ要求が失敗し、「開けない」の知らせになる（黙って壊れない。読み込み直すと直る）。
  Issue #1309 からは、開けなかったときに `workerSrc` を確かめ、無ければ再読み込みを促す文にする（自動では読み込み直さない）。
  版の入らない URL では配らない。
- URL は、パッケージの `pdfjsAssetUrls(base)` が作る。版は `src/pdfjs.ts` が `pdfjs-dist/package.json` から取る
  （版の文字列だけがバンドルに入る。§3 の「import できるのは `src/pdfjs.ts` だけ」のまま）。アプリのバンドルに入った
  本体と同じパッケージの版なので、画面が持つ本体と URL の版は必ず合う。プラグインは同じファイルをディスクから読む
  （`pdfjsVersion()`）。検討した別の形: 実行時に `pdfjs.version` を読む（URL が `loadPdfjs()` の後でしか作れず、部品の
  プロパティを作り直すことになる）、呼び出し側が版を自分で書く（書き忘れと書き間違いが起きる）。
- ファイルは、このパッケージが依存している `pdfjs-dist` から読む。**本体と worker の版がずれない**（ずれると pdf.js は
  開けない）。ソースの木には写さない。`LICENSE` と、`cmaps/`・`standard_fonts/` の中の LICENSE も一緒に出す。
- 下流は `vite.config.ts` に 1 行足せば同じことができる。Vite で作らないアプリのために、ファイルの表を返す
  `pdfjsAssetFiles()` も出す。
- **依存は増えない**。プラグインは Node の標準のモジュールだけを import する（`vite` も import しない）。
  `pdfjs-dist` は import せず、場所を解決してファイルを読むだけなので、「`pdfjs-dist` を import できるのは
  `src/pdfjs.ts` だけ」（§3）は変わらない。
- プラグインは `src/` の外（`packages/pdf-viewer-svelte/vite/index.js` と `.d.ts`）に、素の JavaScript で置く。
  ビルドのときに Node で動くコードで、ブラウザーのバンドルには入らない。`vite.config.ts` は Node が読み、Node は
  `node_modules` の下の `.ts` の型を剥がさないので、`.ts` では Git のタグで入れた下流で読めない。
  rule `package-bare-imports` が見るのは `packages/*/src` で、ここは対象の外（`node:` の import を許すための
  例外は足していない）。
- 検討した別の形: (a) `pdfjs-dist` から `static/pdfjs/` へ写すスクリプト。写しが古くなる（本体と worker の版がずれる）、
  `.gitignore` と「ビルドの前に写す」手順がアプリごとに要る。(b) worker だけ `?url` で import する。Vite が worker を
  アセットとして出せるが、CMap・標準フォントのフォルダは扱えず、配り方が 2 つに分かれる。
- ビルドの出力は約 3.5 MB（187 ファイル: worker 1.3 MB、CMap 1.5 MB、標準フォント 0.8 MB）増える。読むのは、
  PDF を開いたときに要る分だけ。外すと（scaffold の `pdfViewer`）出力からも無くなる。

**CSP は変えない**（`banto_server::security_headers` と `tauri.conf.json`）。`banto-serve` が返す CSP の下で確かめた
（`e2e/tests/pdf-viewer.spec.ts`、Chromium）。

- worker は `script-src 'self'` で起動する（`worker-src` を書いていないので `script-src` が使われる）。pdf.js の
  「worker を起動できないときに同じスレッドで動かす」代わりの道ではなく、本物の worker で動く。
- CMap と標準フォントのファイルは `fetch` で読む（`connect-src 'self'`）。
- 標準フォントは、読んだバイト列から `FontFace` を作る。URL から読むフォントではないので、`font-src` を足さなくても
  描ける（ZapfDingbats で確かめた）。Helvetica などは、pdf.js の既定では端末のフォントで描く。
- フォントを埋め込んでいない日本語の PDF（Type0、`UniJIS-UTF16-H`）の文字が出る。CMap を止めると出ない。
- `'wasm-unsafe-eval'` は足さない（§2 のとおり、`wasmUrl` を渡さなければ WebAssembly を使わない）。

### 7. 添付の PDF を開く（#1355、2026-12-28 追記）

§6 の「配線はカード 1 枚だけ」に、items の添付の PDF の「開く」が加わった。パッケージどうしはつながない:
`@banto/attachments` は受け口（`canOpen`・`onOpen`）だけを持ち、アプリが `PdfViewer` のダイアログへ渡す。
scaffold は添付と PDF の表示を別々に外せ、この配線は両方があるときだけ残る。

## ADR-0040 と判断が分かれる理由

[ADR-0040](0040-local-pdf-document-window.md) は「PDF.js を同梱して自前で描く案」を採らなかった
（大きな依存が増える、描画のページにスクリプトと PDF が同居する）。この ADR は pdf.js を採る。場面が違う。

|                    | ADR-0040（手元の PDF の別窓）                                      | この ADR（画面の中の表示）                                               |
| ------------------ | ------------------------------------------------------------------ | ------------------------------------------------------------------------ |
| どこで動くか       | デスクトップ（Tauri）だけ                                          | ブラウザー（LAN・headless）とデスクトップの両方                          |
| PDF の出どころ     | 手元のファイル。独自 scheme `banto-doc` が返す                     | 認証つきの API から読んだバイト列                                        |
| 認証               | scheme の処理が Rust で要求ごとに確かめる。URL を WebView に渡せる | bearer token。URL を iframe やタブに渡せない                             |
| 表示する場所       | 別窓（そのページにはアプリのスクリプトが無い）                     | 画面の中（ダイアログ）                                                   |
| 組み込みのビューア | 使える。窓ごとに WebView2 の設定で保存・印刷も隠せる               | CSP（`frame-src`・`object-src`）で使えない。ブラウザーごとに見た目が違う |

- ADR-0040 では、組み込みのビューアという**依存の要らない道があった**。だから pdf.js の重さは払う理由が
  無かった。今回は、CSP を緩める（`frame-src blob:`）か、token を URL に載せる（または PDF のためだけの
  cookie・一時チケットの認証を足す）かしないと、その道が無い。どちらもセキュリティの決まり（conventions §6）を
  動かす変更で、依存を 1 つ足すより重い。
- 「大きな依存」は、今回はオプションのパッケージの中に閉じる。コアにもテンプレートのアプリにも入らず、
  使うアプリだけが払う。使うときに読むので、最初の画面も重くならない（下の測定）。
- 「スクリプトと PDF の同居」は残る。小さくするために、解釈は worker で行い、PDF の中のスクリプトは実行せず
  （`pdf.sandbox` を読まない）、注釈・リンク・フォームのレイヤーを作らず、canvas に描くだけにする。pdf.js 6 系は
  `eval` を使わない（CSP に `'unsafe-eval'` は無い）。残るのは pdf.js 自体の欠陥で、dependabot の npm の更新で
  追う。どの PDF を見せるか（出どころの信頼）は下流が決める。
- ADR-0040 の決定は変わらない。デスクトップで手元の PDF を開くのは、引き続き別窓と組み込みのビューア。

## 検討した代替案

- **案 A（採用）**: オプションのパッケージ + `pdfjs-dist` への依存。上のとおり。
- **案 B（不採用）: banto では描かない（下流がそれぞれ持つ）**。今の形。banto の依存は増えない。しかし、
  文書の寿命（destroy・追い越された結果を捨てる）・高解像度・CSP の下での worker と CMap の配り方を、下流ごとに
  作り直すことになる。既に 1 つの下流が持ち、ほかの下流も要る（オーナーの根拠:「複数の下流で使うようになった」）。
  conventions §3 の判断基準（下記）にも複数当てはまる。
- **案 C（不採用）: ブラウザーの表示に頼る**（iframe・object・新しいタブ）。依存は要らない。コンテキストの
  3 点（CSP・bearer token・キオスクでの操作と見た目の違い）で使えない。CSP に `frame-src blob:` を足す形と、
  PDF のための cookie・チケットの認証を足す形は、どちらも全アプリのセキュリティの面を広げる。
- **案 D（不採用）: テンプレートに直接入れる**（`apps/admin-template/src/lib` に部品、アプリの `package.json` に
  `pdfjs-dist`）。写して作るアプリの全部が `pdfjs-dist` を継承し、要らないアプリは外す手間を負う
  （template-scope §1 の 2）。直しは写しの経路（upgrading の B）でしか届かない。パッケージなら、使うアプリだけが
  依存に足し、直しはタグを上げると届く（経路 A）。
- **`@banto/ui` に足す案（不採用）**: コアに実行時の依存が入り、全利用者が継承する。
- **PDF の解釈を自前で書く案（不採用）**: 仕様が大きく、壊れたファイルへの耐性とフォント・画像の形式の対応が要る。
  信頼できない入力のパーサを自力で保守することになる（conventions §3 の基準の正反対）。
- **サーバーでページを画像にする案（不採用）**: フロントの依存は増えないが、Rust の側に PDF の描画の依存
  （ネイティブのライブラリ）が要り、ページごとの API と一時ファイルが増える。拡大のたびに往復する。
- **pdf.js を包んだ Svelte の部品を使う案（不採用）**: 依存が 2 段になる。要る機能は小さく、文言・寿命・URL の
  受け渡しを banto の決まりに合わせるには、結局包み直す。

conventions §3 の判断基準（P1-5）との照合: 自前実装が肥大化する（○）、セキュリティ境界に関係する（○。信頼
できないバイナリの解釈）、エッジケースが多い領域（○）、十分に成熟している（○。Mozilla が保守し Firefox の
組み込みのビューアでもある。実行時の依存は無い）、必要な部分だけ引ける（△。ビューアの UI は引かないが、
解釈と描画の本体は丸ごと要る）、増加量を測定して確認済み（○。次節）。

## バンドルの増加量（測り方と結果）

測り方（2026-12-10、開発機。`pdfjs-dist` 6.5.438・Svelte 5.60.2・Vite 8.4.1 の本番ビルド）: Svelte 5 の最小の
ページを 2 つ作り、片方はカウンターのボタンだけ（基準）、もう片方は `PdfViewer` を 1 つ置く。それぞれ
`vite build` して、出力のチャンクの大きさを比べる。静的に配るファイルは `node_modules/pdfjs-dist` の中の
大きさを測る（gzip は `gzip -9`）。測定用のページはリポジトリに入れていない。

| 何が                                                        |                     大きさ |     gzip | いつ読むか                 |
| ----------------------------------------------------------- | -------------------------: | -------: | -------------------------- |
| 最初のチャンクの増加（部品と純粋な関数）                    | +18.9 kB（29.4 → 48.3 kB） |  +7.3 kB | 部品を import した画面     |
| CSS                                                         |                     2.1 kB |   0.7 kB | 同上                       |
| pdf.js の本体（別チャンク）                                 |                   444.2 kB | 133.6 kB | 最初の PDF を渡したとき    |
| worker `pdf.worker.min.mjs`（静的ファイル）                 |                 1,271.9 kB | 378.1 kB | 同上                       |
| CMap `cmaps/`（169 ファイル。静的ファイル）                 |                 1,167.7 kB |        - | 要る CMap だけ、1 つずつ   |
| 標準フォント `standard_fonts/`（16 ファイル。静的ファイル） |                   798.0 kB |        - | 要るフォントだけ           |
| （任意）`wasm/`（15 ファイル）・`iccs/`                     |        1,388.5 kB・15.0 kB |        - | `wasmUrl` を渡したときだけ |

- **PDF を開かない画面の増加は 0**（部品を import しない画面には何も入らない）。部品を置いた画面でも、
  PDF を渡すまでは +7.3 kB（gzip）だけ。
- PDF を開くと、本体と worker で約 512 kB（gzip）を読む。同じ配信元の静的ファイルなので、2 回目からは
  キャッシュが効く。
- アプリの配布物（`embed-ui` のバイナリ・インストーラ）は、worker・CMap・標準フォントを置くと約 3.2 MB
  増える（CMap と標準フォントは要るものだけ置いてもよい。配り方は PR2 のレシピ）。
- banto の lockfile に増えるパッケージは `pdfjs-dist` の 1 つ（`@napi-rs/canvas` は入れない。決定 §2）。
  `node_modules` の展開後の大きさは約 37.6 MB（開発時だけ。ソースマップと legacy 版を含む）。

許容する理由: 増加は使うアプリだけが払い、使う瞬間まで読まない。conventions §3 が避けたいのは「全利用者の
バンドルと監査の面が黙って増える」ことで、これには当たらない。

## template-scope の 4 条件の判定

| #   | 基準         | 判定                                                                                                                                                                                                      |
| --- | ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1   | 横断性       | △。どの管理画面にも要るものではない。手順書・資料を画面で読ませる業務画面には共通して要り、複数の下流が使う                                                                                               |
| 2   | 削除容易性   | ○。テンプレートに配線しない。消すのはフォルダ 1 つと docs の参照、検査の許可リストの 1 項目（[remove-optional-assets](../recipes/remove-optional-assets.md)）。PR2 の `/ui-demo` の配線は scaffold が外す |
| 3   | 代替不能性   | △。描画そのものは実績のある外部のソフト（pdf.js）に任せる。banto が持つのは、その上の薄い部品（寿命・高解像度・文言・URL の受け渡し）。ブラウザーの表示では代替できない（代替案 C）                       |
| 4   | 無ドメイン性 | ○。業種の知識を持たない。どの PDF を・どの画面から開くか、置き場所・権限は下流が決める                                                                                                                    |

1 と 3 が条件つきなので、**コアではなくオプション**（template-scope §3）。1・3 は「複数の下流が使う」ことで
補う（image-assets・touch-keys と同じ補い方）。

## 帰結

- `@banto/*` のパッケージが 1 つ増える（14 個目）。版は他と揃える（`check:versions`）。
- 「`@banto/*` の依存は空」は「**ADR つきの 1 件を除いて空**」になる。conventions §3・§4・§5 と機械検査の
  説明を、その形に直した。2 件目を足すには、同じく ADR と許可リストの項目が要る。
- 下流は、このパッケージを依存に足すと `pdfjs-dist` も入る。worker・CMap・標準フォントのファイルを自分の
  配信元に置くのは下流の仕事（Apache-2.0 などのファイルを配ることになるので、`pdfjs-dist` の `LICENSE` と、
  `cmaps/`・`standard_fonts/` の中の LICENSE のファイルを一緒に置く。パッケージの Vite のプラグイン
  `pdfjsAssets()` がまとめて配る。決定 §6、[レシピ](../recipes/pdf-viewer.md)）。
- **できないこと**: 文字の選択・検索、スクリーンリーダーでの本文の読み上げ（canvas の絵だけで、文字の
  レイヤーが無い。ページには `aria-label` が付くだけ）、PDF の中のリンク・フォーム、印刷・保存、パスワードつきの
  PDF、連続スクロール・サムネイル、ピンチでの拡大。本文を読み上げる必要がある資料は、PDF 以外の形でも出す。
- worker の URL は pdf.js が全体で 1 つ持つ（`GlobalWorkerOptions.workerSrc`）。1 つのアプリで違う URL を混ぜない。
- 渡したバイト列は部品が写しを取る（pdf.js は受け取ったバイト列を worker に移し、元のバッファを使えなくする）。
  大きな PDF では、読み込みの間メモリを 2 倍使う。
- **まだ確かめていないこと**（下流で）: WebView2（デスクトップの配布版。Tauri の asset protocol が worker の
  `.mjs` を返す MIME を含む）、Chromium 以外のブラウザー。**タッチの実機での確かめは banto ではしない**
  （2026-12-06 の決定で対象外）。下流に確かめてもらう。banto の CSP の下での動作と、フォントを埋め込んでいない
  CJK の PDF の表示は、PR2 の e2e で確かめた（決定 §6）。
- 確かめたこと（2026-12-10、開発機のブラウザー、CSP なし）: 本物の `pdfjs-dist` 6.5.438 で、2 ページの PDF の
  表示・ページ送り・拡大（`devicePixelRatio` 1.5 で canvas が 1.5 倍の画素）・壊れたデータの知らせ・開き直し。
  部品の単体試験は pdf.js を差し替えて行う（寿命と、追い越された結果を描かないこと）。

## 再検討の条件

- **利用先が 1 つに減ったら、banto から外す**（その下流が自分で持つ。image-assets・touch-keys と同じ合図）。
- `pdfjs-dist` が、重大な欠陥を直さない・保守が止まる・ライセンスが変わる。
- pdf.js が `'unsafe-eval'` や `'wasm-unsafe-eval'` を**必須**にするなど、banto の CSP を緩めないと動かなくなる。
- 文字のレイヤー（選択・検索・読み上げ）、注釈・フォーム、印刷が要るようになる。部品を少しずつ太らせず、
  範囲と攻撃面（注釈・リンク・スクリプト）を決め直す。
- pdf.js の本体と worker の大きさが大きく増える（目安: gzip の合計が今の 2 倍）。
- banto の認証や CSP が変わり、ブラウザーの組み込みのビューアを画面の中で安全に使えるようになる
  （代替案 C を見直す）。
