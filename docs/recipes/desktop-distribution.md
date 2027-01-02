# レシピ: Windows のデスクトップ版を配布する

作成日: 2026-12-27（Issue #1337。トラックB＝アプリ作者向け）

テンプレートから作ったアプリの Windows デスクトップ版を、ビルドして、利用者に配り、更新版を配り、
困ったら元の版に戻すための手引き。自動更新（Tauri updater）は扱わない（テンプレートには入っていない。
扱いは [template-scope.md §5](../template-scope.md#5-バックログの取捨残す物の優先順位付け) と
[roadmap.md §3](../roadmap.md#3-v2--将来構想バックログ)）。

例はテンプレートのままの名前（製品名 `banto-admin`、identifier `dev.banto.admin`）で書く。
自分の名前に読み替える。確かめた範囲は[最後の節](#確かめたこと確かめていないこと)。

## ビルドする

### 前提

[windows-setup.md](windows-setup.md#前提ツール未導入のもののみ) の前提ツール（Node.js・pnpm・Rust の
MSVC ツールチェーン）をそろえ、`pnpm install` を済ませる。初めてのビルドでは、Tauri がインストーラを作る道具
（NSIS）を取りに行くので、インターネットに接続しておく。

### コマンド

リポジトリの直下で実行する。[リネーム](rename.md)したあとは、`admin-template` を自分の `<name>-app` に
読み替える。

```powershell
pnpm --filter admin-template tauri:build:windows
```

できるのは、インストーラ 1 つ。

```
target\release\bundle\nsis\banto-admin_<版>_x64-setup.exe
```

名前は `<製品名>_<版>_<CPU>-setup.exe`。利用者に配るのはこのファイルだけでよい。`target\release\` に
できる `admin-template.exe` は単体で配らない（ファイアウォールの許可は、Program Files の下にインストールしたときだけ使える）。

### 素の `tauri build` との違い

このコマンドは `tauri build --features embed-ui --config src-tauri/tauri.fw-elev.conf.json` を実行する。
できたインストーラの中身は `node scripts/verify-desktop-bundle.mjs` で検査できる（PATH に 7-Zip が要る。週次の CI も同じ）。

|                                           | `tauri:build:windows`                           | 素の `pnpm --filter admin-template tauri build`                   |
| ----------------------------------------- | ----------------------------------------------- | ----------------------------------------------------------------- |
| 別の端末が LAN から開く画面（`embed-ui`） | 入る                                            | 入らない（仮のページが返る）                                      |
| ファイアウォールの許可を行う昇格ヘルパー  | 入る（本体の隣の `admin-template-fw-elev.exe`） | 入らない                                                          |
| 作るインストーラ                          | NSIS だけ                                       | `tauri.conf.json` の `targets: "all"`（Windows では NSIS と MSI） |

MSI は配らない。アンインストールでファイアウォールのルールを外す処理が NSIS にしか無い
（[lan-access.md](lan-access.md#ファイアウォールで許可する段階-2uac-で昇格)）。

## 配る前に変えるもの

一度配ったあとで変えると更新がうまく引き継がれないものがあるので、最初に決める。変え方は
[rename.md](rename.md)。

| 項目       | 場所（`apps/admin-template/` の下）           | 配ったあとに変えると                                                                                                     |
| ---------- | --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 製品名     | `src-tauri/tauri.conf.json` の `productName`  | インストーラが前の版を見つけられず、別のアプリとして並んで入る（インストール先とアンインストールの登録が製品名で決まる） |
| identifier | 同 `identifier`（ほかの箇所は rename.md）     | **データの場所が変わり、今までのデータが空に見える**                                                                     |
| 版         | 下の 3 か所                                   | 更新のたびに必ず上げる（[理由](#版を必ず上げる理由)）                                                                    |
| アイコン   | `src-tauri/icons/`（`tauri icon` で作り直す） | 影響しない                                                                                                               |

`identifier` の 2 番目の部分（`dev.banto.admin` なら `banto`）は、`bundle.publisher` を指定しないと
発行元の名前として登録される。

版は次の 3 か所を同じ値にする。

- `src-tauri/tauri.conf.json` の `version`（インストーラの版とファイル名）
- `apps/admin-template/package.json` の `version`（ログイン画面に出る版）
- ルートの `Cargo.toml` の `[workspace.package] version`（アプリが返す版の情報）

`pnpm check:versions`（CI でも走る）は、`packages/*/package.json` も含めて版がそろっていることを検査する。

## インストール先とデータの場所

テンプレートは `installMode: "perMachine"`（PC 全体へのインストール）。

- インストール先は `C:\Program Files\<製品名>\`。インストールとアンインストールには管理者の承認（UAC）が要る。
- WebView2 が入っていない PC では、インストーラがインターネットから取りに行く（Tauri の既定）。
- **データは Windows の利用者ごと**。同じ PC でも、サインインする人が違えば別の DB になる。

利用者ごとのデータは `%APPDATA%\<identifier>\`（例: `C:\Users\<利用者>\AppData\Roaming\dev.banto.admin\`）。

| もの                                          | 場所（`%APPDATA%\<identifier>\` の下）                             |
| --------------------------------------------- | ------------------------------------------------------------------ |
| DB（アプリの設定・利用者・監査ログも中）      | `admin-template.sqlite3`（動いている間は `-wal`・`-shm` もできる） |
| バックアップとリストアの予約                  | `backups\admin-template.sqlite3\`                                  |
| 添付ファイル                                  | `attachments\`                                                     |
| 画面から書き出したファイル                    | `exports\`                                                         |
| [ログ](windows-setup.md#デスクトップ版のログ) | `logs\app.log`                                                     |

DB のファイル名は、リネームしても `admin-template.sqlite3` のまま。添付を外した構成には `attachments\` は無く、商品の機能を外した構成には `exports\` は無い。

このフォルダーの外にあるもの:

- `%LOCALAPPDATA%\<identifier>\`: 画面の部品（WebView2）のデータ。
- Windows の資格情報マネージャー: 自動ログインを有効にしたときのパスワード（`keyring_store.rs` の
  `SERVICE_NAME` の名前で登録される）。
- ファイアウォールのルール: 設定画面で許可したとき（`<identifier>.lan.tcp.program`）。

デスクトップ版は `BANTO_DB` を読まない（DB の場所は変えられない）。

### アンインストールするとデータはどうなるか

アンインストールの確認画面に「アプリケーションデータを削除する」（英語の表示では
Delete the application data）のチェックがある。**既定は外れていて、そのままならデータは残る。** 本体のファイル・ショートカット・
このアプリが作ったファイアウォールのルールは消える。

チェックを入れると、`%APPDATA%\<identifier>\` と `%LOCALAPPDATA%\<identifier>\` が丸ごと消える。
DB、添付、**同じフォルダーにあるバックアップも消え、元に戻せない**。

消えるのは、**アンインストーラを実行しているアカウントのフォルダーだけ**。ほかの利用者のデータは残る。
一般の利用者が、別の管理者アカウントの資格情報を UAC に入れて実行した場合は、対象が管理者側の
フォルダーになる仕組み（この場合の動きは確かめていない）。資格情報マネージャーの項目は消えない。

## 署名しないで配るとき

テンプレートは署名の設定を持たないので、そのままビルドしたインストーラは未署名になる。利用者の PC では
次のように見える。

- **SmartScreen**: ダウンロードしたインストーラを開くと「Windows によって PC が保護されました」
  （Windows protected your PC）が出る。「詳細情報」を開いて実行を選ぶと進める。組織の設定で、この
  回避ができないようになっていることがある。版が変わるたびに、評判は積み直しになる。
- **UAC**: インストール時の確認が、発行元を確認できないアプリの表示（黄色）になる。
- **スマート アプリ コントロール**（Windows 11）が有効な PC では、評判の無い未署名のファイルは実行できない。

社内で配るなら、配る人が入手元とファイルのハッシュ（`Get-FileHash`）を利用者に伝え、上の操作を案内する。
詳しくは Microsoft の
[SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)。

### 署名する場合の入口

Tauri は、`tauri.conf.json` の `bundle.windows` に設定があるとビルド中に署名する。

- 証明書が Windows の証明書ストアにある場合: `certificateThumbprint`・`digestAlgorithm`（例: `sha256`）・
  `timestampUrl`。
- 署名の道具やサービスを使う場合: `signCommand`（`%1` が対象のファイルに置き換わる）。

手順は [Tauri の Windows Code Signing](https://v2.tauri.app/distribute/sign/windows/)。証明書の鍵や
パスワードはリポジトリに入れない。署名しても、評判がたまるまで SmartScreen の警告が出ることがある
（EV 証明書でも同じ）。ビルドのあと、次で確かめる（`Valid` なら署名されている。未署名は `NotSigned`）。

```powershell
(Get-AuthenticodeSignature .\banto-admin_<版>_x64-setup.exe).Status
```

## 更新版を配る

### 配る側

1. [版を上げる](#配る前に変えるもの)。`productName` と `identifier` は変えない。
2. [ビルドする](#コマンド)。
3. 下の「利用者の PC で行うこと」と一緒に配る。**元の版のインストーラは残しておく**（戻すときに要る）。

### 利用者の PC で行うこと

1. **先に書き込みを止める。** 動いたまま取ったバックアップには、そのあとに入った変更が無く、元の版に戻したときに
   消える。ほかの人に編集をやめてもらい、LAN で共有しているときは、設定 → サーバ・接続の
   「詳しく」で「LANアクセスを有効にする」を外して「保存して適用」を押し、「停止中」になったことを確かめる（ほかの端末と、機械トークンで
   書き込む連携がつながらなくなる）。ここから更新が終わるまで、データを変えない。
2. **最後のバックアップを取り、データのフォルダーの外へ写す。** 管理者が、設定 → データの「今すぐバックアップ」で作り、
   一覧に増えたことを確かめる。「フォルダを開く」で開いた場所から USB メモリや共有フォルダへコピーし、大きさが
   元と同じことを見る（添付も 1 ファイルに入る。
   [詳しい説明](database-backup.md#sqlite-バックアップリストア設定画面m17)）。フォルダーに置いたままだと、
   [残す数](database-backup.md#残す数を決めて古いものを自動で消す1331)の掃除や、データを削除する
   アンインストールで消えることがある。
3. **アプリを終える。** すべての窓を閉じる。動いたまま進めると、インストーラは「OK」を押せばアプリを終了させる
   （Windows の再起動マネージャーの強制終了。保存中のものが失われることがある）。

   Windows の利用者が複数なら、DB も利用者ごとに別なので、1〜3 を利用者ごとに行い、**全員のアプリが終わってから**
   次へ進む。

4. 新しいインストーラを実行する。前の版がある旨の画面では、**「アンインストールしない」（英語の表示では
   Do not uninstall）のまま上書きする**（テンプレートは、版が違うときにこちらを最初から選んである）。
   「インストールする前にアンインストールする」（Uninstall before installing）を選ぶと、旧版の
   アンインストーラが開き、データを削除するチェックが出るうえ、ファイアウォールのルールも外れる（LAN から
   接続できなくなる。アプリを起動して、設定でもう一度許可する）。

   同じ版を入れ直すときの画面は別で、最初の「コンポーネントの追加・再インストール」を選ぶ。

5. アプリを起動し、ログインとデータを確かめる。LAN で共有していたなら、確かめてから「LANアクセスを有効にする」を
   入れ直す（手順 1 で外した状態が保存されている。バックアップから戻したときも同じ）。

インストーラの表示は、Windows の表示言語が日本語なら日本語、それ以外は英語（言語を選ぶ画面は出ない。
`bundle.windows.nsis.languages` で決め、先頭の言語がほかの言語の PC で使われる）。アンインストーラは、
インストールのときに記録した言語を使う。記録が無いアカウント（別の管理者が実行するときなど）では、最初に
言語を選ぶ画面が出る見込み（確かめていない）。

前の版がある画面の最初の選択は、`installerHooks`（`windows/fw-elev-hooks.nsh`）で変えている。Tauri の
NSIS の雛形の既定は「アンインストールする前提」の側。この変更は雛形の内部（画面の変数
`ReinstallPageCheck` と、`NSIS_HOOK_PREFINISHPAGE` が展開される位置）に頼るので、Tauri を上げたら生成された
`installer.nsi` を読み直す。フックの位置が変わると、知らせは出ずに Tauri の既定に戻ることがある。

`/S` を付けた無人のインストールでは画面が出ず、そのまま上書きする。動いているアプリは確認なしで
終了させられる。

上書きでは、`%APPDATA%\<identifier>\` のデータに触れない（DB・バックアップ・添付・ログは残る）。
インストール先が同じなので、ファイアウォールのルールも残る。

### migration はいつ走るか

インストールの時には走らない。**新しい版を最初に起動した時**に、その利用者の DB に適用される。
利用者ごとの DB は、それぞれが最初に起動した時に移行される。適用した DB は、古い版では開けなくなる。

起動で「起動できません」の画面が出たら、書かれた理由と[ログ](windows-setup.md#デスクトップ版のログ)を見る。

### 版を必ず上げる理由

- インストーラは版を比べて画面を変える。中身が違うのに版が同じだと「再インストール」に見え、利用者も
  配る側も、どちらが入っているかを版で見分けられない。
- ログイン画面や版の情報に出るのは、この版。問い合わせを受けたときの手がかりになる。

## 元の版に戻す

**古い版は、新しい版が migration を適用した DB を開けない。** 「起動できません」の画面に
`migration … was previously applied but is missing in the resolved migrations` が出る。新しい版が migration を
足していなければ開けるが、それに頼らず、次の手順で更新前のバックアップに戻す。**更新のあとに入れた変更は
無くなる。** Windows の利用者が複数なら、手順 2・4・5 は利用者ごとに行う。

1. アプリを終える（ほかの利用者の分も）。
2. 今のデータのフォルダーを、別の場所へ丸ごとコピーする。更新前のバックアップで戻せなかったときの、最後の
   戻し先になる。次の例は、利用者と日時ごとに新しいフォルダーを作り、同じ名前のフォルダーがあるとき・
   コピーに失敗したとき・元と数や大きさが違うときに止まる。

   ```powershell
   & {
     $ErrorActionPreference = 'Stop'
     $src = "$env:APPDATA\dev.banto.admin"
     $dst = "D:\rollback\$env:USERNAME-$(Get-Date -Format yyyyMMdd-HHmmss)"
     if (Test-Path -LiteralPath $dst) { throw "既にあります: $dst" }
     New-Item -ItemType Directory $dst | Out-Null
     Copy-Item -LiteralPath $src -Destination $dst -Recurse -Force
     $list = { param($root) Get-ChildItem -LiteralPath $root -Recurse -File -Force |
       ForEach-Object { "$($_.FullName.Substring($root.Length)) $($_.Length)" } | Sort-Object }
     $a = @(& $list $src)
     $b = @(& $list "$dst\dev.banto.admin")
     if ($a.Count -eq 0 -or ($a -join "`n") -cne ($b -join "`n")) { throw "コピーが元と一致しません: $dst" }
     "退避しました: $dst（$($a.Count) ファイル）"
   }
   ```

   **「退避しました」が出なければ、次へ進まない。** 出たフォルダーに `admin-template.sqlite3` と、使っているなら
   `attachments\` があることも見る。

3. 元の版のインストーラを実行する。新しい版がある旨の画面では「アンインストールしない」を選ぶ
   （テンプレートの既定は `allowDowngrades: true` なので選べる。`false` にした場合は、先にアンインストール
   する。データを削除するチェックは入れない）。**最後の画面の、アプリを実行するチェック（`Run <製品名>`）は外す。**
4. 更新前のバックアップを「リストアの予約」の名前でコピーする。古い版では画面が開けないので、手で置く。
   置き場所の `backups\admin-template.sqlite3\` に `restore-pending.sqlite3`（前の予約）か
   `restore-in-progress`（途中で止まったリストアの印）があれば、**ここで止めて**、それが何かを確かめる。

   ```powershell
   $dir = "$env:APPDATA\dev.banto.admin\backups\admin-template.sqlite3"
   New-Item -ItemType Directory -Force $dir | Out-Null
   # 同じ名前があると上書きせずに失敗する。移動ではなくコピーする（不正と判断された予約は消される）
   [IO.File]::Copy('D:\backup\banto-YYYYMMDD-HHMMSS.sqlite3', "$dir\restore-pending.sqlite3", $false)
   ```

5. アプリを起動する。予約が起動時に適用される。管理者でログインし、監査ログにこの起動の `restore_applied` の
   記録があることと、データが戻っていることを確かめる。記録が無ければ戻っていないので、利用を再開しない。
   デスクトップ版は、適用できたことをログには書かない。書くのは適用しなかったときの理由だけ
   （`起動時のリストア適用に失敗しました` など）。

リストアすると、設定もバックアップを取ったときの値に戻り、機械に発行したトークンは失効する（再発行が要る）。
**バックアップのファイルを DB の場所へ直接置かない**（中の添付が取り出されない）。

更新版を配る前に、別の PC か試験用の Windows 利用者で、更新と戻しを一度通しておく。

## 確かめたこと・確かめていないこと

確かめた（2026-12-27、Windows 11、tauri-cli 2.13.1）:

- `tauri:build:windows` でのビルドと、できるファイルの場所・名前（版 15.1.0 で約 11 MB）。インストーラと
  本体の exe は未署名（`Get-AuthenticodeSignature` が `NotSigned`）。
- 表示の言語は、2027-01-02 にビルドで生成された NSIS のスクリプトを読んで確かめた。前の版がある画面の
  最初の選択は、生成された画面のスクリプトとフックを使う小さな試験用の実行ファイル（何もインストールしない）で、
  版を上げる・同じ・下げるの 3 通りを確かめた（tauri-cli 2.13.1）。
- 上書き・ダウングレードの画面の選択肢、動いているアプリの扱い、アンインストールの「データを削除」が消す
  フォルダーは、**そのビルドが生成した NSIS のスクリプト**（`target\release\nsis\x64\`）を読んで確かめた。
  Tauri を上げたら読み直す。
- データの場所・移行の時点・リストアの予約の適用は、アプリのコードを読んで確かめた。
- 「元の版に戻す」の手順 2 の退避の例は、一時フォルダーと小さなファイルで、成功するときと、止まるとき（使用中の
  ファイル・元のフォルダーが無い・コピー中の変更）を Windows PowerShell 5.1 と PowerShell 7 で試した。

確かめていない（**インストーラもアプリも実行していない**）:

- インストール、上書き更新、ダウングレード、アンインストールの実際の画面と結果。
- 手で置いたリストアの予約で、実際の新旧 2 つの版を戻すこと。
- SmartScreen・UAC・スマート アプリ コントロールの表示（Microsoft の文書による）。
- 署名の設定をしたビルド。
- ARM64 と 32 ビットの Windows、Windows 以外。
