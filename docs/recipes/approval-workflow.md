# 下書き → 申請 → 承認／差し戻しを作る

アプリ作者向け。見本の見積（`quotes`）に状態を足し、決まった人だけが次の状態へ進められるようにする手順（#1367）。
ここに載せるコードは製品に入っていない。自分のアプリに書き足す。汎用のワークフローの仕組みは banto に無い。

パスは `apps/admin-template/` が起点。`lib/` は `src/lib/`。前提は[親と明細](line-items.md)の作り（版が必須、
ロックしてから検査）。**見本の見積を外したコピー**（`scaffold` の `full` 以外）では、自分のリソースに読み替える。

## できること

| 今の状態       | 操作     | 次の状態            | できる人                                                   |
| -------------- | -------- | ------------------- | ---------------------------------------------------------- |
| （作成・複製） | -        | 下書き `draft`      | `editor` 以上                                              |
| 下書き         | 申請     | 申請中 `submitted`  | `editor` 以上の利用者                                      |
| 申請中         | 承認     | 承認済み `approved` | 権限 `quotes.approve` を持つ、**申請した本人でない**利用者 |
| 申請中         | 差し戻し | 下書き（理由つき）  | 権限 `quotes.approve`（本人でもよい。取り下げになる）      |

- 編集と削除は下書きだけ。申請中と承認済みは**サーバーが断る**。承認済みから戻す操作は無い。
- 状態は上の 3 つの操作の口でだけ変わる。通常の保存の入力（`QuoteInput`）に状態は無く、`status` を送っても
  無視される（未知のキーは読み飛ばす）。

## 足すファイル

| ファイル                                                                      | 中身                          |
| ----------------------------------------------------------------------------- | ----------------------------- |
| `core/migrations-sqlite/NNNN_quote_approval.sql`                              | 列の追加（postgres 版も同名） |
| `core/src/quotes/approval.rs`                                                 | 遷移の規則と SQL              |
| `lib/banto/quotes/QuoteApproval.svelte`                                       | 詳細ページの承認の欄          |
| `core/src/quotes/approval_tests.rs`・`core/src/rest/quotes/approval_tests.rs` | 試験                          |

直すのは `quotes.rs`・`rest/quotes.rs`・`rest/mod.rs`・`lib.rs`（core と `src-tauri`）・`resources/quotes.ts`・
詳細ページ・監査の表示名 2 か所・`messages/{ja,en}.json`・`scripts/verify-architecture.mjs`。

## DB

新しい番号の migration を両方言に足す（当てた migration は書き換えない。[conventions](../conventions.md) §11）。

```sql
ALTER TABLE quotes ADD COLUMN status TEXT NOT NULL DEFAULT 'draft'
    CHECK (status IN ('draft', 'submitted', 'approved'));
ALTER TABLE quotes ADD COLUMN submitted_by_id INTEGER;  -- PostgreSQL は BIGINT
ALTER TABLE quotes ADD COLUMN submitted_by TEXT;
ALTER TABLE quotes ADD COLUMN reject_reason TEXT;
```

今ある行は下書きになる。`submitted_by_id` は判定に使う `users.id`、`submitted_by` は画面に出すための
申請時のユーザー名。

### 申請した人を何で覚えるか

`users.id` を使う。

- 消した利用者の番号は使い回されない（SQLite は `AUTOINCREMENT`、PostgreSQL は identity 列）。バックアップを
  戻すと番号も戻るが、見積も同じ時点に戻る。
- ユーザー名は、消した利用者の名前で作り直せるので判定に使わない。
- 監査の `AuditActor`（`id`・`uid`）や `Identity.account_id`（`account_uid`）は、記録と画面のための値で、
  認可の入力にしないと決めてある（例外は、レコードのコメントの書き手の判定だけ。ADR-0034 の追記、Issue #1365）。
- REST は `require_auth` が付けた `AuthenticatedSession` の `stamp`、Tauri は `Caller` の
  `UiSettingsOwner::Account` から取る。どちらも画面の設定の持ち主を決めるのと同じ値。

閲覧公開などの grant のセッション、Tauri のログイン不要モード、利用者を別のアプリに任せる参加のアプリには
`users.id` が無い。これらは**申請も承認も差し戻しもできない**（権限があっても）。参加のアプリで使うなら、何で本人を
見分けるかを自分で決め直す。

## サービス層

`quotes.rs` の側。

- `QuoteSummary`・`Quote`・`JoinedRow`・`quote_of`・`quote_of_joined` に `status`・`submitted_by`・
  `reject_reason` を足す。`HEADER_COLUMNS`・`SELECT_ROWS`・`SELECT_WITH_LINES` にも足す。`submitted_by_id` は
  応答に入れない。`column_map()` に `status` を足す（一覧の絞り込み用）。
- `update_in_tx!` と `delete_in_tx!` の `check_version` の直後に、次を呼ぶ。**ロックした取引の中**で見るので、
  読んでから書くまでの間に申請・承認が割り込まない。

```rust
fn check_draft(current: &Quote) -> Result<(), BantoError> {
    if current.status == "draft" {
        return Ok(());
    }
    Err(BantoError::Validation {
        field_errors: vec![FieldError {
            field: "status".to_string(),
            message: "申請中・承認済みの見積は変更できません".to_string(),
        }],
    })
}
```

`quotes/approval.rs` は、親のマクロ（`read_locked!`・`read_lines!`）を使うので、`quotes.rs` の**末尾近く**で
`mod approval;` と宣言し、`QuoteTransition`（`Submit`・`Approve`・`Reject { reason }`）と
`Requester { account_id: Option<i64>, username: String }` を公開する。`transition(id, version, who, transition)`
は `(変更前, 変更後)` を返し、次の順で確かめる。

1. `version` がある（無ければ `Validation`）。差し戻しの理由は空でなく 200 文字以内。
2. 取引を始めて親をロックする（`update_in_tx!` と同じ。SQLite は `BEGIN IMMEDIATE`、PostgreSQL は `FOR UPDATE`）。
3. 存在（`NotFound`）→ `version` の一致（違えば `Conflict`）→ 今の状態 → 申請した人との比較。
4. 状態の列を書き、`version` を +1 して確定し、変更の通知を出す。

規則の中心は次の形（`submitted_by_id` は同じ取引で `SELECT` する）。

```rust
// 3 つの操作に共通: 利用者を区別できないセッションは断る。
let Some(me) = who.account_id else {
    return Err(refused("status", UNKNOWN));
};
// ...
QuoteTransition::Approve => {
    let Some(submitter) = submitted_by_id else {
        return Err(refused("status", UNKNOWN));
    };
    if me == submitter {
        return Err(refused("status", "自分が申請した見積は承認できません"));
    }
    // status = "approved"。submitted_by_id と submitted_by は残す
}
```

申請は `submitted_by_id`・`submitted_by` を書いて `reject_reason` を消す。
差し戻しは状態を `draft` にし、`submitted_by_id`・`submitted_by` を消して理由を残す。

### エラーの種類

| 場合                       | 種類                     | 理由                                                 |
| -------------------------- | ------------------------ | ---------------------------------------------------- |
| 版が違う                   | `Conflict`（409）        | 今ある衝突の扱いのまま                               |
| 状態が違う・本人・不明な人 | `Validation`（`status`） | 理由の文が画面に届く。`Forbidden` だと固定の文になる |
| 権限・役割が足りない       | `Forbidden`（403）       | 口のガード。`denied` を監査する                      |

`Validation` は監査に残らない。自己承認の試みも記録したいときは、`Forbidden` を返して配線で
`record_denied_as` を呼ぶ形に変える（画面の文は「権限がありません」になる）。

## 権限

手順は [add-permission.md](add-permission.md)。この題材の値は、キー `quotes.approve`、文言
`perm.quotes_approve`・`perm.quotes_approve_desc`。REST と Tauri のガードに同じ式を書くために
`core/src/lib.rs` に置く。

```rust
pub mod perms {
    use banto_admin_services::permissions::PermissionKey;

    pub fn quotes_approve() -> PermissionKey {
        PermissionKey::parse("quotes.approve").expect("a valid permission key")
    }
}
```

権限はロールを見ない。`viewer` に付ければ承認でき、`admin` でも付けなければできない。

## REST と Tauri

| REST                            | Tauri            | ガード                |
| ------------------------------- | ---------------- | --------------------- |
| `POST /api/quotes/{id}/submit`  | `quotes_submit`  | `editor` 以上         |
| `POST /api/quotes/{id}/approve` | `quotes_approve` | 権限 `quotes.approve` |
| `POST /api/quotes/{id}/reject`  | `quotes_reject`  | 権限 `quotes.approve` |

本文は `{ version }`（差し戻しは `{ version, reason }`）。応答は遷移した後の `Quote`。

- REST の `submit` は、今の書き込みのルーター（`RoleGuard`）に route を足す。`approve`・`reject` は別の
  `quotes_approval_router` にして、`PermissionGuard`（`permission: perms::quotes_approve()`）の後ろに
  `require_auth` を重ね、`quotes_router` で merge する。
- ハンドラは `Extension<AuthenticatedSession>` と `Extension<AuditActor>` を受け取る。

```rust
fn requester(session: &AuthenticatedSession) -> Requester {
    Requester {
        account_id: session.stamp.map(|stamp| stamp.account_id),
        username: session.identity.id.clone(),
    }
}
```

- Tauri は `require_role`（申請）か `require_permission`（承認・差し戻し）が返した `Caller` を使う。

```rust
fn requester(caller: &Caller) -> admin_template_core::quotes::Requester {
    admin_template_core::quotes::Requester {
        account_id: match caller.ui_owner {
            UiSettingsOwner::Account(id) => Some(id),
            _ => None,
        },
        username: caller.username.clone(),
    }
}
```

- `generate_handler!` に 3 つのコマンドを足す。
- `core/src/rest/mod.rs` の冒頭の Route table に 3 行足す（足さないと `verify:architecture` が落ちる）。
- `scripts/verify-architecture.mjs` に足す行。権限で守る対は `role` を書かない。

```js
// DUAL_PATH
{ tauri: 'quotes_submit', rest: 'POST /api/quotes/{id}/submit', role: 'Editor' },
{ tauri: 'quotes_approve', rest: 'POST /api/quotes/{id}/approve' },
{ tauri: 'quotes_reject', rest: 'POST /api/quotes/{id}/reject' },
// PERMISSION_PAIRS（approve と reject の 2 行）
{ tauri: 'quotes_approve', rest: 'POST /api/quotes/{id}/approve', permission: 'perms::quotes_approve()' },
```

## 監査

遷移が成功したら 1 件。`action` は `submit`・`approve`・`reject`、REST は `record_write`、Tauri は `record_ok`。
`detail` は状態・申請者・差し戻しの理由の差分にする（通常の保存の `detail` の欄は変えない）。

```rust
pub fn quote_transition_detail(before: &Quote, after: &Quote) -> serde_json::Value {
    let fields = |quote: &Quote| {
        serde_json::json!({
            "status": quote.status,
            "submittedBy": quote.submitted_by,
            "rejectReason": quote.reject_reason,
        })
    };
    let changes =
        banto_admin_services::audit::diff::diff_changes(&fields(before), &fields(after), &[], &[]);
    serde_json::json!({ "name": after.title, "changes": changes })
}
```

監査は本体の**確定の後**に書く。同じ取引ではないので、監査が書けなくても遷移は取り消されない。

新しい `action` の表示名は、`routes/(app)/audit-log/+page.svelte` と `lib/resource/ResourceHistory.svelte` の
**両方**の `actionLabels` に足す（`audit.actionSubmit`・`actionApprove`・`actionReject`）。

## 画面

詳細ページは `<ResourceDetail>` の代わりに `<QuoteApproval {id} />` を置く。`QuoteApproval.svelte` は、
フォームの上に状態と操作のボタンを出し、下に `ResourceDetail` を置く。

`ResourceDetail` は変更の通知で読み直さず、遷移の後も古い `version` を持ったままになる。そこで、
**先に 1 件を読んで版を覚え、それから `{#key}` でフォームを作る**。遷移の後も同じ順で作り直す。
この順なら、ボタンが送る版がフォームに出ている版より新しくなることは無い（間に誰かが変えれば 409 になる）。

**承認する中身は、先に読んだ 1 件から承認の欄に出す。** 下のフォームは自分で読み直すので、まだ読めていない、
または読めなかったときにもボタンは押せる。欄に件名・得意先・発行日・明細と合計を出せば、見えている中身と
送る版が必ず同じ読み取りのものになる。

```ts
async function load() {
	try {
		quote = await getDataProvider().getOne<Head>('quotes', Number(id));
	} catch {
		quote = null; // the form below shows why
	}
	revision += 1;
}

const unsaved = $derived(form?.hasPendingChanges() ?? false);

async function run(action: Action) {
	if (!quote || busy || unsaved) return;
	busy = true;
	const body = { version: quote.version, ...(action === 'reject' ? { reason } : {}) };
	try {
		if (getBantoMode() === 'tauri') {
			await invokeCommand(`quotes_${action}`, { id: Number(id), ...body });
		} else {
			await httpRequest(`/api/quotes/${Number(id)}/${action}`, { method: 'POST', body });
		}
		reason = '';
		notify('success', m['quotes.approvalDone']());
	} catch (error) {
		const body = isProviderError(error) ? error.body : null;
		const message =
			body?.kind === 'validation' ? body.field_errors[0]?.message : (error as Error).message;
		notify('error', message ?? String(error));
	}
	// Also after a refusal: somebody else may have moved the quote.
	await load();
	busy = false;
}
```

```svelte
{#if revision > 0}
	<div class="approval" inert={busy}>
		{#if quote}
			<!-- 状態。続けて、ボタンが対象にする中身（送る version と同じ読み取り） -->
			<p>{quote.title} / {quote.customer || '—'} / {quote.issuedOn ?? '—'}</p>
			<QuoteLinesView value={quote.lines} />
			<!-- 状態ごとのボタン。disabled={busy || unsaved} -->
		{/if}
		{#key revision}
			<ResourceDetail bind:this={form} resource={quotesResource} {id} />
		{/key}
	</div>
{/if}
```

- `revision` は 0 から始め、部品を作るときに `load()` を 1 回呼ぶ。最初の読み込みが終わるまでフォームを出さない
  （先に出すと、作り直したときに入力が消える）。
- 未保存の変更があるうちは、ボタンを押せなくして理由を出す（作り直すと入力が消えるため）。
- `busy` の間は `inert` にする。二度押しと、遷移中の入力の消失を防ぐ。
- ボタンの出し分けは `sessionStore` で決める。申請は `role` が `viewer` でないとき、承認と差し戻しは
  `hasPermission('quotes.approve')` のとき。`identity.id`（ユーザー名）が `submittedBy` と同じなら承認を
  出さず理由を書く。`authDisabled` と `publicViewer` では 3 つとも出さない。**見た目だけで、判定はサーバー。**
- デモ（`getBantoMode() === 'demo'`）には専用の口が無いので、欄ごと出さない。

`resources/quotes.ts` のスキーマには、読み取り専用の `status`（`select`、3 つの選択肢）を足す。
申請後の保存が断られると、`status` の下にサーバーの文が出る。欄が無いと出す場所が無い。

## 一覧と件数

`resources/quotes.ts` の `list` に列と「承認待ち」のビューを足す。

```ts
list: {
	columns: {
		// 今の列はそのまま
		status: { width: 110 }
	},
	views: [
		{
			id: 'awaiting-approval',
			label: () => m['quotes.viewAwaiting'](),
			filters: [{ field: 'status', op: 'eq', value: 'submitted' }]
		}
	]
},
```

絞り込みの表示も選択肢の表示名になる（「状態 一致する 申請中」）。件数をナビに出すなら [nav-count.md](nav-count.md)。

## 状態を迂回できる道

| 道                                                   | 見本の見積での扱い                                                                               |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| 通常の保存（`update`）                               | `check_draft` で断る                                                                             |
| 一覧のセル編集                                       | 同じ `update` を通るので断られ、文がセルの下に出る                                               |
| 一覧の引き出し（詳細）                               | 承認の欄は**出ない**。保存と削除はサーバーが断る。遷移は「ページで開く」で行う                   |
| 削除                                                 | `check_draft` で断る。画面の通知に、断った理由の文が出る                                         |
| 作成・複製                                           | 必ず下書き。INSERT は状態の列を書かない                                                          |
| Tauri の `quotes_update`・`_delete`                  | 同じサービスを呼ぶので、同じ検査                                                                 |
| 直接の SQL                                           | 見積を書くのは `quotes.rs` だけ。新しい SQL を書くなら、同じ取引で状態を見る                     |
| 一括編集・CSV の取り込み・ごみ箱・機械トークン・添付 | 見積には無い。**足すときは、それぞれの書き込みに同じ検査が要る**（添付の追加・削除も中身の変更） |
| バックアップの復元                                   | DB ごと戻るので、状態も戻る                                                                      |

生成器で作ったリソースは、上の「無い」道を持つことがある（[add-resource.md](add-resource.md)）。
`ごみ箱`を付けると削除の SQL が変わるので、置き換えた側にも `check_draft` を残す。

## 試験で確かめること

今ある試験で直すのは 2 つ。`quotes/tests.rs` の `Quote` を直接作る所に 3 つの欄を足す。
`rest/tests.rs` の「テンプレートの権限カタログは空」を、足した権限に合わせる。

| 試験                                                                        | 場所                  |
| --------------------------------------------------------------------------- | --------------------- |
| 3 状態 × 3 操作（許す組だけ通り、ほかは何も変わらない）                     | サービス              |
| 版なし・版違い・無い id                                                     | サービス              |
| 申請中・承認済みの更新と削除の拒否                                          | サービス・REST・Tauri |
| 保存に `status` を混ぜても変わらない                                        | サービス              |
| 自己承認の拒否（権限があっても）                                            | サービス・REST・Tauri |
| `users.id` の無いセッションは申請・承認・差し戻しできない                   | サービス・Tauri       |
| 申請した本人は、権限があれば差し戻せる（取り下げ）                          | サービス              |
| 承認の欄が読めるまでボタンは無い。フォームが遅い・失敗でも中身が欄に出る    | 画面                  |
| 権限なし（`admin` でも）は 403 と `denied`、権限のある `viewer` は通る      | REST・Tauri           |
| 差し戻し → 直す → 再申請、遷移ごとの監査 1 件                               | サービス・REST・Tauri |
| 同じ版への 2 つの承認が同時に来ると 1 つだけ通る（ファイルの DB で 2 接続） | サービス              |

REST の試験は、`banto-serve` と同じ `user_auth_state(users, audit)` でセッションを作る。
`users.id` を持たない作りの認証では、申請が全部断られる。

```bash
cargo fmt --all
cargo test -p admin-template-core quotes
cargo test -p admin-template quotes      # src-tauri
pnpm check
pnpm verify:architecture
```

## できないこと

- 多段の承認、承認者の指名、代理、期限、通知、承認の取り消し。承認の履歴は監査ログだけに残る。
- 比べるのは**申請した人**だけ。作った人や直前に直した人が、他の人の申請を承認することは止めない。
- 1 人が 2 つのアカウントを使うこと、管理者がパスワードを付け直して他人として承認することは防げない
  （監査に残る）。

## 確かめたこと・確かめていないこと

このレシピの作例を一時的に実装して確かめた。

- SQLite で、上の表の試験（core と `src-tauri` のコマンド）、`pnpm check`、`cargo clippy`、
  `verify:architecture`。
- `banto-serve` の画面を Chromium で、申請 → 差し戻し → 直して再申請 → 承認まで一巡。自己承認の欄の
  出し分け、申請後の保存・削除・セル編集の拒否、古い画面で承認を押したときの 409、未保存のままの
  ボタン無効、監査ログの表示、複製が下書きになること。承認の欄とフォームの読み取りを、それぞれ遅らせた
  場合と失敗させた場合に、中身の見えない承認ができないこと。

確かめていないこと。

- PostgreSQL の実サーバー（`--features postgres` の型検査と clippy だけ）。`core/tests/pg_smoke.rs` の
  `quotes_on_postgres` に遷移を足して確かめる。
- Tauri のデスクトップ画面の操作、ブラウザー単体のデモの表示、e2e と基準画像。
