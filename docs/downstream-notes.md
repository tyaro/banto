# 下流の追従メモ（版ごと）

> 本書は日本語のみ（[upgrading.md](upgrading.md) と同じく英訳なし）。

## 対象読者と位置づけ

- **読者**: banto-industrial・temp-scada など、banto の派生アプリの保守者。
- **位置づけ**: 版ごとの正は [CHANGELOG.md](../CHANGELOG.md) の「消費側への注意」と
  [upgrading.md](upgrading.md)。本書には、**特定の下流に固有の注意・確かめ方・置き換えられる
  自前実装**を版ごとに残す（CHANGELOG に書くほど一般的でないもの、または宛先がはっきりしているもの）。
- **更新の決まり**: リリースのたびに、その版の節を足す（新しい版が上）。下流へ伝え終えたかどうかの
  状態は書かない。

## v10.1.0

CHANGELOG [10.1.0] の移行の手順・消費側への注意 7 項目と、upgrading の例 18 を正とする。以下は下流向けの補足
（banto-industrial・temp-scada に共通。宛先があるものは見出しに書く）。

- **#1075（grid の件数・集計の書き方）**: 既定が端末のロケールから 'ja' に変わる。日本語で表示する画面は見た目が同じ。
  英語などに切り替えられる画面でグループ化・集計を使っていれば、`messages.formatNumber` を渡す
  （`i18n.ts` を写している下流は `gridMessages()` を写し直せば入る）。
- **#1080（閉じた後に失敗した保存の知らせ）**: インライン編集の `onCellEdit` が reject しうる grid（PLC・タグへの書き込みを
  セルから行う一覧など）は、確定した直後に別のセルを開く・行が消える、の後で失敗すると、表の下に `role="alert"` の
  知らせが出る。自前のトースト・エラー表示と二重にならないか、`[role="alert"]` を数える E2E が外れないかを確かめる。
- **#1074（Glass）**: Glass を使う画面の visual の基準画像は作り直す（状態の文字色がわずかに変わる）。標準は変わらない。
- **`Required<GridMessages>`・`Required<UiMessages>`** を使っていれば、増えたキーを足す
  （grid 4 つ・ui の `pagination*` 10 個。CHANGELOG [10.1.0] A の「移行注意」）。
- **#1068・#1069・#1070 → 設備監視画面を検討している下流**（要請元）: 自前の黄の段・ランプの色は
  `--banto-caution*`・`--banto-<state>-fill` に、`rowClass` と自前の CSS で塗っている行の地は `rowTone` に、
  自前のページ送りは `Pagination` と `BantoGrid` の `pageSize` に置き換えられる。状態と段の対応・ランプの部品は
  下流が持つ（#1000 の分担どおり）。`-fill` は上に文字を載せない表示専用。ページ表示は client モードだけで、
  server モードの履歴は provider で切って `Pagination`（総数が分からなければ `pageCount` を省いて `hasNext`）を外で組む。
- **#1071 → 同上**（対策資料の PDF・部品手配のリンク）: 自前で opener・shell 系の plugin を足している下流は、
  `openExternalUrl`（既定は `https:` だけ）と `openLocalDocument`（資料のフォルダの中の `.pdf` だけ）に寄せられる。
  capability は scope つきの `opener:allow-open-url` だけにし、`opener:default`・`open-path` は入れない。
  自前の `Cargo.lock` には `tauri-plugin-opener` の系統で crate が 33 増える（Windows のビルドに入るのは 2 つ）。
  `local_documents.rs` を写すなら、Windows 限定の `webview2-com` 0.39・`windows-core` 0.62 を、下流の tauri・wry が
  引いている版に合わせて足す（版がずれると crate が二重に入る）。資料のフォルダの書き込み権限は運用で絞る（ADR-0040 §8）。
  Linux（WebKitGTK）では PDF は表示されない。
- **Tauri のコマンドを写す下流**: `local_document_open`・`documents_dir_get`・`documents_dir_set` を写したら、
  `scripts/verify-architecture.mjs` の一覧も写す（写さないと `pnpm verify:architecture` が落ちる）。

## v10.0.0

CHANGELOG [10.0.0] の移行の手順・消費側への注意 13 項目と、upgrading の例 17 を正とする。以下は下流向けの補足。

- **#1027 の `app.html` の「読み込み中」**と、それを消すルート layout・`hooks.server.ts` も下流に取り込む
  （CHANGELOG に案内あり）。
- **capability**: `banto-tauri-panel:allow-list`・`banto-tauri-panel:allow-close` を足す。
- **dock**: `DockLayoutStore` を自前で実装・モックしていれば `commit` の戻り値を Promise にする。
  `createPanelPopOut` に `storage` を渡し、`connect()` は dock のレイアウトを読み終えてから呼ぶ。
  #1060: dock に `overlayInset`。
- **#1029（二重起動の防止）**: デスクトップ版は同じ版の二重起動を防ぎ、データフォルダの DB を排他にする。
  コピーしたテンプレートは `instance_guard.rs` を写し、`run()` の最初に plugin を登録する。排他が効くのは
  ロックを実装したデスクトップ版同士だけ（版が違っても同じ DB を排他する）。ロックを取らないもの＝#1028 より前の
  デスクトップ版と `banto-serve` は守りの外なので、初めて新しい版を起動する前に、同じ DB を使うそれらを止め、
  以後も併用しない（`instance_guard.rs` の冒頭のコメント）。
- **#1059 → banto-industrial の Hub**: Modal・Drawer・CommandPalette が開いている間、外側は `inert` になり、
  トーストのボタン（「取り消し」など）も押せない。Hub の `/tags` の削除は 6 秒の猶予の取り消しをトーストにだけ
  出すので、猶予中にパレットを開いたままにすると取り消せない。版を上げるときに、試験用のタグで次の 3 つを
  確かめる: パレットを開かない／期限内に閉じる／期限を越えて開いたままにする。そして猶予中の取り消しを保証する
  形（猶予中はモーダルを開かせない／タイマーを止める／最前面から取り消せる）にする
  （tyaro の指摘 #1059 issuecomment-7232451014）。
- **#1059 → temp-scada の Inspector**: v10 では、DOM に残った登録済みのモーダルが背景を操作不能にし続ける
  可能性がある。右フライアウトが `hidden`・`inert` になってもタグ選択は DOM に残る（temp-scada #397 の
  `docs/reviews/dock-d2-leftovers-2026-11-26.md`）。v10 に上げるときに、広い幅でタグ選択を開いたまま dock の
  実測幅 1099 CSS px 以下へ縮め、選択を続けられるか、閉じる設計ならキャンバス・右ペインをクリックと Tab で
  操作できるかを確かめる。Esc・広い幅へ戻したとき・フォーカスの戻り先も確かめる（tyaro の指摘 #1067）。
- **#1057**: 知らせの要素の中に操作部を置かない。ConnectionBanner・StartupSplash・`+error`・ErrorState などを
  写した下流は写し直す。

## v9.3.0

- **→ banto-industrial#1281**: `banto-tauri-panel`（git 依存 `tag = "v9.3.0"`）と `createPanelPopOut` で配線する
  （レシピ `docs/recipes/panel-windows.md`、upgrading 例 16）。パネル id は ASCII 英数字と `-`・`_` の 64 文字まで。

## v9.2.0

- CHANGELOG [9.2.0] の「消費側への注意」: `isUsersAdminAvailable` → `isUsersAdminWritable`、
  `users.unavailable*`・`audit.unavailable*` キーの削除、空の一覧のボタン名、`computeDropRegion` の非推奨。

## v9.1.1

- **→ temp-scada**（#986）: 日本語の題名・標準／touch 密度で、dock の各タブの選択と ⋯・✕ を確かめる。
  dock のタブを写す visual の基準画像は変わりうる。

## v9.1.0

- **banto-industrial**: 自前の `ListenerWrites`・`RunningHub::shutdown_and_report` と 5 秒の受け入れを、
  `WriteLedger`（`stop_all_until`）と `stop_within` に置き換えられる（#980・#981）。
  `LedgerOutcome::running == 0` は、枠だけを共有する未登録の listener を別に止めていなければ、
  DB を閉じる根拠にならない。
- **#944**: パスワード欄の隣に表示・非表示のボタンが並ぶので、`getByLabel('パスワード')` は
  `{ exact: true }` にする。下線の検査はラッパーに対して行う（CHANGELOG [9.1.0] の移行の手順 2）。

## v9.0.0

- PR #972 本文の「下流への影響」8 点。
- **#939 → temp-scada**: `ThreePaneDock` の `defaultPlaces` で `pinDesignerDefaultPlaces` を置き換えられる。
- **#947 → banto-industrial**（PR #950、`BoundServer::from_listener`）: 通常の証明書更新は listener を作り直さず
  acceptor を差し替える。作り直すのは失効と本当の再作成だけ（PR #950 本文の移る手順）。
  v9.1.0 の #980・#981 で 5 秒の受け入れと `ListenerWrites` を置き換えられる（v9.1.0 の節）。

## v8.x 以前・版によらないもの

- v8 の分は CHANGELOG [8.0.0] の「消費側への注意」と upgrading、
  [docs/reviews/downstream-usability-d1-2026-11.md](reviews/downstream-usability-d1-2026-11.md) §6。
- **#925（v8.0.0）**: 自前の `Cargo.lock` を持つ下流は `libsqlite3-sys` が自動では上がらない
  （CHANGELOG [8.0.0] に案内あり）。
- **banto-industrial#1333（キオスク表示の窓の部品）は banto に入れない**（2026-11-26 オーナー判断、コメント済み）。
