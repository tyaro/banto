# レシピ: 添付先のリソースを増やす

作成日: 2026-12-04（Issue #1129）

対象読者: **テンプレートから作ったアプリの作者・AI エージェント（トラックB）**。
テンプレートの添付（`@banto/attachments` + `banto-attachments`）は、デモの `items` の
レコードにだけ付けられる。別のリソース（`orders` など）のレコードにも付けたいときの手順。

## 前提: 添付は「親のレコード」に従う

添付 1 件は、親（`resource` と `resourceId` の組）を 1 つ持つ。添付そのものに
「誰が見てよいか」の欄は無く、**親を見られる人が添付を見られる**。添付の id は
連番なので、判定を足し忘れると、ログインした人なら誰でも id を順に試して他人の
レコードの添付を取れてしまう。そのため添付の口は、どれも親で判定する
（[conventions §1](../conventions.md)）。

判定は `apps/admin-template/core/src/attachment_wiring.rs` の 3 つの関数にある。
REST と Tauri はどちらもここを通るので、**書き換えるのはこの 1 ファイルだけ**でよい。

| 関数                          | 聞かれること                                                  | テンプレートの答え                   |
| ----------------------------- | ------------------------------------------------------------- | ------------------------------------ |
| `validate_attachment_parent`  | upload が名指しした親は、添付を付けてよい実在の親か           | `items` の実在するレコードだけ       |
| `authorize_attachment_read`   | この人は、この親の添付を読んでよいか（一覧・本体・縮小画像）  | 常に許可（`items` は全員が見られる） |
| `authorize_attachment_delete` | この人は、この親の添付を消してよいか（`editor` 以上の床の後） | 常に許可                             |

## チェックリスト（実施順）

| #   | ステップ                                                                                                                                                           | 変更箇所                                                                            |
| --- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------- |
| 1   | `validate_attachment_parent` に新しい `resource` の枝を足す。id の形（正規の表記か）を確かめ、親が実在することを親のサービスで確かめる                             | `core/src/attachment_wiring.rs`                                                     |
| 2   | 親にレコード単位の閲覧制限があるなら、`authorize_attachment_read` をその親の読み取りと同じ規則にする。見えない親と存在しない親は、どちらも `Ok(false)` にする      | 同上                                                                                |
| 3   | `authorize_attachment_delete` を決める。読み取りを絞ったなら、少なくとも「読めない人は消せない」にする                                                             | 同上                                                                                |
| 4   | 判定に要るサービスが `AttachmentParents` から届くか確かめる（下の「判定に使うサービス」）                                                                          | 同上（要るときだけ `rest/mod.rs`・`src-tauri/src/lib.rs` の 1 か所ずつ）            |
| 5   | 親を消したときに添付も消す。`sweep_item_attachments` と同じ形の掃除を、親の delete（1 件・一括）の両経路から呼ぶ                                                   | `core/src/attachment_wiring.rs`・親の REST ハンドラと Tauri コマンド                |
| 6   | 画面に添付のパネルを置く。`items/ItemAttachments.svelte` を写し、`resource` を新しい名前にする。作成フォームからも上げるなら、資産定義に `type: 'file'` の欄を足す | `src/routes/(app)/<name>/`・`src/lib/banto/resources/<name>.ts`                     |
| 7   | 試験を足す（下の「試験」）                                                                                                                                         | `core/src/attachment_wiring.rs`・`core/src/rest/tests.rs`・`src-tauri/src/tests.rs` |

### 判定の例（下書きは作成者と admin だけ）

```rust
pub async fn authorize_attachment_read(
    parents: &AttachmentParents,
    caller: &AttachmentCaller<'_>,
    resource: &str,
    resource_id: &str,
) -> Result<bool, BantoError> {
    match resource {
        "items" => Ok(true),
        "reports" => {
            let Ok(id) = resource_id.parse::<i64>() else {
                return Ok(false);
            };
            match parents.resources.reports.get(id).await {
                Ok(report) => Ok(!report.draft
                    || caller.role.at_least(Role::Admin)
                    || report.created_by.as_deref() == Some(caller.username)),
                // 存在しない親は「見えない」と同じ答えにする。
                Err(BantoError::NotFound { .. }) => Ok(false),
                Err(err) => Err(err),
            }
        }
        // 知らない種類の親は読ませない。
        _ => Ok(false),
    }
}
```

- 返すのは `Ok(true)`（許可）か `Ok(false)`（拒否）。`Err` は調べること自体に
  失敗したとき（DB の障害など）だけに使う。
- 親自身の読み取りの口（一覧・詳細）と**同じ規則**にする。規則を 2 か所に書かず、
  親のサービスか配線層の関数 1 つを両方から呼ぶ。
- 添付先を増やしたら、最後の枝（知らない種類）は `Ok(false)` にしておく。次に添付先を
  足した人が判定を書き忘れても、漏れずに「見えない」で気づける。テンプレートが
  常に許可なのは、旧版の DB に残った `items` 以外の添付を掃除できるようにするため。

### 拒否したときの答え

フックが `Ok(false)` を返したあとの応答は、同じファイルのガード
（`list_attachments`・`read_attachment_body`・`read_attachment_thumbnail`・
`deletable_attachment`）が決めていて、アプリごとに書き換えない。

| 口                                 | 拒否のときの答え                                                              |
| ---------------------------------- | ----------------------------------------------------------------------------- |
| 一覧（親を指定）                   | 空の一覧。添付の無い親・存在しない親と同じ                                    |
| 本体・縮小画像（添付の id を指定） | 見つからない（404 / `NotFound`）。存在しない id と同じ                        |
| 削除（添付の id を指定）           | 見つからない（404 / `NotFound`）。監査ログには `denied` を 1 行残し、消さない |

「権限がない（403）」を返さないのは、id を順に試す人に「その id は使われている」と
教えないため。id を指定する口は、要求に書かれた親ではなく、**保存してある添付の
メタから親を引いて**判定する。

### 判定に使うサービス

3 つの関数は `AttachmentParents`（親を調べるためのサービスの束）を受け取る。

- `pnpm banto add resource` で足したリソースは、`parents.resources.<name>` で届く
  （`AppResources`。何も足さなくてよい）。
- `items` と同じ形で手書きしたサービスは、`AttachmentParents` に欄を足し、
  `AttachmentParents::new` の引数を 1 つ増やす。呼び出しは 2 か所だけ
  （`core/src/rest/mod.rs` の `api_router` と、`src-tauri/src/lib.rs` の
  `attachment_parents`）。`rest::Services` と `AppState` の呼び出し箇所は変わらない。
- 呼んだ人は `AttachmentCaller`（`username` と `role`）。`username` は、upload が
  添付の `createdBy` に入れる値と同じ。

### 試験

- `attachment_wiring.rs` の単体試験で、新しい親について「見える人は読める・
  見えない人は空の一覧と `NotFound`・消せない人は `deletable_attachment` が `None`」。
- REST（`core/src/rest/tests.rs`）と Tauri（`src-tauri/src/tests.rs`）の両方で、
  見えない人が一覧・本体・縮小画像・削除のどれでも添付に届かないこと。テンプレートの
  `read_routes_hide_attachments_whose_parent_the_rule_refuses`・
  `attachments_read_commands_hide_what_the_parent_rule_refuses` などが手本になる
  （テンプレートは判定を試験用に差し込んでいる。派生アプリは実際の規則と実際の
  データで書けるので、`with_attachment_refusal_for_tests` は要らない）。

## 検証

```bash
cargo test -p admin-template-core attachment   # 判定と REST の口
pnpm verify:architecture                       # attachment-guard: 両経路がガードを通ること
pnpm check
```

`pnpm verify:architecture` の `attachment-guard` は、REST と Tauri が
`AttachmentsService` の `list_for_record`・`read_body`・`read_thumbnail` を直接
呼んでいないこと、`delete` の前に `deletable_attachment` を呼んでいることを見る。
判定の中身（規則が正しいか）は見ないので、上の試験で確かめる。

## やってはいけないこと

- REST のハンドラや Tauri のコマンドに判定を直接書く（片方の経路だけが守られる）。
  判定は `attachment_wiring.rs` の関数に書く。
- 添付の口から `AttachmentsService` の読み取りを直接呼ぶ（親の判定を通らない）。
- 拒否を 403 にする、拒否の理由を応答に書く（id が使われていることが漏れる）。
- 要求に書かれた `resource`・`resourceId` を、id 指定の口の判定に使う（保存してある
  メタの親を使う）。

## 関連

- [docs/conventions.md](../conventions.md) §1 — 両経路で同じ認可と監査
- [add-resource.md](add-resource.md) — 親にするリソースの足し方
- [remove-optional-assets.md](remove-optional-assets.md) — 添付を使わないなら外す
- [docs/design/attachments-plan.md](../design/attachments-plan.md) §3.5 — 添付の API
