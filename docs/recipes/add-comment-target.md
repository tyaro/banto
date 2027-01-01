# レシピ: コメントを付けるリソースを増やす

作成日: 2027-01-01（Issue #1365）

対象読者: **テンプレートから作ったアプリの作者・AI エージェント（トラックB）**。
テンプレートのレコードのコメント（経過メモ。`@banto/comments` + `banto-comments`）は、
デモの `items` のレコードにだけ付けられる。別のリソース（ここでは `reports` を例にする）の
レコードにも付けたいときの手順。

## 前提: コメントは「親のレコード」に従う

コメント 1 件は、親（`resource` と `resourceId` の組）を 1 つ持つ。**親を読める人が読み、
親を編集できる人が書く**。編集は書いた本人だけ、削除は本人か `admin`（本人の判定は書き換えない）。

判定は `apps/admin-template/core/src/comment_wiring.rs` にある。REST と Tauri はどちらもここを
通るので、対象の登録と判定はこの 1 ファイルで済む。削除の後の掃除だけは、親の削除の口にも足す。

| 場所                      | 決めること                               | テンプレートの答え                       |
| ------------------------- | ---------------------------------------- | ---------------------------------------- |
| `COMMENT_PARENTS`         | コメントを付けられる親と、その表         | `items` だけ                             |
| `validate_comment_parent` | 名指しされた親が実在するか               | `items` の実在するレコードだけ           |
| `authorize_comment_read`  | この人は、この親のコメントを読んでよいか | 閲覧公開のセッション以外は読める         |
| `authorize_comment_write` | この人は、この親に書いてよいか           | 常に許可（その前に `editor` の床がある） |

**DB の表は足さない。** `record_comments` は `resource`・`resource_id` を文字列で持ち、
リソースの名前を制限していないので、既にある表をそのまま使う。

## チェックリスト（実施順）

| #   | ステップ                                                                     | 変更箇所                                                                   |
| --- | ---------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| 1   | `COMMENT_PARENTS` に親を足し、`validate_comment_parent` に実在確認の枝を足す | `core/src/comment_wiring.rs`                                               |
| 2   | 親にレコード単位の制限があるなら、読み取りと書き込みの判定を合わせる         | 同上                                                                       |
| 3   | 親を消したときにコメントも消す。1 件と一括、REST と Tauri の全部の口         | 親のサービス・親の削除の口                                                 |
| 4   | 画面にコメントのパネルを置く                                                 | `src/routes/(app)/<name>/`                                                 |
| 5   | 試験を足す（下の「試験」）                                                   | `core/src/comment_wiring/`・`core/src/rest/tests/`・`src-tauri/src/tests/` |

REST の `/api/comments*` と Tauri の `comments_*` は、`resource` を受け取る共通の口なので足さない。

## 1. 対象を登録する

```rust
pub const COMMENT_PARENTS: &[CommentParent] = &[
    CommentParent { resource: "items", table: "items", id_column: "id", id: ParentId::Integer },
    CommentParent { resource: "reports", table: "reports", id_column: "id", id: ParentId::Integer },
];
```

`table` と `id_column` は SQL にそのまま書かれるので、定数だけを書く。文字列の主キーは
`ParentId::Text`。**親の id は使い回さない**（`pnpm banto add resource` の表は使い回さない）。
使い回すと、消し残ったコメントが新しいレコードに付く。

`validate_comment_parent` の `match` には、同じ名前の枝を足す。

```rust
"reports" => {
    let id = resource_id
        .parse::<i64>()
        .map_err(|_| BantoError::BadRequest("invalid reports comment id".to_string()))?;
    if id.to_string() != resource_id {
        return Err(BantoError::BadRequest(
            "non-canonical reports comment id".to_string(),
        ));
    }
    parents.resources.reports.get(id).await?;
    Ok(())
}
```

- `COMMENT_PARENTS` に無いリソースは、一覧も書き込みも `BadRequest`（`unsupported comment resource`）で断られる。
- 一覧にだけ足して枝を忘れると、`Storage` のエラーになる（単体試験
  `the_parents_table_and_the_existence_check_name_the_same_resources` も落ちる）。
- この関数は呼んだ人を受け取らず、読むだけにする。書き込みの後の確かめ直しからも呼ばれる。
  親のサービスの `get` が「呼んだ人に見えるか」まで答える作りなら、可視性を見ない実在確認を
  別に持って、それを呼ぶ。
- `pnpm banto add resource` で足したリソースは `parents.resources.<name>` で届く。`items` と同じ形で
  手書きしたサービスは、`CommentParents` に欄を足して `CommentParents::new` の呼び出しを全部直す
  （`core/src/bin/banto-serve.rs`・`src-tauri/src/lib.rs`・試験）。

## 2. 判定（行ごとの閲覧制限があるとき）

テンプレートの 2 つのフックは、**どのリソースにも同じ答え**を返す。親に行ごとの閲覧制限が
あるのに書き換えないと、親を見られない人にもコメント（本文と書いた人の名前）が読める。
コメントの id は連番なので、画面に出さないだけでは守れない。

```rust
pub async fn authorize_comment_read(
    parents: &CommentParents,
    caller: &CommentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    if caller.public_viewer {
        return Ok(false);
    }
    match resource {
        "items" => Ok(true),
        "reports" => {
            let Ok(id) = resource_id.parse::<i64>() else {
                return Ok(false);
            };
            match parents.resources.reports.get(id).await {
                // 一覧・詳細の口と同じ関数を使う。
                Ok(report) => Ok(reports::may_read(&report, caller.role, caller.own_uid())),
                Err(BantoError::NotFound { .. }) => Ok(false),
                Err(err) => Err(err),
            }
        }
        // 知らない種類の親は読ませない。
        _ => Ok(false),
    }
}
```

- 規則は親の読み取りの口（一覧・詳細）と同じにする。2 か所に書かず、関数 1 つを両方から呼ぶ。
- **本人かどうかはユーザー名で決めない。** ユーザーを消して同じ名前で作り直すと、別の人が前の人の行と
  コメントを読めてしまう。使い回されない ID（`users.account_uid`。`caller.own_uid()` が空でないものだけを返す）を
  親の行にも保存して比べる。

```rust
// 欄の `draft`・`created_by_uid` は例。
pub fn may_read(report: &Report, role: Role, uid: Option<&str>) -> bool {
    // 両方あって同じときだけ本人。ID の無い古い行やセッションは、本人として扱わない。
    let own = uid.is_some() && report.created_by_uid.as_deref() == uid;
    !report.draft || role.at_least(Role::Admin) || own
}
```

- `authorize_comment_write` は、親の**書き込み**の口と同じ規則にする。書く・直す・消すの全部が通り、
  先に読み取りの判定も通るので、読めない親には書けない。応答の `canEdit`・`canDelete` にも効く。
- 返すのは `Ok(true)` か `Ok(false)`。`Err` は調べること自体の失敗だけ。
- 権限キー（[add-permission.md](add-permission.md)）で決めるなら `caller.permissions` を読む。
- 閲覧公開のセッションに出さない（`public_viewer` を断る）のはテンプレートの選択。消すと公開される。

断ったときの答えはアプリで書き換えない。読めない親の一覧・作成は、無い親と同じ「見つからない」。
読めないコメントの id を指定した編集・削除も「見つからない」。

## 3. 親を消したときの掃除

| 親の消し方                     | コメント                                   |
| ------------------------------ | ------------------------------------------ |
| ごみ箱へ移す                   | 残る（口からは見えない。復元でまた見える） |
| ごみ箱の完全に消す処理         | 一緒に消える。**何も足さなくてよい**       |
| ごみ箱を使わない削除・一括削除 | **削除の口から掃除を呼ぶ**                 |

掃除を足し忘れても、削除は成功し、コメントは親が無いのでどの口からも読めない。ただし本文の行は
DB に残る。`COMMENT_PARENTS` の親の取り残しは、後でごみ箱の掃除（起動時など）が消すが、それまで
残り、削除の監査に `commentsRemoved` が付かない。`pnpm verify:architecture` は `items` の削除の口
しか見ないので、足し忘れは試験でしか分からない。

親のサービスに `db()` と `events()` を足し（`core/src/items.rs` の `[scaffold:comments]` の印の所が手本）、
`items` の削除（`core/src/rest/items.rs`・`src-tauri/src/lib.rs`）と同じ順に呼ぶ。
**見張り（`CommentLeftovers`）は削除の前に作る**。掃除が失敗したり、途中で要求が切れたりしたときに、
ごみ箱の掃除へやり直しを知らせる。

```rust
// Tauri は state.resources.reports。
let leftovers = CommentLeftovers::on(state.reports.db(), state.reports.events());
let deleted = state.reports.delete_as(id, query.version, Some(&actor.username)).await?;
let detail = report_delete_detail(&deleted.row); // 今の削除が監査に渡している内容
let detail = match deleted.trash_id {
    Some(_) => {
        leftovers.none(); // ごみ箱では残す
        detail
    }
    None => sweep_parent_comments(leftovers, "reports", &[id.to_string()], detail).await,
};
```

- この `detail` を削除の監査に渡す。
- ごみ箱を使わないリソース（`delete_returning_previous`）は、`match` なしで毎回掃除する。
- 一括削除を足してあるなら、そこでも消した id の全部を渡す。
- `CommentsService::delete_for_record` は直接呼ばない（rule `comment-guard`）。

## 4. 画面

`src/routes/(app)/items/ItemComments.svelte` を写し、`RESOURCE` の値を替えて、詳細ページの `after` と
一覧の `detailAfter` に出す（手本は `items/[id]/+page.svelte` と `items/+page.svelte`）。`setUnsaved` も渡す。
渡さないと、書きかけのコメントがあるまま離れても確認が出ない。通信（`commentsAdmin.ts`）と文言は共通なので足さない。パネルの props は
[packages/comments/README.md](../../packages/comments/README.md)。

## 試験

手本は `core/src/rest/tests/comments.rs` と `src-tauri/src/tests/comments.rs`。REST と Tauri の両方で見る。

- 親が見える人は一覧と作成ができる。存在しない親は「見つからない」。
- 見えない人は一覧・作成が「見つからない」、コメントの id を指定した編集・削除も「見つからない」
  （`comments_of_a_parent_out_of_reach_answer_like_none`）。
- 行を作った人で決めるなら、その人を消して**同じユーザー名で作り直した人**には、親もコメントも「見つからない」。
- 読めるが編集できない人は、一覧の `canEdit`・`canDelete` が `false` で、書けない。
- ごみ箱を使わない削除（と足してあれば一括削除）で、コメントの行が無くなる
  （`a_delete_without_the_trash_takes_the_items_comments`）。
- ごみ箱を使うなら、移しても残り、復元で見え、完全に消すと無くなる
  （`the_trash_keeps_the_comments_until_the_purge`）。

## 検証

```bash
cargo test -p admin-template-core comment   # 判定・REST の口・掃除
pnpm verify:architecture                    # comment-guard
pnpm check
```

`comment-guard` は、REST と Tauri が `CommentsService` の読み書きを直接呼ばず `comment_wiring` を
通ること、`CommentCaller` を各経路の `comment_caller` だけが作ることなどを見る。判定の中身と、
足したリソースの掃除の呼び忘れは見ないので、上の試験で確かめる。

## 関連

- [docs/conventions.md](../conventions.md) §1 — 両経路で同じ認可と監査
- [add-resource.md](add-resource.md) — 親にするリソースの足し方
- [add-attachment-target.md](add-attachment-target.md) — 同じリソースに添付も付ける
- [remove-optional-assets.md](remove-optional-assets.md) — コメントを使わないなら外す
- [docs/design/record-comments-design.md](../design/record-comments-design.md) — 判定と親が消えるときの決まり
