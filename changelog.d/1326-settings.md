- fix(settings): 設定の各節で、読み込みの失敗が既定値・「無効」・「無い」に見えるのを直した（#1326）。
  一度も読めていない値は、入力欄と保存ボタンを出さず、失敗の表示と再読み込みを出す（監査ログの保持期間・バックアップ・システム情報・PostgreSQL のバックアップ・LAN アクセス・ログイン不要モードと権限・自動ログイン・機械用 API トークン・ログイン画面のお知らせ・資料のフォルダ）。失敗はそのカードにだけ出す。後の再読み込みだけが失敗したときは前の値を残して知らせ、権限の拒否（403・401）では前の値を隠す。
  - 拒否された読み込みでは「通信状態を確認し、再読み込みしてください」を出さず、権限が無い旨・ログインし直す旨を出す（失敗の表示を使う全画面）。
  - クライアント側ページングの一覧（`ResourceClientGrid`）は、後の読み込みが拒否されたら前の行と件数を出さない。拒否の後に届いた保存の応答でも行を戻さない（次の読み込みの成功まで）。
  - バックアップは一覧と復元の予約を別々に読む。どちらかが拒否されたら一覧・予約・操作の欄を隠し、それ以外の失敗はその部分にだけ出す。復元を予約した後の読み直しに失敗したら、予約の状態を確かめられていないと出す（「予約なし」に見せない）。拒否で隠した後に予約の成功が届いても、次の読み込みの成功まで隠したままにする。
  - 再読み込みを重ねても、古い応答が入力中の値を上書きしない（お知らせ・資料のフォルダ・監査ログの保持期間）。
  - LAN アクセスの状態は、ファイアウォールの案内などからの読み直しが拒否されたときも隠して失敗を出す。
  - 文言キー `resource.loadErrorForbidden`・`resource.loadErrorUnauthorized` を追加し、`settings.savedValuesUnavailable`・`settings.loginNoticeRetry`・`settings.documentsDirRetry` を削除した。`backup.pendingUnknown` も追加した。
  - **B（コピーしたテンプレート）**: `lib/resource/valueRead.svelte.ts`（新規）、`lib/resource/loadFailure.ts`・`ResourceLoadError.svelte`・`readState.svelte.ts`・`ResourceClientGrid.svelte`、`routes/(app)/settings/` の `+layout.svelte`・各 `*Section.svelte`・`MachineTokensCard.svelte`・`PostgresBackups.svelte`・`LoginNoticeCard.svelte`・`DocumentsDirCard.svelte`・`authSettingsStore.svelte.ts`・`systemInfoStore.svelte.ts`、`messages/ja.json`・`en.json` を取り込む。`reloadAuthSettings()` は無くなり、`authSettingsStore.open()`（設定に入るとき）・`load()`（読み直し）を使う。2 つのストアの `error` は `string` から `ProviderError` になった。
