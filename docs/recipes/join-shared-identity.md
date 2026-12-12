# レシピ: アプリを「参加のアプリ」に切り替える（利用者をほかのアプリと共有する）

> English: [join-shared-identity.en.md](join-shared-identity.en.md)

作成日: 2026-12-12（Issue #1195 の段 B6e。判断は
[ADR-0042](../adr/0042-shared-identity-assertion.md)、migration の規約は
[conventions §11](../conventions.md#11-マイグレーションの流儀)）

対象読者: **派生アプリの開発者・AI エージェント**。自前のアカウント（`users` の表）を持っていたアプリを、
利用者をほかのアプリ（**発行元**）に任せる**参加のアプリ**に切り替えるときの手順。
**テンプレートのアプリは参加の配線を持たない**（ADR-0042「オーナーの決定」3）。組み立てるのは派生アプリで、
このレシピは、そのときに DB・UI 設定・Tauri の配線で守ることを並べる。

用語: **発行元**＝利用者とパスワードを持ち、署名つきの証明を出すアプリ。**参加**＝証明を確かめて
セッションを作るアプリ（`banto-server` の feature `identity`、`banto_server::identity::JoinerRole`）。
`account_uid`＝発行元の `users.account_uid`（証明の `sub`。再利用されない）。

## 全体の流れ

1. migration の組を参加の組に替える（§1）。
2. **新しい DB** で始める。既存の DB は持ち越さない（§2）。
3. ログイン無しで起動し、発行元を確かめてから、発行元のログインに切り替える（§3）。
4. 個人の UI 設定を、確認済みの対応で移す（§4）。
5. Tauri の配線を書く（§5）。
6. 確かめる（§6）。

## 1. migration の組を参加の組に替える

参加のアプリの DB は、土台の表だけの組 `MigrationSet::Joiner` で作る（`users` の表が無い）。

- **組を写す**: `apps/<app>/core/migrations-joiner-sqlite/`・`migrations-joiner-postgres/` を、テンプレートから
  そのまま写す（この版のテンプレートをコピーしたアプリには既にある）。**写したファイルは書き換えない**。
- **`migrate!` の向き先を替える**: `core/src/db.rs` の 1 行
  `pub const MIGRATION_SET: MigrationSet = MigrationSet::Standard;` を `MigrationSet::Joiner` にする。
  起動・復元の検証・バックアップの manifest は、この定数から `sqlx::migrate!("./migrations-joiner-sqlite")`
  （PostgreSQL は `-postgres`）を選ぶ。`db.rs` を自分で書き直していて `sqlx::migrate!` を直接呼んでいる
  アプリは、その向き先を同じディレクトリに替える。**1 つの DB に流す組は 1 つだけ**（2 本の `migrate!` を
  同じ DB に当てない）。
- **業務の migration は、基準版の後に足す**: 参加の組の基準版は 6（`JOINER_BASELINE_MIGRATION_VERSION`。
  `0001_settings`〜`0006_config_drafts`）。アプリの業務の表は `0007_…` から、両方言に同じファイル名で足す
  （`pnpm scaffold` で添付・設定の下書きを外したアプリも、7 以上の番号で足す）。基準版までのファイルは、
  復元が「同じ組の DB か」を見分ける証拠なので、変えない・足さない。
  - 足した業務の表の名前を、`scripts/lib/migration-sets.mjs` の `JOINER_APP_TABLES` に書く（テンプレートでは空）。
    書かないと、`pnpm verify:architecture` の `foundation-tables-two-sets` が「土台の表ではない」で落ちる。
  - 参加の組の migration は、この検査が読める形（`CREATE TABLE`・`ALTER TABLE … ADD COLUMN`・
    `CREATE [UNIQUE] INDEX`・データの文）で書く。業務の表から `users` は参照できない（参加の DB に無い）。
    人を指す列は `account_uid`（TEXT）で持つ。
- **土台の表（settings・audit_log・ui_settings・attachments・設定の下書きの 4 表）を変えるときは、両方の組に
  足す**（従来の組と参加の組に、それぞれの新しい連番で）。一致の検査が見る表の一覧と、意図した違い
  （`ui_settings` の持ち主の列）は `scripts/lib/migration-sets.mjs` にある。土台の表は banto が持つので、
  派生アプリが自分で変えることは勧めない（banto の更新を取り込めなくなる）。
- **外すもの**（参加の DB に `users` と `items` が無いため、そのままでは動かない）:
  - デモの seed（`db.rs` の `seed_if_empty`。`items` の表が無い）。
  - アカウントの口: REST の `users_router` と `extra_auth_router`（パスワードの変更つき）。`GET /api/auth/status`
    は `banto_server::identity::joiner_auth_status_router` で立てる。Tauri の利用者・パスワードのコマンドと、
    利用者の画面も同じ。
  - `banto-serve create-admin`（ローカルのアカウントを作る口。参加のアプリには無い）。
  - `startup::check` が返す `Startup.users` は `None`。`with_builtin_admin_id` は呼ばない（組み込みの admin の行が
    無いので、ログイン無しのセッションの監査は `actor_id` が NULL、`actor_kind` が `local`）。

## 2. 既存の DB は持ち越さない

**参加のアプリは、参加の組の新しい DB で始める。従来の組の DB を参加の組へ変える口は無い**（banto は既存の DB の
移行も検出もしない）。

- 参加のビルドを従来の DB に向けて起動すると、migration の検査で止まる（履歴が食い違う）。
- **違う組の DB への復元は断られる**: 起動時の復元は、復元先の DB が選んだ組と違うと分かったら当てない
  （DB・添付・予約は変えず、理由を出す。そのあとの migration の検査が起動を止める）。バックアップの取り込みと
  復元の候補の検証も組ごとで、従来の組のバックアップは参加のアプリに取り込めない（逆も同じ）。
- 業務のデータは、アプリが自分の手順で新しい DB へ移す。監査を持ち越すなら、古い行の `actor_uid` を埋めてから
  `users` を手放す（「オーナーの決定」7。banto は既存の行を書き換えない）。
- 古い DB のファイルは消さずに保管する（§4 で使う）。

## 3. ログイン無しで始まり、発行元のログインに切り替える

**参加のアプリもログイン無しモードを持つ**。新しい DB は `auth.disabled=true`・`auth.disabled_role=admin` で
始まる（参加の組の `0004_auth_mode_defaults`。固定の値で、`users` は読まない）。この 2 つのキーは参加でも
必須で、無い DB は起動しない。grant とログイン無しモードは発行元を通らない。

発行元のログインに切り替える（`auth.disabled=false` を保存する）ときに守ること:

- **設定のサービスは `SettingsService::new(db).without_local_accounts()` で作る**（REST・Tauri・CLI の全部の
  経路で同じに）。既定のサービスは、ログインが要るモードへの保存で「管理者のアカウントがあるか」を `users` に
  聞くので、参加の DB では storage のエラーになる（黙っては通らない）。
- **保存の前に、配線が発行元を確かめる**: 発行元の設定（固定した鍵の一覧・`aud`・アプリの資格・通信の口）が
  あり、発行元から**確かめられる応答**が返ること。サービスは発行元を見られないので、この確かめはサービスには
  無い。確かめずに切り替えると、誰もログインできないアプリになる（`create-admin` に当たる逃げ道は無い）。
- **戻す手段を用意しておく**: 発行元の設定を誤ったまま切り替えたときのために、アプリを止めて
  `auth.disabled=true` へ戻す手順（DB に対する自分の CLI）を持つ。
- **ヘッドレス（`banto-serve` の形）**: ログイン無し×閲覧公開なしでは待ち受けない（従来と同じ規則。断るときの
  案内は「発行元のログインに切り替えるか、閲覧公開を有効にする」）。閲覧公開で入った人は viewer なので、
  画面からは切り替えられない。起動の前に、アプリの CLI（従来の `create-admin` の位置づけ。発行元を確かめ、
  `without_local_accounts()` のサービスで保存し、監査に 1 行残す）で切り替える。デスクトップ版は、ログイン無しの
  セッション（admin）が設定の画面から切り替えられる。

切り替えた後の再起動と、同じ組のバックアップの復元の検証は、`users` を読まずに通る
（`admin-template-core` の `joiner_set_tests` が確かめている）。

## 4. 個人の UI 設定（ドックの配置など）

参加のアプリでは、人の UI 設定の持ち主は **`sub:<account_uid>`**（`UiSettingsOwner::Subject`）。従来の
`acct:<users.id>` とは別の持ち主で、表の列も違う（従来の組は `user_id`、参加の組は `account_uid`）。

- REST（`banto-server` の `ui_settings_router`）は、渡した `AuthState` が参加の状態なら自分で `Subject` を作る。
  grant のセッションは `grant:<kind>`、デスクトップのログイン無しのセッションは `local` のまま。
- **従来の DB のまま参加に切り替えると、個人の UI 設定の保存は 500 になる**（表に `account_uid` の列が無い。
  読むと「無い」）。§2 のとおり、参加の組の新しい DB へ移す。

### 古い設定を移す（確認済みの対応だけ）

古い DB の `acct:<users.id>` の行を、新しい DB の `sub:<account_uid>` の行へ写す。**写すのは、旧アカウントと
発行元の `account_uid` の対応を確かめた人だけ**。

- **同じ名前だけでは引き継がない**。発行元の「tanaka」が、このアプリの旧アカウント「tanaka」と同じ人とは
  限らない（名前は使い回されることがあり、別の人の配置を渡すことになる）。対応は、運用の担当者が人ごとに
  確かめる（発行元の `users.account_uid` と、古い DB の `users.id`）。
- **対応が確かめられない旧設定は、別に保全する**: 古い DB のファイルを残しておけば、後から確かめられた分を
  同じ文で写せる（下の文は、既にある行を上書きしない）。

SQLite の例（アプリを止めて、新しい DB に対して `sqlite3` で流す。`old.sqlite3` は古い DB の写し）:

```sql
ATTACH DATABASE 'old.sqlite3' AS old;

-- 確かめた対応だけを入れる。1 人の account_uid に、旧アカウントは 1 つ。
CREATE TEMP TABLE ui_owner_map (
    old_user_id INTEGER PRIMARY KEY,
    account_uid TEXT NOT NULL UNIQUE
);
INSERT INTO ui_owner_map (old_user_id, account_uid) VALUES
    (2, '<発行元で確かめた account_uid>');

-- 確かめた人の行を写す。新しい DB に同じキーの行が既にあれば、そちらを残す。
INSERT INTO ui_settings (owner, key, value, revision, account_uid, updated_at)
SELECT 'sub:' || m.account_uid, s.key, s.value, s.revision, m.account_uid, s.updated_at
FROM old.ui_settings AS s
JOIN ui_owner_map AS m ON s.user_id = m.old_user_id
WHERE true
ON CONFLICT (owner, key) DO NOTHING;

-- 写していない（対応を確かめていない）人の行。古い DB に残る。
SELECT u.id, u.username, s.key
FROM old.ui_settings AS s
JOIN old.users AS u ON u.id = s.user_id
WHERE s.user_id NOT IN (SELECT old_user_id FROM ui_owner_map)
ORDER BY u.id, s.key;

DETACH DATABASE old;
```

- 表の CHECK（`owner = 'sub:' || account_uid`）が、持ち主と列の食い違いを断る。`acct:` で始まる持ち主は
  参加の DB に入らない。
- `local`・`grant:<kind>` の行（`user_id` が NULL）は人の行ではない。要るなら持ち主をそのままにして写せる
  （`account_uid` は入れない）。
- PostgreSQL には `ATTACH` が無い。古い DB の `ui_settings`（と `users` の `id`・`username`）を、新しい DB の
  作業用の表（例: `old_ui_settings`）に取り込んでから、同じ `INSERT … SELECT` を流し、作業用の表を消す。
- この手順は `joiner_set_tests` の
  `ui_settings_move_to_a_joiner_database_only_by_a_confirmed_mapping` が、本物の 2 つの組で確かめている。

### 発行元で消えた人の行

**発行元で利用者が消えても、参加のアプリの UI 設定の行は残る**（参加のアプリは発行元の削除を知らない。
`account_uid` は再利用されないので、ほかの人が読むことは無い）。消したいときは、自分の手順で流す:

```sql
DELETE FROM ui_settings WHERE owner = 'sub:<account_uid>';
```

## 5. Tauri の配線（派生アプリが書く）

テンプレートの `src-tauri` は参加の配線を持たず、`Startup.users` が `None` なら起動を断る。参加の
デスクトップ版は、派生アプリが自分で配線する。REST と同じ規則にする（conventions §1）。

- **UI 設定の持ち主**: **発行元が確かめたセッションの `sub`** で `UiSettingsOwner::Subject(<sub>)` を作る。
  **`sub` が無い・空のセッションは断る**（利用者の名前から作らない。`Local`・共用の持ち主へ落とさない。
  `Account` にもしない）。ログイン無しのセッションは `Local`、grant は種類。
- **権限と `identityLink` は、同じ時点の値で返す**: REST の `GET /api/auth/identity` は、1 つの応答の
  `permissions` と `identityLink` を、照合と同じロックの中で読んだ 1 組で返す。`AuthState::identity_link(token)`
  は**呼んだ時点**の値を返す（照合しない・無操作の期限を延ばさない）ので、照合の**後**に読んだつながりを、
  先に得た権限と 1 つの応答に混ぜると、間に入った見直し（復旧と権限の縮小）で「古い権限」と `verified` が
  並び、帯「利用者管理につながらないため…」が誤って消える。自分のコマンドで組み立てるときは、
  **つながりを先に読み、その後に照合して権限を得る**（ずれても「新しい権限」と古い `unreachable` の組に
  なるだけで、帯は次の読み取りで消える）。`identity_link` は認可の代わりにしない。
- **`request_timeout` を変えたら、画面の期限も合わせる**: 参加の `JoinerConfig::request_timeout`（既定 10 秒）を
  変えたアプリは、`createIdentityLinkMonitor` の `timeoutMs`（既定 50 秒）と、HTTP の provider の
  `identityLinkTimeoutMs`（既定 55 秒）を、`request_timeout × 4` に余裕を足した値にする（読み直しの間隔 60 秒より
  短く）。短すぎると、サーバーが返そうとしている結論を捨てて、帯が前の状態のまま残る。
- **設定のサービス**は §3 のとおり `without_local_accounts()`。**ログイン・identity のコマンド**は、REST と同じ
  `kind`・文言・`IdentityLink` を返す（`banto_server::identity` が定数と型を公開している）。
- 画面の部品（`@banto/ui` の `UserManagementNotice`・`IdentityLoginNotice`・`IdentityLinkBanner`、
  `@banto/admin-core` の `createIdentityLinkMonitor`）は、見本 `/ui-demo/joiner` を見て自分の画面に配線する。

## 6. 確かめ

- `cargo test -p <app>-core joiner_set`（参加の組の起動・切り替え後の再起動・復元の検証・UI 設定の移し方）。
- `pnpm verify:architecture`（`foundation-tables-two-sets`・方言の対称）と `pnpm verify:migrations`。
- 新しい DB での初回の起動（ログイン無し）→ 発行元のログインへの切り替え → 再起動 → 発行元の利用者でログイン。
- 発行元を止めた状態で、帯の表示（届かない）と、復旧後に消えることを確かめる。
- 2 人でログインして、UI 設定が人ごとに分かれること。発行元で名前を替えても配置が残ること。

## 今は入っていないこと

- 参加のセッションは、今は設定の下書きを編集できない（別の PR で直す）。
- `igen` を進める・鍵の作り直しの画面、無操作の期限を延ばさない identity の読み取りの REST の口。
