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
3. ログイン無しで起動し、発行元と「このアプリに管理者として入れること」を確かめてから、発行元のログインに
   切り替える（§3）。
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
  `0001_settings`〜`0006_config_drafts`）。その後の `0007_message_overrides`（v13.2.0）と
  `0008_message_languages`（Issue #1266 段階 4）も banto の表。
  アプリの業務の表は `0009_…` から、両方言に同じファイル名で足す
  （`pnpm scaffold` で添付・設定の下書きを外したアプリも、9 以上の番号で足す）。基準版までのファイルは、
  復元が「同じ組の DB か」を見分ける証拠なので、変えない・足さない。
  - v13.1.x までに業務の表を `0007_…` から足したアプリは、その番号を変えない。`0007_message_overrides.sql` のほうを、
    空いている次の番号に変えて両方言に入れる（[upgrading.md §4](../upgrading.md#4-db設定配布資産の移行)）。
    v13.2.0 で業務の表を `0008_…` から足したアプリも同じで、`0008_message_languages.sql` のほうを空いている番号にする。
  - 足した業務の表の名前を、`scripts/lib/migration-sets.mjs` の `JOINER_APP_TABLES` に書く（テンプレートでは空）。
    書かないと、`pnpm verify:architecture` の `foundation-tables-two-sets` が「土台の表ではない」で落ちる。
  - 参加の組の migration は、この検査が読める形（`CREATE TABLE`・`ALTER TABLE … ADD COLUMN`・
    `CREATE [UNIQUE] INDEX`・データの文）で書く。業務の表から `users` は参照できない（参加の DB に無い）。
    人を指す列は `account_uid`（TEXT）で持つ。
  - 従来の組も残していて、**両方の組に同じ業務の migration（同じ版・同じ中身）を足す**なら、版は**両方の**
    基準版より後にする（従来の組の基準版は 14。`BASELINE_MIGRATION_VERSION`）。どちらかの基準の範囲の版に同じ
    中身を置くと、復元が別の組の DB を「同じ組」と見るので、`pnpm verify:architecture` と `joiner_set` の試験が断る。
- **土台の表（settings・audit_log・ui_settings・message_overrides・message_languages・attachments・設定の下書きの 4 表）を変えるときは、両方の組に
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
- **運用の管理者の新規ログインを確認して保存する**（v13.0.0から）。参加アプリが起動するとき、
  ログインに使う同じ `JoinerRole` から `admin_login_probe(required_permissions, origin)` を作って保持する。
  必要な権限には、このアプリで認証方式を変更する操作が要求するものをすべて指定する。admin ロールだけで
  操作できるアプリは空のリストを渡す。権限のリストと監査の経路名（`"rest"`・`"tauri"`・`"cli"`）は配線側で決め、経路ごとに probe を保持する。
  参加側のログイン試行の上限は probe ごとに数える。発行元の上限も適用される。
- 切り替え操作の呼び手を認可した後、運用の管理者の発行元の利用者名・パスワードで
  `probe.require_login(&settings, &config, disabled_permissions, ip, username, password).await` を呼ぶ。
  発行元の署名を確かめ、このアプリの admin ロールと必要な権限がすべて揃った場合にだけ、設定を一括で保存する。
  発行元が届かない、資格を確認できない、管理の権限が足りない場合はログイン無しのまま。
  試しのセッションは画面に渡さず、パスワードと証明はログや監査に含めない。
  REST・Tauri・CLI に同じ保存処理を配線し、成功時の設定変更の監査と稼働中の認証状態への反映は呼び手が行う。
- probe のエラーは REST・Tauri・CLI で同じ区分を使う。標準の HTTP 対応では `Unauthorized` は 401、`Forbidden` は 403、
  試行上限を含む `BadRequest` は 400、到達不能・検証不能・混雑を含む `Other` は 500 になる。後者の詳細や再試行までの
  秒数は型から判別できないため、画面では該当する区分の失敗として扱い、文言を解析して理由を作らない。
- **発行元にログインできないときの復旧**。アプリを停止し、対象の DB を開くローカル復旧 CLI で
  `SettingsService::new(db).without_local_accounts()` を使う。発行元の資格は不要。
  1. `server_config()` で現在値を読み、`enabled=false` にして `set_server_config(&server)` で保存する。閲覧公開は有効にしない。
  2. 保存成功後に `auth_config()` で現在値を読み、`disabled=true` にして `set_auth_config(&auth)` で保存する。
     どちらかが失敗したらアプリを停止したまま原因を解消し、最初の手順から再試行する。汎用の `set`・`set_many` による直接書き込みは使わない。
- **ヘッドレス（`banto-serve` の形）**: ログイン無し×閲覧公開なしでは待ち受けない（従来と同じ規則。断るときの
  案内は「発行元のログインに切り替えるか、閲覧公開を有効にする」）。閲覧公開で入った人は viewer なので、
  画面からは切り替えられない。起動前にアプリの CLI で運用の管理者の利用者名とパスワードを受け取り、同じ
  `require_login` で保存し、設定の変更を監査に残す。デスクトップ版ではログイン無しのセッション（admin）が
  設定画面からこの操作を行える。

- **編集中の設定の下書きは、切り替えの前に反映するか、解除しておく**（設定の下書きを使うアプリ）: 下書きの
  編集中のロックの持ち主は、文字列の全体で比べる（従来のアカウントは `acct:<users.id>`、ログイン無しの
  セッションは `local`、参加のセッションは `sub:<account_uid>`）。切り替えた後の人は別の持ち主なので、
  **前の持ち主のロックは引き継がれない**（§2 でデータを移すときの旧 `acct:` のロックも同じ）。**下書きの本体は
  残る**。残ったロックは、解除の権限を持つ人が解除してから、編集を続ける。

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
- **セッション・権限・発行元との接続状態**は REST と同じ
  `AuthState::authenticate_external_with_link(token).await` で取得する（feature `identity`、v13.0.0から）。
  `Some(Ok(Some((session, permissions, link))))` ならその 3 つを応答に使う。猶予内の最初のタイムアウトでは
  最後の証明の権限と `unreachable`、復旧時には見直した権限と `verified` が一緒に返る。grant の接続状態は
  `None`。`Some(Ok(None))` は無効なセッション、`Some(Err(..))` は照合を断った結果。外側の `None` は
  外部認証を使わない構成を示し、そのときだけ通常の identity の経路に進む。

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
- 発行元を停止し、ログイン必須・LAN 有効・閲覧公開なしの保存済み設定から §3 のローカル復旧を行う。
  復旧後はログイン無しで LAN と閲覧公開が無効のまま、LAN から画面に接続できないことを確かめる。
- **切り替えの確かめの対照**: 発行元は応答するが、入れた利用者がこのアプリの admin でない（このアプリの管理の
  権限を外した・ロールがこのアプリの一覧に無い）とき、切り替えが**保存されない**こと（`auth.disabled` は `true`
  のまま。画面と CLI の両方で）。管理者で確かめたときだけ保存され、その人が新しくログインできること。
- 発行元を止めた状態で、帯の表示（届かない）と、復旧後に消えることを確かめる。向きは 2 つとも見る:
  **正常 → 初めてのタイムアウト**（その読み取りの応答で帯が出る。次の読み取りまで遅れない）と、
  **届かない → 復旧**（権限が縮んだときに、古い権限と `verified` が並ばない）。
- 設定の下書きを使うアプリ: 切り替えの前に編集中だった下書きが、切り替えの後も残っていること。前の持ち主の
  ロックは、解除してから編集できること。
- 2 人でログインして、UI 設定が人ごとに分かれること。発行元で名前を替えても配置が残ること。

## 今は入っていないこと

- `igen` を進める・鍵の作り直しの画面、無操作の期限を延ばさない identity の読み取りの REST の口。
