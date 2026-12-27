# レシピ: `banto-serve` を動かし続ける（常駐運用）

作成日: 2026-12-27（Issue #1338。トラックB＝アプリ作者向け）

`banto-serve` を社内の PC やサーバーで動かし続けるときの手引き。`banto-serve` はテンプレートが持つ
Tauri 不要のサーバーで、コピーしたアプリが自分のものとして使う。環境変数・HTTPS・バックアップの
詳しい説明は [lan-access.md](lan-access.md) と [database-backup.md](database-backup.md) にある。
ここでは、動かし続けるために要ることだけを書く。

例は Windows では `C:\banto`、Linux では `/opt/banto`（実行ファイル）と `/var/lib/banto`（データ）を
使う。場所・利用者名・ポートは自分の環境に読み替える。

**確かめた範囲**: コマンドの表示と終了コードは Windows で実際に動かして確かめた。タスク スケジューラへの
登録と権限の設定、Linux の例（systemd・cron）は**実行して確かめていない**。本番の前に試すこと。

## 最初に用意するもの

配布するのは、画面を組み込んだ（`embed-ui`）release ビルドの 1 ファイル。

```sh
pnpm --filter admin-template build
cargo build --release -p admin-template-core --bin banto-serve --features embed-ui
# できるもの: target/release/banto-serve（Windows は banto-serve.exe）
```

PostgreSQL を使うなら `--features embed-ui,postgres`。アプリ名を変えたあとは、パッケージ名を
読み替える。

- **専用の、権限の低いユーザー**で動かす。管理者や `root` で動かさない。
- **SQLite では、`BANTO_DB` を必ず絶対パスで指定する。** 未指定の既定は `./banto-dev.sqlite3`（作業フォルダーの下）
  なので、起動のしかたで作業フォルダーが変わると別の DB ができる。PostgreSQL では接続 URL を指定し、
  添付の保存先 `BANTO_ATTACHMENTS_DIR` も絶対パスで指定する（[DB の選択](database-backup.md#db-の選択banto_db)）。
- **秘密（PostgreSQL の URL とパスワード）は、コマンドラインにも、誰でも読めるファイルにも書かない。**
  下の例のように、サービスのユーザーと管理者だけが読めるファイルに置く。
- 最初の管理者のパスワードは、ファイルや引数に書かず、`create-admin` の非表示の入力で入れる。
- 同じ SQLite の DB を、2 つのサーバーやデスクトップ版で同時に開かない（`banto-serve` は二重起動を
  断らない。ポートが違えば 2 つとも起動する）。

## Windows: タスク スケジューラで動かす

`banto-serve` は Windows のサービスとして作られていない。サービスにするには別の道具が要る。
ここでは OS に付いているタスク スケジューラを使う。

### フォルダーと環境変数

`C:\banto` に `banto-serve.exe` を置き、`data`・`logs`・`backups` のフォルダーを作る。環境変数は
タスクに直接渡せないので、ファイル `C:\banto\env.cmd` に書く（パスは英数字にする。値の中の `%` は
`%%` と書く）。

```bat
@echo off
set "BANTO_DB=C:\banto\data\app.sqlite3"
set "BANTO_BIND=0.0.0.0"
set "PORT=8721"
```

起動用の `C:\banto\run-banto.cmd`。ログを 3 世代残してから起動し、終了コードをそのまま返す。

```bat
@echo off
call C:\banto\env.cmd
cd /d C:\banto
if exist logs\banto-serve.2.log move /y logs\banto-serve.2.log logs\banto-serve.3.log >nul
if exist logs\banto-serve.1.log move /y logs\banto-serve.1.log logs\banto-serve.2.log >nul
if exist logs\banto-serve.log move /y logs\banto-serve.log logs\banto-serve.1.log >nul
C:\banto\banto-serve.exe >> logs\banto-serve.log 2>&1
exit /b %ERRORLEVEL%
```

権限は、管理者の PowerShell で次のように絞る（`banto-svc` は作っておいた専用ユーザー）。実行ファイルと
スクリプトは読むだけ、`data`・`logs`・`backups` だけに書けるようにする。

```powershell
icacls C:\banto /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' 'banto-svc:(OI)(CI)RX'
icacls C:\banto\data /grant 'banto-svc:(OI)(CI)M'
icacls C:\banto\logs /grant 'banto-svc:(OI)(CI)M'
icacls C:\banto\backups /grant 'banto-svc:(OI)(CI)M'
```

### 最初の管理者を作り、手で起動してみる

```powershell
cmd /c 'call C:\banto\env.cmd && C:\banto\banto-serve.exe create-admin --username owner'
C:\banto\run-banto.cmd
```

2 つめは起動したままになる。別の端末で [ヘルスチェック](#見張る)を確かめ、Ctrl-C で止める。表示は
`logs\banto-serve.log` に出る。

### タスクに登録する

```powershell
$action = New-ScheduledTaskAction -Execute 'C:\banto\run-banto.cmd' -WorkingDirectory 'C:\banto'
$trigger = New-ScheduledTaskTrigger -AtStartup
$settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) `
  -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew `
  -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$cred = Get-Credential -UserName "$env:COMPUTERNAME\banto-svc" -Message 'タスクを実行するユーザー'
Register-ScheduledTask -TaskName 'banto-serve' -Action $action -Trigger $trigger -Settings $settings `
  -User $cred.UserName -Password $cred.GetNetworkCredential().Password -RunLevel Limited
Start-ScheduledTask -TaskName 'banto-serve'
```

- `-ExecutionTimeLimit ([TimeSpan]::Zero)` が要る。既定のままだと、時間制限（3 日）でタスクが
  止められる。
- ユーザーに「バッチ ジョブとしてログオン」の権利が要る（`secpol.msc` の「ユーザー権利の割り当て」）。
- 失敗時の再起動（`-RestartCount`）が、プログラムが失敗の終了コードで終わった場合にも働くかは
  確かめていない。止まったことには[ヘルスチェック](#見張る)で気づけるようにする。

## Linux: systemd で動かす

専用ユーザー `banto` を作り、`/opt/banto/banto-serve` を置く（所有者は `root`）。データのフォルダー
`/var/lib/banto` は `banto` が書けるようにする。

環境変数のファイル `/etc/banto/banto.env` は `root` だけが読めるようにする
（`sudo install -m 600 /dev/null /etc/banto/banto.env` で空のファイルを作ってから編集する）。
下の手順でシェルでも読み込むので、空白や記号（`&` など）を含む値は `'…'` で囲む。

```sh
BANTO_DB=/var/lib/banto/app.sqlite3
BANTO_BIND=0.0.0.0
PORT=8721
```

`/etc/systemd/system/banto.service`:

```ini
[Unit]
Description=banto-serve
After=network-online.target
Wants=network-online.target
StartLimitIntervalSec=300
StartLimitBurst=5

[Service]
User=banto
Group=banto
WorkingDirectory=/var/lib/banto
EnvironmentFile=/etc/banto/banto.env
ExecStart=/opt/banto/banto-serve
Restart=on-failure
RestartSec=10
# 2 は環境変数や引数の誤り。直すまで何度起動しても同じ
RestartPreventExitStatus=2
TimeoutStopSec=30
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=full

[Install]
WantedBy=multi-user.target
```

```sh
# 最初の管理者（環境変数のファイルを読み込み、banto ユーザーで実行する）
sudo sh -c 'set -a; . /etc/banto/banto.env; exec runuser -u banto -- /opt/banto/banto-serve create-admin --username owner'
sudo systemctl daemon-reload
sudo systemctl enable --now banto
systemctl status banto
```

`ProtectSystem=full` は `/usr`・`/boot`・`/etc` を読み取り専用にする。データは `/var/lib/banto` に
置くので影響しない。

## 外からの接続と HTTPS

- ファイアウォール（Windows）: [lan-access.md の「ファイアウォールの許可に必要な情報」](lan-access.md#ファイアウォールの許可に必要な情報windows)。
  Linux は使っているファイアウォールで `PORT` の TCP を、使う端末の範囲にだけ許可する。
- HTTP は平文。HTTPS はリバースプロキシで: [lan-access.md の Caddy の例](lan-access.md#リバースプロキシでのtls終端caddy-例)。
  この構成では `BANTO_BIND=127.0.0.1` にする。

## 止め方と更新

### 安全な停止が働く場合

停止の合図を受けると、新しい書き込みを断り、受け付けた書き込みを最大 10 秒待ってから終わり、
`shutting down (<合図>)` と表示する（[停止の説明](lan-access.md#banto-servetauri-不要のサーバー)）。

| 止め方                                                | 停止処理                                                           |
| ----------------------------------------------------- | ------------------------------------------------------------------ |
| `systemctl stop`・`docker stop`（SIGTERM）            | 働く                                                               |
| コンソールの Ctrl-C・Ctrl-Break                       | 働く                                                               |
| Windows のコンソールのウィンドウを閉じる              | 働く（OS が待つのは約 5 秒）                                       |
| Windows のシャットダウン                              | 受ける作りだが、タスクで動かした場合に合図が届くかは確かめていない |
| タスク スケジューラの「終了」（`Stop-ScheduledTask`） | **確かめていない。働くと考えないこと**                             |
| `Stop-Process`・タスク マネージャー・`kill -9`        | 働かない                                                           |

強制終了でも、DB の 1 つの書き込みは確定か取り消しのどちらかになる。ただし添付の行と本体が
食い違うことはある（[添付の点検](#見張る)）。タスクで動かしている場合は、使っている人がいない時に
止め、プロセスが残っていないかを確かめる。

```powershell
Stop-ScheduledTask -TaskName 'banto-serve'
Get-Process banto-serve -ErrorAction SilentlyContinue   # 何も出なければ止まっている
```

残っていた場合は、表示された `Id` を指定して `Stop-Process -Id <Id>` で止める（停止処理は通らない）。

### 更新の手順

**止めてから、最後のバックアップを取る。** 動いたまま取ると、そのあと止めるまでに入った変更が
バックアップに無く、元の版に戻したときに消える。

1. 新しい `banto-serve` をビルドする。コピーしたアプリに Banto の新版を取り込むときは
   [upgrading.md](../upgrading.md) を読む。
2. サーバーを止め、プロセスが残っていないことを確かめる。同じ DB を使うほかのもの（デスクトップ版、
   DB に書き込む自作の処理）も止める。
3. 止めたまま、**今の（古い）実行ファイル**でバックアップを取り、終了コードが 0 であることを確かめる。
   サーバーが止まっていても取れる。

   ```powershell
   cmd /c 'call C:\banto\env.cmd && C:\banto\banto-serve.exe backup --out C:\banto\backups\before-update.sqlite3'
   ```

   ```sh
   sudo -u banto env BANTO_DB=/var/lib/banto/app.sqlite3 /opt/banto/banto-serve backup --out /var/lib/banto/export/before-update.sqlite3
   ```

   同じ名前のファイルがあると止まるので、更新のたびに名前を変える。

4. 古い実行ファイルを別名で残してから、新しいものに置き換える。
5. 起動して、ログ・`/api/health/ready`・ログインを確かめる。

**PostgreSQL の場合**は、`backup --out` を使えず、画面からの保存はサーバーが動いている間にしかできない。
利用者と機械からの接続を先に止め（プロキシやファイアウォールで、作業する端末だけにする）、
設定画面で保存して完了を確かめてから、サーバーを止める。更新の前に
[旧世代の復元手段](database-backup.md#アプリを更新する前に旧世代の復元手段を確保する)（保管 ID・古い実行ファイル・
設定・別の DB への試験復元）を用意する。

### 元の版に戻す（SQLite）

起動時に DB の移行が適用される。**移行したあとの DB は、古い版では開けない**
（`migration … was previously applied but is missing in the resolved migrations` で止まる）。
画面も開けないので、更新前のバックアップを「リストアの予約」の名前で置いて、古い版を起動する。
**更新のあとに入った変更は、戻すと無くなる。**

1. サーバーと、同じ DB を使うほかのものを止め、プロセスが残っていないことを確かめる。
2. 今の状態も取っておく。止めたまま、**新しい実行ファイル**で `backup --out` を実行する（更新の手順 3 と同じ。
   名前は `before-rollback` などに変える）。取れないときは、データのフォルダー（DB・`attachments`・`backups`）を
   丸ごと別の場所へコピーする。
3. 予約を置くフォルダー `<DB のフォルダー>/backups/<DB のファイル名>/` を見る。
   **`restore-pending.sqlite3`（前の予約）か `restore-in-progress`（途中で止まったリストアの印）があれば、
   ここで止める。** 上書きしたり消したりせず、それが何かを確かめてから決める。
4. 更新前のバックアップを、その名前で**コピーする**（移動しない。予約が不正と判断されると、そのファイルは
   消される）。次の例は、同じ名前のファイルがあると上書きせずに失敗する。

   ```powershell
   New-Item -ItemType Directory -Force C:\banto\data\backups\app.sqlite3 | Out-Null
   [IO.File]::Copy('C:\banto\backups\before-update.sqlite3', 'C:\banto\data\backups\app.sqlite3\restore-pending.sqlite3', $false)
   ```

   ```sh
   sudo -u banto mkdir -p /var/lib/banto/backups/app.sqlite3
   sudo -u banto sh -c 'set -C; cat /var/lib/banto/export/before-update.sqlite3 > /var/lib/banto/backups/app.sqlite3/restore-pending.sqlite3'
   ```

   **失敗したら起動しない。** 途中まで書かれたファイルが残っていないかも確かめる。

5. 古い実行ファイルに戻して起動する。ログに
   `起動時にリストアを適用しました（適用前の自動バックアップ: pre-restore-….sqlite3）` と出ることを確かめる。
   出なければ戻っていないので、利用を再開しない。
6. `/api/health/ready`・ログイン・データを見て、`banto-serve check-attachments` で添付も確かめてから、
   利用を再開する。

この手順は、移行の記録だけを変えた DB（添付なし）で、Windows で試した。実際の新旧 2 つの版と、添付がある DB では
試していないので、更新の前に別のフォルダーで一度通しておく。

**バックアップのファイルを `BANTO_DB` の場所へ直接置かない。** 中に入っている添付ファイルが取り出されない。
PostgreSQL は[試験復元と切替の手順](database-backup.md#postgresql-バックアップ一式を試験復元する)に従う。

## バックアップを毎日とる

`banto-serve backup --out` は、サーバーが動いたまま、DB と添付を 1 ファイルに書き出す
（[詳しい説明](database-backup.md#アプリを起動せずにファイルへ書き出すbanto-serve-backup---out1176)）。

- 終了コードは 0 = 作った、1 = 作れなかった、2 = 引数の誤り。
- 出力先が既にあると上書きせずに 1 で止まる（`出力先 … は既にあります`）。名前に日時を入れる。
- 出力先のフォルダーは先に作る。DB のあるフォルダーの下の `backups/` は、アプリが使うので出力先にしない。
- **画面で決める[「残す数」](database-backup.md#残す数を決めて古いものを自動で消す1331)は、この書き出しには
  効かない。** 古いものは自分で消す。
- **[「最後のバックアップ」](database-backup.md#最後のバックアップからの経過を知らせる1356)にも数えない。**
  この方法だけで取るなら、管理者へのお知らせは日数を 0 にして止め、下の終了コードの確認で失敗に気づく。
- **同じ PC の中だけに置かない。** 別の PC やサーバーへも写す。
- **PostgreSQL では使えない**（`PostgreSQL では非対応です` で 1）。
  [PostgreSQL のバックアップ運用](database-backup.md#postgresql-利用時のバックアップ運用)を使う。

### Windows

`C:\banto\backup.ps1`（Windows PowerShell で読めるように、UTF-8（BOM 付き）で保存する）:

```powershell
$ErrorActionPreference = 'Stop'
$env:BANTO_DB = 'C:\banto\data\app.sqlite3'
$dir = 'C:\banto\backups'
$out = Join-Path $dir ('app-{0:yyyyMMdd-HHmmss}.sqlite3' -f (Get-Date))

cmd /c "C:\banto\banto-serve.exe backup --out $out >> C:\banto\logs\backup.log 2>&1"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# 別の PC へ写す（使うときは行頭の # を外し、写し先を指定する）
# Copy-Item -LiteralPath $out -Destination '\\fileserver\banto-backups\'

# 新しい 14 個より古いものを消す。最初は -WhatIf で一覧を出すだけ
Get-ChildItem -LiteralPath $dir -File -Filter 'app-*.sqlite3' |
  Where-Object Name -match '^app-\d{8}-\d{6}\.sqlite3$' |
  Sort-Object Name -Descending |
  Select-Object -Skip 14 |
  Remove-Item -WhatIf
```

手で `powershell -NoProfile -File C:\banto\backup.ps1` を実行し、`WhatIf:` に出る一覧が消してよいもの
だけであることを確かめてから、`-WhatIf` を外す。バックアップに失敗した回は、何も消さない。

毎日 2 時に実行するタスク:

```powershell
$action = New-ScheduledTaskAction -Execute 'powershell.exe' `
  -Argument '-NoProfile -ExecutionPolicy RemoteSigned -File C:\banto\backup.ps1'
$trigger = New-ScheduledTaskTrigger -Daily -At 2:00
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable
$cred = Get-Credential -UserName "$env:COMPUTERNAME\banto-svc" -Message 'タスクを実行するユーザー'
Register-ScheduledTask -TaskName 'banto-backup' -Action $action -Trigger $trigger -Settings $settings `
  -User $cred.UserName -Password $cred.GetNetworkCredential().Password -RunLevel Limited
```

失敗は、タスクの「前回の実行結果」（0 以外）で分かる。`banto-serve` のエラー文は `logs\backup.log` に
残る（写しの失敗は残らない）。定期的に見るか、監視の道具に拾わせる。

```powershell
(Get-ScheduledTaskInfo -TaskName 'banto-backup').LastTaskResult
```

### Linux（cron）

`/opt/banto/backup.sh`（`chmod 755`）。出力先は先に作る（`sudo -u banto mkdir /var/lib/banto/export`）。`set -e` があるので、
バックアップに失敗した回は後の行を実行しない。

```sh
#!/bin/sh
set -eu
export BANTO_DB=/var/lib/banto/app.sqlite3
dir=/var/lib/banto/export
out="$dir/app-$(date +%Y%m%d-%H%M%S).sqlite3"

/opt/banto/banto-serve backup --out "$out"

# 別の PC へ写す（使うときは行頭の # を外し、写し先を指定する）
# scp "$out" backup@fileserver:/srv/banto-backups/

# 14 日より古いものの一覧。確かめてから、-print を -delete に変える
find "$dir" -maxdepth 1 -type f -name 'app-????????-??????.sqlite3' -mtime +14 -print
```

`/etc/cron.d/banto-backup`（失敗は `syslog` にも残す）:

```
0 2 * * * banto /opt/banto/backup.sh >>/var/lib/banto/backup.log 2>&1 || logger -p user.err "banto backup failed"
```

戻し方は[設定画面のリストア](database-backup.md#sqlite-バックアップリストア設定画面m17)。バックアップは、
ときどき実際に戻して確かめる。

## 見張る

- **ヘルスチェック**（ログイン不要。[詳しい説明](lan-access.md#ヘルスチェック監視リバースプロキシ向け)）:
  `GET /api/health` はプロセスが応えれば 200 `{"status":"ok"}`、`GET /api/health/ready` は DB も
  応えれば 200、応えなければ 503 `{"status":"unavailable"}`。通知には `ready` を使う。

  ```powershell
  Invoke-RestMethod http://127.0.0.1:8721/api/health/ready -TimeoutSec 5   # 503 や接続できないときは例外
  ```

  ```sh
  curl -fsS --max-time 5 http://127.0.0.1:8721/api/health/ready
  ```

  `BANTO_BIND` を特定の IP アドレスにした場合は、そのアドレスを指定する。

- **添付の点検**（読み取りだけ。[詳しい説明](database-backup.md#添付の食い違いを点検するbanto-serve-check-attachments1333)）:
  `banto-serve check-attachments` を `BANTO_DB` を指定して実行する。終了コードは 0 = 食い違い無し、
  1 = 点検できない、2 = 引数の誤り、3 = 食い違いあり。添付を外した構成には無い。

  ```powershell
  cmd /c 'call C:\banto\env.cmd && C:\banto\banto-serve.exe check-attachments'
  ```

## ログ

`banto-serve` のログは**標準出力と標準エラーだけ**で、自分ではファイルに書かない。出す量を変える設定も、
保存の期限や世代の機能も無い。出るのは、起動時の DB の場所と URL、停止、エラー、DB が応えなくなった・
戻ったとき（`health: the database does not answer` / `answers again`）など。要求ごとのアクセスの記録は
出ない（操作の記録は、設定画面の監査ログ）。

- Windows: 上の `run-banto.cmd` が `C:\banto\logs\banto-serve.log` に書き、起動のたびに 3 世代まで
  回す。起動に失敗して再起動を繰り返すと、古い世代から消える。
- Linux: journal に入る。`journalctl -u banto -e`。保存の量は journald の設定で決まる。

## 困ったとき

起動に失敗した理由はログの `banto-serve:` の行に出る。環境変数の誤りは終了コード 2、そのほかの
起動の失敗は 1。

| 表示・症状                                                                                         | 原因と対処                                                                                                                                                                      |
| -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `PORT="…" は使えません` など + `環境変数を直してから起動してください`（2）                         | `PORT`・`BANTO_BIND`・`BANTO_VIEWER_PUBLIC`・`BANTO_PG_MAX_CONNECTIONS` の値の誤り（[一覧](lan-access.md#banto-servetauri-不要のサーバー)）                                     |
| `アドレス … のポート … で待ち受けられません`                                                       | ポートが使用中・権限なし・この PC に無いアドレス。表示の次の行に従う。二重に起動していないかを確かめる                                                                          |
| `ログインなしの設定で、閲覧公開も無効です…`                                                        | 管理者を作る前の新しい DB。**作ったはずなのに出る場合は、別の DB を開いている**（`BANTO_DB` の指定漏れ、作業フォルダーの違いで `banto-dev.sqlite3` ができていないかを確かめる） |
| `DB のファイル … がありません`（`backup`・`check-attachments`）                                    | `BANTO_DB` のパスの誤り                                                                                                                                                         |
| `unable to open database file (code 14)`                                                           | DB のフォルダーが無い、または実行ユーザーに権限が無い                                                                                                                           |
| `database is locked (code 5)`（起動時は `初回起動の既定設定を書き込めませんでした: …` として出る） | ほかのプロセスが DB に書き込み中。もう 1 つの `banto-serve`・デスクトップ版・DB を開いた道具を閉じる                                                                            |
| `file is not a database (code 26)`                                                                 | `BANTO_DB` が DB でないファイルを指している、または壊れている。バックアップから戻す                                                                                             |
| `migration … was previously applied but is missing…`                                               | 新しい版が使った DB を、古い版で開いた。新しい版を使うか、[元の版に戻す](#元の版に戻すsqlite)                                                                                   |
| `この DB は v8.0.0 より前の版のものです`                                                           | [upgrading.md の v8.0.0](../upgrading.md#42-v800-基準の作り直しdb-を作り直すデータの移行は無い)                                                                                 |
| `前回のリストアが途中で止まり、添付フォルダを元に戻せませんでした…`                                | 何も消していない。ファイルを開いているほかのプログラム・権限・空き容量を直して、もう一度起動する                                                                                |
| `前回のリストアの後片付けがまだ終わっていないため、バックアップを作成できません`                   | サーバーを一度起動して後片付けを終わらせてから、もう一度実行する                                                                                                                |
| `起動時のリストア適用に失敗しました`                                                               | 予約したリストアは適用されず、サーバーは起動する。続く理由を確かめる                                                                                                            |
| 同じ PC では開けるが、ほかの PC からつながらない                                                   | ファイアウォールと `BANTO_BIND`（`127.0.0.1` はこの PC だけ）                                                                                                                   |
| 手では動くのに、タスクでは動かない                                                                 | ログを確かめる。実行ユーザーの権限（`data`・`logs` への書き込み、バッチ ジョブとしてログオン）と `env.cmd` のパス                                                               |
