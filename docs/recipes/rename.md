# レシピ: コピーとリネーム（`scripts/rename.mjs`）

作成日: 2026-10-08（README「1. コピーとリネーム」から切り出し。トラックB＝
アプリ作者向け）

Banto は**コピーして使う**前提のテンプレート（[template-scope.md §1](../template-scope.md)）。
コピーした直後に、名称・識別子をリネームスクリプトで一括書き換えする手順と、
スクリプトが書き換える箇所・書き換えない箇所の全量を記す。
次のステップ（デモ `items` の差し替え・オプション資産の削除）は
[README「テンプレートから自分のアプリを作る」](../../README.md#テンプレートから自分のアプリを作る)。

## 手順

1. リポジトリをコピー（GitHub の「Use this template」、または
   `git clone` 後に `rm -rf .git && git init` で履歴を切り離す）。
   何も書き換えないうちに、最初のコミットをしておく（`git add -A && git commit -m "banto からコピー"`。
   「Use this template」なら済んでいる）。次の手順の書き換えを差分で確かめられ、戻すこともできる。
2. **リネームスクリプトを実行**（P2-1。名称・識別子の一括書き換え）:

   ```sh
   node scripts/rename.mjs \
     --name my-app \
     --title "My App" \
     --identifier com.example.myapp \
     --repo https://github.com/me/my-app   # 省略可
   # --dry-run を付けると書き換え内容の事前確認のみ
   ```

3. スクリプトが**やらない**こと（下記）を手で済ませる。実行後に案内も表示される。
   差し替わった `AGENTS.md`（と `AGENTS.en.md`）の「要書き換え」の欄も埋める。
4. `packages/*` は現状 `@banto/*` のままモノレポ内 `workspace:*` 参照で使う分には
   リネーム不要（配布する場合のみ検討）。

## スクリプトが書き換える箇所（手動でやる場合のチェックリスト）

- ルート `package.json` の `name`/`description`
- `apps/admin-template/package.json` の `name`（`<name>-app`）と、ルート `package.json`・
  `e2e/playwright.config.ts` の `--filter` 参照の追随
- `apps/admin-template/src-tauri/tauri.conf.json` の `productName`/`identifier`
  （`dev.banto.admin` を自分の逆順ドメイン識別子に）・`app.windows[0].title`
- アプリ内の表示文言（`src/app.html` の `<title>`、`src/lib/components/Sidebar.svelte`・
  `src/lib/banto/loginBrand.ts` のブランド名。画面ごとのタブの題名の「- <アプリ名>」も
  この `loginBrand.name`）と、E2E のログイン見出しアサーション
- OS keyring のサービス名: `apps/admin-template/src-tauri/src/keyring_store.rs` の
  `SERVICE_NAME`（既定 `"dev.banto.admin-template"` → `--identifier` の値。手動でやる場合に
  見落とすと、新アプリの資格情報が旧テンプレートの keyring 識別子のまま同居する）
- ファイアウォールの許可を昇格して行う helper（Issue #219 段階 2、[ADR-0021](../adr/0021-firewall-elevated-helper.md)）の
  identifier: `apps/admin-template/elev/src/lib.rs` の `IDENTIFIER`（`tauri.conf.json` の
  `identifier` と同じ値。食い違うと本体が helper を起動しない。`cargo test -p admin-template-fw-elev`
  の `identifier_matches_tauri_conf` が検出する）。NSIS のフック
  （`src-tauri/windows/fw-elev-hooks.nsh`）は Tauri の定義から名前を作るので書き換え不要
- Rust ワークスペース `Cargo.toml` の `workspace.package.repository` と各
  `packages/*/package.json` の `repository.url`（`--repo` 指定時。`@banto/*` パッケージを
  独自に配布する場合は [publishing.md](../publishing.md) の scope 問題も参照）
- Web マニフェスト（`static/manifest.webmanifest`）の `name`/`short_name`
  （PWA の「ホーム画面に追加」で使う表示名。アイコン画像は差し替えが必要 — 下記
  「やらないこと」）
- AI エージェント向けの `AGENTS.md`・`AGENTS.en.md`・`CLAUDE.md`: banto 本体の保守者向けの内容を、
  `docs/templates/` の派生アプリ向けのひな形に差し替える。3 ファイルは別々に判定し、
  手つかずと確かめられた本体の文書だけを差し替える（ほかは残して、理由を表示する）。手つかずとみなすのは、
  git で追跡していて、コミットしていない変更が無く、そのファイルを変えたコミットが 1 つだけの物。
  最初のコミットの前や git が無いとき、履歴が浅いときは確かめられないので残す（コミットしてから再実行すれば
  差し替わる）。banto の履歴ごと clone したコピーでも残る。3 つとも差し替えたら、ひな形は消す。

> **リネームしてはいけないもの**: `X-Banto-Client: banto` CSRF ヘッダは「Banto」の
> 文字列に見えるが、LAN REST の固定プロトコル値であってブランド名ではない。
> 送信側（`packages/admin-core/src/providers/http.ts` 等の `CLIENT_HEADER_NAME`）と
> 検証側（`crates/banto-server/src/csrf.rs`）の両方にハードコードされており、`banto` を
> 機械的に一括置換すると LAN REST 認証が 403 で全滅する。リネームスクリプトは対象
> ファイルを明示列挙するため安全だが、手動置換や `sed -i` での一括置換をする場合は
> このヘッダを除外すること。

## スクリプトがやらないこと

- アイコン: `pnpm --filter <name>-app tauri icon <画像>`（Windows では `tauri dev`/
  `tauri build` に `icons/icon.ico` が必須。同梱済みで、独自アイコンに差し替えるとこの
  コマンドで全形式を再生成できる — [windows-setup.md](windows-setup.md)）
- ログイン画面のロゴ・背景・文字色・キャッチコピー: `src/lib/banto/loginBrand.ts` を編集する。
  背景と文字色は読みやすさを保てる組み合わせにする。
  既定では正確なアプリ版をログイン前にも表示する（LAN クライアントからも見える）。
  画面に表示しない場合は同ファイルの `showVersion` を `false` にする。配信される
  JS からアプリ版を隠す設定ではない。
  管理者からのお知らせは、起動後に「設定 → 外観」で入力する（ログイン前にも表示）。
- ルート `README.md`/`LICENSE`（著作権者名）の文言
- visual regression スナップショットの再生成（旧ブランドの見た目で撮られているため
  `pnpm e2e:visual --update-snapshots`）
- トラックA の文書（`docs/`）の削除。アップストリームを
  追わずハードフォークするなら不要になれば削除してよい（テンプレートの「すべては
  削除可能」方針、[README「ドキュメントの2トラック」](../../README.md#ドキュメントの2トラック)）
- banto 本体専用の物の削除（下記）

## コピー先に残る banto 本体の物

`pnpm scaffold`（どのプリセットでも）は、次の本体専用の物を消す。一覧は
`node scripts/scaffold.mjs --list-banto-only`。

- ワークフロー `deploy-demo.yml`（ライブデモの公開）・`template-acceptance.yml`（テンプレート自体の
  受け入れ）・`external-consumer.yml`（Git 依存の検証）・`codeql.yml`（CodeQL の検査）
- `fixtures/external-consumer/`・`changelog.d/` と、それぞれのスクリプト
- `SECURITY.md`（脆弱性の報告先）・`CONTRIBUTING.md`（Issue・プルリクエストの受け方）と、README の日本語版・英語版に
  あるその案内。どちらも窓口が banto のもの。書き換えた文書は案内ごと残し、banto の報告先が残っていれば警告する。
  消す文書を、書き換えた README や残す文書が指したままなら、何も変えずに止まる。残す文書に `changelog.d/` など、
  ほかの本体専用のものへのリンクが残っているときも同じ

scaffold を使わず rename だけのコピーでは、これらは残る。上の 4 つのワークフローは
`github.repository == 'tyaro/banto'` のときだけ走るので、何もしない（要らなければ消してよい）。
**`SECURITY.md` と `CONTRIBUTING.md` は、消すか自分の窓口に書き直す**（残すと、アプリの問題の報告が banto へ届く）。
消すときは、`README.md`・`README.en.md` にあるその案内も消す。

どちらの場合も残るが、そのままで害は無いもの（要らなければ消してよい）:

- `CHANGELOG.md`・`docs/reviews/`・`docs/design/`・`docs/history/`・`docs/adr/` — banto の記録。
  消すときは、そこを指すリンクを `pnpm check:doc-links` で確かめる
- `tyaro/banto` を指す URL（文書・コメント・各パッケージの README）と、`--repo` を指定しなかったときの
  `repository`
- ワークフロー `dock-exhaustive.yml`（`@banto/dock-svelte` の週次の総当たりテスト。`packages/` を
  持つ間は通る）・`visual-baselines.yml`（手動実行だけ。display プリセットは消す）
- ワークフロー `dependency-audit.yml`（週次の依存の監査。開発依存も見る。要らなければ消してよいが、
  開発を止めている間の脆弱性に気づく手段が減る）
- `.github/dependabot.yml`・`.claude/launch.json` — コピー先でもそのまま使える

`ci.yml`・`tauri-check.yml` はコピー先の CI として使う。週次の `tauri-check.yml`・`dock-exhaustive.yml`・
`dependency-audit.yml` は、失敗すると**コピー先の**リポジトリに Issue を立てる。

### 自分のアプリのデモを GitHub Pages に公開するとき

`deploy-demo.yml` を雛形にし、build ジョブの `if` の値を自分の `<owner>/<repo>` に、`BASE_PATH`
（とジョブ名）を `/<repo>` に直す。`pnpm scaffold` を使うなら、実行前に別の名前（例
`deploy-pages.yml`）へ写しておく（元の名前のファイルは scaffold が消す）。

## 別リポジトリから git 依存として参照する場合

ここまでは「banto 自体をフォークして 1 リポジトリ内で使い続ける」場合の手順。
**別リポジトリが `@banto/*`/`banto-*` を git 依存として参照する**（コピーせず消費する）
場合は追加の作業が要る — [consume-as-git-dependency.md](consume-as-git-dependency.md)。

リネーム後に Banto の新しい版を取り込むとき、何が置き換わるか（ファイル名・クレート名の
読み替え）は本書の「書き換える箇所」を基準にする（[upgrading.md §3.2](../upgrading.md)）。
