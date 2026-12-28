# LAN の人・端末・機械の認証

状態: #1296 は保留。#1294 と #1295 は既定で無効の初版を実装。実機と PostgreSQL 実 DB は未確認。[対応計画 §3](leaps-requests-plan.md) を参照。

## 1. 再起動後に誰の操作として続けるか

登録端末の復帰だけでよいと確認したため #1294 を先行した。人の操作として監査を続ける端末に限り、[ロードマップ M11](../roadmap.md) の永続化見送りを再検討する。外部システムには #1295 を使う。端末と機械は個別に有効化する。

| 主体 | 発行・権限 | 監査の種類と名前 | 期限・失効 | 再起動時 |
| --- | --- | --- | --- | --- |
| 人 #1296（保留） | 自前の LAN ログイン。現行のロール・個別権限 | `account`、利用者名と UID | 絶対期限・無操作期限、ログアウト、アカウント変更、保持解除 | 再ログイン |
| 端末 #1294 | サーバーの登録に従い発行。初版は登録ごとの既存ロール | `grant:device_<id>`、`device:<id>` | 通常の期限と登録の変更・削除 | セッションを再発行。未登録なら従来のログインまたは閲覧公開 |
| 機械 #1295 | 管理者が発行。既存ロール | `machine`、トークン名 | 任意の期限・明示失効 | DB の登録を要求ごとに照合 |

[監査の列](../../crates/banto-admin-services/src/audit.rs) は既存の `actor_kind` と `actor_username` を使い、端末・機械では人の ID と UID を空にする。端末 ID とトークン名は再利用を避ける。監査画面と CSV も種類を併記する。登録・変更・失効の主体は操作した管理者。監査に秘密や照合値を含めない。

## 2. 実装時に守る境界

- [AuthState](../../crates/banto-server/src/auth/state.rs) の認証から既存のロール・権限判定へ渡す。[Identity](../../crates/banto-server/src/auth/session.rs) は下流が構造体リテラルで作るため必須フィールドを増やさない。端末・機械には人専用のパスワード変更や共通認証の証明発行を許可しない。外部の発行元を使う参加セッションの再確認は [ADR-0042](../adr/0042-shared-identity-assertion.md) に従う。
- 管理操作は REST と Tauri の両方で同じ認可・監査を行う。LAN の接続元判定と機械の Bearer 受理は REST 側に限る。認証済みの権限不足は拒否を監査し、無効な資格情報は未認証とする。DB 照合に失敗した要求に権限を与えない。
- DB 復元で解除済みの権限を復活させない。端末はホスト側の設定で管理し、SQLite の組み込み復元では機械トークンを失効させる。手動の DB 差し替えには別途運用手順が必要。SQLite・PostgreSQL ごとに復元経路を確認する。

## 3. 各機能の検証点

### #1296 人の保持（保留中の案）

現行の [TokenPolicy](../../crates/banto-server/src/auth/policy.rs) とプロセス内時計だけでは停止期間を測れない。DB にトークンの照合値、アカウント UID、[SessionStamp](../../crates/banto-server/src/auth/session.rs)、発行・最終利用・期限の UTC 時刻を保存する案。再開で期限を延ばさず、時計の逆行や不整合時は再ログインを求める。利用者の無効化、パスワード変更、同名の再作成、認証モード変更を検証する。SSE の周期確認では無操作期限を延ばさず、並行する最終利用更新がログアウト済みの行を再作成しないことを試す。保存対象は自前のアカウントに限定する。

### #1294 端末の登録

[GrantRegistry](../../crates/banto-server/src/grant.rs) の register_device で IP と端末の固定主体を対応させる。従来の GrantCondition の型は維持する。
接続元はサーバーが観測したアドレスを使い、登録 IP と一致した端末だけに状態を返す。発行後の要求でも照合する。共有 IP では端末を区別できないため対象外とした。

[ADR-0017](../adr/0017-credential-less-grant.md) の世代管理で解除と発行の競合を防ぎ、解除後は次の要求と SSE の再検証で拒否する。
テンプレートの設定は起動時に読む。独自の管理画面を持つ場合は設定の削除後に同じレジストリの remove_device を呼べる。

### #1295 機械の登録

環境変数 `BANTO_MACHINE_TOKENS=1` のときだけ、ログインした管理者が設定画面で発行・失効できる。名前は前後の空白を除いて 1〜64 文字で、失効後も同名では発行できない。発行時に一度だけ表示する秘密は OS の乱数 32 バイトから作る。標準の migration `0020` と参加用の `0009` が追加する `machine_tokens` 表には、ID、名前、ロール、照合用の SHA-256、期限、最終利用時刻、失効状態を持つ。期限と最終利用時刻の単位は UTC の Unix 秒。認証に成功した時点で最終利用時刻を更新する。後段のロール判定で拒否した場合も含む。

機械の Bearer は、配線が許可表に書いた口でのみ受理する。共通部品は `banto-server` の [`routes/machine_tokens.rs`](../../crates/banto-server/src/routes/machine_tokens.rs) にある `require_auth_or_machine` で、`MachineAccess` にメソッドと `MatchedPath` の組の許可表を渡す。表に無い口と、`MatchedPath` が取れない要求は `401`。`bmt_` 以外の Bearer は `require_auth` と同じに扱う。対象は items（`apps/admin-template/core/src/rest/items.rs`）と、定義に `"machineTokens": true` を書いて生成器で足したリソース（Issue #1364、[レシピ](../recipes/add-resource.md#機械トークンを受けるmachinetokens)）。トークンはリソースに限定しないので、対象を増やすと発行済みのトークンがそのロールのまま使える。既存のクライアントヘッダー `X-Banto-Client: banto` も送る。HTTPS を使い、トークンを URL、ログや監査に残さない。

| 操作 | 必要なロール |
| --- | --- |
| `GET /api/<name>/{id}`、`POST /api/<name>/list` | viewer 以上 |
| `POST /api/<name>`、`PUT /api/<name>/{id}`、`DELETE /api/<name>/{id}` | editor 以上 |

admin を選んでも一括削除、インポート、設定、利用者管理、SSE、機械トークン管理には使えない。通常のセッションは発行しない。照合と最終利用の更新は [1 つの SQL](../../crates/banto-admin-services/src/machine_tokens.rs) で行い、各要求で失効・期限を判定する。書き込み成功と権限不足を監査する。

環境変数を外すと受理を停止し、再び有効にすると期限内の未失効トークンは使える。恒久的に解除するには先に管理画面で失効させる。組み込みの SQLite 復元は本体入れ替え前に全件を失効させる。PostgreSQL の外部復元や手動で DB を戻す場合は、サーバーを停止したまま復元先で `UPDATE machine_tokens SET revoked = TRUE` を実行して失効を確認してから再開する。
