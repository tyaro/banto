# レシピ: 窓を閉じてもトレイに常駐する（`banto-desktop-tray`）

作成日: 2027-01-02（トラックB＝アプリ作者向け）

> English: [tray-resident.en.md](tray-resident.en.md)

× を押しても終了せずトレイに隠れ、トレイの「終了」（確認つき）でだけ終わるデスクトップ版にする。テンプレートの
アプリには配線していない（opt-in）。判断は [ADR-0047](../adr/0047-desktop-tray.md)。確かめた OS は Windows だけ。

## 1. 依存を足す

`apps/admin-template/src-tauri/Cargo.toml`（別リポジトリのアプリは git タグ参照。
[consume-as-git-dependency.md](consume-as-git-dependency.md)）:

```toml
tauri = { version = "2", features = ["tray-icon"] }
banto-desktop-tray = { path = "../../../crates/banto-desktop-tray" }
tauri-plugin-notification = "2"
```

## 2. トレイの側を 1 ファイルに置く

`src-tauri/src/tray.rs`。メニューの項目・文言・アイコン・終了処理の中身はアプリのものに書き換える。

```rust
//! Tray-resident behaviour (docs/recipes/tray-resident.md).

use std::time::Duration;

use banto_desktop_tray::{
    ask_confirm, hide_to_tray_on_close, restore_window_on_left_click, show_window, ConfirmPrompt,
    ExitCleanupOnce, QuitAdmission, QuitAnswerDecision, QuitGate, QuitRequestDecision, TrayHint,
};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{App, AppHandle, Manager, RunEvent};

const MAIN_WINDOW: &str = "main";
const EXIT_BUDGET: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Exit(ExitCleanupOnce<()>);

/// Replace with your own work: raise a mark that refuses new work and return
/// whether something is running, both under the lock that accepts work.
struct Work;

impl QuitAdmission for Work {
    fn begin_quit_confirm(&self) -> bool {
        false
    }
    fn cancel_quit_confirm(&self) {}
}

/// Call at the end of `setup`.
pub fn setup(app: &App) -> tauri::Result<()> {
    app.manage(QuitGate::new());
    app.manage(Exit::default());

    let open = MenuItem::with_id(app, "open", "開く", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "終了", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_window(app),
            "quit" => confirm_quit(app),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = restore_window_on_left_click(builder, open_window).build(app)?;
    // Dropping the last handle removes the icon.
    app.manage(tray);

    // Only now that there is a way back to the window.
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        hide_to_tray_on_close(&window, || TrayHint {
            flag_file_name: "tray-hint-shown".into(),
            title: "アプリ名".into(),
            body: "タスクトレイで動作を続けます。".into(),
        });
    }
    Ok(())
}

/// Pass to `App::run`.
pub fn on_run_event(app: &AppHandle, event: RunEvent) {
    // `AppHandle::exit` and OS sign-out / shutdown both end up here.
    if let RunEvent::Exit = event {
        clean_up(app);
    }
    // Clicking the Dock icon while the window is hidden.
    #[cfg(target_os = "macos")]
    if let RunEvent::Reopen { .. } = event {
        open_window(app);
    }
}

fn open_window(app: &AppHandle) {
    show_window(app, &[MAIN_WINDOW]);
}

fn confirm_quit(app: &AppHandle) {
    let Some(gate) = app.try_state::<QuitGate>() else {
        return;
    };
    if gate.request() == QuitRequestDecision::ShowPrompt {
        prompt_quit(app, false);
    }
}

fn prompt_quit(app: &AppHandle, busy: bool) {
    let handle = app.clone();
    let prompt = ConfirmPrompt {
        title: "終了の確認",
        message: if busy {
            "実行中の処理を止めて終了します。よろしいですか?"
        } else {
            "終了します。よろしいですか?"
        },
        ok_label: "終了",
        cancel_label: "キャンセル",
    };
    ask_confirm(app, prompt, move |confirmed| {
        match handle.state::<QuitGate>().answer(confirmed, busy, &Work) {
            QuitAnswerDecision::Proceed => {
                clean_up(&handle);
                handle.exit(0);
            }
            QuitAnswerDecision::AskAgain => prompt_quit(&handle, true),
            QuitAnswerDecision::Cancelled | QuitAnswerDecision::Ignored => {}
        }
    });
}

/// Runs once per process; a second caller waits for the first.
fn clean_up(app: &AppHandle) {
    let Some(exit) = app.try_state::<Exit>() else {
        return;
    };
    exit.0.run_or_wait((), EXIT_BUDGET, |_deadline| {
        // Stop your work here, giving up at `_deadline`.
        // It runs on a thread of its own: `move` in a clone of what it needs (`app.clone()`).
    });
}
```

## 3. `run()` に組み込む

`lib.rs` に `mod tray;` を足し、次の 4 か所を変える。

```rust
// (1) 先頭の 2 つの plugin の後で、dialog を register_dialog で登録する。
let builder = tauri::Builder::default()
    .plugin(desktop_log::init())
    .plugin(instance_guard::init());
if let Err(err) = banto_desktop_tray::register_dialog(builder)
    .plugin(tauri_plugin_notification::init())
    // (2) 残りの .plugin(..)・.manage(..) はそのまま。
    .setup(|app| {
        // ... 今の中身 ...
        tray::setup(app)?; // (3) Ok(()) の直前。
        Ok(())
    })
    .invoke_handler(/* そのまま */)
    // (4) .run(context) を、build してから run にする（RunEvent を受けるため）。
    .build(tauri::generate_context!())
    .map(|app| app.run(tray::on_run_event))
{
    exit_startup_refused(format_args!("アプリの実行中にエラーが起きました: {err}"));
}
```

**`tauri_plugin_dialog::init()` を直接登録しない。** 登録しただけで画面の `window.confirm` が Promise を返すように
なり、`if (!confirm(...)) return;` が常に先へ進む（削除などが確認なしで実行される）。ブラウザでは起きないので
E2E では見つからない。

**必須の条件**: ほかの plugin や初期化スクリプトで、先に `window.confirm` を変更できない形にしない。`register_dialog` は
それを置き換えられない。保険として画面の読み込みを止め、空の窓にする（理由は開発者ツールのコンソールに出る）。Windows の
WebView2 では、画面のスクリプトが 1 つも走らないことを確かめた。ほかの OS の WebView では確かめていない。

## 4. × の扱い

- `hide_to_tray_on_close` は、**トレイを作れた後で**呼ぶ（戻る手段の無い隠れた窓を作らない）。
- 隠せなかったときは、窓は開いたままで、通知も出さない。
- 通知は初回だけ（印は app の data dir の `flag_file_name`）。文言は閉包で渡すので、隠した時点の表示言語にできる。
  `tauri-plugin-notification` を登録していなければ何も出さず、印も作らない。
- メインの窓が隠れている間も、ログインしたままの画面は残る。共用の PC では、そのつもりで使う。

## 5. 終了の流れ

1. トレイの「終了」→ `QuitGate::request`（確認中・終了中の 2 回目は何もしない）
2. `ask_confirm` → 答えを `QuitGate::answer` へ
3. `Proceed` → `ExitCleanupOnce` で後始末 → `AppHandle::exit`
4. `RunEvent::Exit`（`exit` の後、OS のサインアウト・シャットダウン）も**同じ** `ExitCleanupOnce` に合流する

守る仕事があるアプリは、`QuitAdmission` で「終了の確認の印を立てる＋今忙しいかを読む」を、**新しい仕事の受付と
同じロック**で行う。忙しいかを確認の文言を選ぶときにも読み、`prompt_quit` に渡す。`cancel_quit_confirm` は、
panic の後にも一時の印を下ろせるようにする（毒された `Mutex` は `PoisonError::into_inner` で開く）。後始末の側は、下ろせない別の
印を立てる（OS の終了では、確認のダイアログが開いたまま後始末が走る）。

後始末の中で、メインスレッドでの処理を待たない（`RunEvent::Exit` はメインスレッドで呼ばれ、期限まで止まる）。

確認のダイアログがほかの窓の裏に回ったとき、もう一度「終了」を選んでも前には出てこない。

macOS の Cmd+Q は確認を通らずに終了する（`RunEvent::Exit` の後始末は走る）。

## 6. ほかの機能との関係

- **パネルの窓**（[panel-windows.md](panel-windows.md)）: `banto-tauri-panel` はメインの窓が**壊れた**ときに
  パネルを閉じる。× で隠すだけなら残り、トレイの「終了」で一緒に閉じる。
- **LAN 配信**: サーバーはアプリのプロセスで動くので、窓を隠しても配信は続く。
- **2 つ目の起動**: テンプレートの `instance_guard` は隠れた窓も表示する。変更は要らない。
- **capability**: 追加は要らない（ダイアログと通知は Rust の側からだけ呼ぶ）。
- **Linux**: Tauri はトレイのクリックを知らせないので、左クリックでは戻らない。メニューの「開く」を残す。

## 7. 確かめ方

インストールしたビルドで（開発ビルドでは、通知の発行元の名前が違う）:

1. × → 窓が消え、初回だけ通知が出る。2 回目は出ない。
2. トレイを左クリック → 戻る。右クリック → メニュー。
3. 隠したままアプリをもう一度起動 → 窓が出る。
4. 「終了」→ 確認。キャンセルで続き、確認中にもう一度「終了」を押しても 2 つ目は出ない。
5. 画面の削除などの確認（`window.confirm`）が、これまでどおり出る。
6. 隠したまま OS をサインアウト → 次の起動で、後始末が走った跡を見る。
