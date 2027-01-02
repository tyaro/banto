# Banto 保守者向け規約 — 変えてはいけない不変条件

> English: [conventions.en.md](conventions.en.md)

対象読者: **このテンプレート自体を保守・機能拡張する人**（トラックA）。
テンプレートから自分のアプリを作る利用者向けの手順は
[README](../README.md) 側（トラックB）にある。両トラックの区別は
[README「ドキュメントの2トラック」](../README.md#ドキュメントの2トラック)を参照。

位置づけ: 各モジュール冒頭の doc コメントに散在していた「なぜこう書くか」の
規約を、機能追加のたびに参照できるよう1箇所に集めたもの。ここに書いた項目は
**機械（lint/型/CI）では強制しきれず、レビューで守る不変条件**に限る。一般的な
言語スタイル（命名・整形）は eslint/prettier/clippy/rustfmt に委ねており、本書の
対象外。

ドキュメントの3分類（2026-07-19 追記、improvement-plan P4-7）: 「なぜ」は
3つに役割分担する — **コードコメント**（その場でしか意味を持たない局所的な
理由）/ **本書**（横断的な不変条件＝守るべきルール）/
**[ADR](adr/README.md)**（代替案を比較して1つを選んだ設計判断＝なぜその
ルールにしたか）。本書の各不変条件の背後にある「なぜ」で、代替案の比較を
伴うものは対応する ADR から辿れる（例: §1・§2 → [ADR-0001](adr/0001-rest-tauri-two-path-symmetry.md)、
§3 → [ADR-0002](adr/0002-minimal-dependencies.md)）。同じ「なぜ」を2箇所に
書かない。

機械検査（2026-07-19 追記、improvement-plan P3-5）: 本書のうち機械検査
可能な項目は `pnpm verify:architecture`（`scripts/verify-architecture.mjs`、
CI の frontend ジョブで強制）が検査する。対象は各節に **[機械検査済み]** と
注記した — それ以外は引き続きレビューで守る。意図的な例外はコード内の
正当化コメント + スクリプトの許可リスト（理由付き）のペアで管理する。

削除可能性: 本書はトラックA の資産であり、アップストリームを追わず
**ハードフォークして独自進化させる**なら丸ごと削除してよい（テンプレートの
「すべては削除可能」方針に従う）。アップストリームを追い続ける／テンプレートを
保守し続けるなら残す。

参照の書き方: 行番号は変化するため、本書は原則**ファイル + シンボル名 + 仕様節**で
参照する。実際のコードが一次情報であり、食い違いがあればコードを正とする。

---

## 1. REST と Tauri の判定対称性 [機械検査済み: mutating 操作の両経路存在]

すべての mutating 操作（create/update/delete/restore/purge/import/login/logout）は、
**REST 経路と Tauri 経路の両方で同一の認可と同一の監査を通す**。origin
（`"rest"` / `"tauri"`）だけが異なる。

- REST: `banto-server` `routes/mod.rs` の `RoleGuard` / `require_role_at_least`
  + `record_write`（V2 テーマC PR-C4 で `admin-template-core` `rest/mod.rs` から
  移設。アプリ側 `rest/items.rs`・`rest/attachments.rs` はこれを import して使う）。
- Tauri: `src-tauri/src/lib.rs` の `require_role`（doc コメントに
  「mirrors REST's `RoleGuard`」と明記）+ 各コマンドの `audit.record(...)`。
- 対応表は `rest/mod.rs` のモジュール doc（仕様 M14）にある。
- **読み取り系（list/get）は両経路とも監査しない**。denied 記録は
  「認証済みだがロール不足」のみ。無セッション（Unauthorized）は記録しない
  — この判断も両側で揃える。

**書き込みを接続の切断から切り離す層は REST だけにある**（Issue #793、
[ADR-0035](adr/0035-detached-writes.md)）。`BoundServer::serve` が POST・PUT・PATCH・DELETE を
別のタスクで最後まで走らせる（除外の口は無い。冪等にはしない）。**同じ router を別の listener（自前の TLS の
listener など）でも出すアプリは、その listener も `BoundServer::from_listener(..).serve(..)` を通す**（router を
`axum::serve` に直に渡さない。渡すと、その口の書き込みは切り離されず、停止の数え上げにも入らない。枠は
`with_write_budget` で共有し、まとめて止めるときは `RunningServer::stop_all`。作り直しで返った
`RemainingWrites` は終わるまで持ち続け、全体の停止でそれも待つ。listener を作り直すアプリは、これを
`WriteLedger`（`with_write_ledger`・`stop_all_until`、Issue #981）に任せる。Issue #947、ADR-0035 §9）。Tauri のコマンドは接続に
結び付いていないので層が要らない。これは輸送の違いで、認可と監査の対称は変わらない。
handler を足すときに包む必要は無いが、**handler の中の順序（確定 → 失効 → 監査）は層では
直らない**。順序の約束（Issue #793 の S2 で点検）:

- **認可はガードを通った時点で決まる**。通った書き込みは、その後にセッションが終わっても
  （ログアウト・アカウントの削除・ロールの変更）最後まで走る。失効が効くのは次の要求から。
- **確定と失効は 1 つの書き込みにする**。セッションを終わらせる変更（ロール・パスワード）は、
  同じ `UPDATE` が `auth_epoch` を進める（別の文に分けない）。設定を閉じる変更は「閉じた状態を
  保存 → 発行済みのトークンを失効」の順（[ADR-0017](adr/0017-credential-less-grant.md) §2）。
- **監査の主体は、認可したときのスナップショットを使う**（書き込みの後に引き直さない。その間に
  セッションが終わっていると主体が取れない。[ADR-0034](adr/0034-owner-identity-builtin-admin.md) §3）。
  ガードが、通したセッションから監査の主体（`AuditActor`: `actor_username`・`actor_id`・`actor_role`・
  `actor_kind`・`actor_uid`）を 1 回だけ作る。`actor_uid` は利用者の `users.account_uid`（参加のアプリの
  セッションでは証明の `sub`）で、grant・組み込みの `admin`・ローカル・CLI は持たない（NULL）。記録だけで、
  認可の入力にしない（[ADR-0042](adr/0042-shared-identity-assertion.md) 決定 §8）。例外は、レコードのコメントの
  「この行の書き手は自分か」の判定だけ（同 ADR と ADR-0034 の追記、Issue #1365）。REST は `require_auth` がリクエストに付け、handler は
  `Extension<AuditActor>` で受け取って `record_write` に渡す。Tauri は `require_role` の戻り値（`Caller`）を
  `record_ok` に渡す。拒否の監査も同じスナップショットで書く。**誰に帰属させるかを決める関数は 1 つ**
  （`AuditActor::attribute`。見るのは配線が付けた印だけで、id・name からは決めない。§10）。
- **ガードの後でクライアントを待つ handler は、待ちの後にもう一度確かめる**。2 MiB を超える本文
  は、ガードを通った後に handler が流し読みするので、クライアントが好きなだけ時間を空けられる。
  **2 MiB を超える本文を受け付けるルート**（`DefaultBodyLimit` を上げたルート。今は
  `POST /api/backups/restore`・`POST /api/attachments`・`POST /api/items/import` の 3 つ）は、本文を
  受け取り終えた所で `banto_server::routes::recheck_role_at_least` を呼び、通ったときだけ書く
  （その戻り値の主体で監査を書く）。そのルートでは本文の大きさで分けず、ストリームでない小さい
  本文も統一して照合し直す。**上限を上げるのは、そのルートの `MethodRouter` だけ**にする
  （`post(handler).layer(DefaultBodyLimit::max(..))`。ルーター全体に掛けると、照合し直さない
  ほかの書き込みまで大きい本文を受け付けてしまう）。上限を上げていないルートは、層が本文を
  ガードの前に受け取り終えるので、要らない。`pnpm banto add resource` が生成するルーターは上限を
  上げないので、要らない（一括インポートなどで上げるときに、同じ規則を当てる）。Tauri の
  コマンドは引数（ファイルの中身を含む）を受け取ってから `require_role` を呼ぶので、要らない。
  照合し直しの結果は「照合が終わった時点でトークンがまだ有効」まで含む（`AuthState::authenticate`
  は、アカウントの照合の後に、トークンの存在・期限・stamp を 1 つのロックの下で確定する）。

機能追加時: 新しい mutating コマンドを片方の経路にだけ足さない。両経路 +
両経路の denied を必ずペアで実装・テストする（template-scope §6 チェックリスト④⑤）。

**機械検査（`verify:architecture` rule 8、CR-1）**: mutating 操作が REST/Tauri
両経路に存在することを、`scripts/verify-architecture.mjs` の `DUAL_PATH`
マニフェスト + 完全性チェックで担保する。新しい Tauri コマンド / REST ルートを
分類（dual-path / desktop-only / read）に足さない限り CI が落ちるため、**片方の
経路にだけ足すミスは必ず捕捉される**。宣言済みの対は**ロール床（認可レベル）も
rule 8 が両経路で照合する**（CR-6。`DUAL_PATH` の `role` フィールド +
読み取り系の `ROLE_READ`）。機械検査の対象外は**監査記録の同一性**
（同じ `AuditEntry` 形状か）のみで、そこはコード + テストで担保する。
desktop-only / read の分類判断は maintainability-review-2026-07.md §3 に根拠。
ロールとは別にユーザーへ個別に付ける**権限のガード**（Issue #697、REST の
`PermissionGuard` / `require_permission` と Tauri の `require_permission`）も
同じ扱いで、両経路が同じ権限を見ることを rule 8 が `PERMISSION_PAIRS` で照合し、
宣言の無い権限のガード（片方の経路だけに足したもの）も捕捉する
（判定は `scripts/lib/permission-guards.mjs`、user-permissions-plan §5）。
権限での拒否も 403 `forbidden` + `denied` の監査で、ロールの拒否と同じ形にする。
設定の下書き → 反映 → 元に戻す（Issue #938）の `/api/config/*` は、床をルーターの本体に書かず、
アプリの配線が渡す `ConfigDraftsAccess { read, edit, publish, unlock }` で決める。rule 8 はこの
リテラル（テンプレートは `rest/mod.rs` の `config_drafts_access()`。**4 つとも書き出す** —
`default()` や `..` は読めないので落ちる）からガードを読み、REST の口と Tauri のコマンド
（`require_config(state, ConfigDuty::X)`）の床・権限に直して同じ照合に乗せる。対の両端が
**同じ役目**であることも見る（判定は `scripts/lib/config-drafts-gates.mjs`、
config-draft-publish-design §4.9）。両経路は同じ 1 つの値を使うので、ロールを 2 か所に書かない。

**監査記録の canonical 形状**（機械検査外＝コード+テストで揃える規約。逸脱は
maintenance-review-2026-08 §5.3 で実測・是正済み）:

- **`resource` は操作対象で決める。** audit-log の**保持ポリシー設定**
  （`audit_config_get`/`apply`）は監査ログ本体ではなく設定の読み書きなので、
  成功・denied とも `resource: "settings"`（監査ログ本体を読む
  `audit-log/list` だけが `"audit_log"`）。REST では `audit_log_router` を
  list / config の2ガードに分けて実現。denied と成功で `resource` を揃えると、
  管理者が resource でフィルタしたとき拒否と成功が同じ束に入る。
- **`entity_id` は「対象の実体名」。** backup 系は必ずバックアップファイルの
  実名（`backups_create` / 既存ファイルからの restore は `Some`、アップロード
  からの restore はサーバ採番前で実体名が無いので `None` + `detail.fileName`）。
- **監査 detail の最上位 `parentResource`・`parentId` は関連レコード用の予約キー。**
  両方が揃う監査行は、元の `resource`・`entity_id` を監査対象として保ち、
  履歴検索用の記録先 `recordResource`・`recordId` は親に切り替える。
  その行を自身の `resource`・`entityId` で記録先検索しても出ないので、監査対象で
  探す場合は従来の `resource`・`entityId` フィルタを使う。
  `parentResource`・`parentId` はどちらも文字列で記録する。
  別の意味でこの 2 キーを組にして使わない。監査 detail に外部入力をそのまま
  展開しない（記録内容の選別はセキュリティ規約にも従う）。テンプレートの添付
  upload は REST/Tauri とも共通の `attachment_wiring::validate_attachment_parent` で
  `items` のみを許可し、対象の実在を調べてから監査 detail を作る（両経路は、これを
  下のガード `uploadable_attachment_parent` を通して呼ぶ）。
  旧版の添付を削除する場合も親を再検証し、無効なら detail に親キーを付けない。
  派生アプリが添付先を増やすときは、この検証も増やす。
- **添付の upload・読み取り・削除は、呼んだ人と親で判定する（Issue #1129）。** 添付の
  id は連番なので、ロールの床だけでは「親のレコードを見られない人」にも添付が読める。
  upload も、ロールの床と親の実在確認（`validate_attachment_parent` は呼んだ人を
  受け取らない）だけでは、同じ `editor` が編集できないレコードにファイルを付けられる。
  upload は `attachment_wiring::authorize_attachment_upload`、一覧・本体・縮小画像は
  `authorize_attachment_read`、削除は `authorize_attachment_delete` に聞く。REST と
  Tauri は、同じモジュールのガード（`uploadable_attachment_parent`・
  `list_attachments`・`read_attachment_body`・`read_attachment_thumbnail`・
  `deletable_attachment`）だけを通してこの 3 つを呼び、`AttachmentsService` の
  読み取りを直接呼ばず、`upload` の前に必ずそのガードを呼ぶ。upload は
  `AttachmentsService::upload` を直接呼ばず、`uploadable_attachment_parent` の後に
  `attachment_wiring::upload_attachment`（保存 → 親をもう一度見る → 親が無ければ今足した添付を
  取り消して、存在しない親と同じ `NotFound`）を通す。保存の間に親が消された（ごみ箱へ入った）添付を
  残さないため（Issue #1361）。削除は
  `AttachmentsService::delete` を直接呼ばず、`deletable_attachment` の後に
  `attachment_wiring::delete_attachment`（delete → 監査の detail → 削除後のフック
  `after_attachment_delete`）を通す。親の側の後始末を両経路で同じに走らせるため
  （`verify:architecture` の `attachment-guard`）。フックに渡す `AttachmentCaller`
  （呼んだ人の名前・ロール・権限キー）は、経路が認可したセッションのものを、各経路の
  `attachment_caller` 1 つだけが作る（同じ検査が見る）。権限キーは、ロールと同じ 1 回の認可で
  読んだものを渡す（REST は `require_auth` が載せた `SessionPermissions`、upload は
  `recheck_role_at_least_with_permissions` の戻り値。Tauri は `require_role_with_permissions`）。
  upload のガードは、実在確認の後、
  ファイルの書き込みと成功の監査より前に判定する。id 指定の口は、
  要求の値ではなく保存してあるメタから親を引く。拒否の答えは存在の有無を漏らさない形に
  揃える: 一覧は空、本体・縮小画像・削除は存在しない id と同じ `NotFound`、upload は
  存在しない親と同じ `NotFound`（どれも 403 にしない）。書き込みの拒否は、両経路とも
  `denied` を 1 行残す（detail は upload が `attachment_upload_denied_detail`、削除が
  `attachment_delete_denied_detail`。読み取りは他の読み取りと同じく監査しない）。
  **親がごみ箱にある添付**（完全に消している途中も。Issue #1361）は、フックに聞く前にガードが
  「存在しない添付」として答える（一覧は空、本体・縮小画像・削除は `NotFound`）。これは拒否ではないので、
  削除でも `denied` を書かない（存在しない id の削除と同じ）。判定は親の `resource`・`resource_id` で
  表 `trash` を見るだけなので、ごみ箱を使うリソースを増やしても配線に足すものは無い。
  テンプレートの 3 つのフックは常に許可を返す（`items` は全員が見られ、`editor` なら
  誰でも編集できるため）。**派生アプリが、レコード単位の閲覧・編集の制限を持つ
  リソースを添付先にするときは、この 3 つのフックを書き換える**
  （[recipes/add-attachment-target.md](recipes/add-attachment-target.md)）。
- **denied の `detail` は経路で非対称を許容する。** REST は RoleGuard
  ミドルウェアの都合で `{method, path}` が付くが Tauri は `None`。denied は
  「操作が実行されなかった」記録なので監査の主眼は「誰がどの `resource` へ
  拒否されたか」であり、個別操作の特定は不要（実行された操作は成功時の
  `action`/`entity_id` に残る）。この非対称は意図的。
- **REST のログインは argon2 前スロットルでロックアウト中の試行（429）を
  記録しない**（`login_failed` は verifier 到達時のみ）。監査ログ自己 DoS を
  避けるための意図的な非対称で、Tauri 経路（ローカル入力・スロットル無し）は
  全失敗を記録する。ロックアウト自体はレート制限器の状態として別途観測できる。
- **資格情報なしで叩ける認証系は監査を増幅させない**（Issue #278）。REST の
  `POST /api/auth/logout` は**実際にセッションを終えたとき（有効トークンで actor が
  解決できたとき）だけ**記録する（トークン無し・無効・失効済みは記録しない。Tauri の
  `auth_logout` も元から「クリアしたときだけ」記録で同じ）。`login_failed` の
  `actor_username` は呼び出し側指定で実在アカウントとは限らないため、
  `users::bound_username_for_audit` で作成時上限（`MAX_USERNAME_LEN`＝32 文字）まで
  char 境界で切り詰め、末尾 `…` で切り詰めを明示する（REST・Tauri 共通）。
  上限超の username は `UsersService::verify` で DB を引かず、ダミー hash の検証だけ
  行って `None` を返す（存在しないユーザーと同じ応答・同程度の時間）。スロットルの
  キーも username 64 文字で打ち切る。保持処理（起動時・一覧取得時）は書き込みごとの
  上限保証ではないので、書き込み側でこの 2 経路を絞ることが容量の守りになる。

## 2. サービス層は tauri / axum / RBAC / HTTP を知らない [機械検査済み: tauri/axum 非依存のみ]

全サービス（`ItemsService` / `AuditLogService` / `BackupService` /
`SettingsService` / `UsersService` / `banto-attachments` の
`AttachmentsService`）は同じ形を守る:

- `#[derive(Clone)]`（`Db`（Arc-backed なプールの enum ラッパ）/
  `broadcast::Sender` / `PathBuf` は Arc-backed か read-only で clone が安い）。
- `Result<_, BantoError>` を返す。`tauri` / `axum` に依存しない。
- 認可・監査・イベント通知は**呼び出し側（REST/Tauri の wiring 層）が付ける**。
  サービスは actor / RBAC / HTTP を知らない（`audit.rs` doc:
  「This service does not know about actors, RBAC, or HTTP」）。

効果: サービスは `cargo test` で `:memory:` プールから直接叩ける。各サービスの
`#[cfg(test)] mod tests` がこの形を前提にしている。新サービスもこの契約を守る。

意図的なトレードオフ: `Db` は `Db::Sqlite(..)` / `Db::Postgres(..)` の enum で、各サービスのメソッドが
match で両バックエンドの SQL を書き分ける（約 50 対）。マクロや trait では畳まない — 両バックエンドの
SQL の違いが読めることを優先する。match の片方の腕だけを直して両バックエンドの挙動がずれた不具合
（パリティの回帰）は 2026-10 時点で履歴に無い（片方のバックエンドに固有の不具合は別で、合図に数えない）。
見直しの合図は 3 つ目のバックエンドを足すとき、またはそのパリティの回帰が出たとき
（maintenance-review-2026-10 §5。前回の約束は maintenance-review-2026-08 §3.3）。

## 3. 依存を足さない（自前実装の文化）

ワークスペース（ルート `Cargo.toml`）は依存を厳選し、以下を**入れていない**。
それぞれ自前実装で代替している:

| 引きたくなる依存 | 代わりに | 実装箇所 |
|---|---|---|
| `chrono` / `time` | 例外あり（[ADR-0029](adr/0029-chrono-datetime-formatting.md)） | 日時の文字列変換（`SystemTime`・エポックからの日数 → `YYYY-MM-DD` など）は `banto-core::datetime` の 1 か所が `chrono`（`default-features = false`）で行い、`banto-attachments`・`banto-admin-services`（backup・audit）・app の `core/src/db.rs` はそれを呼ぶ（手書きの `civil_from_days` は無い）。`compact_stamp` は文字列処理のまま。ローカル日付の取得だけは app の core が `clock` feature を足す（[ADR-0028](adr/0028-chrono-local-date.md)） |
| MIME 検出ライブラリ | マジックバイト判定 | `banto-attachments` `detect_mime`（下記§6） |
| `multipart` | 生バイト body + `?fileName=` クエリ | `banto-server` `routes/backups.rs`・app `rest/attachments.rs` のアップロード |
| `tower-http` | `axum::middleware::from_fn` の手書き | `security_headers.rs` / `csrf.rs` / `detach.rs` |
| markdown ライブラリ | 自前パーサ + エスケープ | `packages/report/src/core/{parse,bind,html}.ts`（deps 空） |
| `tracing` | `eprintln!` | `audit.rs` |

規約: 上記のどれかを引きたくなったら、それは設計判断であり**議論の対象**。
安易に追加しない（バイナリ肥大・監査面拡大・利用者のコピー負荷を避ける）。

判断基準（2026-07-18 追記、improvement-plan-2026-07.md P1-5）: 目的は
「依存ゼロ」ではなく**総保守コストの最小化**。以下に複数当てはまる場合は
依存の採用を前向きに検討する:

- 自前実装が肥大化する（目安: 100〜200行超、または仕様拡張が始まった）
- セキュリティ境界に関係する（自前だと脆弱性修正を自力で追う必要がある）
- Unicode・日時・暗号・パーサ等、エッジケースが多い領域
- crate/パッケージが十分成熟している（メンテ実績・依存の少なさ）
- feature 限定で必要部分だけ引ける
- バイナリ/バンドルの増加量を測定して許容範囲と確認済み

逆に、どれにも当てはまらない小さな自前実装は現状維持でよい。既存の
自前実装（§3 の表）を予防的に置き換えることはしない — 各実装が上記に
実際に該当し始めた時点で個別に判断する。

個別の「足すか否か」の保留判断は ADR に残す（代替案比較込み）:
**サーバログ（`tracing` を入れず `eprintln!`）は [ADR-0004](adr/0004-server-logging-eprintln.md)**、
**LAN の TLS（rustls を入れずリバースプロキシ終端）は [ADR-0003](adr/0003-tls-via-reverse-proxy.md)**。
いずれも「今は足さない・再検討条件つき」の Accepted。

**依存を足す側の例外も ADR に残す**: UI i18n ランタイムに Paraglide JS を引く判断は
[ADR-0005](adr/0005-i18n-paraglide.md)（本表・本方針は維持したまま、i18n に限った
意図的な例外。コンパイル時 i18n で実行時依存は極小・型安全という P1-5 基準での採用）。
i18n は app 層のみで、`@banto/*` には辞書も i18n 依存も入れない（§5）。
System Info カードの CPU/メモリ取得に `sysinfo` を feature 限定で引く判断は
[ADR-0013](adr/0013-sysinfo-system-metrics-feature.md)（Paraglide に続く2件目の
「足す」側の例外。P1-5 の複数基準該当 - std だけではクロスプラットフォームに
取れない・3アプリで再実装済み・`system` feature 限定・成熟クレート・バイナリ
増分を実装 PR で測定 - を根拠に採用。`banto-admin-services` の opt-in feature
`system-metrics` に限定し、`SystemMetrics` 型自体は feature 無しでも常時
コンパイルされる）。
Windows のファイアウォールの許可（Issue #219 段階 2）で昇格する補助プログラムに
`windows-sys` と `embed-resource` を直接の依存として足す判断は
[ADR-0021](adr/0021-firewall-elevated-helper.md)（3 件目。既に `Cargo.lock` に推移的に入っている版に
揃え、ビルドに入る crate は増えない。補助プログラムと起動のモジュールに限る。Proposed）。
`e2e/` の型検査のためにルートの devDependencies へ `@types/node`・`typescript`・`axe-core` を足す判断は
[ADR-0032](adr/0032-root-e2e-typecheck-devdeps.md)（4 件目。型だけで実行時の影響なし。`typescript` と `axe-core` は
lockfile に既にある版に揃え、新しいパッケージは `@types/node` のみ）。
`@banto/dock-svelte` の性質テスト（Issue #782）のために、そのパッケージの devDependencies へ `fast-check` を足す判断は
[ADR-0033](adr/0033-dock-svelte-fast-check-devdep.md)（5 件目。テストだけで使い、`src/` からは import しない。
lockfile に増えるのは `fast-check` と `pure-rand` の 2 つ）。
`banto-serve create-admin` のパスワードの非表示入力（Issue #866）には `rpassword` を引かず、`admin-template-core` が
`windows-sys`（Windows の `SetConsoleMode`）と `libc`（Unix の `termios`）を直接の依存にして、約 60 行の `unsafe` を
`banto-serve` 専用の非公開モジュール `password_input.rs` 1 ファイルに閉じる（6 件目。どちらも `Cargo.lock` に既にある版で、ビルドに入る crate は増えない。
`rpassword` は新しい crate 2 つと別版の `windows-sys` を足すため）。
pop-out のパネルの窓の plugin `banto-tauri-panel`（Issue #1006）が、ビルド時の依存に `tauri-plugin` を足す判断は
[ADR-0037](adr/0037-tauri-panel-plugin.md)（7 件目。plugin の permission を生成する、Tauri の plugin の決まった作り。
`Cargo.lock` に増えるのは `tauri-plugin` 1 つで、その依存は `tauri-build` の経路で既にある。crate の feature `tauri` の内側なので、
tauri を含まない headless のビルドには入らない。窓の位置を覚える `tauri-plugin-window-state` は引かず、自前で持つ）。
外部の URL を既定のブラウザで開く（Issue #1071）ために、`apps/admin-template/src-tauri` が公式の `tauri-plugin-opener` を足す判断は
[ADR-0039](adr/0039-external-url-opener.md)（8 件目。OS に URL を渡す所は自前で持たず、capability の scope を 2 段目の守りにする。
許すのは scope つきの `opener:allow-open-url` だけ。`Cargo.lock` に増える crate は 33 で、Windows のビルドに入るのは
`tauri-plugin-opener` と `open` の 2 つ、残りは Linux の `zbus` の系統。npm の `@tauri-apps/plugin-opener` は足さない）。
資料の窓（手元の PDF、Issue #1071）のビューアの保存・印刷を隠すために、`apps/admin-template/src-tauri` が
`webview2-com` と `windows-core` を Windows 限定の直接の依存にする判断は
[ADR-0040](adr/0040-local-pdf-document-window.md) §9（9 件目。Tauri の `with_webview` が渡す WebView2 の設定を触るため。
どちらも tauri・wry が既に引いている版に揃え、`Cargo.lock` の crate は増えない。使うのは `local_documents.rs` の
`apply_viewer_settings` の 1 か所で、`unsafe` もそこだけ）。
画面の中で PDF を描く（Issue #1189）ために、オプションのパッケージ `@banto/pdf-viewer-svelte` が `pdfjs-dist` を
実行時の依存にする判断は [ADR-0041](adr/0041-pdf-viewer-package.md)（10 件目。**`@banto/*` のパッケージが
`dependencies` を持つ唯一の例外**。§4 の「依存は空」と §5 の「素の import は `svelte` だけ」に、名前を挙げた 1 件の
許可を足す。根拠は、複数の下流が使うこと、PDF の解釈は自前で持てない大きさとセキュリティ境界であること、
ブラウザーの表示は CSP と bearer token で使えないこと。pdf.js は使うときに動的 import で読み、worker・CMap・
標準フォントの URL は呼び出し側が渡す。lockfile に増えるのは `pdfjs-dist` の 1 つ。増加量の測定と、ADR-0040 が
同じ pdf.js を採らなかった場面との違いは ADR に書いた。コアとテンプレートのアプリには入れない）。
複数のアプリで利用者を共有する（Issue #1195）ために、新しい crate `banto-identity` が `ed25519-dalek` を直接の依存にする判断は
[ADR-0042](adr/0042-shared-identity-assertion.md)（11 件目。Accepted。段 B1 で crate と依存が入った）。
証明の Ed25519 の署名と確かめに使い、暗号は自前で持たない。入れたのは 3 系で、`default-features = false`、feature は
`zeroize` だけ（ADR は 2 系と書いたが、2 系が引く `curve25519-dalek` 4.1.3 に RUSTSEC-2026-0620 が出ているため。ADR 決定 §2 の
「段 B1 での変更」）。ビルドに入る crate は 5 つ増える（`ed25519-dalek`・`ed25519`・`signature`・`curve25519-dalek`・
`curve25519-dalek-derive`）。`Cargo.lock` にはこのほか、別の backend を選んだときだけの `fiat-crypto` の名前が載る（どのビルドにも
入らない）。`sha2` は既にある 0.11 の 1 つの版のまま。C のコードは増えない。base64url と 16 進は crate の中に自前で持つ。`banto-identity` は IO・時計・乱数に触らず、`unsafe` も無い。
直接の依存に持つのは `banto-identity` だけで、`banto-admin-services`・`banto-server` からは既定で off の feature `identity` の
内側でだけ使う（配線は段 B2・B3。機械検査は `verify:architecture` の rule `identity-pure`）。
発行元への通信はアプリが差し込み、TLS・HTTP のクライアントは足さない（ADR-0003 は変えない）。`ring`・`aws-lc-rs`・
`ed25519-compact`・JWT の crate との比べは ADR に書いた。
検索の表記ゆれ（Issue #1357）で、畳む関数 `banto_fold` を SQLite の接続に登録するために、`banto-storage` が
`libsqlite3-sys` を直接の依存にする判断は [ADR-0046](adr/0046-sqlite-search-function.md)（12 件目。Accepted）。
sqlx に SQL の関数を登録する安全な口が無く、生のハンドルで `sqlite3_create_function_v2` を呼ぶため。版は sqlx が引く版
（0.40.0）に揃え、`Cargo.lock` の crate は増えない。feature `sqlite` の内側だけなので、PostgreSQL だけのビルドには入らない。
`links = "sqlite3"` なので、sqlx を上げるときは一緒に揃える（ずれるとビルドが失敗する）。`unsafe` は非公開のモジュール
`crates/banto-storage/src/sqlite_search_fn.rs` の 1 ファイルだけで、crate の `lib.rs` が `#![deny(unsafe_code)]` を持ち、
このモジュールだけが許す。外へ出すのは安全な関数（`banto_storage::sqlite::register_search_functions`）だけ。
この関数を表の定義（索引・生成列・トリガー・ビュー・`CHECK`）には使わない。
トレイ常駐の部品の crate `banto-desktop-tray` が、`tauri`（`tray-icon`）・`tauri-plugin-dialog`・
`tauri-plugin-notification` を足す判断は [ADR-0047](adr/0047-desktop-tray.md)（13 件目。Accepted）。
opt-in の別の crate で、テンプレートのアプリのビルドには入らない。`Cargo.lock` に増える crate は 8
（Windows のビルドに入るのは 6）。feature `tauri` の内側だけなので、headless のビルドには入らない。
dialog の plugin は必ず `register_dialog` で登録する（直接登録すると `window.confirm` が非同期になる）。

## 4. コア → オプションの逆依存禁止 [機械検査済み]

コア（`admin-core` / `grid-svelte` / `forms` / `theme` / `ui`）はオプションを import
しない。依存方向は「シェル→オプション 可、オプション→コア 可、
**コア→オプション 不可**」。**コア/オプションの正準リストは
[template-scope.md §3](template-scope.md) の表**（ここに列挙を複製しない —
複製はドリフト源。機械検査 rule 2/6 は `packages/` を動的走査するため
新パッケージも自動で対象になる）。

現状の担保:

- 全 `packages/@banto/*` の `dependencies` / `peerDependencies` は空。**例外は 1 件**:
  `@banto/pdf-viewer-svelte` の `dependencies` の `pdfjs-dist`（§3 の 10 件目、[ADR-0041](adr/0041-pdf-viewer-package.md)）。
  機械検査（rule `empty-deps`）は `scripts/verify-architecture.mjs` の `PACKAGE_DEPENDENCY_ALLOWLIST` に
  名前を挙げた依存だけを許す（増えても、宣言から消えたのに項目が残っても落ちる）。`peerDependencies` は例外なく空。
  コアは依存を持たない。例外を足せるのはオプションのパッケージだけで、ADR が要る。
- パッケージ間の `from '@banto/...'` import はゼロ。
  複数のコアパッケージで同じ決まりが要るときは、手で複製せず、1 つの原本から生成した写しを
  各パッケージに置く。日付・時刻の文字列の決まりは `packages/ui/src/datetime-core.ts` が原本で、
  forms・grid-svelte の `datetime-core.ts` は `pnpm sync:datetime-core` が書く写し
  （手で直さない。原本と違えば CI の `pnpm check:datetime-core` が落とす。Issue #811）。
  検索の表記ゆれを畳む `packages/admin-core/src/search-fold.ts` も同じ形で、grid-svelte の写しは
  `pnpm sync:search-fold` が書く（`pnpm check:search-fold`。Issue #1357）。
- `theme/banto.css` の「charts/dock がこのトークンを消費する」等はコメントで
  あって import ではない。
- app 層の **`apps/admin-template/src/lib/resource/`**（リソースの画面の共通部品。
  `ResourceDetail` など、[ADR-0030](adr/0030-resource-page.md)）もコアと同じ扱いにする。
  どのプリセットでも残るので、オプションの資産（添付・帳票・コマンドパレットなど）や
  items のデモを import しない。オプションはルートのファイルから snippet（`after`・`actions`）で
  差し込み、`[scaffold:<tag>]` の印で囲む。機械検査は `verify:architecture` の rule
  `resource-no-optional`: `@banto/*` はコアのパッケージだけ、`#lib`・相対の import は
  scaffold のどれかのプリセットが消すファイルを指さない（消す対象は全プリセットの
  `--dry-run --list-touched` から得る。照合は banto 本体だけで行う）。

オプションを同梱するときは template-scope §3 の表に行を追加し、
**削除手順（外すファイル一覧）を明文化する義務**を負う。削除して他が壊れない
構造を保つ（§6 チェックリスト②③）。

## 5. パッケージはアプリ固有 import を持たない [機械検査済み: `#lib`（旧 `$lib`）import のみ]

`packages/@banto/*` のコンポーネントは `sessionStore` や
`@banto/admin-core` の `ProviderError` 等の**アプリ固有シンボルを import しない**。
transport は `client: XxxClient` のように注入する（例: `AttachmentsPanel` は
`AttachmentsClient` を受け取り、`attachmentsAdmin.ts`（アプリ側＝コピーして
書き換える層）を package からは決して import しない）。

機械検査: `verify:architecture` の rule `no-app-import` が、`packages/` の import に
アプリのエイリアス（SvelteKit 3 の subpath imports `#lib`。SvelteKit 2 までの `$lib`
も引き続き検出する）が無いことを grep で確かめる（#325）。あわせて rule
`package-bare-imports` が、`packages/*/src` の素の import 指定子を `svelte`・`svelte/*`
（と相対パス）だけに限る（例外は §4 の `PACKAGE_DEPENDENCY_ALLOWLIST` の 1 件: `pdfjs-dist` を
`packages/pdf-viewer-svelte/src/pdfjs.ts` の 1 ファイルからだけ import できる。ADR-0041。コメントは除いて検査。`$app/`・`@tauri-apps/`・`@lucide/svelte` などで落ちる。
依存を宣言できない§4 のもとで、モノレポでは巻き上げで通り、依存を持たない派生アプリでだけ壊れるのを防ぐ。
ADR-0018 §5）。transport の注入の形はレビューで担保する。

状態所有権: ロード/空/エラー状態はコンポーネント内部が所有し、ホストページに
分岐を漏らさない（grid-svelte と同じ規則）。

## 6. セキュリティ不変条件（横断）[機械検査済み: 一部（mime 無し / settings 対称）]

これらは「守らないと脆弱性になる」種類の規約。ランタイムガードが無い項目は
**全 call site のレビューで担保する**。

- **MIME はマジックバイト判定。クライアント申告を使わない。** `banto-attachments`
  `detect_mime` は `image::guess_format` のマジックバイトで4フォーマットに限定、
  加えて先頭が `%PDF-` なら `application/pdf`（#1144。サムネイル対象外・ダウンロードは
  `attachment` のまま）、UTF-8 の SVG 開始タグはプレビュー候補（#1297、原本はダウンロード専用、表示は画像デコーダー経由の PNG のみ）、それ以外は `application/octet-stream`。`NewAttachment` は `mime` フィールドを
  持たない（申告を受け取りすらしない）。**[機械検査済み: `NewAttachment` に
  mime フィールド無し（rule 9）]**
- **内部の失敗の文は応答に載せない（Issue #1328）。** `BantoError::Storage` は「DB・ライブラリ・OS が書いた文」の
  入れ物で、応答の本文（REST の 500、Tauri のコマンドのエラー）には定型の文 `internal error (id: 1a2b3c4d)` だけを
  載せる。元の文は同じ ID を付けて stderr に 1 行で残す（ADR-0004。`banto: internal error id=… : …`）。本文を作るのは
  `banto-core` の `ErrorBody::from` の 1 か所で、REST の `ApiError` も Tauri の `Serialize` もここを通る。だから
  **変換は応答するときの 1 回だけ**にし、ハンドラは同じ失敗を自分で `eprintln!` しない（1 つの失敗につき 1 行）。
  `Display` は元の文のまま（CLI・起動時の出力は原因を出す）。
  Windows のデスクトップ版（リリースビルド）は stderr の行き先が無いので、その場合だけ、プロセスの stderr を
  `%APPDATA%\<識別子>\logs\app.log` へ流す（Issue #1332。`src-tauri/src/desktop_log.rs` と
  `banto_admin_services::log_file`）。呼び出し側は `eprintln!` のままで、全行が同じ伏字を通る。
  - `BantoError::Other` は「画面の前の人に向けて書いた文」（断った理由・次にすること）で、そのまま届く。
    ライブラリや OS のエラーの文を `Other` に入れない（`Storage` を使う）。原因を引く文は
    `format!("…（{}）", err.public_text())` と書く（`Storage` の原因は定型の文と ID になる）。
  - 記録に残さないもの: 接続 URL の資格情報（`scheme://***@host` にする）、`password=` の値、改行（空白に潰す）、
    PostgreSQL の `detail`（行の値が入る）、値を引用し得る文（PostgreSQL の SQLSTATE クラス 22 のメッセージ、
    デコードの失敗の原因）。残すもの: 失敗の種別、SQLSTATE / SQLite の拡張コード、表・列・制約の名前。
    DB のエラーの選別は `banto_storage::storage_error` が行うので、`sqlx::Error` は `e.to_string()` ではなく
    これで変換する（`e.to_string()` で作った `Storage` も本文は定型になるが、値の選別は通らない）。
  - 監査の detail に失敗の文を入れている箇所（バックアップの失敗、サーバー設定の適用の失敗）は今までどおり
    元の文（読めるのは `audit_log` を読める admin だけ）。
- **ファイルパスにユーザー入力を使わない。** 添付本体は行 id で命名し、`file_name`
  は表示専用。バックアップは `safe_backup_path` がセパレータ・`..`・
  `[A-Za-z0-9._-]` 外を全拒否（Content-Disposition 注入・Windows 予約名も同時に
  封じる）。保存先ディレクトリは DB ファイル名ごと（`backups/<DBファイル名>/`、
  設定された DB パス由来でリクエスト入力ではない）で、`scope_dir` の1関数に集約し
  `scope_name` が不正名を明示エラーにする（同一フォルダの複数 DB の混線防止、#280）。
  添付は `validate_file_name` が同種の検査。
  **呼び出し側のパスを受け取る口は、手元の PDF を開く `local_document_open` だけ**（Issue #1071、
  [ADR-0040](adr/0040-local-pdf-document-window.md)）。受け取るのは設定 `documents.dir` のフォルダからの相対パスで、
  検査は `banto_core::local_document` の 1 か所に置く（文字列の規則 → `canonicalize` → 正規化したフォルダの下かを
  パスの要素の単位で → `.pdf` → 大きさ → 先頭の `%PDF-`）。配線（`src-tauri` の `local_documents.rs`）は、
  **URL からパスを作らない**（scheme `banto-doc` は、コマンドが開いた窓のラベルで引いた相対パスだけを読む）、
  **要求ごとに全部を確かめ直す**、**WebView が実行する種類の応答を返さない**（200 は `application/pdf` + `nosniff` だけ。
  独自 scheme の origin はアプリのコマンドを呼べるため）。フロントの `checkLocalDocumentPath` は同じ文字列の規則の
  事前の検査で、共通の fixture `crates/banto-core/testdata/local-document-paths.json` を両方の試験が読む。
  開ける種類を足すときは ADR-0040 §4 に照らす（HTML・SVG は不可）。
  フォルダ自体を決める設定画面の `documents_dir_set` も管理者だけの口で、受け取るのは設定値の絶対パスだけ（存在するフォルダかを
  保存の前に確かめるが、守りは要求ごとの検査のまま。監査はキーだけ）。
- **重い検証（argon2）の前にスロットルする。** `auth/state.rs` `login_rate_limited` は
  per-(IP+username) と per-IP の2次元スロットルを argon2 verifier の**前**に通す
  （username ローテーション flood での DoS 対策）。回帰テスト
  `per_ip_dimension_bounds_a_username_rotation_flood` が「ロックアウト中は argon2 を
  呼ばない」ことを検証。このチェックは**verifier を await する前に検証の枠を
  原子的に予約**する（Issue #279）: 処理中の試行は失敗件数と同様に
  per-(IP+username)・per-IP のしきい値判定に数え、`MAX_IN_FLIGHT_PER_IP`（4）・
  `MAX_CONCURRENT_VERIFICATIONS`（8）で同時実行数も直接制限する。上限超過は待たせず
  通常の `RateLimited` で即時拒否。枠は RAII ガードで、成功・失敗・エラー・
  future のキャンセルのいずれでも解放される。verifier のハッシュ計算は tokio の
  blocking プールで行う。適用範囲は REST のネットワーク境界（`POST /api/auth/login`）
  で、Tauri の `auth_login` はローカル入力のためスロットル対象外（§1 の非対称）。
- **`DefaultBodyLimit` は service 層チェックの上に置く。** transport 上限は
  service 層の実チェック（`MAX_ATTACHMENT_BYTES` 等）より「快適に上」であればよい
  という順序（`rest/mod.rs` の doc とルータ各所）。
- **security headers ミドルウェアは最外層（LAST）に適用する。** `/api/*` と静的
  フォールバックを merge した後に付けることで、新ルートが opt-in を忘れても
  ヘッダが漏れない構造にする（`security_headers.rs`）。
- **監査 detail に秘密を入れない。** password / hash / bearer token を `detail` に
  絶対入れない。ランタイムガードは無く**レビューで担保**。key/value ストアは
  key のみ記録し value は入れない（`settings_set`）。更新の差分（`detail.changes`、
  #597）は `audit::diff::diff_changes` で作り、秘密の欄名を**必須の引数**で渡して
  マスクする（マスクした欄は `{ field, masked: true }` だけ）。新しい resource の
  update に差分を足すときは、秘密の欄を必ずそこで挙げること。
- **settings の生 key/value 読み取りは admin 対称。** `settings_get` は
  `settings_set` と対称に admin ゲート（任意 key を読めるのは書けるのと同格の
  権限）。UI 設定だけは別コマンド `ui_settings_get`（viewer 可・自名前空間限定）に
  分離する。「同一ストアでも権限の非対称を作らない」。**[機械検査済み:
  `settings_get`/`settings_set` が同一 Admin ゲート（rule 9）]**
- **一覧の共有ビューは専用の口だけで書く（Issue #1312）。** `settings` のキー `list.shared_views.<resource>`
  （resource は `[A-Za-z0-9_-]{1,64}`）。読み取り（`GET /api/list-views/{resource}` / `list_views_get`）は
  `viewer` 以上の全セッションで、閲覧公開の grant も含むので、ビューの名前と絞り込みの値が見える。書き込み
  （`PUT` / `list_views_set`）は `admin` だけで、`ifRevision`（保存値の SHA-256。無ければ `"0"`）が必須。比較と書き込みは
  1 つの判定にする（古い値を条件にした 1 文）。revision は内容のハッシュで、履歴の世代ではない: 途中で変わっても同じ
  内容に戻っていれば一致する。汎用の `settings_set` はこの前置を拒否する。監査は `update` /
  `list_views`、対象 id は resource 名で、ビューの名前だけを残す（絞り込みの値は書かない）。**リソースごとに読む権限を
  分ける派生アプリは、REST と Tauri の両方の GET に自分の判定を足す。** 管理者にも制限を設けるなら、同じキーを読める
  Tauri の `settings_get`（管理者だけ）にも要る。保存の 409 の応答（`current`）にも今の内容が入るので、`PUT` /
  `list_views_set` にも同じ判定を足す。
- **ui-settings の持ち主は、認可したセッションの種類から配線が作る（Issue #786、
  [ADR-0034](adr/0034-owner-identity-builtin-admin.md) 決定 §8）。** 保存先は表 `ui_settings` で、持ち主は
  `UiSettingsOwner`（アカウントは `users.id`、grant は kind、Tauri のログインなしは `local`）。REST は `require_auth` が
  付けた `AuthenticatedSession`（grant か、stamp の `users.id`）から、Tauri は `DesktopSession` の種類から作る。
  **名前（username・`Identity.id`）からも、要求の中身からも作らない**。アカウントに結び付かないアカウントのセッションは
  断る（401）。監査の帰属の印（`audit_as_builtin_admin`）は見ない（印つきの grant・ログインなしの値は `admin` の物ではない）。
  **条件付きの書き込み（`ifRevision`）は、判定と書き込みを 1 文で行う**（読んでから書かない。`UPDATE ... WHERE revision = ?` /
  `INSERT ... ON CONFLICT DO NOTHING`）。revision は書き込みのたびにサービス層が作る乱数で、数にしない（復元・削除の後に
  古い revision が一致しないため）。アカウントの行は外部キーで `users` に結び、孤児の行を作らない。試験は
  `apps/admin-template/core/tests/ui_settings_cases`（両方言で同じ場合を、別々のプール 2 つから）。
  **参加のアプリ（[ADR-0042](adr/0042-shared-identity-assertion.md) 段 B6d）の人の持ち主は `sub:<account_uid>`**
  （`UiSettingsOwner::Subject`。証明の `sub`）。参加か自前かは、通した `AuthState` の状態
  （`SessionValidation::External`）で配線が分け、セッションが運ぶ値では分けない: 参加の状態は `Identity::account_id`
  （無い・空なら 401）、自前の状態は今のまま stamp の `users.id`（`sub:` は作らない）。`sub:` と `acct:` は別の持ち主で、
  読み替えない。参加の組の表には利用者への外部キーが無く、発行元で利用者が消えても行は残る（`account_uid` は
  再利用されないので、ほかの人は読めない）。**設定の下書きの編集者（`/api/config/*` の `editor_of`）も、同じ関数で
  「誰か」を決める**（ロックの持ち主は `acct:<users.id>`・`sub:<account_uid>`・`grant:<kind>`。決め方を 2 つ持たない）。
- **設定のキー名は 2 系統の規則に従い、既存のキーは改名しない（Issue #814）。** 運用設定（`settings` 表）は
  ドット区切り・小文字・項目名は snake_case（`server.viewer_public`・`auth.autologin.enabled`・`first_boot.seeded`）。
  `auth.`・`server.` の前置は Tauri の `settings_set` が拒否する契約。UI の設定（`ui_settings` の論理キー）は
  ドット区切りで、項目名は camelCase を許す（`shell.navLayout`・`dock.threePane.workspace`。wire 契約 spec M12、
  サーバーの検証は `[A-Za-z0-9._-]{1,64}`）。新しいキーはこの規則に従う。既存キーの改名は保存済みの値・e2e・
  FOUC スクリプトに及ぶ破壊的変更なので行わない。
- **SQL 列はホワイトリスト経由のみ。** フロント由来のフィールド名は必ず
  `ColumnMap`（`list_query.rs`）で SQL 列に解決し、値は必ずバインドする（文字列
  補間しない）。未知フィールドの sort は無視、filter は hard error。
  `ListParams` を受けるサービス（現状 items / audit）に `column_map()` を置く
  （固定 ORDER BY のみのサービスには不要）。
  **`ORDER BY` の最後には一意キーが付く**（Issue #243）: `append_order_by` は
  `ColumnMap` の一意キー（既定は登録された `id`、別名なら
  `ColumnMap::unique_key`、無いなら `without_unique_key`）を最後の並べ替えと
  同じ向き（並べ替えが無ければ昇順）で足し、`LIMIT`/`OFFSET` のページングで
  同順位の行が重複・欠落しないようにする。`column_map()` の `id` は**一意な列に
  だけ**割り当てる。
  **この並びの決まりは 3 つの実装で共通**（#243 レビュー対応）: SQL
  （`banto-storage`）・InMemory の `DataProvider`（`idField`、既定 `id`）・grid の
  client sort（行の `id`、無ければ `getRowId`）は、**未知の列（SQL は `ColumnMap`
  に無い列、grid は列定義に無い列、InMemory はどの行にも無いフィールド）を先に
  除いてから**、同順位の行を一意キーで残った最後の並べ替えと同じ向きに並べ、NULL はどちらの向きでも最後、並べ替えが無ければ
  一意キーの昇順（grid の client sort だけは、受け取った配列の順を保つ）。
  共通の fixture `crates/banto-storage/testdata/list-order-parity.json` を 3 つの
  テストが読むので、どれかを変えるときは fixture と 3 つを同時に直す。
  **絞り込みの `between`（半開区間 `[from, to)` を文字列で比べる。date-time-pickers §5.9）も同じ 3 つの実装で共通**で、
  共通の fixture `crates/banto-storage/testdata/filter-between-parity.json` を SQL（SQLite・PostgreSQL）・InMemory・
  grid の client filter のテストが読む。
  **クイック検索（`ListParams.search`、#555）も同じ 3 つの実装で共通**: 前後の空白を除いた語を、文字列列
  （SQL は `ColumnMap::text_column` で登録した列、InMemory は `searchFields`（`foldedFields` の項目も含む）、grid は `filterType` が text の列）の
  どれかが大文字小文字を無視して含む行（`%`・`_`・`\` は文字どおり、NULL は当たらない）。空・空白だけの語は
  検索なし、filters とは AND。列名は `ColumnMap` 経由、語はバインドする。共通の fixture
  `crates/banto-storage/testdata/list-search-parity.json` を SQL（SQLite・PostgreSQL）・InMemory・grid のテストが読む。
  **畳む列（`ColumnMap::folded_text_column`、#1357）**: この列のクイック検索・`contains`・`starts_with` だけは、列と語の両方を
  `banto_core::search_fold::fold` の規則で畳んで比べる（半角と全角、ひらがなとカタカナ。大小は ASCII と全角の英字だけ）。
  語は Rust で畳む → `%`・`_`・`\` をエスケープ → バインドの順（逆にすると全角の `％`・`＿`・`＼` がワイルドカードとして効く）。
  列は SQLite が関数 `banto_fold`、PostgreSQL が `banto-core` の表から作る `translate`・`replace` の式で畳む（表を手で写さない）。
  クライアント側の指定は InMemory が `InMemorySeed.foldedFields`、grid が `GridColumn.searchFold`（どちらも TypeScript の
  `searchFold`。InMemory の `foldedFields` の項目は、サーバーと同じくクイック検索の対象にもなる）。サーバーと同じ列に付けて揃える
  （手で揃える決まりで、機械検査は無い）。
  例は別の fixture `crates/banto-storage/testdata/list-search-fold-parity.json` に置き、SQL（SQLite・PostgreSQL）・InMemory・
  grid のテストが読む。
  **境界（`asOfId`）付きの一覧**（Issue #248、[ADR-0015](adr/0015-snapshot-list-resource.md)）:
  通知なしに行が増減する一覧（監査ログ）は `@banto/admin-core` の
  `SnapshotListResource` で読み、サーバー側は次を守る — 境界の決定・行・件数を
  **1 つの読み取りトランザクション**で行う（PostgreSQL は `REPEATABLE READ`。既定の
  `READ COMMITTED` は文ごとに別の時点を読む）、件数は境界の中で数える、`id` は単調
  増加で再利用しない・行を書き換えない、**行を消す処理は削除の世代（監査ログは
  `settings` の `audit.deletion_epoch`）を削除と同じトランザクションで進め、一覧は
  それを行・件数と同じ読み取りトランザクションで読んで `deletionEpoch` として返す**
  （PostgreSQL では小さい `id` の遅れたコミットと同じ件数の削除が重なると件数が
  変わらない。#256 レビュー）、**境界付きの取得では削除系の副作用（保持期間の
  削除など）を走らせない**（境界の中の削除は画面側で失効として扱うため、取得のたびに
  削除すると 2 ブロック目以降がいつも失効する）。`asOfId` を省略した取得は従来と同じ
  結果にする。
- **CSP は2定義を同期する。** デスクトップは `tauri.conf.json` の
  `app.security.csp`、LAN は `banto-server` の `security_headers.rs`
  `CONTENT_SECURITY_POLICY`。**意図的な差分は connect-src のみ**（Tauri IPC）で、
  それ以外はディレクティブ単位で一字一句一致させる（根拠と `unsafe-inline` が
  必要な理由は `security_headers.rs` 冒頭の doc が一次情報）。編集自体は手動だが、
  **connect-src 以外のディレクティブのドリフトは `verify-architecture.mjs` rule 12 が
  CI で捕捉する**（[ADR-0008](adr/0008-machine-check-stop-gate.md)。src-tauri は
  非コンパイルのため、静かに片方だけ緩む退行を防ぐ）。加えて
  `apps/admin-template/core/tests/tauri_window_csp.rs` が、窓の CSP を
  `SecurityHeaders::new().extra_connect_src(TAURI_IPC_CONNECT_SRC)` の
  `content_security_policy()` と文字列で照合する — どちらかを変えるときは両方を更新する。
- **LAN 応答の connect-src を広げるのは `with_security_headers_using` だけ。**
  アプリ自身のデスクトップシェルが Tauri の WebView で自分の HTTP の画面へ移る場合
  （例: banto-industrial の banto-hub シェル）、その画面には窓の CSP ではなく応答の
  CSP が掛かるので、Tauri IPC が `connect-src 'self'` に止められる。このときは
  `SecurityHeaders` で `TAURI_IPC_CONNECT_SRC` を足し、`request_is_loopback_local`
  で**接続元と宛先（`Host`／`:authority`）の両方がループバックの要求に限る**
  （2026-10-06。LAN のブラウザは厳格なまま）。広げられるのは connect-src だけで、
  ほかのディレクティブとヘッダーは変わらない。リクエストのヘッダー・クエリ・`Host`
  **だけ**で選ばない（相手が決められるため。接続元のループバックとの AND なら狭める
  方向にしか働かない）。接続元だけを見る `request_from_loopback_peer` は、**同じ
  ホストのリバースプロキシがループバック経由でつなぐ構成では、すべての要求の接続元が
  ループバックになり LAN の閲覧者にも広がる**（閲覧者自身の端末の 80 番（http）と
  443 番（https。CSP では http の source が https にも一致する）に届くようになる）
  ので使わない。`request_is_loopback_local` でも、プロキシが `Host` を上流の
  アドレスに書き換える設定（Caddy の `header_up Host {upstream_hostport}`、nginx の
  既定の `proxy_set_header Host $proxy_host`）では効かないので、`Host` を保たせる
  か、広げる設定を入れない。また「`Host` を偽る相手は自分の応答を変えるだけ」は、
  共有キャッシュが `Host` をまたいで応答を使い回さない前提（例: nginx の
  `proxy_cache`＋`proxy_cache_valid`。既定の `proxy_cache_key` は受け取った `Host` を
  含まない）なので、共有キャッシュを前段に置かないか、受け取った `Host` ごとに分ける
  （`proxy_cache_key` に `$host` を含める）。公開側では想定外の `Host` を拒否するか、
  プロキシで CSP を厳格な値に上書きする。影響の分析は `security_headers.rs` 冒頭の doc が一次情報。
- **grant（資格情報なしのセッション発行、ADR-0017。閲覧公開はその 1 種類目
  `publicViewer`）。** 資格情報を持たないクライアントに、登録済みの種類の
  **固定 identity** のセッションを発行する
  （[ADR-0017](adr/0017-credential-less-grant.md)。閲覧公開は
  [ADR-0012](adr/0012-lan-public-viewer-synthetic-session.md)、
  [viewer-public-plan §2.2](design/viewer-public-plan.md)）。認証をバイパスする公開
  ルータは作らない — 発行後のトークンは既存の `require_auth` + `RoleGuard` +
  監査 + SSE の再検証にそのまま乗る。以下はレビューで担保する規約:
  - **発行口は `POST /api/auth/grant/{kind}` だけで、登録済みの `GrantSpec`
    （`GrantSpec::public_viewer` など）から固定の identity を発行する。** ルートは
    クライアントから identity・role を一切受け取らない（**昇格経路を作らない**。
    レビューはまずここを見る）。未登録の種類は 404、条件が偽なら 403 `forbidden`。
  - **条件は要求ごとに評価する**（閲覧公開なら `server.viewer_public`。再起動不要。
    banto-serve と Tauri 組み込みサーバで同一挙動）。状態 `grants.<kind>` と発行は
    同じ `GrantRegistry::availability` を使う。
  - **種類ごとの同時セッション数の上限 `max_sessions`（既定 256）は FIFO。**
    資格情報無しで発行できるので、レート制限ではなく上限で無限増殖を防ぐ。上限到達でも
    発行は失敗せず**その種類の最古のトークンを失効**させる（壁のモニターの再読み込みが
    閲覧を止めない）。他の種類・実ログインセッションは巻き込まない。
  - **寿命は既定 8 時間／アイドル 1 時間で、remember しない。**
  - **管理者相当の種類は `require_loopback_peer` を付ける。** 接続元が不明なら拒否する。
  - **条件を閉じるときは「条件を永続化してから `revoke_grant_tokens(kind)`」を同じ関数の
    中で行う**（世代が、止まっている発行との競合を直列化する。`revokedGrants: n` は監査の
    detail に載せてよい）。実ログインセッションは対象外。
  - **発行は監査しない**（資格情報の検証ではなく、再読み込みのたびに `login`
    を積むと監査ログが埋まる）。grant セッションが mutating を叩いた際の
    `denied` は既存の `RoleGuard` が actor `public` などで記録する。
  - **`POST /api/auth/logout` は自分のトークンだけ失効する**（他の端末に影響しない）。
  - **`change-password` は grant セッションを明示的に拒否する。** 同名の通常
    アカウントが存在しても対象にしない。grant セッションでアカウント系 UI を出さない。
  - **種類名 `account`・`local` は予約**（identity の `kind` に使われる）。
  - **リバースプロキシの注意（ADR-0017 §6）。** 同一ホストのプロキシの後ろでは接続元が
    すべてループバックに見え、`require_loopback_peer` は何も守らない。外部公開の前に
    管理者相当の grant はロックダウンし、再試運転の間も `/api/auth/grant/{kind}` を
    プロキシから外へ公開しない。これは運用ルールで、banto が技術的に強制できるものではない。
  - 「認証無効 + LAN 有効」は**閲覧公開 ON のときだけ**許可する
    （`SettingsService` の両方向ガード、viewer-public-plan §2.3）。OFF のときの
    排他は 2026-07-08 決定のまま。
- **ログインの許可・トークンの発行・トークンでの認可は、認証モードの世代でモードの切り替えと直列にする**
  （[ADR-0034](adr/0034-owner-identity-builtin-admin.md) 決定 §6）。`AuthState` が、今のモード
  （`AuthMode::LoginRequired` / `AuthMode::NoLogin`）と、切り替えのたびに進む世代を、トークンの表と同じロックの
  中に持つ。契約は「切り替えが終わった後は、旧い世代から発行も利用もできない」。以下はレビューで担保する
  （試験は `auth/tests.rs` の「ADR-0034 section 6」の節と、`src-tauri` の `adr0034_*`）:
  - **切り替えの口は `AuthState::switch_auth_mode` だけ。** 1 つのロックの中で、世代を進め、アカウントの
    トークンを全部失効させる（ログイン必須 → ログインなしも、その逆のロックダウンも同じ）。grant のトークンは
    対象外で、種類ごとの世代と `revoke_grant_tokens` が守る。
  - **設定を変える側は「保存 → 同じ関数の中で、`.await` を挟まずに `switch_auth_mode`」の順**（grant の
    「永続化 → 失効」と同じ形）。Tauri は `auth_config_apply` が `auth_config_lock` の下で行う
    （`apply_mode_to_session`。画面のセッションの付け替えと同じ 1 歩）。起動時は、待ち受けを始める前に保存済みの
    モードを写す。失効した数は監査の detail に `revokedSessions: n` で載せてよい。
  - **発行**: ログインは入口で世代を読み、照合を await した後、表のロックの中で「世代が入口と同じ」かつ
    「モードがログイン必須」のときだけトークンを入れる。違えば、資格情報が正しくても発行しない
    （`LoginOutcome::LoginDisabled`。往復してログイン必須に戻っていたら `Unavailable`）。ログインなしの間は
    入口で断り、照合を走らせない（失敗の回数にも、監査にも残らない。Tauri の `auth_login` と同じ扱い・同じ文言
    `LOGIN_DISABLED_MESSAGE`）。await を挟んで発行する口を足すときは、同じく入口の世代を渡す。
  - **認可**: アカウントのトークンは発行時の世代を持ち、今の世代と同じ間だけ通る。`AuthState::authenticate` は
    アカウントの照合の**後**に確かめる。権限の読み取りは、その後のもう 1 つの await なので、**トークンと権限を
    両方読む所は `AuthState::authenticate_with_permissions` を通す**（入口の世代を、権限の読み取りの後にもう
    一度比べる）。`require_auth`・`GET /api/auth/identity`・`require_auth` なしで重ねた `PermissionGuard` が
    これを通る。`authenticate` と `session_permissions` を手で組み合わせない。認可の途中に切り替えが終わった
    要求は未認証（`require_auth` は 401、identity は `null`）。
  - **進行中の書き込み**: ガードを通った（主体のスナップショットを持った）書き込みは、切り替えで中断せず、
    認可したときの主体で最後まで走る（§1 の「認可はガードを通った時点で決まる」と同じ。切り替えは待たない）。
  - **Tauri の画面のセッション**は、スロットの `seq` と `auth_config_lock` が同じ直列を保つ
    （`install_account_unless_auth_disabled`・`settle_session`。S-94・S-95・S-99）。セッションと権限を両方読む所は
    `authorized_session` を通す（`require_permission`・`session_permissions`・`require_role_with_permissions`）。確定したセッションと、その確定の
    ロックの中の `seq` を組で受け取り（後から `read_slot` で読まない）、権限の読み取りの後にその `seq` を比べる。
    動いていたら**未認証で終える**（最初の照合の間に付け替わった場合も同じ。今のスロットから認可し直さない。まだガードを通っていない要求が、別の主体の
    権限と監査の名義で通ってしまう）。画面に出すための `auth_identity` だけは読み直してよく（`displayed_session`）、
    `auth_resolve` は同じ窓を `stale` で返す。
  - **ログインなしの間（`auth.disabled` = on）の REST は読み取り専用**（ADR-0034 §6）。規則を別に足すのではなく、
    モードを写した結果として成り立つ: アカウントのログインは断られ、アカウントのトークンは通らないので、届くのは
    閲覧公開（viewer。読み取りと、自分の kind の ui-settings の PUT）と、派生アプリが明示して登録した grant
    （その `GrantSpec` のロールと権限どおり）だけになる。だから、**ログインなしの間に REST から業務・管理のデータを
    変えられる口を足さない**（新しい未認証の口・「アカウントが 0 の間だけ」開く口を作らない。初回セットアップの口は
    v8.0.0 で消した）。
  - **両方の配線が、起動時に保存済みのモードを写す**（最初の要求より前）。Tauri は `apply_mode_to_rest_sessions`、
    `banto-serve` は `startup::check` が読んだ値で `switch_auth_mode` を呼ぶ。`banto-serve` は実行中にモードを
    切り替える口を持たない（認証モードの保存は Tauri のコマンドだけ）。REST に保存の口を足すなら、保存の直後に
    同じ関数の中で `switch_auth_mode` を呼ぶ（上の「永続化 → 失効」）。
  - **起動を止める条件は `admin_template_core::startup::check` の 1 か所に書く**（ADR-0034 §2・§4〜§6・§9）:
    組み込みの行、予約名の当たり、`auth.disabled` の欠落・`true` / `false` 以外、ログインなしでの `auth.disabled_role` の
    欠落・知らない値、ログイン必須で管理者のアカウントが 0、`banto-serve`（`Wiring::Headless`）ではさらに
    「ログインなしで閲覧公開も off」（listen しない）。**欠けた・読めないキーを既定で埋めない。黙ってログインなしへ
    戻さない**（どちらも、DB を書き換えられる人が認証を外せる形になる）。同じ関数を復元の候補にも掛ける
    （`sqlite_restore_manifest(wiring)`。作業用のコピーに migration と初回の seed を当ててから。復元先の配線で条件が変わる:
    ログインなしで閲覧公開も off の候補を、Tauri は受け入れ、`banto-serve` は交換の前に断る）。
  - **ログイン必須への切り替え（ロックダウン）は、ログインできる管理者のアカウントが 1 つ以上あるときだけ通る**。
    ローカルアカウントでは `SettingsService::set_auth_config` が判定する。参加アプリでは `JoinerAdminLoginProbe::require_login` を通し、
    発行元での新規ログインとこのアプリの管理権限を確かめてから `SettingsService::require_joiner_login` が保存する。配線は `auth_config_lock` の下で保存を呼び、
    その後に `switch_auth_mode` を呼ぶ（順序を変えない）。認証モードのキーを `settings.set("auth.disabled", ..)` で
    直接書かない（判定を通らない）。最後の管理者のガードは、ログインなしの間も掛ける。
  - **画面を通らずに最初のアカウントを作る口は `banto-serve create-admin` だけ**（`admin_template_core::first_account`、
    ADR-0034 §7）。待ち受けず、予約された復元があれば何も書かずに止まり、「初回の seed（印が無ければ。起動と同じ関数）→
    管理者の作成 → ログイン必須 → 監査」を 1 つのトランザクションで書く。「アカウントだけ」「ロックダウンだけ」の口を
    足さない。ネットワーク越しの口にしない。Tauri の実行ファイルには持たせない。パスワードを引数で受けない。
- **到達確認の口（Issue #219 段階 1、[lan-reach-check-design](design/lan-reach-check-design.md)）。**
  管理者の画面が発行した使い捨てのトークンで「別の端末からこの待受に届いた」ことを記録する、
  grant と並ぶ**もう 1 つの未認証の口 `POST /api/reach-check`** の規約（`banto_server::reach_check`）。
  以下はレビューで担保する（テストは `reach_check/tests.rs`）:
  - **セッションを発行しない。** 応答は `{ "result": "<コード>" }` だけ（コードは Rust、文言は
    クライアント — §13）。`AuthState`・grant・`require_auth` に触らず、成功しても他の `/api/*` は 401 のまま。
    閲覧公開・ログイン不要モードの設定に左右されない。
  - **トークンの条件**: `uuid` v4、期限 5 分（単調な時計）、1 回限り（照合と消費は同じロックの中）、
    同時に 1 つ（新しい発行で前のものを失効）、比較は定数時間（自前の `constant_time_eq`。依存を足さない）。
    期限・世代・ホストの判定は比較で一致した後だけ。使用済み・期限切れ・別の世代・形の不正は同じ `unusable`。
  - **世代で失効する。** トークン・その要求を受けた待受のルーター・保管所の世代が一致するときだけ通す。
    待受の世代を進める側は、同じロックの中で `begin_generation` を呼び、トークンと結果を捨てる
    （適用の失敗で旧 listener を戻すときも同じ）。発行は観測した世代が今の世代のときだけ。
  - **`Host` は発行時のホストと受けた待受のポートに一致させる**（不一致は `hostMismatch` で消費しない）。
    これは貼り替えの検出で、届いた NIC の証明ではない。
  - **接続元はソケットの値（`ConnectInfo`）だけ。** `X-Forwarded-For` 等は読まない。接続元が不明なら拒否
    （fail closed）。loopback と、発行時に列挙したこのPCのアドレスは「このPC自身」として記録も消費もしない。
  - **失敗した照合は接続元 IP ごとに回数制限**（1 分に 10 回で 1 分止め、照合せずに 429 ＋ `Retry-After`。
    表は 256 件で古いものから捨てる）。成功・このPC自身は数えない。
  - **監査しない・トークンを残さない。** 発行も到達も監査せず（資格情報なしの口で監査を増幅させない — §1）、
    トークンは記録・応答・ログ・`Debug` のどれにも出さない。記録はメモリだけ（最新 8 件）。
  - **CSRF の層をルーター自身が持つ**（`X-Banto-Client`）。アプリの `/api` の層の外で merge しても効く。
    未認証の口を増やさないため、発行する画面の無いサーバ（`banto-serve`）には載せない。
- **セッションは要求ごとにアカウントと照合する（Issue #204）。** セッションは
  確立時のアカウントの行 id と `auth_epoch` を持ち、REST の `require_auth`
  （`AuthState::authenticate`）と Tauri の `require_role`（`current_session`）が
  毎回 `users` の行を読み直す。アカウントが無い・どちらかの値が違えば失効させ、
  一致すれば**今の**ロールで認可する
  （[ADR-0014](adr/0014-account-bound-session-revocation.md)）。レビューで担保する規約:
  - **セッションを終わらせるべき書き込みは、同じ `UPDATE` で `auth_epoch` を
    増やす**（ロール変更・パスワード変更・パスワードリセット・アカウントの無効化）。
    同種の操作を足すときも同じにする。利用者の分を全部切る操作（#1363。`UsersService::end_sessions`）は
    `auth_epoch` だけを進め、操作した本人のセッションを残すのは、新しい世代が「その要求を
    確かめたときの世代 + 1」のときだけ（読み直した世代に合わせない）。残すのは要求を出した
    1 件だけで、デスクトップの窓は、認証したときの slot の `seq` が変わっていれば（途中で
    ログインし直していれば）残さない（パスワードの変更も同じ。`rebind_own_session`）。セッションの一覧は、
    トークンとその一部を出さず、接続元の IP を監査・ログ・DB に書かない。
    画面からデスクトップの slot を付け替えうるコマンドを呼ぶときは、素の `invoke` でなく
    `TauriAuthProvider.runSessionCommand` を通し、返る `seq` を画面側の revision に反映する。
  - **無効なアカウント（`users.disabled_at` に値がある。#1351）は、ログインできず、照合では
    「いない」と扱う。** `UsersService::verify` は断り（argon2 の計算はパスワード違いと同じだけ
    行う）、`get_by_username`（REST の `user_session_lookup` と Tauri の `current_session` が
    使う）と共通認証の見直しは見つけない。応答はパスワード違いと同じにし、理由
    （`reason: account_disabled`）は `login_failed`・`issue_failed` の監査の detail にだけ残す。
    「ログインできる管理者」（`has_admin` と、降格・削除・無効化の最後の管理者のガード）にも
    数えない。`users` を自前の SQL で読んで認可・管理者の数を決める所を足すときは、
    `disabled_at IS NULL` を条件に入れる。
  - **最終ログイン（`users.last_login_at`。#1351）は、パスワードのログインが成功した所で
    だけ書く。** `verify`・`verify_login` の中では書かず、`version`・`updated_at`・`auth_epoch`
    を動かさず、書けなくても、ロックで待たされても、ログインを断らない・止めない
    （`record_login_or_warn` が上限つきで待つ）。
  - **「パスワードの変更が必要」の印（`users.must_change_password`。#1351）のあるセッションを
    通すのは、`GET /api/auth/check`・`GET /api/auth/identity`・
    `POST /api/auth/change-password`・`POST /api/auth/logout` だけ。** ほかは全部断る
    （`require_auth` は `403`、本文 `{ kind: "password_change_required", message }`）。
    公開の `AuthState::authenticate`・`authenticate_with_permissions` は印のあるセッションを
    通さず（`Err(BantoError::Forbidden)`）、`revalidate`・`revalidate_with_permissions` は
    `Ok(None)` を返す（開いているストリームは閉じる。セッションは残す）。通す 3 つのルートは
    クレートの中だけの入口（`authenticate_gated`・`authorize_gated` と
    `Authorized::allowing_password_change`）を使い、ログアウトはセッションを確かめない。通す口を
    増やさない（増やすと `auth/tests.rs` の
    `only_the_named_routes_let_a_pending_password_change_through` が落ちる）。印は要求のたびに
    DB から読み、読めなければ要求を断る（セッションは残す）。印の間は権限を読まず、`identity` の
    `permissions` は空にする。今あるアカウントに印を付ける書き込みは、同じ `UPDATE` で
    `auth_epoch` を増やす（印のあるセッションは必ず新しいログインから始まる。印を先に読んで
    から行を照合する順は、これを前提にしている）。本人の変更は、確かめたときの `auth_epoch` と
    `disabled_at IS NULL` を `UPDATE` の条件に入れ、同じ `UPDATE` で印を外す。`AuthState` の
    判定の読み手は `user_auth_state` と、印を付ける口を持つ `users_router`（まだ無いときだけ）が
    入れる。どちらも使わずに印を付けるなら `with_password_change_reader` を足す。
    ルートを足したときは、テンプレートの `rest/tests.rs` の
    `a_pending_password_change_is_refused_on_every_route_but_the_named_ones` がソースから
    拾って確かめる。
  - **デスクトップ（Tauri）で印のあるセッションを通すのは、`auth_check`・`auth_identity`・
    `auth_resolve`・`auth_change_password`・`auth_logout` だけ。** セッションを確かめる入口
    （`current_session`・`current_session_at`・`authorized_session` と、その上の
    `require_role`・`require_role_with_permissions`・`require_permission`・`require_config`・
    `session_permissions`）は、印のあるセッションを `BantoError::Forbidden` で断る（監査の
    `denied` は作らない）。通す口は `session_allowing_password_change`（`auth_check`・
    `auth_change_password`）・`displayed_session`（`auth_identity`）・`resolve_body`
    （`auth_resolve`）で、`Gated::allowing_password_change` を呼ぶのはこの 3 つだけ。
    ログアウトはセッションを確かめない。印は `read_session_source` がアカウントの行より先に
    読む（順を入れ替えない）。ログイン不要モードのセッションには印が無い。画面への
    知らせ（`banto://event`。`forward_events`）も `current_session` を通し、セッションが無い間・
    印のある間は届けない（後からも送らない）。コマンドを足した
    ときは、`src-tauri/src/tests.rs` の
    `a_pending_password_change_is_refused_by_every_command_but_the_named_ones` が
    `generate_handler!` の一覧から拾って確かめ、通す口や呼び手を増やすと
    `only_the_named_functions_take_a_session_with_a_pending_password_change` が落ちる。
  - **印のある人の画面の入口は `routes/(app)/+layout.ts` の load で専用の画面（`routes/password-change`）へ送る。**
    設定などを読む前に送り、`(app)` の外でアカウントのセッションを使うルート（`panel/[id]`）は自分で中身を出さない。
  - **アクセスの判断に同期の `verify`/`identity_for` を使わない。**
    `authenticate`（`require_auth`）を通す。`require_auth` の外にあるルート
    （`check`/`identity`/`change-password`）は、クレートの中の `authenticate_gated`・
    `authorize_gated` を自分で呼ぶ。
  - **実アカウントの REST `AuthState` は `SessionValidation::Lookup` で組み立てる**
    （`user_auth_state`）。`SessionValidation` はコンストラクタの必須引数で既定値は
    無い。`DisabledNoRevocation` はアカウントの保存先を持たないテスト・公開閲覧専用
    サーバ以外で使わない。照合付きの状態で「作ってそのままログイン」させる経路は
    `issue_account_token` を使う（世代を持たないトークンは拒否される）。
  - **Tauri のウィンドウのセッションは `DesktopSession` の enum で持つ**
    （`Account` / `AuthDisabledLocal`）。読むのは `current_session` だけで、合成
    セッションを `id` などの値で見分けない。
  - 保存先が答えられないときは要求を失敗させる。失効も素通りもさせない。
  - **参加のセッションの読み替え（[ADR-0042](adr/0042-shared-identity-assertion.md) 決定 §6・§7、Issue #1195 段 B3）。**
    複数のアプリで利用者を共有する構成の、参加のアプリの `AuthState`（`SessionValidation::External`。
    `banto_server::identity::JoinerRole::auth_state` で組み立てる。feature `identity`）のセッションに**かぎり**、
    上の 2 つをこう読み替える。自前のアカウントのセッション（`Lookup`）は変えない。
    - 「要求ごとにアカウントと照合する」は「**60 秒以内に発行元と照合する**」になる。セッションは `users` の行ではなく、
      発行元が署名した最後の証明に結び付く。見直しの時期・間・上限は `banto_identity::RefreshPolicy` の 1 か所で、
      結果は応答を**受けた時刻**に、待った後のトークンの状態へ当てはめる。同じセッションの見直しは同時に 1 本で、
      見直しの時期に来たほかの要求は、その**結果を待って**同じ結果で判断する（結果が出る前に、古い権限で通さない）。
    - 「保存先が答えられないとき」は、見直しの結果の 4 通りに置き換える: ①確かめられた新しい証明 → ロール・権限を
      入れ替える。②発行元がはっきり失効と答えた（200 と `result:"revoked"` と、知っている `reason` だけ）→ セッションを切る。
      ③**発行元に届かない**（接続できない・時間切れ）→ **最後の証明のまま通す**。上限は、通常のセッションは
      セッションの期限、「保持」は最後に成功した見直しから 24 時間で、過ぎたら切る。④**応答は来たが確かめられない**
      （401・200 でない状態・読めない本文・署名や `aud`・`nonce` の合わない証明）→ **その要求を失敗させる**。
      権限は更新せず、セッションは切らず、運用に知らせる（`JoinerAlertSink`。既定は標準エラー）。開いている
      SSE の再確認が ④ になったら、認可の条件の無い流れも**閉じる**（保存先の一時的なエラーとは扱わない）。
    - **素通りさせるのは ③ だけ。④ を ③ に混ぜない**（偽の応答や取り違えを通す穴になる）。通信の口
      （`IssuerTransport`）が `Unreachable` を返してよいのは、接続できない・時間切れのときだけ。復旧の判断
      （見直しの時刻を進める）は、確かめられた応答でだけ行う。
    - 新しいログインは、③ も ④ も 503。**自分の利用者の表へ戻ることは決してしない**。ログインの失敗の上限
      （`RateLimitPolicy`）は、発行元へ中継する前に掛ける（上の「重い検証の前にスロットルする」と同じ順）。
    - **画面へ伝えるのは、③ か ④ かの区別と固定の文言だけ**（段 B5a）: ログインの 503 の `kind`
      （`identity_unreachable`・`identity_unverified`）、`GET /api/auth/identity` の `identityLink`（③ の間
      `unreachable`。④ は 200 にせず、この口は 503 と `identity_unverified`）。発行元の状態・理由・宛先・証明は
      本文に出さない（理由は運用への知らせに出す）。資格なしで読める `GET /api/auth/status` に出す利用者の
      管理先は、アプリが `JoinerConfig::user_management` に明示的に書いた表示名と人向けの URL だけで、`iss`・
      `aud`・通信の宛先・資格からは作らない。
    - 束ね（証明）を持たないアカウントのトークンは断る。証明・`nonce`・パスワードは、ログ・知らせ・`Debug` に出さない。
- **アプリ独自の SSE は `SseContext` ＋ `sse_response` を使う（Issue #935、
  [sse-stream-design](design/sse-stream-design.md)、[レシピ](recipes/app-sse-stream.md)）。**
  `/api/events` 以外の長い配信（現在値など）を、自前の `Sse` で組まない。確かめ直し（失効したセッションを
  15 秒ごとに閉じる、ADR-0014）・停止の知らせ・keepalive・接続数の規則が配信ごとに分かれるのを避けるため、
  規則は `banto_server::sse` の 1 か所にあり、アプリは `SseContext`（`require_auth` の内側でだけ取り出せる）を受けて
  `sse_response` に流れを渡すだけにする。レビューで担保する規約:
  - **`require_auth` の内側に置く。** 外では `SseContext` が 500 を返す（token を確かめないまま開かない）。
  - **権限で守る配信は、層の `PermissionGuard` と `context.require_permission(..)`（細かい条件は `reauthorize_with`）を組で付ける。**
    層は開く 1 回しか見ないので、`require_permission` が無いと、権限を外しても開いている配信が続く。付け忘れは
    `verify-architecture` の規則 8 が、同じファイルのハンドラーに限って検出する。
  - **確かめられなければ閉じる**（条件を付けた配信は、セッション・権限の確かめ直しが失敗・時間切れなら閉じる。
    条件の無い配信と `/api/events` は #230 のまま閉じない）。権限が外れてから閉じるまでは最大 20 秒。
  - **値を作る側が周期ごとに送り、値に作った印を入れる。** 土台は値を送り直さない（作る側が止まったことを隠さないため）。
    読み口は `createSseStream` を使い、`onSessionChange`・`onForbidden` で表示中の値を消す。
  - **1 画面 1 本**にまとめ、種類は `event:` の名前で分ける。「接続 n 台」は既定で数えず、`/api/events` を開かない画面の
    1 本だけ `counted_as_client()` で数える。

## 7. `{@html}` は自前生成の全エスケープ済み出力のみ [機械検査済み: 使用箇所の許可リスト]

`{@html}` の使用は最小限に留め、**自前で生成・全エスケープした安全な文字列**に
限る。現状の2箇所:

- `report/src/ReportView.svelte`: 自前エンジン `renderHtml` の出力のみ。
  `html.ts` は全 text/attribute を例外なくエスケープし、`javascript:` src も
  ブロック（「no 'trusted' string anywhere in this module」）。
- `settings/ConnectivitySection.svelte`: `qrcode` クレート生成の SVG（LAN 接続 QR と、到達確認の URL の QR。後者も `LanReachCheckPanel.svelte` へ渡す snippet としてこのファイルで描く — Issue #219 PR-C3。
  settings-split で `settings/+page.svelte` から移動、choiapp-feedback-2026-09 §3.1）。

外部由来・未エスケープの文字列を `{@html}` に流さない。

## 8. Svelte 5 runes の落とし穴

`@banto/*` のコンポーネントで踏みやすい罠。`AttachmentsPanel.svelte` が実例:

- **`$effect` は意図した依存だけを追い、副作用は `untrack` で囲う。** effect 内で
  読み書きする state がトラッキング対象に入ると `effect_update_depth_exceeded`
  （無限ループ）になる。reload 系の同期プレフィックスは `untrack()` で囲む。
- **object URL は所有者が revoke する。** `createObjectURL` した URL は reload /
  teardown / download の `finally` で必ず revoke（`attachmentsAdmin.ts`:
  「Callers own the returned URL's lifetime」）。
- **非同期レースは要求の所有者で無効化する。** admin-core と、admin-core を import できるアプリは
  `createRequestOwner`（`request.svelte.ts`、shared-primitives-upstream-plan §3.1）を使う:
  失効した要求の結果・エラーを反映しない、旧要求の `finally` で新要求の busy を解かない、一時資源は
  `hold` して成功・失敗・失効のどの経路でも一度だけ解放し、採用したものは `adopt` で移す。
  admin-core を import できないパッケージ（§4）は同じ契約を内部に持ち、契約の表
  （`packages/admin-core/tests/contracts/request-owner.json`）を自分のテストで流す。
  `AttachmentsPanel.svelte` の `++loadToken`（superseded な結果を破棄して URL を revoke）は
  この契約の手書きの実例で、置き換えない。

## 9. テーマトークンのみ・生値は theme に集約 [機械検査済み: packages の色値、packages と admin-template の文字サイズ・枠線幅]

UI CSS は `var(--banto-*)` トークンのみを使い、色・寸法の**生値をコンポーネントに
書かない**。生値の集約先は `packages/theme/src/css/banto.css`。glass プリセットは
`backdrop-filter: var(--banto-backdrop, none)` のようにオプトインで効かせる
（visual-refresh-design.md）。

**`backdrop-filter` は `-webkit-` を先、無印を後ろに書く**（rule `backdrop-filter-order`。判定は
`scripts/lib/backdrop-filter-order.mjs`、例は `scripts/backdrop-filter-order.test.mjs`）。逆の順だと、本番ビルドの圧縮
（lightningcss）が無印を捨て、Chromium・Firefox でぼかしが消える（dev では出ない）。無印だけでもよい（圧縮が
`-webkit-` を足す）。ぼかした要素は中の `position: fixed` の基準になるので、中でモーダルを開ける器
（`SurfaceCard`・`OverlayPanel`・ドックの面と窓）は `:has([aria-modal='true']:not([popover]))` の間だけ
`backdrop-filter: none` にする。画面の座標に置くメニューは `Menu` の `openAt()`（最上位の層）を使う。

適用範囲の注記: 機械検査（rule 5 raw-colors）が
走査するのは `packages/` のみ。app 層（`apps/admin-template/src`）の生値は
**正当化コメント付きの意図的例外としてのみ**許容する（login のブランド面・
設定の QR コードの白地（暗い配色でも読み取れるよう固定）等が既存例。理由コメント無しの生値は書かない）。

**寸法**とは、余白・文字サイズ・枠線幅の段階のこと。トークンは `--banto-space-1`〜`-8`・
`--banto-font-size-xs`/`sm`/`md`/`base`/`lg`/`xl`/`2xl`/`3xl`（12 / 13 / 14 / 14 / 16 / 20 / 28 / 48px。最小 12px。#557）・`--banto-border-width`/`-strong`（値と丸めの規則は
[theme-dimension-tokens.md](design/theme-dimension-tokens.md) §5.2）。本文の文字サイズは root の `1rem` を
継承する。本文の大きさを明示するときだけ `--banto-font-size-base`（`1rem`）を使い、生の `font-size: 1rem` は書かない。次は「寸法」に含めず、トークンにしなくてよい（理由コメントも不要）:

- `0`、`em` 単位の値（文脈相対。アイコンと文字の間隔など）、`1px` 未満の調整やヘアラインのオフセット
  （`-1px` の margin など）、`calc()` の中で部品の形から導く値。
- 部品の形（幅・高さ・列幅・アイコンの大きさ）。部品ごとのローカルなカスタムプロパティか、2 つ以上の
  部品・アプリが共有するときだけ用途名のトークン（既存の `--banto-shell-*` のような）にする。
- `3px`・`4px` の縁（左端の強調バーなど）。部品の形として扱う。

**文字サイズと枠線幅は機械検査で守る**（rule `raw-dimensions`、theme-dimension-tokens.md §7 D8）。
`packages/*/src` と `apps/admin-template/src` の `.svelte` の `<style>` と `.css` で、`font-size`・`font` と
`border`・`border-*`（`-width` を含む）・`outline`・`outline-width` の値に生の絶対値（`px`・`rem`・`pt`・`mm`・
`vw` など、`small`・`thin` などのキーワード）があると落ちる。許可するのは `0`・`none`・`inherit` などのキーワード、
`em`・`%` などの相対値、`var(--banto-*)`（フォールバック込み）、`--banto-*` を使う `calc()`/`min()`/`max()`/`clamp()`、
`border` 系の `3px`・`4px`（上の強調の縁。`outline` には効かない）。`border-radius`・`border-color`・`border-style`・
`border-collapse`・`outline-offset` などの幅でないプロパティと、余白（誤検知が多いので見ない）・部品の形
（`width`・`height`。1px の区切り線の `height` を含む）は対象外。判定は `scripts/lib/raw-dimensions.mjs`、
例はそのテスト `scripts/raw-dimensions.test.mjs`。属性（SVG の `font-size="…"`）・`style` 属性・`style:` ディレクティブ・
Tailwind のクラスは見ないので、そこはレビューで守る。

例外の書き方: 部品の形などで段に入れない値は、(1) その行か宣言の直前に理由のコメントを書き、(2)
`scripts/verify-architecture.mjs` の `RAW_DIMENSION_ALLOWLIST` に「ファイル → 許す値」を理由つきで足す（rule 5 の
`RAW_COLOR_ALLOWLIST` と同じ方式）。許可リストは小さく保つ。許した値がファイルから無くなると「もう使われていない」
として落ちるので、そのときは項目を外す。現在の項目は印刷 CSS（`@banto/report` の `print.css`。テーマ非依存の
`11pt`・`1px`）と、display プリセットだけが置く `/monitor` の壁掛け時刻（`clamp(3rem, 12vw, 7rem)`）の 2 つ。

## 10. 3-way provider 分岐 + demo は明示拒否

環境分岐は `tauri` / `server` / `demo` の3種を `getBantoMode()` で判定し、
**provider 層（`*Admin.ts` / setup）に閉じる**。UI コンポーネントは環境分岐を
持たない。demo モードの扱いは次のとおり（#712）:

- 業務のリソース（items など）は demo で InMemory の `DataProvider` を使ってよい。
- 管理系は既定で `demoModeMessage()`（`lib/banto/clientText.ts`）で明示拒否する（ブラウザ単体で backend 機能を使わせない）。
  例外は**ユーザー一覧と監査ログの読み取りだけ**で、demo 専用の固定の見本データ（`providers/demoUsers.ts`・
  `providers/demoAuditLog.ts`）を返す。**書き込みは `demoModeMessage()` で明示拒否のまま**。
  バックアップ・システム設定・添付・CSV 取り込みも拒否のまま。
- 画面は環境を見ない。「見本である旨の注意書き」を出すかは provider が返す（`isUsersAdminWritable()` など）。

一部操作のモード制限（download/upload は server 限定、folder は tauri 限定 等）も provider 層で表現。

LAN 閲覧公開（#189）の `publicViewer` は**4番目のモードではない**。これは
`server` モードの中で「ログイン済みか、合成 viewer セッションか」を区別する
**session 層の状態**（発行元が返す `identity.kind === 'publicViewer'`）であり、provider の
選択には影響しない（grant の種類は provider のモードではない） — 公開閲覧端末も通常の http provider が bearer トークンで
既存 API を叩く（[ADR-0012](adr/0012-lan-public-viewer-synthetic-session.md)
案B の不採用理由）。
通常アカウントも `public` という username を持てるため、identity の id・name・role
から合成セッションを推測しない。属性がない provider は通常セッションとして扱う。

## 11. マイグレーションの流儀

- 連番ファイル名（`0001_items.sql` … `0009_items_updated_at_index.sql`）を `sqlx::migrate!`
  で埋め込み実行。V2「PostgreSQL アプリ全体対応」以降、方言ごとに2系統に分岐:
  `apps/admin-template/core/migrations-sqlite/`（従来の DDL を後方互換のため
  byte 等価で維持）と `.../migrations-postgres/`（同一スキーマの Postgres 厳密
  型版: `BIGINT GENERATED BY DEFAULT AS IDENTITY` / `BOOLEAN` / TEXT 時刻列は
  `now()::text` 既定 等）。`db::run_migrations` が接続のバックエンドで振り分け。
  **2系統のファイル名/連番の対称は `verify-architecture.mjs` rule 11 が CI で
  捕捉する**（[ADR-0008](adr/0008-machine-check-stop-gate.md)。PG CI は smoke のみで
  各 `sqlx::migrate!` はディレクトリ独立のため、片系統だけ足すと静かに欠落する。
  同名ペア内の型差は上記の意図的分岐でレビュー担保）。
- **リリース済みの migration は追記のみ**（本文・コメントとも 1 バイトも変えない。
  削除・改名もしない）。SQLx は適用した migration の本文をコメント込みで checksum
  して DB に記録し、起動時に照合するため、書き換えるとその版以前に作った DB が
  `VersionMismatch(<version>)` で起動しなくなる。変更は新しい連番で足す。
  **HEAD から辿れる最新の `v*` タグに含まれる `migrations*/` 配下のファイルが
  作業ツリーで不変なことは `pnpm verify:migrations`
  （`scripts/verify-migrations-frozen.mjs`）が CI で捕捉する**（#312 で docs の
  移動に伴いコメント内のパスを書き換えて起きかけた事故の再発防止）。
  - **例外（1 回だけ）: v8.0.0 の基準の作り直し**（[ADR-0034](adr/0034-owner-identity-builtin-admin.md) 決定 §9）。
    v8.0.0 は互換不要で DB を作り直すので、`0003_users.sql`・`0005_audit_log.sql` を両方言で書き換え、
    `0014_ui_settings.sql` を足す。v7.11.0 以前の DB は `VersionMismatch` で止まるのが狙いで、明示のエラーに
    写して断る（読まない・移行しない）。`pnpm verify:migrations` には、タグ `v7.11.0` と比べるときに
    この 4 ファイルだけを許す今回かぎりの許可を置く。**v8.0.0 のタグの後は、また追記のみ**。
- **テーブル定義はアプリが所有**。`banto-attachments` は自前マイグレーションを
  持たず、テスト内の `CREATE TABLE` を `0006_attachments.sql` と同期させる
  （「MUST be kept in sync」）。
  設定の下書き（Issue #938）の 4 表（`0016_config_drafts.sql`）も同じで、`banto-admin-services` と
  `banto-server` の試験が写しを持つ。こちらは写しが 3 つ（両方言）あるので、
  `verify:architecture` の `config-drafts-ddl-copies` が本物と突き合わせる。
- リストア検証（`REQUIRED_TABLES`）は Banto 基盤が所有する `settings` / `users` /
  `audit_log` / `ui_settings` の**テーブル存在のみ**確認し、列は見ない（粗いが安価な「Banto の
  DB か」判定）。派生アプリが差し替え・削除する `items` 等のドメインテーブルは
  必須にしない。
- **リストアの候補は migration の履歴でも確かめる**（[ADR-0034](adr/0034-owner-identity-builtin-admin.md) 決定 §9）。
  候補の `_sqlx_migrations` を読み取り専用で読み、(a) 失敗した行が無い、(b) 各行の版がこのアプリの migration にあり
  checksum が一致する、(c) 基準（`0001`〜`0014`、`db::BASELINE_MIGRATION_VERSION`）が全部適用済み、を見る。
  基準より後の未適用は許す。見るのは予約のときと、起動時の適用の直前（入れ替えの前）の 2 回。
  版と checksum の一覧（`MigrationManifest`）は**配線の層が渡す**（`db::sqlite_migration_manifest()` を
  `BackupService::with_migrations` と `apply_pending_restore_at_startup` へ。サービス層は migration を持たない）。
  渡していない `BackupService` は予約を断る。派生アプリが自分の migration を足すときは、同じ `migrations-sqlite/` に
  置けば一覧に入る。
- **migration の組は 1 つの DB に 1 つ**（Issue #1195 の段 B6b、[ADR-0042](adr/0042-shared-identity-assertion.md)）。
  アプリが流す組は `db::MIGRATION_SET`（型 `db::MigrationSet`。既定は今の組 `Standard`）で、ソースの 1 行で選ぶ
  （feature・環境変数・scaffold のオプションでは選ばない）。基準版（`MigrationSet::baseline_version`）と必須の表
  （`MigrationSet::required_tables`）は組ごとに持ち、`MigrationSet::sqlite_manifest` が `MigrationManifest` に入れて渡す
  （`MigrationManifest::with_required_tables`。渡さなければ今の組の 4 表）。組を足すときは、両方言のディレクトリと
  一緒に variant を足す（`sqlx::migrate!` はコンパイルのときにディレクトリを読むので、ディレクトリより先には足せない）。
  **既にある DB を別の組へ移すことはしない**。起動時のリストアの適用は、既にある復元先の DB の `_sqlx_migrations` を
  読み取り専用で読み、適用済みの行（版と checksum）に選んだ組の**基準版までの** migration と同じものが 1 つも無ければ、
  別の組の DB として**適用を断る**（`StartupRestoreError::NotApplied`。DB・添付・予約は変えない。そのあとの通常の
  migration が起動を止める）。基準版より後の行は証拠にしない（派生アプリが 2 つの組のアプリに同じ migration を足しても、
  その 1 行で別の組の DB を置き換えない）。DB が無い・SQLite が使える DB でないと答えた（`SQLITE_NOTADB`・
  `SQLITE_CORRUPT`）・履歴が無い・基準の行が 1 つでも同じ（同じ組の別の版）ときは今までどおり適用する。それ以外で履歴を
  読めなかったとき（`SQLITE_BUSY`・`SQLITE_LOCKED`・入出力・権限など）は組が分からないので、**今回は適用しない**
  （`NotApplied`。予約は残し、次の起動で確かめ直す）。
- **土台の表は 2 つの組にある。変えるときは両方の組に足す**（Issue #1195 の段 B6c、
  [ADR-0042](adr/0042-shared-identity-assertion.md)）。組は 2 つ: 従来の組 `MigrationSet::Standard`
  （`migrations-sqlite/`・`migrations-postgres/`）と、利用者をほかのアプリ（発行元）に任せる参加のアプリ向けの、
  土台だけの組 `MigrationSet::Joiner`（`migrations-joiner-sqlite/`・`migrations-joiner-postgres/`。`users` が無い。
  0001 からの別の連番で、基準版は `JOINER_BASELINE_MIGRATION_VERSION`、必須の表は settings・audit_log・ui_settings）。
  土台の表（settings・audit_log・ui_settings・message_overrides・message_languages・trash・attachments・設定の下書きの 4 表）の定義は両方の組にある。
  **列や索引を足すときは、両方の組に、それぞれの新しい連番で足す**（どちらも追記のみ。連番は揃えない）。
  `verify:architecture` の `foundation-tables-two-sets` が、migration を順に流した結果の「同じ名前の表・列・制約・
  索引」の定義と列の並びを方言ごとに突き合わせる（判定は `scripts/lib/migration-sets.mjs`）。比べる表は、
  同じファイルの一覧（必須の土台の表 `REQUIRED_FOUNDATION_TABLES` ＋有効な任意の機能の表
  `OPTIONAL_FOUNDATION_TABLES`）で決め、その表が**両方の組に**あること・参加の組にそれ以外の表が無いことも
  確かめる（土台の表を足すときは、この一覧にも足す）。例外は、参加の組を選んだ派生アプリが基準版の後に足した
  業務の表で、同じファイルの `JOINER_APP_TABLES`（テンプレートでは空）に名前を書いたものだけを許す（段 B6e。
  手順は [recipes/join-shared-identity.md](recipes/join-shared-identity.md)）。意図した違いは
  `ui_settings` の持ち主の列だけで（従来の組は `users(id)` を指す `user_id`、参加の組は `account_uid`）、同じファイルの
  `INTENDED_DIFFERENCES` に書く。同じ検査が、**2 つの組に同じ版・同じ中身のファイルが、どちらかの組の基準の範囲に無い**ことも確かめる
  （上の「別の組の DB」の見分けは、基準版までの版と checksum の一致に依る）。版がどちらかの組の基準版以下の
  一致は断り、**両方の**基準版より後の一致（派生アプリが両方の組に足した同じ業務の migration）だけを許す。
  クレートの試験（`joiner_set_tests`）も同じ規則で、基準版は `db.rs` の定数から読む（読めなければ全部の版を比べる）。方言の対称（rule 11）と凍結
  （`pnpm verify:migrations`）は参加の組も対象。`pnpm scaffold` は、添付・設定の下書きを外すとき両方の組と、
  上の一覧から外す。
  参加の組は**新しい DB だけ**が対象で、`auth.disabled=true`・`auth.disabled_role=admin` で始まる（`users` を読まない
  固定の値）。`users` を持たない組（`MigrationSet::has_local_users` が `false`）では、起動の検査 `startup::check` と
  復元の候補の検証は、ログイン不要・ログインが要るの両方のモードで `users` を読まない（`check_startup`・`has_admin` を
  呼ばず、`Startup.users` は `None`）。`auth.disabled*` の必須の検査と `banto-serve` の公開の条件は組によらず同じ。
  認証のモードの保存は、配線が `SettingsService::without_local_accounts()` を使う（`has_admin` の代わりの確かめは
  配線がする）。
- **バックアップは添付の実体も運ぶ**（Issue #1162、[design/backup-attachments-design.md](design/backup-attachments-design.md)）。
  バックアップのファイルにだけ表 `banto_backup_attachment_files` を足す（migration ではない。アプリの DB には無く、
  リストアの適用で消す）。`BackupService` は `banto-attachments` に依存せず（§2・§4）、添付フォルダは**配線の層が渡す**
  （`startup::sqlite_attachments_dir` を `BackupService::with_attachments_dir` と
  `apply_pending_restore_at_startup_with_attachments` へ。`with_migrations` と同じ形）。渡さない配線では DB だけの
  バックアップになり、添付を 1 件以上含むバックアップのリストアは断る。リストアは添付フォルダを丸ごと入れ替えるので、
  DB と同じフォルダに自分以外の SQLite ファイルがあれば断る（添付フォルダを共有する DB の添付は id では見分けられない）。
  今の DB の行が指さないものは消さずに `attachments.pre-restore-<日時>` へ移す（移せなければ断る）。
  進行の印（`restore-in-progress`）は rename で置き換え、空・壊れた印は「不明」として何も消さない。入れ替えを元に戻せなかったときは
  `StartupRestoreError::Unrecovered` で、**両方の入口が起動を止める**（§1）。この表が無いファイル（それより前の版のバックアップ）は受け付け、DB だけを戻して添付フォルダに触らない。
- **初回の seed は「seed 済みの印」で 1 回だけ**（ADR-0034 決定 §5）。`first_boot::seed_first_boot_settings` は
  `settings` の `first_boot.seeded` が無いときだけ `FIRST_BOOT_SETTINGS` を書き、同じトランザクションで印を書く
  （一覧が空でも印は書く）。migration が先に入れた行があっても書き、同じキーは seed の値が勝つ。
  起動の順序は「予約されたリストアの適用 → migration → seed → 設定の読み取り」。
- 検証で開いた接続は全パスで `conn.close()`（Windows のファイルロック残り対策）。

## 12. doc コメントは仕様節を参照する

モジュール冒頭と個別の設計判断で仕様節を引き、設計の「なぜ」を仕様に紐付ける
文化を維持する。新モジュールも冒頭で該当仕様節を引く（参照ファイル数は
`rg -l 'spec §|spec M'` で測る。2026-08 時点で Rust 約40 / TS+Svelte 約159）。

**参照の文法**（接頭辞と参照先の対応）。文書を統合・移動・改名する前に、被参照を
**パス形式（`docs/xxx.md`）とラベル/節番号形式（`spec §N` 等）の両方**で `rg`
して数えること（片形式のみの計測は誤判定の実績あり、maintenance-review-2026-08 §2.1）:

| 表記 | 参照先 |
| --- | --- |
| `spec §N` | `ui-framework-spec.md` の §N（**この表記は ui-framework-spec 限定**） |
| `roadmap MN` / `spec MN` | `roadmap.md` の MN 節（M10 以降の実体は roadmap。spec §15 は初期案 M0〜M9 のみ。新規は `roadmap MN` 表記を推奨） |
| `<文書名> §N` / `<文書名> <節ラベル>` | `docs/design/<文書名>.md` または `docs/reviews/<文書名>.md` の該当節（例 `attachments-plan §3.7`・`session-controller-design §5.2`・`display-preset-plan D1-c`・`choiapp-feedback-2026-09 §3.2`）。文書名はファイル名の拡張子抜きで、配置ディレクトリが変わっても表記は変わらない |
| `conventions §N` | 本書の §N（節番号は不変に保つ） |
| `M-review YYYY-MM §N` | `docs/reviews/feature-review-YYYY-MM.md` の §N |
| `CR-N` / `AD-N` | `docs/reviews/maintainability-review-2026-07.md`（§4 と §7 追補） |
| `ADR-000N` | `adr/000N-*.md` |
| `Discussion #N` | GitHub Discussion（**出典メモ限定** — ADR の「関連」欄・レビュー文書の経緯注のみ可。コード・docs 本文の正規参照には使わない。本文は Discussion を読まずに自立していること。[ADR-0010](adr/0010-discussions-predecision-layer.md)） |

## 13. UI 文言はキー経由（Paraglide）で持つ [機械検査済み: app 層の生日本語リテラル] {#i18n-messages}

§9（色・寸法の生値は theme に集約）の**文言版**。UI に出すテキストは
`messages/{en,ja}.json` のキーに置き、コンポーネントは **Paraglide 経由**
（`import * as m from '#lib/paraglide/messages.js'` → `m['key']()`。`#lib` は
package.json の `imports` による subpath import で、拡張子が必須）で参照する。
生の文言（日本語リテラル等）をコンポーネントに直書きしない
（[ADR-0005](adr/0005-i18n-paraglide.md)）。

- **対象は app 層のみ**（`apps/admin-template/src`）。`@banto/*` パッケージは
  辞書も i18n 依存も `#lib` import も持たず（§5）、文言は**レイヤ①の
  `messages` props 経由**で注入された解決済み文字列として受け取る
  （レイヤ①注入方式、[ADR-0005](adr/0005-i18n-paraglide.md)）。パッケージに
  `messages/*.json` を置かない。
- base/source ロケールは英語（メッセージの真実源）、既定**表示**ロケールは
  日本語（`locale.ts` の custom-banto 戦略で視覚回帰ゼロ、ADR-0005）。
- ロケール解決・永続化は provider/設定層（`locale.ts`）に閉じる（§10）。
  UI コンポーネントはロケール分岐を持たない。
- ブランド名 "Banto" は翻訳しない。ロケール表示名（日本語 / English）は
  各言語のネイティブ名で持ち翻訳しない（両ロケールで同値のキー）。
- **書式には `formatLocale()`、切り替えには `switchLanguage()`**（#1266、
  [ADR-0044](adr/0044-runtime-message-overrides.md)「段階 4 で決めたこと（画面）」）。管理者が足した表示言語では、
  Paraglide の `getLocale()` はその言語の**補完用の言語**（`en`・`ja`）を返す。日付・数値・言語名の書式
  （`Intl.*`・`toLocaleString`）と日付入力の `locale` には `formatLocale()`（`#lib/banto/displayLanguage.js`）を渡す
  [機械検査済み: eslint が `getLocale()` をこの 3 か所へ渡す書き方を断る]。表示言語の切り替えは
  `switchLanguage(code)`（`#lib/banto/locale.js`）を呼ぶ。Paraglide の `setLocale()` は、追加した言語を知らず、
  補完用の言語と同じ標準の言語への切り替えでは何もしない。

現状の担保: `apps/admin-template/src` の `.svelte` と `.ts`（試験・生成物 `paraglide/`・辞書
`messages/*.json` を除く。見本データと検索語のファイルだけスクリプトに理由付きで許可）に
コメント外の日本語リテラルが無いことを
`verify:architecture`（rule `raw-jp-in-app`）が grep で検査する（§9 の
生色値検査と同型）。正当な例外はスクリプトの許可リストに理由付きで追加する。

**app 層は preset ごとに opt-out できる**（display-preset-plan.md D1-c、
Issue #190）: `apps/admin-template/package.json` の `banto.i18n` が
`"raw"`（既定は `"keys"` = 今日の挙動）のとき、単一言語アプリとして UI 文言を
直書きしてよい（キオスク／常設ダッシュボードのような display プリセット向け）。
`@banto/*` パッケージ側は無関係— レイヤ①の `messages` props 注入方式は不変。
`banto.i18n = "raw"` のときは `verify:architecture`（rule `raw-jp-in-app`）と
`scripts/check-i18n-nonempty.mjs` が**自身をスキップし、理由を出力**する
（`scripts/lib/i18n-mode.mjs` の `readI18nMode` を両者が共有）。
画面の文言の実行時の上書き（[ADR-0044](adr/0044-runtime-message-overrides.md)）の Vite プラグイン
（`apps/admin-template/vite/messageOverrides.ts`）も `"raw"` では何もしない
（差し替え口を入れず、画面は上書きを読まない。[recipes/message-overrides.md](recipes/message-overrides.md)）。

## 14. `.svelte.ts` ソース配布パッケージは dev optimizer から除外する [機械検査済み]

`@banto/*` はソース配布（`exports` が `./src/index.ts`、`.svelte.ts` を生で出荷。
[publishing.md](publishing.md) / [ADR-0007](adr/0007-derived-app-dev-optimizer-exclude.md)）。
派生アプリでは node_modules 実体になり、Vite dev の依存オプティマイザが `.svelte.ts` を
preprocess せず `svelte.compileModule` に渡して `import type` 等で 500 になる（issue #150）。

不変条件: **`.svelte.ts` を `src/` にソース配布する `@banto/*` パッケージのうち
`apps/admin-template` が依存するものは、`apps/admin-template/vite.config.ts` の
`optimizeDeps.exclude` に必ず列挙する**（新規追加時も同期）。`.svelte` コンポーネント
のみのパッケージ（charts/attachments/report）は preprocess 経路を通るため対象外。`@banto/ui` は
`createToastStore()`（`toast.svelte.ts`、#220 段階 2c）を持つので**対象**（トーストを使わない派生アプリでも、
`@banto/ui` を足すなら exclude に加える）。
`verify:architecture`（rule `optimizedeps-svelte-source`）が「admin-template が依存し
`.svelte.ts` を持つ `@banto/*`」と exclude リストの一致を機械検査する。
外部利用 fixture（`fixtures/external-consumer/`、#271）も同じ集合を dependencies・
`+page.svelte` の import・exclude に持つ（rule `external-consumer-fixture`。`crates/*` の
全 crate が fixture の Rust 側の Git 依存にあることも同じ rule が検査する）。新しい
`.svelte.ts` 同梱パッケージ・公開 crate を足したら fixture にも足す。

---

## プロセス（別ドキュメントに既出）

- **実施プロセス**（司令塔設計 → タスク分割 → モデル委譲 → 検証 → PR + CI ゲート）:
  [roadmap.md §7](roadmap.md#7-実施プロセス)。
- **機能追加チェックリスト**（4条件判定 / 削除手順明文化 / 逆依存禁止 /
  両経路対称 / admin は 403 + UI 非表示の両方をテスト）:
  [template-scope.md §6](template-scope.md#6-今後の運用ルールと宿題)。
- **拡張の提供形態**（パッケージ + 削除可能デモ + レシピ、runtime プラグイン機構は
  作らない）: [template-scope.md §3.1](template-scope.md#31-今後の機能拡張の提供形態2026-07-15-決定)。
- **配布**（git tag / `path:` 依存での消費）: [publishing.md](publishing.md)。
