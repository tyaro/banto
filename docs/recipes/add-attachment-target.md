# レシピ: 添付先のリソースを増やす

作成日: 2026-12-04（Issue #1129）

対象読者: **テンプレートから作ったアプリの作者・AI エージェント（トラックB）**。
テンプレートの添付（`@banto/attachments` + `banto-attachments`）は、デモの `items` の
レコードにだけ付けられる。別のリソース（`orders` など）のレコードにも付けたいときの手順。

## 前提: 添付は「親のレコード」に従う

添付 1 件は、親（`resource` と `resourceId` の組）を 1 つ持つ。添付そのものに
「誰が見てよいか」の欄は無く、**親を見られる人が添付を見られ、親を編集できる人が
添付を付けられる**。添付の id は連番なので、判定を足し忘れると、ログインした人なら
誰でも id を順に試して他人のレコードの添付を取れてしまう。upload も同じで、ロール
（`editor` 以上）と親の実在だけで通すと、他人の非公開のレコードにファイルを付けられる。
そのため添付の口は、どれも呼んだ人と親で判定する（[conventions §1](../conventions.md)）。

判定は `apps/admin-template/core/src/attachment_wiring.rs` の 4 つの関数にある。
REST と Tauri はどちらもここを通るので、**書き換えるのはこの 1 ファイルだけ**でよい。

| 関数                          | 聞かれること                                                                  | テンプレートの答え                               |
| ----------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------ |
| `validate_attachment_parent`  | upload が名指しした親は、添付を付けてよい実在の親か（呼んだ人は見ない）       | `items` の実在するレコードだけ                   |
| `authorize_attachment_upload` | この人は、この親に添付を付けてよいか（`editor` 以上の床と、上の実在確認の後） | 常に許可（`items` は `editor` なら誰でも編集可） |
| `authorize_attachment_read`   | この人は、この親の添付を読んでよいか（一覧・本体・縮小画像）                  | 常に許可（`items` は全員が見られる）             |
| `authorize_attachment_delete` | この人は、この親の添付を消してよいか（`editor` 以上の床の後）                 | 常に許可                                         |
| `after_attachment_delete`     | 添付を消した後の、親の側の後始末（下の「消した後の後始末」）                  | 何もしない                                       |

## チェックリスト（実施順）

| #   | ステップ                                                                                                                                                                                  | 変更箇所                                                                            |
| --- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| 1   | `validate_attachment_parent` に新しい `resource` の枝を足す。id の形（正規の表記か）を確かめ、親が実在することを親のサービスで確かめる。存在しない親は `NotFound { resource, id }` にする | `core/src/attachment_wiring.rs`                                                     |
| 2   | 親にレコード単位の編集制限があるなら、`authorize_attachment_upload` をその親の書き込みと同じ規則にする（編集できない人は付けられない）                                                    | 同上                                                                                |
| 3   | 親にレコード単位の閲覧制限があるなら、`authorize_attachment_read` をその親の読み取りと同じ規則にする。見えない親と存在しない親は、どちらも `Ok(false)` にする                             | 同上                                                                                |
| 4   | `authorize_attachment_delete` を決める。読み取りを絞ったなら、少なくとも「読めない人は消せない」にする。ふつうは upload と同じ規則                                                        | 同上                                                                                |
| 5   | 判定に要るサービスが `AttachmentParents` から届くか確かめる（下の「判定に使うサービス」）                                                                                                 | 同上（要るときだけ `rest/mod.rs`・`src-tauri/src/lib.rs` の 1 か所ずつ）            |
| 6   | 親を消したときに添付も消す。`sweep_item_attachments` と同じ形の掃除を、親の delete（1 件・一括）の両経路から呼ぶ                                                                          | `core/src/attachment_wiring.rs`・親の REST ハンドラと Tauri コマンド                |
| 7   | 画面に添付のパネルを置く。`items/ItemAttachments.svelte` を写し、`resource` を新しい名前にする。作成フォームからも上げるなら、資産定義に `type: 'file'` の欄を足す                        | `src/routes/(app)/<name>/`・`src/lib/banto/resources/<name>.ts`                     |
| 8   | 試験を足す（下の「試験」）                                                                                                                                                                | `core/src/attachment_wiring.rs`・`core/src/rest/tests.rs`・`src-tauri/src/tests.rs` |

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
                    // ユーザー名は、消して作り直すと別の人になる。名前を使い回すなら、
                    // `AttachmentCaller` に `uid` を足して比べる（add-comment-target.md の 2）。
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
- `authorize_attachment_upload` も同じ形で書く。こちらは親の**書き込み**の口と同じ
  規則にする（上の例なら「下書きは作成者と admin だけが編集できる」）。読み取りの
  フックを正しく書いても、これを常に許可のままにすると、`editor` なら誰でも他人の
  下書きにファイルを付けられる。
- 親の規則が**権限キー**（[add-permission.md](add-permission.md)）のときは、
  `caller.permissions`（`SessionPermissions`）を読む。経路が認可したセッションのもので、
  ロールと同じ 1 回の認可で読んである。親のサービスが「名前・ロール・権限キー」から
  可否を決めるなら、その 3 つをそのまま渡す。

  ```rust
  // 閲覧制限つきの報告は、権限キー `reports.restricted` を持つ人だけが読める。
  Ok(report) => Ok(!report.restricted || caller.permissions.has(&perms::REPORTS_RESTRICTED)),
  ```

- 添付先を増やしたら、最後の枝（知らない種類）は `Ok(false)` にしておく。次に添付先を
  足した人が判定を書き忘れても、漏れずに「見えない」で気づける。テンプレートが
  常に許可なのは、旧版の DB に残った `items` 以外の添付を掃除できるようにするため。

### 消した後の後始末

添付の id を持つ行が親の側にある場合（例: 画像の添付を、レコード内の決まった位置に
「図」として並べる表）は、添付を消したらその行も消す。`after_attachment_delete(parents, meta)`
に書く。`meta.resource` / `meta.resource_id` / `meta.id` で、消した添付と親が分かる。

```rust
pub async fn after_attachment_delete(parents: &AttachmentParents, meta: &AttachmentMeta) {
    if meta.resource == "reports" {
        // `forget_figure` は派生アプリが親のサービスに足す想定の例（テンプレートには無い）。
        if let Err(err) = parents.resources.reports.forget_figure(meta.id).await {
            eprintln!(
                "banto: 添付 {}（{} / {}）の図の行の削除に失敗しました: {err}",
                meta.id, meta.resource, meta.resource_id
            );
        }
    }
}
```

- REST も Tauri も `attachment_wiring::delete_attachment`（`AttachmentsService::delete` →
  監査の detail → このフック）を通るので、経路ごとに足さなくてよい。
- 呼ばれるのは「メタデータの削除が成功し、処理がそこまで到達したとき」。ファイルの削除の完了、
  親の側の後始末の完了、再試行は保証しない（ベストエフォート）。`AttachmentsService::delete` は
  先にメタデータを消し、ファイルの削除に失敗してもログを出して成功を返す。メタデータの削除の後に
  処理が中断するとフックは走らず、同じ id で再試行しても `NotFound` でフックに届かない。
  拒否された削除と、失敗した削除（存在しない id など）でも呼ばれない。
- 参照の整合性が必須のアプリは、このフックだけに任せない（例: 親の側の読み取りで消えた添付を
  無視する、定期的に掃除する）。
- 失敗のログには添付 id と親（`resource`・`resource_id`）を残す（上の例のとおり）。
- 失敗は記録して返さない（添付はもう消えているので、呼んだ側には成功を返し、監査も残す）。
- 親のレコードを消すときの掃除（`sweep_item_attachments` / `sweep_items_attachments`）では
  呼ばれない。親の行は親と一緒に消える。

### 拒否したときの答え

フックが `Ok(false)` を返したあとの応答は、同じファイルのガード
（`uploadable_attachment_parent`・`list_attachments`・`read_attachment_body`・
`read_attachment_thumbnail`・`deletable_attachment`）が決めていて、アプリごとに
書き換えない。

| 口                                 | 拒否のときの答え                                                                                      |
| ---------------------------------- | ----------------------------------------------------------------------------------------------------- |
| upload（親を指定）                 | 見つからない（404 / `NotFound`）。存在しない親と同じ。監査ログには `denied` を 1 行残し、書き込まない |
| 一覧（親を指定）                   | 空の一覧。添付の無い親・存在しない親と同じ                                                            |
| 本体・縮小画像（添付の id を指定） | 見つからない（404 / `NotFound`）。存在しない id と同じ                                                |
| 削除（添付の id を指定）           | 見つからない（404 / `NotFound`）。監査ログには `denied` を 1 行残し、消さない                         |

「権限がない（403）」を返さないのは、id を順に試す人に「その id は使われている」と
教えないため。id を指定する口は、要求に書かれた親ではなく、**保存してある添付の
メタから親を引いて**判定する。upload の拒否が存在しない親と同じ答えになるのは、
`validate_attachment_parent` が存在しない親に `NotFound { resource, id }` を返すとき
（`items` はそうなっている。足した枝もそう書く）。upload のガードは、実在確認、
フックの順に呼び、どちらもファイルの書き込みと成功の監査より前に済む。

### 判定に使うサービス

4 つの関数は `AttachmentParents`（親を調べるためのサービスの束）を受け取る。

- `pnpm banto add resource` で足したリソースは、`parents.resources.<name>` で届く
  （`AppResources`。何も足さなくてよい）。
- `items` と同じ形で手書きしたサービスは、`AttachmentParents` に欄を足し、
  `AttachmentParents::new` の引数を 1 つ増やす。呼び出しは 2 か所だけ
  （`core/src/rest/mod.rs` の `api_router` と、`src-tauri/src/lib.rs` の
  `attachment_parents`）。`rest::Services` と `AppState` の呼び出し箇所は変わらない。
- 呼んだ人は `AttachmentCaller`（`username`・`role`・`permissions`）。`username` は、upload が
  添付の `createdBy` に入れる値と同じ。`permissions` はそのセッションの権限キー
  （権限キーを登録していないアプリでは常に空）。`AttachmentCaller` を作るのは各経路の
  `attachment_caller` だけで、ハンドラやコマンドは触らない。
- `validate_attachment_parent` は呼んだ人を受け取らない（実在確認だけ）。親のサービスの
  `get` が「呼んだ人に見えるか」まで含めて答える作り（見えないものは `NotFound`）なら、
  「全部見える人」の値を作って渡さず、**実在確認用の読み取り**（`exists(id)` など、
  可視性を見ないもの）を親のサービスに別に持ち、ここからはそれを呼ぶ。

### 試験

- `attachment_wiring.rs` の単体試験で、新しい親について「見える人は読める・
  見えない人は空の一覧と `NotFound`・消せない人は `deletable_attachment` が `None`・
  編集できない人は `uploadable_attachment_parent` が `false`」。
- REST（`core/src/rest/tests.rs`）と Tauri（`src-tauri/src/tests.rs`）の両方で、
  見えない人が一覧・本体・縮小画像・削除のどれでも添付に届かないこと、同じ `editor`
  でも編集できない親には添付を付けられないこと（書き込まれず、監査は `denied` だけ）。
  テンプレートの `read_routes_hide_attachments_whose_parent_the_rule_refuses`・
  `attachments_read_commands_hide_what_the_parent_rule_refuses`・
  `upload_route_refuses_a_parent_the_rule_refuses`・
  `attachments_upload_refused_by_the_parent_rule_is_denied_and_not_found` などが手本になる
  （テンプレートは判定を試験用に差し込んでいる。派生アプリは実際の規則と実際の
  データで書けるので、`with_attachment_refusal_for_tests` は要らない）。

## 検証

```bash
cargo test -p admin-template-core attachment   # 判定と REST の口
pnpm verify:architecture                       # attachment-guard: 両経路がガードを通ること
pnpm check
```

`pnpm verify:architecture` の `attachment-guard` は、REST と Tauri が
`AttachmentsService` の `list_for_record`・`read_body`・`read_thumbnail`・`delete` を直接
呼んでいないこと、`upload` も直接呼ばず `upload_attachment` を通していること、
`upload_attachment` の前に `uploadable_attachment_parent` を、
`delete_attachment` の前に `deletable_attachment` を呼んでいること、`AttachmentCaller { … }` を各経路の
`attachment_caller` だけが作っていることを見る。
判定の中身（規則が正しいか）は見ないので、上の試験で確かめる。

## やってはいけないこと

- REST のハンドラや Tauri のコマンドに判定を直接書く（片方の経路だけが守られる）。
  判定は `attachment_wiring.rs` の関数に書く。
- 添付の口から `AttachmentsService` の読み取りを直接呼ぶ（親の判定を通らない）。
- 添付の口から `AttachmentsService::delete` を直接呼ぶ（`after_attachment_delete` が走らない。
  `delete_attachment` を通す）。
- 添付の口から `AttachmentsService::upload` を直接呼ぶ（保存の間に親が消されても、添付が残る。
  `upload_attachment` を通す）。
- `validate_attachment_parent` に書き込みや、呼ぶ人で答えが変わる判定を入れる（upload のあとの
  再検査と `banto-serve check-attachments` からも呼ばれる）。
- upload の口から `validate_attachment_parent` だけを呼ぶ（実在確認は呼んだ人を
  見ない。`uploadable_attachment_parent` を通す）。
- 拒否を 403 にする、拒否の理由を応答に書く（id が使われていることが漏れる）。
- 要求に書かれた `resource`・`resourceId` を、id 指定の口の判定に使う（保存してある
  メタの親を使う）。

## 関連

- [docs/conventions.md](../conventions.md) §1 — 両経路で同じ認可と監査
- [add-resource.md](add-resource.md) — 親にするリソースの足し方
- [add-comment-target.md](add-comment-target.md) — 同じリソースにコメント（経過メモ）も付ける
- [remove-optional-assets.md](remove-optional-assets.md) — 添付を使わないなら外す
- [docs/design/attachments-plan.md](../design/attachments-plan.md) §3.5 — 添付の API
