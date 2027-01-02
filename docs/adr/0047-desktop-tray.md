# ADR-0047: トレイ常駐の部品は、opt-in の crate `banto-desktop-tray` に置く

> English: [0047-desktop-tray.en.md](0047-desktop-tray.en.md)

- 状態: Accepted
- 日付: 2027-01-02（オーナー決定）
- 関連: [conventions.md](../conventions.md) §3・§4 / [ADR-0002](0002-minimal-dependencies.md)・
  [ADR-0011](0011-git-tag-distribution.md)・[ADR-0037](0037-tauri-panel-plugin.md) /
  [レシピ](../recipes/tray-resident.md)

## コンテキスト

窓を閉じても仕事を続ける Tauri のアプリ（トレイ常駐）には、どのアプリでも同じになる処理がある: 窓を戻す、× で終了せず
隠して初回だけ知らせる、トレイの左クリックで戻す、終了の確認ダイアログ、確認中や終了処理中にもう一度「終了」が押された
ときの扱い、同意と終了の間に新しい仕事が始まらないようにする直列化。下流のアプリが持っていた実装を、再利用できる形で
banto に置く。終了の後始末の 1 回化は、先に `banto-exit-once`（`std` のみ）として分けてある。

テンプレートのアプリは常駐しない。依存は足さないのが基本（conventions §3、ADR-0002）なので、使うアプリだけが
取り込める形にする。

## 決定

### 1. 別の crate で、opt-in

`crates/banto-desktop-tray` を新しく作り、テンプレートのアプリには配線しない。テンプレートのアプリのビルドには
入らない（`cargo tree -p admin-template` に、この crate も下の 2 つの plugin も、`tauri` の feature `tray-icon` も出ない）。
`banto-tauri-panel` に入れないのは、dock を使わないアプリが常駐だけ使えるようにし、常駐しないアプリに通知と
ダイアログの依存を持ち込まないため。

トレイそのもの（メニューの項目・状態の文言）、終了処理の中身、2 つ目の起動の扱いは、アプリごとに違うので持たない。

### 2. 判断は Tauri に依存しない側に置き、feature で切る

`default = ["tauri"]`（ADR-0037 と同じ）。`QuitGate`・`decide_*`・`QuitAdmission`・`claim_once_flag`・
`banto-exit-once` の再公開は `--no-default-features` でビルドと試験ができる（CI の headless の job）。

### 3. 依存（conventions §3）

| 依存                           | 使う所                     | 代わりの案と、採らない理由                                                                                                                                                                                             |
| ------------------------------ | -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tauri`（feature `tray-icon`） | 窓の操作・トレイのクリック | トレイの crate を直接使う: Tauri の窓とイベントの橋渡しを自分で持つことになる                                                                                                                                          |
| `tauri-plugin-dialog`          | 終了の確認                 | 自前の Win32 のダイアログ: `MessageBoxW` はボタン名を変えられず、`TaskDialogIndirect` は `unsafe` と manifest が要り、Windows だけになる。画面の中のダイアログ: 窓が隠れている間は見えず、画面が読めていないと出せない |
| `tauri-plugin-notification`    | 隠した初回の通知           | 自前の WinRT の通知: OS ごとの実装が要る。通知を出さない: × を押した利用者が終了したと思う                                                                                                                             |

どれも Rust の側からだけ呼ぶので、capability の追加は要らない。

`Cargo.lock` に増える crate は、この crate を除いて **8**（`tauri-plugin-dialog`・`tauri-plugin-notification`・
`tauri-plugin-fs`・`rfd`・`notify-rust`・`tauri-winrt-notification`・`mac-notification-sys`・
`objc2-uniform-type-identifiers`）。Windows のビルドに入るのは最初の 6 つ。`tauri-plugin-fs` は dialog の依存で、
plugin としては登録しない。

### 4. `tauri-plugin-dialog` は `register_dialog` で登録する

このプラグインは、登録しただけで全部の窓の `window.confirm` を Promise を返す関数に差し替える。画面の
`if (!window.confirm(...)) return;` は常に先へ進み、削除などが確認なしで実行される。`register_dialog` は、WebView の
本来の `confirm`・`alert` に固定する plugin を**先に**、dialog の plugin を後に登録する。固定した `confirm` は、本来の
関数が真偽値の `true` を返したときだけ `true`。無い・壊れている `confirm` は、常に `false` を返すものにする。ほかの
コードが先に `confirm` を変更できない形にしないことが、使う条件。破られたときは、保険として画面の読み込みを止める
（空の窓になり、理由をコンソールに出す。Windows の WebView2 の実機で、画面のスクリプトが走らないことを確かめた。ほかの
WebView は未確認）。順と中身は crate の試験（実物の init script を node で走らせる）が見る。

### 5. 2 つ目の起動との関係

テンプレートの `instance_guard.rs`（`raise_main_window`）は、`unminimize`・`show`・`set_focus` を呼ぶので、常駐で窓が
隠れていても表示する。変更は要らない（Windows の実機で、隠れた窓が前面に戻ることを確かめた。OS の制限で前面に出ないことはあり得る）。

## 帰結

- 常駐するアプリは、crate と `tauri-plugin-notification` を依存に足し、[レシピ](../recipes/tray-resident.md) の形で組み込む。
- `tauri-plugin-notification` を登録すると、その plugin が画面の `window.Notification` を差し替える。capability を
  足さないので、画面からの通知は許可されない。
- Linux では Tauri がトレイのクリックの知らせを出さないので、メニューに「開く」が要る。
- 確かめる対象の OS は Windows だけ。macOS・Linux はコードとしてはビルドする形だが、動きは確かめていない。
