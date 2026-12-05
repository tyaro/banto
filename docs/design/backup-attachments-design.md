# 内蔵バックアップに添付ファイルを含める 設計メモ — Issue #1162

作成日: 2026-12-06
状態: **実装済み**（Issue #1162 の PR）。形式（SQLite に埋め込む）と、添付を含まない今までのバックアップを受け付けることは、オーナーと決めた。
トラック: 保守者向け（トラックA）
関連: Issue #1162、`crates/banto-admin-services/src/backup.rs`（実装と doc コメントが一次情報）、
[attachments-plan](attachments-plan.md) §3.3（添付の置き場所）、conventions §1・§2・§3・§4・§11、
[ADR-0002](../adr/0002-minimal-dependencies.md)（依存を足さない）、[ADR-0034](../adr/0034-owner-identity-builtin-admin.md) §9（リストアの候補の検査）

## 1. 目的

内蔵のバックアップ（SQLite）で、DB と、その時点の `attachments` 表が指す実体を **同じ時点のものとして 1 回の操作で**
保存し、戻す。これまでは DB だけが対象で、戻すと行と実体が食い違うことがあった。PostgreSQL は対象外のまま（今どおり断る）。

## 2. 形式 — バックアップは今と同じ `.sqlite3` 1 本

`VACUUM INTO` で取ったスナップショットのファイルに、次の表を足す。新しい crate は足さない
（`sha2` は添付で使っている workspace の依存。ADR-0002）。ダウンロード・アップロードの口（REST・Tauri）は変わらない。

```sql
CREATE TABLE banto_backup_attachment_files (
  attachment_id INTEGER NOT NULL,          -- スナップショットの attachments.id
  kind          TEXT    NOT NULL CHECK (kind IN ('body', 'thumb')),
  size_bytes    INTEGER NOT NULL,          -- content のバイト数
  sha256        TEXT    NOT NULL,          -- content の SHA-256（16 進の小文字）
  content       BLOB    NOT NULL,
  PRIMARY KEY (attachment_id, kind)
);
```

- `body` は本体 `{id}`、`thumb` はサムネイル `{id}.thumb.jpg`（行の `has_thumbnail` が真で、ファイルがあるときだけ）。
- **表があること**が「添付を含むバックアップ」の印になる。行が 0 件でも表は作る（添付が 0 件の DB の、添付を含むバックアップ）。
- **表が無いファイル**は、今までの形式（添付を含まない）として扱う。受け付けて DB だけを戻し、添付フォルダには触らない。
- この表は migration ではない。アプリの DB には無く、適用のときに消す（§5.2）。`_sqlx_migrations` の検査には関わらない。

## 3. 層と配線

- `BackupService` は `banto-attachments` に依存しない（conventions §2・§4。添付はオプションで、scaffold が crate ごと外す）。
  添付フォルダは**配線の層が渡す**: `BackupService::with_attachments_dir(..)` と
  `BackupService::apply_pending_restore_at_startup_with_attachments(db_path, manifest, attachments_dir)`。
  `with_migrations` と同じ形。サービスが知るのは `attachments` 表の 4 列（`id`・`size_bytes`・`sha256`・`has_thumbnail`）と、
  ファイル名の決まり（`{id}`・`{id}.thumb.jpg`）だけ。
- テンプレートの配線は `admin_template_core::startup::sqlite_attachments_dir(db_path)` の 1 か所で決める
  （`banto_attachments::sqlite_base_dir`）。scaffold が添付を外すと、この関数が `None` を返す形に差し替わる。
- 添付フォルダを渡していないとき:
  - スナップショットに `attachments` の行が無い（または表が無い）→ 空の表を足す（添付 0 件を含むバックアップ）。
  - 行がある → 表を足さない（今までの形式。一覧に「添付を含まない」と出る）。渡さない配線のままの下流は、今までと同じ動きになる。
- 今までの `apply_pending_restore_at_startup(db_path, manifest)` は残す（添付フォルダなしで同じ処理を呼ぶ）。

## 4. 作成

1. `VACUUM INTO` で、一覧の対象外の名前（`.backup-<pid>-<nonce>.tmp`）にスナップショットを取る。
2. そのファイルを別の接続で開き（`journal_mode = DELETE`）、1 つのトランザクションで表を作って、スナップショットの
   `attachments` の行を id 順に読み、行ごとに実体を読んで入れる。
   - 本体は、行の `size_bytes`・`sha256` と照らす。無い・サイズが違う・ハッシュが違うときは、**その回は失敗**。
   - サムネイルは行にハッシュが無いので、読んだ内容のサイズとハッシュを表に書く。`has_thumbnail` が真でファイルが無いときは
     入れない（本体から作った派生物で、今の DB でも開けない状態をそのまま写す）。
3. 接続を閉じ、正式な名前（`banto-YYYYMMDD-HHMMSS(-N).sqlite3`）へ rename する。
4. 途中で失敗したら一時ファイルを消してエラーを返す。**成功のバックアップとして一覧に出ない**。
   REST・Tauri は失敗を監査に `backup_failed` として残す（成功は今までどおり `backup`）。
5. 作成は 1 つのサービスの中で直列にする（rename は Windows で上書きになるので、名前の取り合いを避ける）。

DB のスナップショットが先なので、取っている間の添付の追加・削除はバックアップの中身を食い違わせない。
スナップショットの後に消された添付は「実体が無い」で失敗になり、もう一度取れば通る。

## 5. 検証と適用

### 5.1 検証（予約のときと、起動時の適用の直前の 2 回）

今までの検査（整合性・必須の表・migration の履歴・アプリの起動条件）に加えて、表があるファイルでは次を見る。
1 つでも外れたら、候補の内容の問題として断る（起動時は予約を消す）。

- 候補の `attachments` の行ごとに `body` が 1 つあり、サイズと SHA-256 が行と一致し、`content` を実際にハッシュした値も一致する。
- `body` の件数が行の件数と同じ（行の無い `body` が無い）。
- `thumb` は、`has_thumbnail` が真の行のものだけで、サイズとハッシュが表の値と一致する。

### 5.2 適用（起動時、プールを作る前）

`A` = 添付フォルダ、`S` = `A.restore-staging`、`O` = `A.restore-old`（どれも同じ親フォルダなので rename で入れ替えられる）。
`P` = 予約ファイル、`D` = DB。

0. **前回の途中の片付け**:
   - 印 `restore-strip-pending`（下の 6）があれば、`D` から埋め込みの表を消して印を消す。
   - `O` があり `P` もある → 入れ替えの途中で落ちた。**巻き戻す**（`A` があれば `S` へ rename、`O` を `A` へ rename）。そのあと最初からやり直す。
   - `O` があり `P` が無い → DB の入れ替えまで済んでいる。`O` を消す。
   - `.backup-*.tmp` の残りを消す。
1. `P` を検証する（§5.1）。
2. 今の `D` を checkpoint する（今までどおり）。
3. `P` に表があり、添付フォルダが渡されていれば、`S` を空にして実体を展開する（書く前にもう一度ハッシュを照らす）。
4. **適用前の自動バックアップ**（`pre-restore-*`）: 今の `D` を一時名へコピーし、今の `A` の実体を §4 と同じ決まりで入れて、正式な名前へ rename する。
   今の DB と実体が食い違っていて入れられないときは、リストアを止めない: DB だけの `pre-restore-*` を作り、
   これから入れ替える `A` を `A.pre-restore-<stamp>` へ**コピー**して残す（警告を出す）。
5. `A` を `O` へ rename（`A` が無ければ空の `O` を作る）→ `S` を `A` へ rename。
6. 印 `restore-strip-pending` を書く → 古い `-wal`・`-shm` を消す → `P` を `D` へ rename（ここで DB が替わる）。
7. `D` から埋め込みの表を消して `VACUUM` し、印を消す（失敗しても起動は止めない。印が残り、次の起動で消す）。
8. `O` を消す。

落ちた場所ごとの次の起動:

| 落ちた場所            | 残るもの                      | 次の起動                                                        |
| --------------------- | ----------------------------- | --------------------------------------------------------------- |
| 1〜4 の途中           | `P`。今の `A`・`D` はそのまま | 最初からやり直す（`pre-restore-*` がもう 1 つ増えることがある） |
| 5 の途中・5 と 6 の間 | `P`・`O`                      | 巻き戻して最初からやり直す                                      |
| 6 の rename の後      | `O`・印（`P` は無い）         | 表を消し、`O` を消す。DB も添付も新しい側                       |
| 7 の途中              | 印                            | 表を消す                                                        |

今の添付は 4 の `pre-restore-*`（または `A.pre-restore-<stamp>`）に入ってから 5 で動かすので、どこで落ちても、
今の添付も戻す添付も失わない。表が無い予約（今までの形式）と、添付フォルダを渡していない配線では、3・5・8 を飛ばす（`A` に触らない）。

## 6. 画面と API

- `BackupInfo`・`PendingRestoreInfo` に `attachmentCount`（`number | null`）を足す。`null` は「添付を含まない」（表が無い、または読めない）。
  一覧と予約の表示で、`null` に「添付を含まない」、1 件以上に件数を出す。0 件は何も出さない。
- 一覧のたびに各ファイルを読み取り専用（`immutable`）で開いて表の有無と件数を見る。
- `AppliedRestoreInfo` に `restored_attachment_count`（`Option<u64>`）を足し、`restore_applied` の監査の detail に入れる。

## 7. 限界

- LAN 経由のアップロードの上限（256 MB）とダウンロード（全体をメモリに読む）は変えていない。添付が多いと、
  バックアップがこの上限を超える。その場合はサーバの `backups/<DB 名>/` に直接置いて「このバックアップからリストア」を使う。
- SQLite の添付フォルダは DB の親フォルダごと（attachments-plan §3.3）。同じフォルダに DB を 2 つ置く構成では添付フォルダも共有になり、
  片方のリストアが両方の添付を入れ替える（添付の id が衝突するので、もともと支えていない構成）。
- 行の無い実体（孤児）はバックアップに入らず、リストアの入れ替えで消える。
