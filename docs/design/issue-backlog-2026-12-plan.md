# 2026-12 の洗い出しで起票した Issue の消化計画

作成日: 2026-12-25（同日、[PR #1368](https://github.com/tyaro/banto/pull/1368) のレビューを受けて §2・§4.1・§4.4・§6・§7・§8・§10 を直した）
状態: **完了**（2027-01-02。44 件すべて対応して閉じた。版ごとの内訳は [CHANGELOG](../../CHANGELOG.md)、進み具合の記録は §7 の表）。計画は 2026-12-25 に確定（§8 の 1・2・3・5・7・8 をオーナーが推奨どおりで確定。推奨を添えていなかった §8 の 4・6 は、4 を 2026-12-31、6 を 2027-01-01 に決めた）
トラック: 保守者向け（トラックA）
Issue: 親 [#1323](https://github.com/tyaro/banto/issues/1323)、子 [#1324](https://github.com/tyaro/banto/issues/1324)〜[#1367](https://github.com/tyaro/banto/issues/1367)（44 件）
関連: [template-scope.md](../template-scope.md) §1・§4、[publishing.md](../publishing.md)（版の判定）、
[maintainers.md](../maintainers.md)（PR・CI・リリース・委譲の運用）、[conventions.md](../conventions.md) §1〜§5、
[design-ux-review-2026-11.md](../reviews/design-ux-review-2026-11.md)（前回の洗練案、親 [#559](https://github.com/tyaro/banto/issues/559)）

この文書は **順番・まとめ方・判断点** だけを書く。各 Issue の背景と「やること」は写さない（Issue の本文が正）。
Issue の本文にある行番号は 2026-12-25 の main（`91da512e`）のもの。本文で「推定」「未再現」と書いた項目は、
着手の最初に現状を確かめる。

## 1. 背景

2026-12-25 に、v15.1.0 の時点で不足・改善すべき物を洗い出した。調べた観点は、バックエンド、フロント、
文書と開発体験、CI・試験・依存の 4 つと、デモモードの実画面（ダッシュボード・一覧・詳細・設定・
ユーザー管理・監査ログ、ライト / ダーク、1,211px と 375px）。見つけた 44 件を [#1324](https://github.com/tyaro/banto/issues/1324)〜[#1367](https://github.com/tyaro/banto/issues/1367) に起票した。

分類ごとの件数:

| 分類 | Issue | 件数 |
| --- | --- | --- |
| データの欠け・失敗が見えない | [#1324](https://github.com/tyaro/banto/issues/1324)〜[#1328](https://github.com/tyaro/banto/issues/1328) | 5 |
| 運用 | [#1329](https://github.com/tyaro/banto/issues/1329)〜[#1333](https://github.com/tyaro/banto/issues/1333) | 5 |
| 文書・導入 | [#1334](https://github.com/tyaro/banto/issues/1334)〜[#1341](https://github.com/tyaro/banto/issues/1341) | 8 |
| CI・試験 | [#1342](https://github.com/tyaro/banto/issues/1342)〜[#1345](https://github.com/tyaro/banto/issues/1345) | 4 |
| UI・デザイン | [#1346](https://github.com/tyaro/banto/issues/1346)〜[#1350](https://github.com/tyaro/banto/issues/1350) | 5 |
| 既存機能の改善 | [#1351](https://github.com/tyaro/banto/issues/1351)〜[#1358](https://github.com/tyaro/banto/issues/1358) | 8 |
| 追加機能 | [#1359](https://github.com/tyaro/banto/issues/1359)〜[#1367](https://github.com/tyaro/banto/issues/1367) | 9 |

## 2. 方針

1. **実害の大きい順に出す**。「黙ってデータが欠ける」「失敗が見えない」を最初の版にまとめる。
2. **波ごとにリリースする**。全部が終わるまで待たない。下流の要請が来たら、その Issue を先に片付ける
   （この計画より優先）。
3. **PR は小さく分ける**。1 つの Issue が複数の項目を持つとき（[#1326](https://github.com/tyaro/banto/issues/1326)・[#1333](https://github.com/tyaro/banto/issues/1333)・[#1355](https://github.com/tyaro/banto/issues/1355) など）は、項目ごとに
   PR を分けてよい。Issue のチェック欄で進み具合を追う。
4. **文書と CI は、リリースを待たずに並行で入れる**（波 D）。版に載らないものは、ほかの波の合間に進める。
5. **大きい機能は設計書から始める**（波 G）。設計書でオーナーの判断を取ってから実装に入る。入れるかどうかは
   [template-scope.md §1](../template-scope.md) の 4 条件で先に判定する。
6. **基準画像は、見た目が変わる PR ごとに作り直す**（[maintainers.md](../maintainers.md) §2.3。PR を作る前に
   そのブランチで `visual-baselines.yml` を dispatch する）。E2E (visual + axe-core) は必須チェックなので、
   作り直しを波の終わりへ後回しにはできない。同じ画面に続けて触る直しは、1 つの PR にまとめて作り直しの
   回数を減らす（§4.1 の A6、§4.4）。
7. **不変条件は波に関係なく守る**。mutating な操作は REST と Tauri の両経路 + denied の試験（conventions §1）、
   依存を足さない（ADR-0002）、UI の文言はキー経由（conventions §13）。

## 3. 波の一覧

| 波 | 中身 | Issue | 版の見込み |
| --- | --- | --- | --- |
| 0 | オーナーの設定だけで済むもの | [#1342](https://github.com/tyaro/banto/issues/1342)（設定の部分）、[#1340](https://github.com/tyaro/banto/issues/1340)（非公開の報告の口） | なし |
| A | 黙って欠ける・失敗が見えない | [#1327](https://github.com/tyaro/banto/issues/1327)、[#1325](https://github.com/tyaro/banto/issues/1325)、[#1326](https://github.com/tyaro/banto/issues/1326)、[#1328](https://github.com/tyaro/banto/issues/1328)、[#1324](https://github.com/tyaro/banto/issues/1324)、[#1346](https://github.com/tyaro/banto/issues/1346)、[#1349](https://github.com/tyaro/banto/issues/1349)、[#1358](https://github.com/tyaro/banto/issues/1358) | 規約に照らして判定（§8 の 1・2・3） |
| D | 文書・CI（並行） | [#1334](https://github.com/tyaro/banto/issues/1334)、[#1335](https://github.com/tyaro/banto/issues/1335)、[#1341](https://github.com/tyaro/banto/issues/1341)、[#1343](https://github.com/tyaro/banto/issues/1343)、[#1344](https://github.com/tyaro/banto/issues/1344)、[#1340](https://github.com/tyaro/banto/issues/1340)、[#1342](https://github.com/tyaro/banto/issues/1342)、[#1336](https://github.com/tyaro/banto/issues/1336)、[#1339](https://github.com/tyaro/banto/issues/1339) | なし（[#1335](https://github.com/tyaro/banto/issues/1335)・[#1341](https://github.com/tyaro/banto/issues/1341) は次の版に載る） |
| B | 運用 | [#1329](https://github.com/tyaro/banto/issues/1329)、[#1330](https://github.com/tyaro/banto/issues/1330)、[#1333](https://github.com/tyaro/banto/issues/1333)、[#1331](https://github.com/tyaro/banto/issues/1331)、[#1356](https://github.com/tyaro/banto/issues/1356)、[#1332](https://github.com/tyaro/banto/issues/1332)、[#1338](https://github.com/tyaro/banto/issues/1338)、[#1337](https://github.com/tyaro/banto/issues/1337)、[#1345](https://github.com/tyaro/banto/issues/1345) | minor |
| E | 画面の体裁 | [#1347](https://github.com/tyaro/banto/issues/1347)、[#1348](https://github.com/tyaro/banto/issues/1348)、[#1350](https://github.com/tyaro/banto/issues/1350) | minor |
| F | 一覧・CSV・フォームの小さい機能 | [#1354](https://github.com/tyaro/banto/issues/1354)、[#1359](https://github.com/tyaro/banto/issues/1359)、[#1352](https://github.com/tyaro/banto/issues/1352)、[#1355](https://github.com/tyaro/banto/issues/1355)、[#1353](https://github.com/tyaro/banto/issues/1353)、[#1364](https://github.com/tyaro/banto/issues/1364) | minor |
| U | 利用者とセッションの管理 | [#1351](https://github.com/tyaro/banto/issues/1351)、[#1363](https://github.com/tyaro/banto/issues/1363) | minor（列の追加。§8 の 5） |
| G | 設計から始める機能 | [#1360](https://github.com/tyaro/banto/issues/1360)、[#1361](https://github.com/tyaro/banto/issues/1361)、[#1362](https://github.com/tyaro/banto/issues/1362)、[#1357](https://github.com/tyaro/banto/issues/1357)、[#1366](https://github.com/tyaro/banto/issues/1366)、[#1365](https://github.com/tyaro/banto/issues/1365)、[#1367](https://github.com/tyaro/banto/issues/1367) | 機能ごとに判定 |

版の番号は書かない。リリースのたびに `[Unreleased]` を [publishing.md](../publishing.md) の
「バージョニング規約」に照らして判定する。上の「見込み」は目安。

## 4. 波ごとの進め方

### 4.0 波 0: オーナーの設定

コードの変更が無い。オーナーがリポジトリの設定で行う。

- [#1342](https://github.com/tyaro/banto/issues/1342): Dependabot のアラートとセキュリティ更新を有効にする。必須チェックに PostgreSQL の 2 ジョブを足す。
- [#1340](https://github.com/tyaro/banto/issues/1340): private vulnerability reporting を有効にする。

[#1342](https://github.com/tyaro/banto/issues/1342) の残り（週次の audit、CodeQL）と [#1340](https://github.com/tyaro/banto/issues/1340) の残り（`SECURITY.md`、CONTRIBUTING の方針）は波 D。

### 4.1 波 A: 黙って欠ける・失敗が見えない

最初にリリースする波。順番と理由:

| 順 | Issue | 規模 | 先にする理由・注意 |
| --- | --- | --- | --- |
| A1 | [#1327](https://github.com/tyaro/banto/issues/1327) CSV の Shift_JIS | 小 | 日本の現場で最初に踏む。フロントだけ |
| A2 | [#1325](https://github.com/tyaro/banto/issues/1325) 20,000 件の打ち切りの表示 | 小 | フロントだけ。A5 の上限の値と合わせる |
| A3 | [#1326](https://github.com/tyaro/banto/issues/1326) 読み込みの失敗の表示 | 小〜中 | PR を分ける: 一覧・日報 / ダッシュボード / 設定 / トースト |
| A4 | [#1328](https://github.com/tyaro/banto/issues/1328) 500 の本文と記録 | 小〜中 | フロントが `message` を当てにしていないかを先に確かめる |
| A5 | [#1324](https://github.com/tyaro/banto/issues/1324) 一覧の `limit` の上限 | 小〜中 | この波では **全件が要る経路の洗い出しと移し替えまで**。上限そのものは別の判断（下の説明、§8 の 1） |
| A6 | [#1346](https://github.com/tyaro/banto/issues/1346) 日時とロールの表示 | 小 | 基準画像が変わる |
| A7 | [#1349](https://github.com/tyaro/banto/issues/1349) フォームの検証の a11y | 小 | NVDA で確かめる |
| A8 | [#1358](https://github.com/tyaro/banto/issues/1358) 書式の言語追従 | 小 | report と charts は追加のみにする |

- **A1 → A2 → A3 は順に入れる**。A1 と A2 は `ResourceListPage.svelte`、A2 と A3 は `ResourceClientGrid.svelte` と
  日報の見本に触る（§5 の「同じファイルに触る組」）。同じエージェントに続けて任せるか、前の PR のマージを待つ。
  A8 も日報の見本に触るので A3 の後。A4・A7 はこれらと別のファイルなので、並行でよい。
- **A5（[#1324](https://github.com/tyaro/banto/issues/1324)）は 2 段に分ける**。いまは `pagination` を省いた要求が全件を返すので、サーバーが黙って
  切り詰める（200 のまま一部だけを返す）と、全件のつもりで受けていた派生アプリが一部を全件として扱う。
  呼び出しがエラーにならなくても、実行時の意味は変わる（[publishing.md](../publishing.md) の規約では major の検討が要る）。
  波 A の目的（黙って欠けるのを無くす）にも反する。
  1. この波でやること: A2（[#1325](https://github.com/tyaro/banto/issues/1325)）を先に出す。全件が要る経路（CSV 出力・帳票・ダッシュボード・クライアント側モード）を
     テンプレートと既知の下流で洗い、分割取得か全件専用の口に移す。ここまでは互換のまま。
  2. 上限の導入は別の判断（§8 の 1）。入れる版では、`limit` が巨大・省略・境界値のときの挙動を REST / Tauri /
     SQLite / PostgreSQL で確かめ、**一部だけを返したことを呼び出し側が知れる契約**にする。
  3. 第 1 段が終わっても Issue は閉じない。既存の口に上限が無いあいだは、大きい応答でサーバーに負荷を
     掛けられる問題が残る。§8 の 1 で (a) か (c) を選んで既存の口が残る場合は、その残りの危険を Issue と
     この文書に書いてから閉じる。§7 では第 1 段と第 2 段を別の行で追う。
- **A6 の基準画像**は、A6 の PR を作る前にそのブランチで作り直す。A3 の表示の直しも画像が変わるなら、その PR で作り直す。
- 波 A が終わったらリリースする（A5 の 2 は、判断しだいでこの版に入れない）。

### 4.2 波 D: 文書・CI（並行）

版を待たない。ほかの波の合間に入れる。まとまりごとに 1 PR。

| 順 | Issue | 中身 |
| --- | --- | --- |
| D1 | [#1334](https://github.com/tyaro/banto/issues/1334) | 古い記述の直し（windows-setup、README の生成器、「次リリース」）。文書だけ |
| D2 | [#1344](https://github.com/tyaro/banto/issues/1344) | 呼ばれていないスクリプト試験、template-acceptance の起票、`-win32` の基準画像 |
| D3 | [#1343](https://github.com/tyaro/banto/issues/1343) | axe の対象を広げる。落ちたものは別の Issue にする |
| D4 | [#1335](https://github.com/tyaro/banto/issues/1335) | コピー先に残る本体専用の物。rename / scaffold を触るので template-acceptance で確かめる |
| D5 | [#1341](https://github.com/tyaro/banto/issues/1341) | `rust-version` の宣言。通る最低版を確かめてから |
| D6 | [#1340](https://github.com/tyaro/banto/issues/1340)、[#1342](https://github.com/tyaro/banto/issues/1342) | `SECURITY.md`、CONTRIBUTING の方針、週次の audit、CodeQL |
| D7 | [#1336](https://github.com/tyaro/banto/issues/1336) | 版ごとの必須作業の表、非推奨の予告の方針 |
| D8 | [#1339](https://github.com/tyaro/banto/issues/1339) | 派生アプリ用の AGENTS.md のひな形。D4 と同じ rename / scaffold の話なので、D4 の後 |

D1〜D3 は最初の週に入れてよい。D3 で落ちた画面は、波 E の画面の直しと一緒に直す。

### 4.3 波 B: 運用

| 順 | Issue | 規模 | 注意 |
| --- | --- | --- | --- |
| B1 | [#1329](https://github.com/tyaro/banto/issues/1329) 停止の合図 | 小 | Windows と Unix の両方。CI の Rust は両 OS で回る |
| B2 | [#1330](https://github.com/tyaro/banto/issues/1330) ヘルスチェック | 小 | 出す情報は最小限。CSRF・セッションの検査との関係を決める |
| B3 | [#1333](https://github.com/tyaro/banto/issues/1333) 設定の検証と上限 | 小 × 4 | 項目ごとに PR。添付の総量と HTTP のタイムアウトは、決めるだけで終えてもよい |
| B4 | [#1331](https://github.com/tyaro/banto/issues/1331) バックアップの削除と保持数 | 中 | REST・Tauri・監査・画面。PostgreSQL でも確かめる |
| B5 | [#1356](https://github.com/tyaro/banto/issues/1356) バックアップの経過の表示 | 小 | B4 と同じ画面（`DataSection.svelte`）。B4 の後 |
| B6 | [#1332](https://github.com/tyaro/banto/issues/1332) デスクトップのログ | 中 | まず現状を確かめる（推定の項目）。ADR-0004 の範囲で作る |
| B7 | [#1338](https://github.com/tyaro/banto/issues/1338) 常駐運用の手引き | 小 | B1・B2 が入ってから書く |
| B8 | [#1337](https://github.com/tyaro/banto/issues/1337) デスクトップ配布の手引き | 小 | B6 が入ってから書く（ログの場所を載せる） |
| B9 | [#1345](https://github.com/tyaro/banto/issues/1345) 週次の tauri build | 小〜中 | B8 の手順を CI で確かめる形にする |

### 4.4 波 E: 画面の体裁

| 順 | Issue | 規模 | 注意 |
| --- | --- | --- | --- |
| E1 | [#1347](https://github.com/tyaro/banto/issues/1347) 管理画面の体裁 | 中 | ユーザー管理 / 監査ログ / 商品一覧で PR を分ける。波 U の前に入れる |
| E2 | [#1348](https://github.com/tyaro/banto/issues/1348) ダッシュボード | 中 | 並び（2 列・KPI）と中身（前期比・当月・軸ラベル）で PR を分ける |
| E3 | [#1350](https://github.com/tyaro/banto/issues/1350) チャートの代替の表 | 中 | 意図した設計の再考。方針をオーナーに確かめてから（§8 の 6） |

基準画像は PR ごとに作り直す（PR を作る前。方針の 6）。回数を減らすため、同じ画像に効く直しは 1 つの PR にまとめる:
E1 は画面ごと（ユーザー管理 / 監査ログ / 商品一覧）に 1 PR、E2 は `/dashboard` を写す画像が全部変わるので、
並びと中身を続けて入れるなら 1 つの PR にまとめてよい。`dashboard-widgets.md` の記述を E2 と一緒に直す。

### 4.5 波 F: 一覧・CSV・フォームの小さい機能

| 順 | Issue | 規模 | 注意 |
| --- | --- | --- | --- |
| F1 | [#1354](https://github.com/tyaro/banto/issues/1354) 選択した行の CSV 出力 | 小 | |
| F2 | [#1359](https://github.com/tyaro/banto/issues/1359) レコードの複製 | 小 | 生成器の出力にも入れる |
| F3 | [#1352](https://github.com/tyaro/banto/issues/1352) CSV の列の対応付け | 中 | A1（[#1327](https://github.com/tyaro/banto/issues/1327)）の後 |
| F4 | [#1355](https://github.com/tyaro/banto/issues/1355) 添付の操作 | 小〜中 | 複数・ドロップ / 進捗 / PDF で PR を分ける。PDF は scaffold の組み合わせを確かめる |
| F5 | [#1353](https://github.com/tyaro/banto/issues/1353) 連動する選択肢と自動計算 | 中 | 追加のみ。G1（明細行）で使うので、G1 の前に入れる |
| F6 | [#1364](https://github.com/tyaro/banto/issues/1364) 生成器と機械トークン | 中 | 既定は無効 |

F1・F2 は `ResourceListPage.svelte`・`ResourceDetail.svelte` に触る。F3 も同じファイルなので、順に入れる。

### 4.6 波 U: 利用者とセッションの管理

| 順 | Issue | 規模 | 注意 |
| --- | --- | --- | --- |
| U1 | [#1351](https://github.com/tyaro/banto/issues/1351) 無効化・最終ログイン・変更の強制 | 中 | migration（SQLite・PostgreSQL）。共通認証（ADR-0042）と資格情報なしのセッション（ADR-0017・0045）との関係を先に確かめる |
| U2 | [#1363](https://github.com/tyaro/banto/issues/1363) セッションの一覧と強制ログアウト | 中 | U1 の後。[#1294](https://github.com/tyaro/banto/issues/1294)・[#1296](https://github.com/tyaro/banto/issues/1296) との関係を確かめる |

認証の中核に触るので、設計の確認（短い設計メモか ADR）を先に取る。下流への案内を
[downstream-notes.md](../downstream-notes.md) に書く。

### 4.7 波 G: 設計から始める機能

どれも、設計書（`docs/design/<名前>-design.md`）を先に書き、オーナーの判断を取ってから実装する。
入れるかどうかの判定（4 条件）も設計書に書く。

| 順 | Issue | 規模 | 注意 |
| --- | --- | --- | --- |
| G1 | [#1360](https://github.com/tyaro/banto/issues/1360) 明細行の作例 | 大 | 作者が一から作ると最も難しい。F5 の後 |
| G2 | [#1361](https://github.com/tyaro/banto/issues/1361) ごみ箱・削除の取り消し | 中〜大 | 監査イベント（restore）が増える。conventions §1 を直す |
| G3 | [#1362](https://github.com/tyaro/banto/issues/1362) 一括編集 | 中 | G2 の後（どちらも一覧の一括操作とサービス層の一括の口に触る） |
| G4 | [#1357](https://github.com/tyaro/banto/issues/1357) 検索の表記ゆれ | 中〜大 | SQLite / PostgreSQL、サーバー側 / クライアント側を揃える |
| G5 | [#1366](https://github.com/tyaro/banto/issues/1366) ナビの件数のバッジ | 中 | 口だけ足し、中身はレシピ |
| G6 | [#1367](https://github.com/tyaro/banto/issues/1367) 状態遷移・印刷の作例 | 小〜中 | レシピだけ。G1 の作例を使えるなら G1 の後 |
| G7 | [#1365](https://github.com/tyaro/banto/issues/1365) レコードのコメント | 中 | 下流から具体的な要望が出てから、としていた。2027-01-01 にオーナーが着手を決めた |

## 5. 依存の関係

先に入れる側 → 後に入れる側。

- [#1327](https://github.com/tyaro/banto/issues/1327)（Shift_JIS）→ [#1352](https://github.com/tyaro/banto/issues/1352)（列の対応付け）
- [#1325](https://github.com/tyaro/banto/issues/1325)（打ち切りの表示）→ [#1324](https://github.com/tyaro/banto/issues/1324)（`limit` の上限）。上限の値を合わせる
- [#1329](https://github.com/tyaro/banto/issues/1329)（停止の合図）・[#1330](https://github.com/tyaro/banto/issues/1330)（ヘルスチェック）→ [#1338](https://github.com/tyaro/banto/issues/1338)（常駐運用の手引き）
- [#1332](https://github.com/tyaro/banto/issues/1332)（デスクトップのログ）→ [#1337](https://github.com/tyaro/banto/issues/1337)（配布の手引き）→ [#1345](https://github.com/tyaro/banto/issues/1345)（週次の tauri build）
- [#1331](https://github.com/tyaro/banto/issues/1331)（バックアップの削除）→ [#1356](https://github.com/tyaro/banto/issues/1356)（経過の表示）。同じ画面
- [#1335](https://github.com/tyaro/banto/issues/1335)（コピー先の残り物）→ [#1339](https://github.com/tyaro/banto/issues/1339)（AGENTS.md のひな形）
- [#1347](https://github.com/tyaro/banto/issues/1347)（ユーザー管理の体裁）→ [#1351](https://github.com/tyaro/banto/issues/1351)（無効化など）→ [#1363](https://github.com/tyaro/banto/issues/1363)（セッションの一覧）
- [#1353](https://github.com/tyaro/banto/issues/1353)（連動する選択肢）→ [#1360](https://github.com/tyaro/banto/issues/1360)（明細行の作例）→ [#1367](https://github.com/tyaro/banto/issues/1367)（状態遷移の作例）
- [#1361](https://github.com/tyaro/banto/issues/1361)（ごみ箱）→ [#1362](https://github.com/tyaro/banto/issues/1362)（一括編集）
- [#1343](https://github.com/tyaro/banto/issues/1343)（axe の対象）で落ちた画面 → [#1347](https://github.com/tyaro/banto/issues/1347)・[#1348](https://github.com/tyaro/banto/issues/1348) と一緒に直す

同じファイルに触る組（並行にしない）:

- `ResourceListPage.svelte`: [#1325](https://github.com/tyaro/banto/issues/1325)・[#1327](https://github.com/tyaro/banto/issues/1327)・[#1352](https://github.com/tyaro/banto/issues/1352)・[#1354](https://github.com/tyaro/banto/issues/1354)・[#1362](https://github.com/tyaro/banto/issues/1362)
- `ResourceClientGrid.svelte`・日報の見本: [#1325](https://github.com/tyaro/banto/issues/1325)・[#1326](https://github.com/tyaro/banto/issues/1326)・[#1358](https://github.com/tyaro/banto/issues/1358)
- `settings/DataSection.svelte`: [#1326](https://github.com/tyaro/banto/issues/1326)・[#1331](https://github.com/tyaro/banto/issues/1331)・[#1356](https://github.com/tyaro/banto/issues/1356)
- `users/+page.svelte`: [#1346](https://github.com/tyaro/banto/issues/1346)・[#1347](https://github.com/tyaro/banto/issues/1347)・[#1351](https://github.com/tyaro/banto/issues/1351)
- `banto-serve.rs`: [#1329](https://github.com/tyaro/banto/issues/1329)・[#1333](https://github.com/tyaro/banto/issues/1333)
- `scripts/scaffold.mjs`・`rename.mjs`: [#1335](https://github.com/tyaro/banto/issues/1335)・[#1339](https://github.com/tyaro/banto/issues/1339)・[#1355](https://github.com/tyaro/banto/issues/1355)（PDF の組み合わせ）・[#1360](https://github.com/tyaro/banto/issues/1360)

## 6. 委譲と検証

進め方は [maintainers.md](../maintainers.md) と [roadmap.md §7](../roadmap.md#7-実施プロセス) のとおり。
この計画で足すことだけを書く。

- **1 PR = 1 つのエージェント**。任せる範囲を小さくする。レビューの指摘の直しは、要点だけを渡した
  新しいエージェントに任せる。
- **モデルの目安**: 文書・軽い直し（波 D の大半、A1・A2・A6、F1・F2）は軽いモデル。サーバーの認可・監査・
  migration に触るもの（A4・A5、B4、U1・U2）と、波 G の設計は上位のモデル。
- **検証**: `pnpm check`・`pnpm lint`・`pnpm format:check`・`cargo test`・`pnpm e2e`。template-acceptance・external-consumer は、
  ワークフローの対象の条件と [maintainers.md](../maintainers.md) の決まりをそのまま守る（赤ならマージしない）。
  `pnpm scaffold --dry-run` は、template-acceptance が走らない変更（フロントだけの構造の変更）で足す自己確認で、
  template-acceptance の代わりにはしない。
- **実機の確認が要るもの**: A1（Excel 16 の CSV、WebView2）、A7（NVDA）、B1（Windows のサービス停止）、
  B6（リリースビルド）、F4（Tauri の添付）。終わらなかった確認は [#757](https://github.com/tyaro/banto/issues/757) に足す。
- **PostgreSQL**: A5・B4・U1・G2・G4 は PostgreSQL でも確かめる。
- **Definition of Done** は [AGENTS.md](../../AGENTS.md) の様式。

## 7. 進み具合

PR を入れるたびに、この表を直す。状態は「未着手 / 設計中 / 実装中 / マージ済み / リリース済み / 設定確認済み / 見送り」。版に載らないもの（波 0・D の一部。版の列が「—」）は、「マージ済み」か「設定確認済み」で完了。

| 波 | Issue | 状態 | PR | 版 |
| --- | --- | --- | --- | --- |
| 0 | [#1342](https://github.com/tyaro/banto/issues/1342)（設定） | 完了 | — | 2026-12-30 に Issue を閉じた |
| 0 | [#1340](https://github.com/tyaro/banto/issues/1340)（設定） | 済み（12/27 に有効化） | — | — |
| A | [#1327](https://github.com/tyaro/banto/issues/1327) | 完了（2027-01-01 に閉じた。Excel と WebView2 の実機で確認済み） | [#1371](https://github.com/tyaro/banto/pull/1371) | |
| A | [#1325](https://github.com/tyaro/banto/issues/1325) | マージ済み | [#1376](https://github.com/tyaro/banto/pull/1376) | |
| A | [#1326](https://github.com/tyaro/banto/issues/1326) | マージ済み | [#1383](https://github.com/tyaro/banto/pull/1383)、[#1384](https://github.com/tyaro/banto/pull/1384)、[#1385](https://github.com/tyaro/banto/pull/1385)、[#1386](https://github.com/tyaro/banto/pull/1386) | |
| A | [#1328](https://github.com/tyaro/banto/issues/1328) | マージ済み | [#1373](https://github.com/tyaro/banto/pull/1373)、[#1381](https://github.com/tyaro/banto/pull/1381) | |
| A | [#1324](https://github.com/tyaro/banto/issues/1324) 第 1 段（全件の経路の移し替え） | マージ済み | [#1376](https://github.com/tyaro/banto/pull/1376)、[#1387](https://github.com/tyaro/banto/pull/1387) | |
| A | [#1324](https://github.com/tyaro/banto/issues/1324) 第 2 段（上限の判断と導入。§8 の 1） | マージ済み（(a) に決定） | [#1388](https://github.com/tyaro/banto/pull/1388) | |
| A | [#1346](https://github.com/tyaro/banto/issues/1346) | マージ済み | [#1389](https://github.com/tyaro/banto/pull/1389) | |
| A | [#1349](https://github.com/tyaro/banto/issues/1349) | 完了（2027-01-01 に閉じた。NVDA で確認済み。未確認は Issue に記載） | [#1372](https://github.com/tyaro/banto/pull/1372)・[#1497](https://github.com/tyaro/banto/pull/1497) | |
| A | [#1358](https://github.com/tyaro/banto/issues/1358) | マージ済み | [#1390](https://github.com/tyaro/banto/pull/1390) | |
| D | [#1334](https://github.com/tyaro/banto/issues/1334) | マージ済み | [#1370](https://github.com/tyaro/banto/pull/1370) | — |
| D | [#1344](https://github.com/tyaro/banto/issues/1344) | マージ済み | [#1374](https://github.com/tyaro/banto/pull/1374) | — |
| D | [#1343](https://github.com/tyaro/banto/issues/1343) | マージ済み | [#1377](https://github.com/tyaro/banto/pull/1377) | — |
| D | [#1335](https://github.com/tyaro/banto/issues/1335) | マージ済み | [#1393](https://github.com/tyaro/banto/pull/1393) | |
| D | [#1341](https://github.com/tyaro/banto/issues/1341) | マージ済み | [#1392](https://github.com/tyaro/banto/pull/1392) | |
| D | [#1340](https://github.com/tyaro/banto/issues/1340)（文書） | マージ済み | [#1394](https://github.com/tyaro/banto/pull/1394)、[#1486](https://github.com/tyaro/banto/pull/1486) | 方針は 12/31 に決定（§8 の 4） |
| D | [#1342](https://github.com/tyaro/banto/issues/1342)（ワークフロー） | マージ済み | [#1395](https://github.com/tyaro/banto/pull/1395)、[#1397](https://github.com/tyaro/banto/pull/1397) | |
| D | [#1336](https://github.com/tyaro/banto/issues/1336) | 完了 | [#1396](https://github.com/tyaro/banto/pull/1396)・[#1506](https://github.com/tyaro/banto/pull/1506) | 非推奨の予告の方針は 2027-01-01 に決定（[publishing](../publishing.md#非推奨の予告)） |
| D | [#1339](https://github.com/tyaro/banto/issues/1339) | マージ済み | [#1398](https://github.com/tyaro/banto/pull/1398) | — |
| B | [#1329](https://github.com/tyaro/banto/issues/1329) | マージ済み | [#1399](https://github.com/tyaro/banto/pull/1399) | |
| B | [#1330](https://github.com/tyaro/banto/issues/1330) | マージ済み | [#1400](https://github.com/tyaro/banto/pull/1400) | |
| B | [#1333](https://github.com/tyaro/banto/issues/1333) | マージ済み | [#1401](https://github.com/tyaro/banto/pull/1401)、[#1402](https://github.com/tyaro/banto/pull/1402)、[#1403](https://github.com/tyaro/banto/pull/1403)、[#1404](https://github.com/tyaro/banto/pull/1404) | 添付の総量と HTTP の上限は文書だけ（12/27 決定） |
| B | [#1331](https://github.com/tyaro/banto/issues/1331) | マージ済み | [#1405](https://github.com/tyaro/banto/pull/1405)、[#1406](https://github.com/tyaro/banto/pull/1406) | 第 1 段は 1 件の削除、第 2 段は残す数と自動の掃除 |
| B | [#1356](https://github.com/tyaro/banto/issues/1356) | マージ済み | [#1407](https://github.com/tyaro/banto/pull/1407) | 既定 7 日、管理者のダッシュボードで知らせる |
| B | [#1332](https://github.com/tyaro/banto/issues/1332) | マージ済み | [#1375](https://github.com/tyaro/banto/pull/1375) | |
| B | [#1338](https://github.com/tyaro/banto/issues/1338) | マージ済み | [#1408](https://github.com/tyaro/banto/pull/1408) | 文書だけ |
| B | [#1337](https://github.com/tyaro/banto/issues/1337) | マージ済み | [#1413](https://github.com/tyaro/banto/pull/1413) | 文書だけ |
| B | [#1345](https://github.com/tyaro/banto/issues/1345) | マージ済み | [#1415](https://github.com/tyaro/banto/pull/1415) | 起動の確認は見送り。Firefox / WebKit の e2e は別の PR |
| E | [#1347](https://github.com/tyaro/banto/issues/1347) | マージ済み | [#1417](https://github.com/tyaro/banto/pull/1417)、[#1419](https://github.com/tyaro/banto/pull/1419) | 商品一覧は横スクロールが再現せず変更なし |
| E | [#1348](https://github.com/tyaro/banto/issues/1348) | マージ済み | [#1420](https://github.com/tyaro/banto/pull/1420)、[#1421](https://github.com/tyaro/banto/pull/1421) | KPI と途中の月 → 積み上げ棒を横向きに（名前を縮める案は読めず見送り）の 2 PR |
| E | [#1350](https://github.com/tyaro/banto/issues/1350) | 完了 | [#1502](https://github.com/tyaro/banto/pull/1502)（設計）・[#1503](https://github.com/tyaro/banto/pull/1503)・[#1504](https://github.com/tyaro/banto/pull/1504)・[#1505](https://github.com/tyaro/banto/pull/1505) | 設計: [chart-table-design](chart-table-design.md) |
| F | [#1354](https://github.com/tyaro/banto/issues/1354) | マージ済み | [#1422](https://github.com/tyaro/banto/pull/1422) | チェックボックスは CSV 出力ができる一覧・人すべてに出す（閲覧者も） |
| F | [#1359](https://github.com/tyaro/banto/issues/1359) | マージ済み | [#1423](https://github.com/tyaro/banto/pull/1423) | 詳細のボタンと行の右クリックメニュー。定義の `duplicate` で有効にする |
| F | [#1352](https://github.com/tyaro/banto/issues/1352) | マージ済み | [#1424](https://github.com/tyaro/banto/pull/1424) | 対応は成功したときだけ端末に覚える（ユーザー・一覧ごと）。ID は `id` の見出し以外では自動で選ばず、覚えない |
| F | [#1355](https://github.com/tyaro/banto/issues/1355) | 実装は完了（タッチの実機と Firefox・Safari は、[#757](https://github.com/tyaro/banto/issues/757) の決定で対象外。#1507 の、閲覧専用に変わるときの NVDA の読み上げは未確認） | [#1425](https://github.com/tyaro/banto/pull/1425)・[#1426](https://github.com/tyaro/banto/pull/1426)・[#1427](https://github.com/tyaro/banto/pull/1427)・[#1498](https://github.com/tyaro/banto/pull/1498)・[#1501](https://github.com/tyaro/banto/pull/1501)・[#1507](https://github.com/tyaro/banto/pull/1507) | 1 つ目（マージ済み）: 複数選択・ドロップ・画像の貼り付け。2 つ目（#1426、マージ済み）: 進捗の表示。3 つ目（#1427、マージ済み）: PDF の画面内表示。4 つ目（#1498、マージ済み）: デスクトップ版の NVDA の確認で見つかった、ボタンの名前・送信の読み上げ・フォーカスの直し。5・6 つ目（#1501・#1507）: 待っている間・削除の後・閲覧専用に変わるときのフォーカスと、確認中に対象や権限が変わった削除の取り消し |
| F | [#1353](https://github.com/tyaro/banto/issues/1353) | マージ済み | [#1429](https://github.com/tyaro/banto/pull/1429)・[#1430](https://github.com/tyaro/banto/pull/1430) | 1 つ目（#1429、マージ済み）: 連動する選択肢。2 つ目（#1430、マージ済み）: 自動計算 |
| F | [#1364](https://github.com/tyaro/banto/issues/1364) | マージ済み | [#1431](https://github.com/tyaro/banto/pull/1431) | 定義の `"machineTokens": true` で、生成する REST の口が機械トークンを受ける。既定は無効 |
| U | [#1351](https://github.com/tyaro/banto/issues/1351) | マージ済み（実機の確認が残る） | 設計: [#1432](https://github.com/tyaro/banto/pull/1432)、無効化: [#1433](https://github.com/tyaro/banto/pull/1433)、最終ログイン: [#1434](https://github.com/tyaro/banto/pull/1434)、変更の強制（サーバー）: [#1435](https://github.com/tyaro/banto/pull/1435)、変更の強制（画面）: [#1436](https://github.com/tyaro/banto/pull/1436) | [設計メモ](user-status-design.md)。D1〜D7 は 2026-12-28 に決定。無効化 → 最終ログイン → 変更の強制の 3 つの PR に分ける |
| U | [#1363](https://github.com/tyaro/banto/issues/1363) | マージ済み（実機の確認が残る） | 設計: [#1437](https://github.com/tyaro/banto/pull/1437)、サーバーとデスクトップ: [#1438](https://github.com/tyaro/banto/pull/1438)、画面: [#1439](https://github.com/tyaro/banto/pull/1439) | [設計メモ](session-list-design.md)。S1〜S7 は 2026-12-29 に決定。サーバーとデスクトップ → 画面の 2 つの PR に分ける |
| G | [#1360](https://github.com/tyaro/banto/issues/1360) | マージ済み（実機の確認が残る） | 設計: [#1440](https://github.com/tyaro/banto/pull/1440)、サーバー: [#1441](https://github.com/tyaro/banto/pull/1441)、画面の口: [#1442](https://github.com/tyaro/banto/pull/1442)、作例の画面: [#1443](https://github.com/tyaro/banto/pull/1443)、文書: [#1444](https://github.com/tyaro/banto/pull/1444) | [設計メモ](line-items-design.md)。L1〜L8 は 2026-12-29 に決定。サーバー → 画面の口 → 作例の画面 → 文書の 4 つの PR に分ける |
| G | [#1361](https://github.com/tyaro/banto/issues/1361) | 完了（2026-12-30 に閉じた。実機・NVDA などの未確認は Issue に記載） | 設計: [#1445](https://github.com/tyaro/banto/pull/1445)（マージ済み）、土台: [#1446](https://github.com/tyaro/banto/pull/1446)（マージ済み）、2a: [#1447](https://github.com/tyaro/banto/pull/1447)（マージ済み）、2b: [#1448](https://github.com/tyaro/banto/pull/1448)（マージ済み）、口と掃除: [#1449](https://github.com/tyaro/banto/pull/1449)（マージ済み）、元に戻す（4a）: [#1450](https://github.com/tyaro/banto/pull/1450)（マージ済み）、ごみ箱の画面（4b）: [#1451](https://github.com/tyaro/banto/pull/1451)（マージ済み）、確認中の変更: [#1452](https://github.com/tyaro/banto/pull/1452)（マージ済み）、生成器と文書（5）: [#1453](https://github.com/tyaro/banto/pull/1453)（マージ済み） | [設計メモ](trash-design.md)。T1〜T8 は 2026-12-30 に決定。土台 → `items` の削除と戻す口（2a）→ 添付の判定と再検査（2b）→ ごみ箱の口と掃除 → 画面 → 生成器と文書の順に PR を分ける |
| G | [#1362](https://github.com/tyaro/banto/issues/1362) | 完了（2026-12-31 に閉じた。NVDA・実機などの未確認は Issue に記載） | 設計: [bulk-edit-design](bulk-edit-design.md)、①[#1464](https://github.com/tyaro/banto/pull/1464)、②[#1466](https://github.com/tyaro/banto/pull/1466)、③[#1469](https://github.com/tyaro/banto/pull/1469)・[#1470](https://github.com/tyaro/banto/pull/1470)、④[#1473](https://github.com/tyaro/banto/pull/1473) | 専用の口で全部か無しか。監査は変わった行ごと。実装は 4 つ（③ は 2 つの PR）。生成器は `"bulkEdit": [...]`。PostgreSQL での実行は CI だけ（作業機では未確認） |
| G | [#1357](https://github.com/tyaro/banto/issues/1357) | 完了（2026-12-31 に閉じた。実機・PostgreSQL での速さなどの未確認は Issue に記載） | 設計: [search-normalization-design](search-normalization-design.md)（[#1476](https://github.com/tyaro/banto/pull/1476)）、畳む関数と ADR-0046: [#1477](https://github.com/tyaro/banto/pull/1477)、TypeScript の関数: [#1478](https://github.com/tyaro/banto/pull/1478)、SQLite の関数の登録: [#1479](https://github.com/tyaro/banto/pull/1479)、畳む列の指定: [#1480](https://github.com/tyaro/banto/pull/1480)、画面側: [#1481](https://github.com/tyaro/banto/pull/1481)、見本: [#1482](https://github.com/tyaro/banto/pull/1482)、生成器: [#1483](https://github.com/tyaro/banto/pull/1483) | S1〜S9 は 2026-12-31 に決定。問い合わせのときに検索語と列の両方を畳む。既にある `text_column` は今のまま、見本と生成する新しいリソースは畳む。PostgreSQL での実行は CI だけ（作業機では未確認） |
| G | [#1366](https://github.com/tyaro/banto/issues/1366) | 完了（2026-12-31 に閉じた。実機・NVDA・閲覧公開などの未確認は Issue に記載） | 設計: [nav-count-design](nav-count-design.md)（[#1484](https://github.com/tyaro/banto/pull/1484)）、ストア: [#1485](https://github.com/tyaro/banto/pull/1485)、一覧のリンク: [#1487](https://github.com/tyaro/banto/pull/1487)、サイドバー: [#1488](https://github.com/tyaro/banto/pull/1488)、ドックとメニューバー: [#1489](https://github.com/tyaro/banto/pull/1489)、レシピ: [#1490](https://github.com/tyaro/banto/pull/1490) | N1〜N14 は 2026-12-31 に決定。サーバーの口は足さず、`getList` の `totalCount` で数える。実装は設計メモ §13 の順 |
| G | [#1367](https://github.com/tyaro/banto/issues/1367) | 完了（PostgreSQL・実機などの未確認は各レシピに記載） | 印刷: [#1493](https://github.com/tyaro/banto/pull/1493)、印刷の直し: [#1494](https://github.com/tyaro/banto/pull/1494)、状態遷移と承認: [#1495](https://github.com/tyaro/banto/pull/1495) | — |
| G | [#1365](https://github.com/tyaro/banto/issues/1365) | 完了（2027-01-02 に閉じた。デスクトップ版・英語の読み上げなどの未確認は Issue に記載） | 設計: [record-comments-design](record-comments-design.md)（[#1508](https://github.com/tyaro/banto/pull/1508)）、クレート: [#1509](https://github.com/tyaro/banto/pull/1509)、サーバー側の前半: [#1510](https://github.com/tyaro/banto/pull/1510)、後半: [#1511](https://github.com/tyaro/banto/pull/1511)、画面のパッケージ: [#1512](https://github.com/tyaro/banto/pull/1512)、画面への配線: [#1513](https://github.com/tyaro/banto/pull/1513) | |

## 8. オーナーの判断が要る点

**2026-12-25 にオーナーが「推奨どおり」で確定した**。確定したのは、推奨を添えていた 1・2・3・5・7・8。
4 と 6 は推奨を添えていなかったので、着手のときに決めた（それぞれの項に書いた）。

| 項 | 決まったこと |
| --- | --- |
| 1 | 波 A では [#1324](https://github.com/tyaro/banto/issues/1324) の第 1 段（全件の経路の移し替え）までを入れる。上限の形 (a)〜(c) は、洗い出しの結果を見てから決める |
| 2 | 500 の本文は形を変えず定型の文にし、相関 ID を付ける。記録に残さない情報を実装の前に決める。下流の確認はリリースの前 |
| 3 | エラーのトーストは自動で消さない。CHANGELOG の「消費側への注意」に書く |
| 4 | Issue は受ける。PR は先に Issue で相談してもらう（2026-12-31） |
| 5 | [#1351](https://github.com/tyaro/banto/issues/1351) の列の追加は minor の扱い。セッションの即時失効は設計の確認で先に決める |
| 6 | 「表で見る」の切り替えを作る（2027-01-01） |
| 7 | 波 G は G1（明細行）→ G2（ごみ箱）の順。G7（コメント）は要望待ち |
| 8 | 波の順番は A → B → E → F → U → G（D は並行） |

以下は、判断を求めたときの文面（経緯として残す）。

1. **[#1324](https://github.com/tyaro/banto/issues/1324) の上限を入れるかどうかと、その形**。黙って切り詰める（200）のも、断る（422）のも、
   `pagination` を省いた要求を既定の件数にするのも、既存の機能の実行時の意味が変わるので、
   [publishing.md](../publishing.md) の規約では major の検討が要る。選べる形:
   - (a) 既存の口はそのままにし、上限つきの新しい口（または明示の指定）を足す。互換なので minor。
   - (b) 既存の口に上限を入れ、一部だけを返したことが分かる契約にする。非互換なので major と移行の案内。
   - (c) 上限は入れず、全件の経路の移し替え（§4.1 の A5 の 1）と文書だけで終える。

   推奨: 波 A では A5 の 1 までを入れ、(a)〜(c) は洗い出しの結果を見てから決める。

   **(a) に決定（2026-12-26）**。既定は上限なしで、アプリがサーバー側で設定したときだけ効く。
   設定しないアプリには、大きい応答でサーバーに負荷を掛けられる危険が残る。
2. **[#1328](https://github.com/tyaro/banto/issues/1328) で 500 の本文を定型の文にすること**。応答の `message` の中身が変わる。推奨: 形（フィールド）は
   変えず、文を定型にし、サーバーの記録と突き合わせる相関 ID を付ける。記録の側にも、認証情報・DB の接続文字列
   などをそのまま残さない（何を落とすかを実装の前に決める）。下流が文面を当てにしていないかを、リリースの前に確かめる。
3. **[#1326](https://github.com/tyaro/banto/issues/1326) のエラーのトーストの既定**。推奨: エラーは自動で消さない。`@banto/ui` の既定が変わるので、
   CHANGELOG の「消費側への注意」に書く。
4. **[#1340](https://github.com/tyaro/banto/issues/1340) の、外部の PR・Issue を受けるかどうか**。方針が決まれば 1 行で済む。**決定（2026-12-31）**: Issue は受ける。PR は先に Issue で相談してもらう。Issue のテンプレートは作らない（増えてきたら足す）。
5. **[#1351](https://github.com/tyaro/banto/issues/1351) の migration**。列の追加だけなら minor（[publishing.md](../publishing.md) の規約）。
   既存の利用者の既定値（有効、変更の強制なし）を確かめる。**無効化で既存のセッションをすぐ失効させること**は、
   列の追加とは別の話（認可の意味の変更）。ADR-0014 の失効の仕組みに載るか、共通認証・資格情報なしのセッションで
   どうなるかを、設計の確認で先に決める。
6. **[#1350](https://github.com/tyaro/banto/issues/1350) のチャートの代替の表**。ポインター専用は意図した設計。再考するかどうか。**決定**（2027-01-01）: 「表で見る」の切り替えを作る。[chart-table-design](chart-table-design.md) の C1〜C9（E1・E2 は進めてよい）。
7. **波 G のどれを入れるか**。推奨の順は G1（明細行）→ G2（ごみ箱）。G7（コメント）は要望待ち。
8. **波の順番**。推奨は A → B → E → F → U → G（D は並行）。画面の体裁（E）を先に見せたいなら、
   A の次に E を入れてもよい。E と B は互いに依存しない。

## 9. この計画に入れないもの

洗い出しで検討し、勧めないと判断したもの（[#1323](https://github.com/tyaro/banto/issues/1323) の末尾に理由がある）。起票していない。

- 承認ワークフローのエンジン（作例のレシピ [#1367](https://github.com/tyaro/banto/issues/1367) で足りる）
- カンバン・カレンダー部品の同梱
- 二要素認証・パスキー
- オフライン対応（Service Worker と同期）
- レコード本文の横断の全文検索

洗い出しで見つけたが起票しなかった小さい項目: カバレッジの計測、SBOM とライセンスの検査、
`smoke.spec.ts`・`users.rs` の大きさ（[maintenance-review-2026-10.md](../reviews/maintenance-review-2026-10.md) の
見直しの合図に足すかどうか）、オプション部品の README の薄さ（attachments・report）、
セッション切れで編集中の入力が失われる件、英語のレシピの網羅。要るものは、この計画の見直しのときに起票する。

## 10. この文書の扱い

- §7 の表は、PR のマージとリリースのたびに直す。冒頭の `状態:` も同時に直す。
- 44 件が「リリース済み」・「見送り」か、版に載らないものは「マージ済み」・「設定確認済み」になったら、状態を「完了」にして [docs/history/](../history/) へ移す
  （移す前に、コードからの参照を `rg` で確かめる）。
- 下流の要請や新しい Issue で順番が変わったら、§3 と §5 を直す。
