# 保守者向けの手引き（運用・決まっていること・教訓）

トラックA（保守者向け）。不変条件は [conventions.md](conventions.md)、設計の経緯は
[design/](design/) と [adr/](adr/README.md)、ここには**日々の運用の手順**と、
**過去の作業で決まって後の前提になっていること**、**繰り返さないための教訓**を置く。
不変条件を足す場所ではない（足すなら conventions.md）。

## 1. PR とレビューの流れ

- PR は作業ごとに小さく分け、worktree で作業して PR の作成までを 1 つの担当が持つ。
  作成後は、レビュー・CI・Codex の指摘・visual 基準画像の再生成を取りまとめる人が引き取り、
  マージはオーナーの承認で行う。
- 「CI が通ったらマージ」と言われたときは、GitHub の自動マージ（スカッシュ）を設定する。
  必須でないチェックは待たない。ただし **External consumer（`external-consumer.yml`）は例外**。
  必須チェックではないが、普通の CI では見られないこと（Git 依存としての導入、dev での描画）を確かめる
  ゲートなので、このワークフローの対象になる PR では、最新の head での成功を確かめてから、
  マージする、または自動マージを設定する（実行中・失敗のときはマージしない）。
  対象は `.github/workflows/external-consumer.yml` の `on.pull_request.paths` を正とする
  （packages・crates・`Cargo.lock`・`pnpm-lock.yaml`・テンプレートの Vite の設定・
  `fixtures/external-consumer/` などで、ロックファイルや fixture だけの変更も含む）。
  fork からの PR でスキップされる扱いは docs/upgrading.md §8.2 を参照する。
  詳しくは [docs/upgrading.md §8.2](upgrading.md) と [AGENTS.md](../AGENTS.md) を正とする。
  手でマージするときは `--match-head-commit` に完全な SHA を渡す。
- main の必須チェックはリポジトリのルールで掛かっている（管理者権限でも飛ばせない）。
- **レビューは 3 か所を見る**。どれか 1 つだけでは取りこぼす。
  1. Codex の行コメント（`pulls/N/comments`）
  2. Codex のまとめ
  3. クロスレビュー（`issues/N/comments`。更新（push）のたびに再レビューが来る）
  - クロスレビューで判断を問われたら、自動マージを外してから確認する。
- レビュー指摘の修正は、実装した担当を再開せず、**要点だけを渡した新しい担当**に任せる
  （読んだ大きなファイルやビルドのログが文脈に積み上がり、消費が急に増えるため）。
  README 1 行のような小さい修正は取りまとめる側が worktree で直してよい。
  同じ worktree に 2 つの担当を同時に入れない。
- **マージの成否を確かめてからブランチを消す**。ネットワークの失敗でマージが通っていないのに head を消すと
  PR が閉じる（2026-11-19 に通信エラーで失敗したマージの後に head を消して起きた。同じ SHA で push し直して reopen すれば戻るが、CI が全部走り直す）。
  ブランチを消すのは、オーナーが後片付けを指示したとき、またはマージの承認とあわせて許されたときだけ。
  **マージの承認とは別の判断**で、担当が終わったことを理由に消さない。
- 積み上げた PR（base が別の PR のブランチ）は、下を squash でマージすると上が衝突する。
  上の base を main に付け替え、main を取り込んで push する（CHANGELOG の記録は PR ごとの
  断片 `changelog.d/` なので、そこでは衝突しない）。
  base が main でない間は CI の一部が走らない。

## 2. CI の仕組み

ジョブの一覧と増減は `.github/workflows/ci.yml` が一次情報（AGENTS.md「ビルドと検証」）。
ここには運用で効く点だけを書く。

週次の `tauri-check.yml`・`dock-exhaustive.yml`・`template-acceptance.yml`・`dependency-audit.yml`・`desktop-bundle.yml` は、
失敗すると追跡用の Issue を起票する（`external-consumer.yml` はタグのときだけ）。
`dependency-audit.yml`（#1342）は ci.yml の `audit` と同じ監査に開発依存の `pnpm audit --dev` を足したもの。
監査の内容を変えるときは両方を揃える。

週次を持つワークフローで `concurrency` を置くときは、group に `github.event_name` を入れる。
push や手動の実行が週次を止めると、起票されず、その週の知らせが失われる。
派生アプリで動くワークフローは、アプリを `--filter <名前>` で指さず `working-directory` で指定する
（対象の無い `--filter` は終了コード 0 で通る。`scripts/rename.test.mjs` が検査する）。

**配布ビルド**（`desktop-bundle.yml`、#1345）: `tauri:build:windows` を通しで回し、`scripts/verify-desktop-bundle.mjs` で
インストーラの中身（名前、本体と昇格ヘルパー、LAN 向けの Web UI）を検査する。週次と手動のほか、バンドルの設定や
検査を触る PR でだけ走る（必須ではない）。インストーラもアプリも起動しないので、起動の確認は §2.6 の手順のまま。

**CodeQL**（`codeql.yml`、#1342）: 必須ではないが、結果は Security タブの Code scanning で見る。指摘は、直すか、
理由を付けて閉じる（Rust は試験コードへの誤検知が多い）。**指摘の中身を公開の Issue・PR・コミットに書かない**。
ただし PR の差分への指摘は、GitHub が PR の注釈として出すので誰でも読める。マージ前の変更への指摘なので許し、
直してからマージする。既にリリースしたコードにも当てはまる指摘なら、注釈には返信せず、非公開の報告と同じに扱う。
失敗しても起票はしないので、週次の結果は Actions の `CodeQL` と Security タブで見る。

**Rust の最低版**（#1341）: rust ジョブの `scripts/check-rust-version.mjs` は、依存が求める版が `rust-version` を
超えると落ちる。Dependabot の PR で落ちたら、その版の機能や修正が要らなければ依存を据え置き（`dependabot.yml` の
ignore）、要るなら `rust-version` と README などの記述を上げて `changelog.d/` に書く。版の区分は
[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)。その版で実際にコンパイルが通るかは、
週次の `tauri-check.yml` の `msrv` ジョブが Linux で見る（手動実行でも走る。上げる PR ではブランチで流して確かめる）。

### 2.1 必須チェックと `changes` ジョブ

- PR の CI は `changes` ジョブが、検証した merge commit の base/head を artifact `ci-verified-base`
  （7 日保持）に記録する。前の run（visual 以外のジョブが全部成功・skipped。作り直しの前の run は visual が
  落ちているので visual の失敗は許す）の記録の base が今と一致し、差分が基準画像だけなら、
  e2e-visual 以外を飛ばす（#740。Rust は matrix のため中身だけ飛ばしてチェック名を保つ）。
  template-acceptance は範囲外。
- 差分が docs だけ（`^docs/`・ルート直下の `*.md`・任意の場所の `README*.md`・`changelog.d/*.md`。帳票の DSL
  `reports/*.md` は含めない）の PR は、記録に頼らず merge commit の base からの差分で判定し、
  重いジョブ（e2e-visual を含む）を飛ばし、必須チェックの frontend ジョブだけを軽く走らせる
  （失敗をマージの条件に残すため、別ジョブにはしない）。走る step は verify:architecture・
  format:check・`pnpm check:doc-links`（相対リンクの実在。許可リストは
  `scripts/check-doc-links.mjs`）・CHANGELOG の断片の検査（`pnpm changelog:check` とスクリプトの試験）で、Lint・型検査・テスト・ビルド等は
  `if: needs.changes.outputs.docs != 'true'` で飛ばす。

### 2.2 Template acceptance

- Copy→rename・Scaffold 4 本は、対象パスが変わったときだけ走る。**対象外の packages だけの変更で走らないのは正常**
  （`packages/theme/**` は対象に入っている）。対象のパスは `.github/workflows/template-acceptance.yml` の `paths` を正とする。
- フロントのみの変更では scaffold.mjs の陳腐化が検出されない。構造を変えたら、4 プリセットの
  `pnpm scaffold --dry-run` で自分で確かめる。メッセージのキー名は scaffold.mjs が名前で一致させている。
  - `audit.*` は display プリセットが消すので、監査ログ画面の外では `resource.*` を使う。
  - 新しい items の migration は、scaffold の items 削除一覧に足す。
  - display は `[scaffold:items]` の区間で items のテストを消すので、items のテストや補助関数は区間の中に置く。
    dry-run が通っても、コピーでの `cargo test` で初めて落ちることがある。
  - minimal/standard は添付を外すとき `rest/mod.rs` の import を消すので、items の REST は完全な path で書く。

### 2.3 visual の基準画像

- 基準画像は **Linux でだけ**作る。`visual-baselines.yml` を dispatch して再生成する（ローカルでは作らない）。
  Windows の手元で流すと自分用の `-win32` の画像ができるだけで（`.gitignore` 済み）、比較の根拠にはならない。
  - 見た目が変わる PR は、**PR を作る前**に基準画像を作る。CI は `pull_request` と `main` への push でだけ起動し（`.github/workflows/ci.yml` の `on:`）、
    作業ブランチへの push だけでは走らないので、ブランチを push → `gh workflow run visual-baselines.yml --ref <branch>`（`commit` の既定は true。試すだけなら `-f commit=false`）→
    bot のコミットを待って PR を作る、とすると CI が 1 回で済む。委譲の指示にも書く。
  - ワークフローが走っている間は、そのブランチへ push しない（non-fast-forward で bot の push が落ちる）。
    修正はコミットまでにして、画像が載ってから取り込む。
  - 新しい e2e が 1 件でも落ちると、run は何もコミットしない。先に e2e を直す。
  - bot の push では CI が自動では走らない。基準画像のコミットの CI は `action_required` で止まっているので、
    `gh run rerun <run-id>` で起動する（`e2e/visual/README.md`。External consumer・Template acceptance も同じ）。
    PR の CI が先に一度走っていれば、この再実行は E2E (visual + axe-core) 以外を飛ばす（§2.1、2026-12-18 に #1293 で確認）。
- **揺らぎの扱い**: 再生成では、関係のない画像（dashboard-*・command-palette・chart-gallery・kiosk・ui-demo）が
  よく揺らぐ。意図した変化でないものは main の版に戻す。
  - 揺らぎと決める前に、**run をまたいで画素数を比べる**。run の中の試行ごとに数が違っても、
    run をまたいで同じなら本当の差分（#674・#700 の kiosk 375x812）。差分の画像で意図した変化かを見る。
  - `/dashboard` を変えた PR（ウィジェットの登録・既定の配置 `dashboardLayout.ts`・KPI の帯。#716）では、`/dashboard` を写す画像が
    全部変わる: `dashboard-*`（各組み合わせ・kiosk・compact・touch・menubar・launcher）と command-palette。幅 900px 以下
    （375x812、サイドバーのある 1024x768）は dock ではなく 1 列で積む表示が写る。再生成の版を採り、戻すのは `/dashboard` を
    写さない画像（chart-gallery・ui-demo など）だけにする。
  - dock-svelte の見た目を変えた PR では、dashboard（ウィジェットの dock）と command-palette が変わる。
    command-palette は背景に dashboard が写るので、dashboard を変えた PR では本当の差分
    （戻さず、再生成の版を採る）。
  - ui-demo の見本を足すと、date/time/datetime picker の画像も変わる（同じページを撮るため）。
    ページが縦に伸びるので、`ui-demo` 全体（`fullPage`）と `ui-demo-grid-row-tone` も変わる（#1293 では表全体が 1px ずれただけ）。
- visual は 2 つの project に分かれている（#798）。`visual` = 画像を撮る spec だけ（`e2e/playwright.config.ts` の `SNAPSHOT_SPECS`、今は `visual.spec.ts`、workers 2）、`visual-ui` = それ以外の機能・axe の spec（並列、workers 4）。
  同じジョブで続けて走る `demo`（`e2e/demo`、`vite dev`）はファイルごとに 2 並列（workers 2）。1 つのファイルの中は順番どおり。
  再生成（`visual-baselines.yml`）と CI は `pnpm e2e:visual`（= `--project=visual`）で同じ対象を選ぶ。**画像を撮る spec を足すときは `SNAPSHOT_SPECS` に入れる**（入れ忘れると `visual-ui` 側で基準画像なしに落ちる）。
- ローカルの visual の e2e は既存のビルドを preview で配信するので、確かめる前に
  `pnpm --filter admin-template build` を回す（`BANTO_E2E_SERVERS=visual` でその spec だけ流せる）。
  `pnpm e2e` は webServer が起動しないことがある。その場合は CI の E2E で確認する。

### 2.4 e2e の書き方

- Firefox と WebKit は `e2e/cross-browser/` の基本の流れだけを確かめる（#1345、CI の `e2e-cross-browser`、必須ではない。
  手元は `pnpm e2e:cross-browser`。Chromium で見るときは
  `pnpm exec playwright test --config=e2e/playwright.config.ts --project=cross-chromium`）。シナリオは smoke に足し、
  ここにはブラウザの差が出るものだけを足す。移動はアプリの中で行い、キー操作の前は `focus()` を呼ぶ
  （WebKit はクリックでボタンにフォーカスしない）。
- ポップオーバー・メニューを開くものは `toPass()` で待つ。ロケーターは `exact: true` を意識する。
- AppPath は全プリセットにあるルート（`/settings` など）を使う。
- smoke の page では `page.context().newPage()` が使えない（`browser.newContext()` を要求される）。
- e2e が「遷移の副作用」で通っていた不具合は、画面遷移をやめると表に出る。
  CI の trace（artifact `playwright-test-results`）の pageError と network で原因を絞れる。
- SvelteKit の shallow `replaceState` は `page.url` を更新しない（URL は `window.location` から作る）。
- 日付に依存する試験は `vi.setSystemTime` で時計を固定する（#1111。年をまたぐと落ちる型は #1259・#1260）。

### 2.5 手元で流すときの準備

- smoke の E2E は、CI と同じく依存の導入 → `pnpm build` → `cargo build -p admin-template-core --bin banto-serve --features embed-ui`
  → `BANTO_E2E_SERVERS=smoke` を付けて E2E、の順に回す。`embed-ui` が埋め込む `apps/admin-template/build` は Git 管理外で、
  新しい worktree には無くてビルドできず、古いものが残っていれば変更前の画面を確かめることになる。画面を変えたら `pnpm build` から
  やり直す。`cargo test` が UI を埋め込まない `banto-serve` で上書きすることがあるので、smoke の直前にもう一度 `cargo build` する。
- デモだけなら `BANTO_E2E_SERVERS=demo`。`rename.mjs` は e2e の見出しも書き換える（#770）。
- `visual-ui` を含む visual の E2E は作成済みのビルドを見るので、先に `pnpm build` する（§2.3）。
- Vitest、`node --test scripts/*.test.mjs`、E2E は同時に流さない（時間切れで落ちる）。作業機の負荷が高いと、
  `recordSearch.test.ts`（30 秒）や `panel-visibility.test.ts`（60 秒に近い）、theme の Glass の重ねた光の試験
  （1 件 5〜7 秒、#1073 で 60 秒の上限）が上限に当たる。CI で通るなら負荷を疑う。
- 残った worktree のせいで `pnpm format:check` が落ちるときは、変更したファイルだけ `prettier --check` で確かめる。

### 2.6 実機確認（WebView2・NVDA）

- NVDA の読み上げはスピーチビューアーで読んで記録する（耳で聞いた記憶に頼らない）。
- WebView2 を外から操作するときは、`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` に `--remote-debugging-port=9333` を
  指定して `pnpm tauri dev` を起動し、CDP でつなぐ。
  - CDP は、ネイティブの select の候補や離脱確認のダイアログを出している間は止まる。
  - 幅を変えるときは `Emulation.setDeviceMetricsOverride`。
  - 起動直後の最初の読み込みが 500 になったら `location.href = '/?t=' + Date.now()` で読み直す。
- 確認用のビルドは専用の ID（識別子）・専用の DB・専用の WebView2 プロファイルで作り、終わったら消す。
  ふだん使う `dev.banto.admin` のデータには触れない。
- 共有の `target` に、消した worktree のパスが残ってビルドが落ちるときは `cargo clean -p banto-tauri-panel -p admin-template`。

## 3. リリースの流れ

版の判定は [publishing.md「バージョニング規約」](publishing.md#バージョニング規約)、タグの規約は同
「タグ運用規約」。手順は次のとおり。

1. **準備 PR**: `[Unreleased]` の切り出しと版上げ。**タグは打たない**。
   - 最初に `pnpm changelog:collect` で `changelog.d/` の断片を `[Unreleased]` の末尾へまとめる
     （断片は消える。足される項目は `--dry-run` で先に見られる）。版の判定と切り出しはその後。
     準備 PR 用のきれいな worktree（未コミットの変更が無い状態）で、1 人で行う。途中で止まったら
     `git restore CHANGELOG.md changelog.d` で元に戻してからやり直す。`[Unreleased]` と同じ文の断片が
     あると、中断の残りか別の変更かを決められないので、何も変えずに止まる。
   - 次の版を決める前に、`git diff -U0 <前タグ> HEAD -- 'crates/*/src/*'` の `^-\s*pub` と
     `packages/*/src/index.ts` の削除された export を見る。
   - 消した公開 API（export と `pub` だけでなく、公開の型のフィールド・props・文言のキーも）は、期限が来ているか
     （[非推奨の予告](publishing.md#非推奨の予告)）を確かめる。major を出すときは、
     `git grep -n "on or after"`（日付は次の行に折れることがある）と CHANGELOG の「非推奨」で、期限の来た予告を洗い、消すか、残すなら日付を直す。
   - CHANGELOG の B 節（テンプレート）は、`git diff --stat vX.Y.Z HEAD -- apps/admin-template/src` で
     取り込むファイルを洗う（v7.6.0 で ShellMenubar・Header・dashboardMemo が漏れた）。
   - 公開の union に種類を足した版は、型エラーの注意に全部の union を挙げる。
   - 必須の作業がある版（メジャーは全部。minor・patch は「消費側への注意」に手作業を書いた版）なら、
     [upgrading.md「版ごとの必ずやること」](upgrading.md#版ごとの必ずやること)の表の一番上に 1 行足す（**タグの前に**）。
     メジャーの行が無いと `pnpm check:doc-links` が落ちる。minor・patch の行は機械で確かめないので、ここで判断する。
   - 移行手順の「変更不要」は、どの経路の利用者に当てはまるかまで限る（例: `serialize()` → `hydrate()` なら不要だが、
     文字列を JSON として読んで `replaceLayout` に渡すなら `saved: true` が要る、#746）。
   - マージの直前に main を取り込み、`pnpm changelog:check --require-empty` で断片が 0 件なのを確かめる。
     並行の PR が先に入って断片が残っていたら（CHANGELOG は衝突しないので、ほかに気付く所が無い）、
     まとめ直して、版の判定・「消費側への注意」・B 節もやり直す。
2. 準備 PR をマージ。
3. main の SHA で `external-consumer.yml` を dispatch する。
4. タグを打つ commit で、もう一度 `pnpm changelog:check --require-empty` を通す（準備 PR の後に入った PR の
   断片が残っていれば、タグを打たずに 1 からやり直す）。緑ならタグ（軽量）を push する。タグの push の run も
   確かめる（この run も断片が 0 件なのを確かめる）。
5. **後片付け PR**: `external-fixture-set-ref.mjs`、fixture の install、CHANGELOG の「検証した組み合わせ」。
6. GitHub リリース。本文は CHANGELOG の節、リンクは `blob/vX.Y.Z` の絶対 URL。

予定されている版番号を鵜呑みにせず、`[Unreleased]` の中身を規約に照らして major/minor を判定し直す。

## 4. 委譲と並行 PR の進め方

- 委譲の指示に書くこと: 決まったこと／取りまとめ側が置く既定（PR 本文で「要確認」に列挙させる）／
  検証の範囲／`pnpm format:check`／ファイルは必要な範囲だけ読むこと（grep で位置を探してから行範囲を読む）／
  ビルド・テストの出力は `tail`・`grep` で絞ること／テストは名前で絞り、全体は最後に 1 回。
- 並行して委譲するときは worktree を分ける。
  - ブランチの削除は、マージが済んだことを確かめ（§1）、オーナーが後片付けを指示したとき、またはマージの承認とあわせて
    許されたときに行う。マージの承認とは別の判断。
  - worktree は、次をすべて確かめてから通常の `git worktree remove` で消す。
    - マージ済みの PR の、専用の worktree である。push 済みでもマージしていない worktree は、
      個別に許可を得たときだけ消す。
    - 未保存の変更が無い（`git status --porcelain` が空）。
    - 固有のファイル（未追跡の成果物）が無い。`git status --porcelain` には git が無視するファイル
      （`.gitignore` の対象）が出ないので、`git status --porcelain --ignored` で別に確かめる。
      独自のメモや成果物が無く、残るのが再生成できるもの（`node_modules`・ビルド出力など）だけであること。
    - それを使っているプロセスが無い。掴んでいるプロセス（担当が起こした
      `vite preview`・`banto-serve`、待機中のコマンド）は止めてから。
  - locked のとき、または削除に失敗したときは、理由を確かめる。理由が分からなければ止めて、オーナーに相談する。
    `git worktree remove -f -f` は、理由が分かっていて上の条件を満たすときだけ。
    `Directory not empty` で止まっても git の登録は外れる。残ったフォルダを手で消すのは、中身を確かめて、
    再生成できるもの（`node_modules`・ビルド出力など）だけだと分かったときに限る。
  - 新しい worktree には `node_modules` が無い。`pnpm install --frozen-lockfile`（`--offline` 可）から始める。
  - 並行の担当はスクラッチ用のディレクトリを共有することがあり、同名のスクリプトが上書きされた。
    一時ファイルの名前は担当ごとに分ける。
- 変更の記録は PR ごとの断片 `changelog.d/<番号>.md` に書き、`CHANGELOG.md` は直接書き換えない
  （#1378。書き方は [changelog.d/README.md](../changelog.d/README.md)）。
- 同じ計画書の状態行や README の同じ場所を書き換えると、1 本マージするたびに残りが衝突する
  （両方の行を残して main を取り込む）。並行で委譲するときは、その文書を触る PR を 1 本に寄せる
  （#686・#687）。同じファイルの自動マージは、手元で該当テストと check を回してから push する。
- Rust を触ったら、push 前に `cargo fmt --all -- --check` も回す。
- 文書の機械置換では、`re.S`（DOTALL）の正規表現で本文を置換しない（誤って本文を消した例がある）。
  文字列の完全一致で置換する。CRLF の環境では `newline=''` で開く（CRLF が混ざると prettier が落ちる）。
- Issue 本文をシェルの heredoc で書くときは `<<'EOF'`（引用符つき）にする。引用符なしだと、バッククォートが
  コマンド置換される（#638 の本文が欠けた）。本文はファイルに書いてから `gh issue create --body-file` で渡す。

## 5. 決まっていること（後の作業の前提）

### 5.1 版番号

[publishing.md「バージョニング規約」](publishing.md#バージョニング規約)が正。

### 5.2 デザイントークン（#557）

[design/visual-refresh-design.md §2.4](design/visual-refresh-design.md) と
[design/theme-dimension-tokens.md](design/theme-dimension-tokens.md) が正。新しい CSS の書き方は
[conventions.md §9](conventions.md)（`--banto-font-size-*`・`--banto-border-width*`・`--banto-space-*`、
packages の CSS に生の色を書くと raw-colors で Frontend と Scaffold 4 本が落ちる）。

### 5.3 楽観ロック（#638・#651）

- 整数の `version` 列。送らなければ従来どおり上書きで、**判定は `version` の有無だけ**。
  kind は `conflict`（REST は 409＋`current`）。
- CSV 取り込みは上書き（`version` は +1）。衝突は監査に残さない。users で版を上げるのは表示名・ロールだけ。
- 状態を「残っているデータから推測」しない。InMemory の版管理は、テーブルのメタデータ `versioned` で持つ（#641）。
- 手本は [recipes/add-resource.md](recipes/add-resource.md) の version の節（`check_version`・`VERSION_BUMP`）。

### 5.4 dock-svelte と「表示」メニュー（#663・#694）

利用者向けの API と挙動は [packages/dock-svelte/README.md](../packages/dock-svelte/README.md)、3 ペインの計画は
[design/three-pane-dock-plan.md](design/three-pane-dock-plan.md) が正。ここには保守で前提になる決定だけを置く。

- ドッキング中のパネルを閉じて開き直すと、元のドッキング先へ戻す（前後・同じタブの組を覚える。無ければ浮動）。
  `dock.open` は浮動で開くまま（Tauri pop-out の戻りを守る）。
- 「表示」メニューはページが中身を渡し、シェルが置き場を決める（メニューバーが出ていればそこ、出ていなければ
  ページ見出しの「表示」ボタン。常に 1 か所）。チェックを外す＝✕ と同じ。
- 浮動ウィンドウの位置固定は錠（#699）。旧ピンの API・文言・型の `pinned` は非推奨の別名で、2027-02-24 以降の
  最初の major で削除する。保存済みの古い JSON の `pinned` を読む処理（`validateDockLayout`）は残す。
  固定中は、移動・リサイズ・キーボード移動/リサイズ・ドラッグでの合流を止め、タブの出し入れ・閉じる・前面化は許す。
  clamp は効く。
- pane が組み替わると再マウントされる（Svelte は親を移せない）。確認（`beforePanelChange`。押し出される側 → 動かす pane の順）で守る。
  `persistent` の pane は木の外で 1 回だけ描き、DOM ごと移すので作り直さない。
- 総当たりのテスト（`DockHostKeyboardMove.test.ts` の float × back。hide × show の総当たりと旧実装との比較の 6 本は
  #782 PR5 で、旧実装の slot と並べる `panel-visibility-exhaustive-shadow.test.ts` は #782 PR7 で削った。性質は
  `place-properties.test.ts`）は、
  環境変数 `DOCK_EXHAUSTIVE=1` のときだけ全部の深さ・件数で走り、未設定（手元の既定）は浅い（#798）。
  CI は dock-svelte を触る PR と main の push で `1` にし、触らない PR は浅い既定（ci.yml の `changes` の出力 `dock`）。
  切り替えは `packages/dock-svelte/tests/fixtures/exhaustive.ts` の 1 か所。影の木・lifecycle の変更は、手元でも
  `DOCK_EXHAUSTIVE=1 pnpm --filter @banto/dock-svelte test` を 1 回通す。
- #694（オーナー決定、Visual Studio・GX Works3 に寄せる）:
  - ドッキングは、ボタンの上で離したときだけ（十字 32px・外周ボタン）。ボタンの外で離すと、区画の上でも浮動。
    端 25% の帯の判定は廃止。
  - 外周に落とすと根を包み、入る側の比率は 0.25（区画への分割は 0.5 のまま）。外周の分割も仕切りで大きさを変えられる。
  - ドロップ先の能力は `dropCenter` / `dropSplit`（タブの組は全員が許すときだけ）。自動で隠す能力は `autoHide`
    （既定 true、メイン区画も既定では隠せる）。
  - ピン＝自動で隠す。区画は縁の帯へ（縁はメイン区画から見た側）、帯のタブを押して引き出し、外を押す・Esc・
    フォーカスが外へ、で引っ込める（戻り先は帯のタブ）。引き出し・引っ込めは `beforePanelChange` に聞かない。
    木⇔帯の移動は kind `auto-hide`。引き出しの開閉で `structureRevision` が進む（待っている承認は stale）。
  - 引き出しの中で開いたモーダル（`aria-modal`）と背景では引っ込めない。ドッキングの層と引き出しの層は
    `isolation: isolate` で分けるが、モーダルが開いている間は外す（OverlayPanel はその場に fixed で描くため）。
- 隠した pane の出し直し（#782 PR5）: 既定のレイアウトでの位置（`core/defaultPlace.ts`。`DockState.defaultLayout` は保存しない）。
  閉じた窓は `dockShare`（隠す直前の比率）だけを持ち、slot は持たない。浮かせた pane の元の場所（`hasHome`）も、端の帯の区画の
  場所も、S の墓石で、slot は #782 PR8c で全部消えた。`dockShare` は帯の区画を「居る」ものとして数える
  （`#shareOf`。`placeInShadowAtDefault` も帯の墓石を見えている子として比率を取る。浮動の墓石は数えない）。
- 影の木 S が配置を決める（#782 PR6）: 浮かせる・元の場所へ戻す・移動・ドロップ・仕切りのドラッグ・隠す・出し直すは、
  `DockState` が非公開の S（`core/shadow.ts`。浮かせた pane は墓石）の上で結果を作り、`layout.docked` にはその射影を入れる。
  新しい配置の操作を足すときも「S の上で作って射影を入れる」（`#projected`）。`core/tree.ts` で見える木を直に組むと、
  墓石の場所を知らない結果になり、S は組み直しになる。事前の問い合わせ（予告）も同じ S の関数を読む
  （`shownTree`・`backTree`・`droppedTree`・`droppedAtEdgeTree`）。浮かせた pane が覚えるのは「印」（内部の `homeMark`）だけで、場所そのものは S の墓石。
- S の上で作らない変化（#782 PR7、2026-11-23 オーナー決定）: 外からの代入（`dock.layout = ...`・`syncPanels`・`saved` なしの
  `replaceLayout`）・丸ごとの置き換えでは、**代入が何を動かしたかを推し量らない**。
  `regraftShadow`（`core/shadow.ts`）が、後の木に前の S の墓石を「元いた入れ物（id）の、元の添字」へ入れ直すだけ。
  入れ物が無ければ S に場所を持たず、「元の場所に戻す」は既定の位置に出す（`#shadowLost` → `placeInShadowAtDefault`）。
  代入をまたぐ比率の再現（#741・#743 の補正、`#withoutGoneShares` / `#withoutLeftShares` / `slotsWithoutLeft`）は消した。
  **木の差分から「動いた pane」を当てる処理を足し直さない**（PR #870 で 5 回塞いで収束せず、オーナーが規則ごと変えた）。
- 端の帯も S の上（#782 PR8b）: 帯へ送った区画の pane は、S の中に `away` と `band` の印の付いた墓石として残る
  （タブの組は組ごと・id も S が持つ）。`autoHideRegion`・`restoreAutoHidden`・帯の pane の `dismiss` は S の上の 1 手で、
  `core/autohide.ts` は帯の一覧（`autoHidden[]`）と縁の計算だけを持つ。守ること:
  - **帯の区画の場所は「その区画の pane が全部、S に `band` の墓石として居る」こと**（`#bandPlaced`）。一部だけ残った墓石は
    `#followShadow` の `settled` が落とす。場所が無い区画は、戻すときに既定の位置 → 帯の端（`#restoredFromBand`）。
  - **保存**: `DockLayout.dockedWithAutoHidden` = S から浮動の墓石を除いた木（`core/bandTree.ts` の `bandTreeOf`）。setter が
    S を追従させた後に `layout` へ書く（だから setter は「S の追従 → `#layout` への代入」の順。`#followShadow` は `next` だけを
    読み、`this.layout` を読まない）。読むのは丸ごと受け取る配置（`#adopt`: `hydrate`・コンストラクタ・`adoptLayout`）だけで、
    `readBandTree` が形（`shapeOf`）と「射影が `docked` と同じ形か」（`writeShadowView`）を確かめる。外からの代入では読まない
    （`$state` の proxy 越しでは自分が書いた木かどうかを見分けられないため）。
  - **id**: 帯のタブの組が S に居る間、その id は `idsOutOfDocked` から外して数える（`#taken`。外さないと
    `withFreeShadowIds` が S の組の id を振り直し、戻したときに別の id の組になる）。逆に、帯の組に帯のものでない pane が
    2 枚見えて「組として」木に出るときは、**木の組が id を保ち、帯の entry の id を `<id>:band` に替える**（setter の
    `#withBandIdsApart`。同じ id が 2 度あると `validateDockLayout` に断られる）。S の組の側を振り直さない: 1 つの組から
    帯が 2 つできたとき、全部戻した後の組の id が戻す順で変わる（PR #876 のクロスレビュー）。帯の区画は pane の id でも
    引けるので（`restoreAutoHidden(paneId)`）、区画の id を控えておくコードを書かない。
  - `markAway` に引数を足さない（`ids.reduce(markAway, s)` の形で呼ばれるので、3 つ目の引数に添字が入る）。帯の印は
    `markInBand`。
- 畳み（`collapsed`）の印も S が持つ（#782 PR8d）: `layout.docked` の印は、いつも S の射影の印と同じ。split の中で見えている子が
  1 つだけの区画（ほかは墓石）を、射影で並ぶ兄弟の横で畳んだ印も、S のその区画に載る（前は docked の木だけが持ち、
  `DockState` が手ごとに引き継いでいた）。守ること:
  - **「1 人になったら畳みを外す」は、pane が場所を出る手の終わりに行う**（`markAway`・`removeFromShadow`・`dockIntoShadow`・
    `dockAtShadowEdge`。`core/shadow.ts` の `settleCollapsed(next, before)` → `settleAlone`）。手の前に子が 2 つ以上見えていて、
    手の終わりに 1 つだけ見えている split の、その子の印を外す。射影（`projectShadow`）では外さない: 射影で外すと、墓石の横で
    後から畳んだ印と区別できない。**pane を取り出した時点（`removeNode` の途中）でも外さない**: 同じ split の中の並べ替えは
    「取り出して入れ直す」ので、途中だけ 1 人になる（PR #879 のクロスレビュー）。畳まれて消える split の最後の子だけは `removeNode` が外す。
  - S に載っている印は「今の射影の兄弟の横で畳んである」の意味。墓石が戻っても外さない（戻った pane の横で畳んだまま）。
  - 射影に出ない印（根・全員が畳み・墓石・タブの中）は、手の終わりの `settleCollapsed` が S から落とす。
- 浮かせた pane の元の場所（#721・#727・#733〜#736・#741。slot は #782 PR8c で消えた）:
  - 保存する配置の `version` は 4 だけ（#782 PR8b。配置は slot を持たない）。`core/validate.ts` が `DOCK_LAYOUT_VERSION`・
    `withLayoutVersion` を持つ。旧実装の複製 `tests/fixtures/slot-main.ts` は #782 PR7 で削った。
  - validate は `version` 1〜3 を断る。`version: 4` の中の浮動 window の `dockSlot`・帯の `slot` は読まずに捨てる。
  - 外したパネルの元の場所は `DockState` の非公開 Map（`#homes`: 印だけを持つ。公開は `hasHome(id)`・`dockBack(id)`・`backTree(id)`、
    README 未記載）。足すのは `undockPanel` だけ（S に墓石が立ったときだけ）。消すのは、setter（浮動でなくなった id）・`hydrate`・
    `reset`・`forgetHomes`。印は浮かせるたびに作り直す（`homeMark` が「同じ浮動か」を見る）。比率の正は S。
  - ライブの置き換え（`syncPanels`・`saved` なしの `replaceLayout`）は setter で入れる（上の `regraftShadow` の規則）。保存値は
    `reconcileThreePaneLayout` で合わせて `forgetHomes` → `adoptLayout` で入れる（#742）。隠れたパネルは場所を
    持たないので（#782 PR5）、`reconcileThreePaneLayout` は今の layout を合わせるのにも使う（`fitThreePaneLayout` は消した）。
  - 公開 API: `DockState.savedLayout()`・`DockHost.replaceLayout` の `saved` オプション。保存値は `saved: true` で入れる
    （`forgetHomes` → `adoptLayout`）。3 ペインの保存は `onLayoutCommit` が届ける `layoutSnapshot()`（`savedLayout()`）を `createDockLayoutStore`（`packages/dock-svelte/src/layoutStore.ts`、#791 K4）の `commit` に渡す。

### 5.5 環境の分岐

環境の分岐（`getBantoMode`・`isTauri`）は配線の層（`setup.ts`）だけに置き、UI は能力
（例 `connectionMonitoring()`）を見る（AGENTS.md・[conventions.md §10](conventions.md)）。

## 6. 教訓

### 6.1 設計・委譲

- **保存されない内部状態に依存する値を保存値に入れない**。かつての homeSlot（浮かせた pane の元の場所。今は S の墓石と印）がその例で、保存・読み込み・丸ごと置き換え・
  ライブの置き換えの各経路で食い違いが出た（#739 で Codex の P2 が 8 件、うち 1 件は自分の修正が入れた回帰）。
  設計の段階で「保存値とライブ値の境目」と全経路を洗い出してから委譲する。直すときは、ライブの置き換えと
  保存値の適用を区別できているかを先に確かめる。
- **推定・復元のロジック**（dock の slot など）は、最初から、旧実装の複製と並べた全列挙の比較テストを書かせる
  （#725 で Codex の P2 が 5 件続き、これで収束した。その fixture `tests/fixtures/slot-main.ts` は、仕組みを影の木に置き換えた #782 PR7 で役目を終えて削った）。確証が無いときは旧実装の振る舞いに倒す。
- Codex は同じ型の指摘を続けて出すので、委譲時に最初から見直させる。
  - ピッカー: 「クリックとフォーカスの一致」「端の値」。
  - charts: 「描画領域の下限を保証し、超える分はラベル側を切る」。
  - 非同期の読み書き: 「操作が重なったとき」。
  - フォーカス: 「論理 focus と DOM focus の一致」「ホストが移した focus を奪わない」。
  - dock-svelte の lifecycle: 「承認と適用の間に構造が変わる」「押し出される側の pane（前面のタブ・包まれる隣）に聞いたか」（#665 で P1・P2 が続いた）。
- 文書に挙動を書くときは、呼び出し側の引数だけでなく、呼ばれる側の分岐（例 `freeId` が元の id を使うか生成するか）まで確かめる（#686）。
- 「消える要素にフォーカスがあるとき」の移し先を最初から決める（#667・#673・#687）。
- Svelte の `$effect` で複数の状態を見るときは、短絡評価で読まれない状態が追跡から漏れるので、先に変数へ読む（#687）。
- popover（top layer）のメニューを開いたまま確認ダイアログ（OverlayPanel）を出すと、メニューが上に残って Esc・フォーカスを奪う（#667）。
  確認が要る操作では、メニューを閉じる。
- `isolation`・z-index で層を分けるときは、その場に `position: fixed` で描くモーダル（`@banto/ui` の OverlayPanel）が
  閉じ込められないかを見る（#700 のクロスレビュー）。重なりの順は jsdom で計算できないので、同じ形の HTML を実ブラウザで開き
  `elementFromPoint` で確かめる（`file://` ではスクリプトを読めないので、スクラッチを `python -m http.server` などで配信する）。
- 余白でも「中身の形から決まる置き場」は、トークンの段に丸めると切れる。`StatusBadge` は `nowrap` なので、
  狭い幅で長い文言を出す場所では折り返しを許す。
- 状態色の文字用トークンは色域の中で 4.6:1 以上（色域テストが見る）。ブランド色の既定や数字用フォントなど、
  見た目の方針は [design/visual-refresh-design.md](design/visual-refresh-design.md) の「#557 の取り決め」。

### 6.2 e2e と visual

- visual の失敗を揺らぎと決める前の確かめ方は §2.3。
- e2e の書き方は §2.4、手元で流すときの準備は §2.5、WebView2・NVDA の実機確認は §2.6。

### 6.3 環境

- Windows のテストのファイル名は、大文字小文字だけの違いで衝突する。
- Windows で CHANGELOG 等を書き換えるときは、改行を保って書く（CRLF が混ざると prettier が落ちる）。
- 作業中に起こした `vite preview`・`banto-serve` や待機コマンドが worktree を掴んで消せないことがある。止めてから消す。
- 新しい worktree には `node_modules` が無い（§4）。
- `gh` が GitHub GraphQL の 504 を返したら再試行する。続くときは REST（`gh api --paginate`）で確かめる。

### 6.4 まだ追っているもの

見送り・保留の項目は [#756](https://github.com/tyaro/banto/issues/756)、実機で未確認の項目は
[#757](https://github.com/tyaro/banto/issues/757) に集約している。

次のメジャーに入れる下流の要望（#778・#786・#790〜#796・#782・#714・#716）の計画は
[design/downstream-requests-2026-11-plan.md](design/downstream-requests-2026-11-plan.md) が正。
