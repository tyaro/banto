# レシピ: Windows でのローカルセットアップ

作成日: 2026-10-08（README「Windowsでのローカルセットアップ」から切り出し。
トラックB＝アプリ作者向け）

Windows でデスクトップアプリ（Tauri）として開発・起動するまでの手順。
ブラウザ単体（`pnpm dev`）だけなら Rust と WebView2 は不要（[README「まず試す: ブラウザデモ」](../../README.md#まず試す-ブラウザデモinmemory)）。

## 前提ツール（未導入のもののみ）

1. **Node.js 26+**: https://nodejs.org/
2. **pnpm 10+**: 管理者不要。`npm i -g pnpm@10.33.0`（版はルートの `package.json` の
   `packageManager` に合わせる。Node.js 25 以降は Corepack が同梱されない）
3. **Rust 1.95 以上**: https://rustup.rs/ （MSVCツールチェーン。インストーラの指示に従い
   Visual Studio Build Tools の「C++によるデスクトップ開発」を入れる。古い版を使っている場合は
   `rustup update stable`）
4. **WebView2 Runtime**: Windows 10/11 は通常プリインストール済み
   （詳細: https://tauri.app/start/prerequisites/ ）

## セットアップ（PowerShell / コマンドプロンプト）

```powershell
cd D:\develop
git clone https://github.com/tyaro/banto.git banto
cd banto
pnpm install

# デスクトップアプリとして起動（初回はRustのコンパイルで数分かかります）
pnpm --filter admin-template tauri dev
```

新しい DB はアカウントなし・ログインなしで起動し、そのままアプリに入る
（v8.0.0 から。初回セットアップの画面は無い。起動時ロールは `admin`）。
ログイン必須にするには、ユーザー管理で管理者のアカウントを作ってから、
設定 → セキュリティで切り替える（ログインなしのまま使う場合の制約は
[no-login-app.md](no-login-app.md)）。Tauriウィンドウ内ではRust+SQLite
（初回起動時に1,000件シード）、ブラウザ実行（`pnpm dev`）ではInMemory
（10,000件）が自動選択される。SQLiteファイルは
`%APPDATA%\dev.banto.admin\admin-template.sqlite3` に作成される。

## デスクトップ版のログ

リリースビルドのデスクトップ版（Windows）は、コンソールを持たない。スタートメニューやエクスプローラーから
起動したときは、診断の行（`eprintln!` の出力と panic の文）を次のファイルに書く（Issue #1332）。

- **置き場**: `%APPDATA%\<識別子>\logs\app.log`（テンプレートのままなら `%APPDATA%\dev.banto.admin\logs\app.log`。
  DB と同じフォルダーの下）。エクスプローラーのアドレス欄に `%APPDATA%\dev.banto.admin\logs` と打てば開く。
- **行の形**: `2026-12-25T09:15:02Z [1234] banto: …`（時刻は UTC、`[ ]` の中はプロセス ID）。
- **画面の ID から原因を探す**: 「サーバーの内部でエラーが発生しました…(ID: 1a2b3c4d)」と出たら、同じ ID の行を探す。

  ```powershell
  Select-String -Path "$env:APPDATA\dev.banto.admin\logs\app*.log" -Pattern 'id=1a2b3c4d'
  ```

  `banto: internal error id=1a2b3c4d: …` の行に、元のエラーの文がある（[conventions.md §6](../conventions.md)）。

- **世代**: 1 ファイルは 5 MB まで。超える前に `app.1.log` へ移し、`app.3.log` までの 3 世代を残す（合計で最大
  約 20 MB。それより古い行は消える）。アプリを止めていれば、手で消してよい。
- **秘密**: 接続 URL の資格情報（`scheme://***@host`）と `password=` の値は伏字にして書く。パスワード・トークンは
  もともと出力していない。ファイルのパスや利用者の操作の内容は載るので、外に渡す前に一度目を通す。
  行の途中から始まる断片は伏字にできないので、書かない: 16 KiB を超える行は先頭だけを書いて続きを捨て
  （切れ目にかかった `password=` の値と URL の `://` より後ろは残さない）、書き込みが追いつかずに出力を
  捨てた所は、その前後の行を次の改行まで捨てる。どちらも「…を捨てました」の行を残す。
- **ファイルができない場合**: `pnpm tauri dev`・debug ビルド・`banto-serve`・macOS・Linux と、端末から
  リダイレクトをつけて起動したとき（例: `admin-template.exe 2> err.txt`）は、今までどおり stderr に出て、
  ファイルは作らない。
- **書けないとき**: フォルダーを作れない・ディスクが満杯などでログを書けなくても、アプリは止まらない（その間の行は少しだけ覚えておき、
  あふれた分は捨てて、書けるようになった後に「…行を捨てました」と 1 行残す）。
- **終了・panic のとき**: 終了の直前に、それまでの行がファイルに入るのを最長 2 秒待つ（ログの側が止まっていても
  2 秒で諦めて終了する）。ログを読むスレッド自身が panic したときは、その文をファイルに書いたうえで、以後の
  `eprintln!` の出力は捨てる（アプリは動き続ける。その後の panic の文はファイルに残る）。

## 補足

- 利用者に配るインストーラの作り方は [desktop-distribution.md](desktop-distribution.md)。
- Windowsでは`tauri dev`/`tauri build`に`icons/icon.ico`が必須（同梱済み）。
  独自アイコンに差し替える場合は`pnpm --filter admin-template tauri icon
<画像>`で全形式を再生成できる（[rename.md](rename.md) の「やらないこと」）。
- 認証はargon2id資格情報ストア（`users`テーブル、
  `crates/banto-admin-services/src/users.rs`）。`pnpm dev`のブラウザ単体
  デモモード（Tauri/バックエンドなし、InMemoryデータ）のみ、Rustバック
  エンドを持たないため`admin` / `admin`固定の簡易セッション認証のまま。
- テーマ・ドックレイアウト等のUI設定は、Tauri/LANブラウザでは SQLite 設定DB
  （`SettingsProvider`、M12で移行済み）へ永続化される。localStorage は初回描画の
  ちらつき防止キャッシュ兼、ブラウザ単体デモモードのフォールバックとして併用する。
- LAN の他端末へ配信する場合は [lan-access.md](lan-access.md)。
