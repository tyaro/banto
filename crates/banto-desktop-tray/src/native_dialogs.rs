//! Registers `tauri-plugin-dialog` without breaking the page's
//! `window.confirm` / `window.alert`.
//!
//! Merely registering the plugin injects a script into every window that
//! replaces `window.confirm` with a function returning a **Promise**
//! (`init-iife.js`). Page code written as `if (!window.confirm(...)) return;`
//! then always goes ahead: deleting, revoking or discarding happens **without
//! confirmation**. A page opened in a browser does not show this, so browser
//! tests do not find it. Only the Rust side (`DialogExt`) is used here, so the
//! replacement is not needed.
//!
//! [`register_dialog`] therefore registers a plugin that pins the WebView's own
//! functions (`native_dialogs.js`) **before** `tauri-plugin-dialog`. Do not
//! call the dialog plugin's `init` yourself.
//!
//! # Why this order works
//!
//! Tauri hands the plugins' init scripts to the webview in registration order.
//! In the wrong order `confirm` always returns `false` (nothing goes ahead
//! unconfirmed). The pinned `confirm` returns `true` only when the original
//! returns the boolean `true`; a missing or broken one is replaced by one that
//! returns `false`.
//!
//! **No other code may lock `confirm` before this** (a plugin registered
//! earlier, say): it cannot be replaced then. As a best effort the load of the
//! page is aborted (`window.stop()`, blank window, the reason in the console).
//! On Windows (WebView2) none of the page's scripts ran in that case; other
//! WebViews have not been checked.
//!
//! # Reach
//!
//! Init scripts go into every window of the app, including ones created later.
//! WebView2 on Windows runs them in iframes too, so all frames are requested.
//!
//! wry on macOS has no handler for `confirm` / `alert` windows, so the original
//! `confirm` is expected to return `false` without showing anything (not
//! verified): operations that need it cannot be done, but none goes ahead
//! unconfirmed.

use tauri::plugin::TauriPlugin;
use tauri::{Builder, Runtime};

/// Registers `tauri-plugin-dialog`, leaving the page's `window.confirm` and
/// `window.alert` as the WebView's own (see the module documentation).
pub fn register_dialog<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    dialog_plugins()
        .into_iter()
        .fold(builder, |builder, plugin| builder.plugin(plugin))
}

/// The plugins in registration order. The pin always comes first.
fn dialog_plugins<R: Runtime>() -> [TauriPlugin<R>; 2] {
    [
        tauri::plugin::Builder::new("banto-native-dialogs")
            .js_init_script_on_all_frames(include_str!("native_dialogs.js"))
            .build(),
        tauri_plugin_dialog::init(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Command, Stdio};
    use tauri::plugin::Plugin;

    /// The real init scripts in registration order, wrapped as Tauri wraps them.
    fn scripts() -> Vec<String> {
        dialog_plugins::<tauri::Wry>()
            .iter()
            .filter_map(|plugin| plugin.initialization_script_2())
            .map(|script| format!("(function () {{ {} }})();", script.script))
            .collect()
    }

    /// Runs `scripts` in a fake `window` and returns `probe` as a string. The
    /// original `confirm` is stood in for by one that returns `answer` and
    /// records the messages in `asked`.
    fn eval(scripts: &[String], probe: &str) -> String {
        let harness = format!(
            r#"
const vm = require('node:vm');
const window = {{ asked: [], errors: [], answer: true, invoked: 0, stopped: 0 }};
window.stop = () => void window.stopped++;
window.console = {{ error: (m) => void window.errors.push(m) }};
window.window = window;
// A bound function's toString says [native code], like the originals.
window.confirm = ((m) => (window.asked.push(m), window.answer)).bind(null);
window.alert = ((m) => void window.asked.push(m)).bind(null);
window.__TAURI_INTERNALS__ = {{ invoke: async () => (window.invoked++, 'Cancel') }};
vm.createContext(window);
for (const script of {scripts}) vm.runInContext(script, window);
process.stdout.write(String(vm.runInContext({probe}, window)));
"#,
            scripts = serde_json::to_string(scripts).unwrap(),
            probe = serde_json::to_string(probe).unwrap(),
        );
        let mut node = Command::new("node")
            .arg("-")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("this test needs node");
        node.stdin
            .take()
            .unwrap()
            .write_all(harness.as_bytes())
            .unwrap();
        let output = node.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn pin_comes_before_the_dialog_plugin() {
        let plugins = dialog_plugins::<tauri::Wry>();
        assert_eq!(
            plugins.each_ref().map(|plugin| plugin.name()),
            ["banto-native-dialogs", "dialog"]
        );
        let pin = plugins[0].initialization_script_2().unwrap();
        assert!(!pin.for_main_frame_only, "iframes too");
    }

    #[test]
    fn confirm_stays_synchronous_with_the_real_plugin_script() {
        let probe = "answer = false; const no = window.confirm('a'); \
                     answer = true; const yes = confirm('b'); \
                     alert('c'); window.alert('d'); \
                     JSON.stringify([no, yes, asked, invoked])";
        assert_eq!(
            eval(&scripts(), probe),
            r#"[false,true,["a","b","c","d"],0]"#
        );
    }

    /// The premise: without the pin, the real plugin replaces `confirm` with one
    /// returning a Promise. If this fails, the plugin has changed and the pin may
    /// no longer be needed.
    #[test]
    fn the_dialog_plugin_alone_replaces_confirm() {
        assert_eq!(
            eval(
                &scripts()[1..],
                "Object.prototype.toString.call(confirm('a'))"
            ),
            "[object Promise]"
        );
    }

    #[test]
    fn wrong_order_refuses_instead_of_going_ahead() {
        let mut reversed = scripts();
        reversed.reverse();
        assert_eq!(
            eval(&reversed, "JSON.stringify([window.confirm('a'), asked])"),
            "[false,[]]"
        );
    }

    #[test]
    fn running_the_pin_twice_is_harmless() {
        let mut twice = scripts();
        twice.extend(scripts());
        assert_eq!(
            eval(&twice, "JSON.stringify([confirm('a'), asked, errors])"),
            r#"[true,["a"],[]]"#
        );
    }

    /// A guarded operation as a page writes it: returns the type of `confirm`'s
    /// result and whether the operation ran.
    const GUARDED: &str = "let done = false; \
         (() => { if (!window.confirm('a')) return; done = true; })(); \
         JSON.stringify([typeof window.confirm('b'), window.confirm('c'), done])";

    /// `prelude`, then the init scripts in registration order.
    fn after(prelude: String) -> Vec<String> {
        let mut all = vec![prelude];
        all.extend(scripts());
        all
    }

    #[test]
    fn only_a_boolean_true_goes_ahead() {
        for body in [
            "return Promise.resolve(true)",
            "throw new Error('x')",
            "return undefined",
            "return 'Ok'",
            "return 1",
        ] {
            // Bound, so that it looks like an original.
            let prelude = format!("window.confirm = function () {{ {body} }}.bind(null);");
            assert_eq!(
                eval(&after(prelude), GUARDED),
                r#"["boolean",false,false]"#,
                "{body}"
            );
        }
    }

    #[test]
    fn a_locked_but_writable_confirm_is_repaired() {
        for function in [
            "() => Promise.resolve(true)",
            "(() => Promise.resolve(true)).bind(null)",
        ] {
            let prelude = format!(
                "Object.defineProperty(window, 'confirm', \
                 {{ configurable: false, writable: true, value: {function} }});"
            );
            // Only the pin, twice: once repaired it is read-only, so the
            // plugin's later strict-mode assignment throws and the pin holds.
            let pin = scripts().remove(0);
            let all = [prelude, pin.clone(), pin];
            assert_eq!(
                eval(&all, GUARDED),
                r#"["boolean",false,false]"#,
                "{function}"
            );
            assert_eq!(
                eval(
                    &all,
                    "JSON.stringify([Object.getOwnPropertyDescriptor(window, 'confirm').writable, \
                     errors.filter((e) => e.includes('cannot be pinned'))])"
                ),
                "[false,[]]",
                "{function}"
            );
        }
    }

    #[test]
    fn a_confirm_that_cannot_be_pinned_stops_the_page() {
        for shape in [
            "get: () => () => Promise.resolve(true)",
            "writable: false, value: () => Promise.resolve(true)",
        ] {
            let prelude = format!(
                "Object.defineProperty(window, 'confirm', {{ configurable: false, {shape} }});"
            );
            // Only the pin: assigning an unrepairable `confirm` is not attempted.
            assert_eq!(
                eval(
                    &[prelude, scripts().remove(0)],
                    "JSON.stringify([stopped, errors, \
                     Object.getOwnPropertyDescriptor(window, 'alert').configurable])"
                ),
                r#"[1,["window.confirm was locked by someone else and cannot be pinned"],false]"#,
                "{shape}"
            );
        }
    }

    /// The page goes on only when `confirm` is safe to use.
    #[test]
    fn the_page_is_not_stopped_otherwise() {
        let locked_alert = "Object.defineProperty(window, 'alert', \
             { configurable: false, writable: false, value: () => {} });";
        for prelude in ["", "window.confirm = undefined;", locked_alert] {
            let mut all = vec![prelude.to_string()];
            // Twice: our own pin is not someone else's lock.
            all.extend([scripts().remove(0), scripts().remove(0)]);
            assert_eq!(eval(&all, "stopped"), "0", "{prelude}");
        }
    }

    /// Missing, not a function, or unreadable: refused, and the dialog plugin
    /// after the pin does not get to put its own in place.
    #[test]
    fn a_broken_confirm_refuses() {
        for prelude in [
            "delete window.confirm;",
            "window.confirm = undefined;",
            "window.confirm = true;",
            "Object.defineProperty(window, 'confirm', \
             { configurable: true, get() { throw new Error('x'); } });",
            "Object.defineProperty(window, 'confirm', \
             { configurable: false, writable: true, value: undefined });",
        ] {
            // The plugin's strict-mode assignment throws on a read-only property.
            let dialog = format!("try {{ {} }} catch {{}}", scripts().remove(1));
            assert_eq!(
                eval(&[prelude.into(), scripts().remove(0), dialog], GUARDED),
                r#"["boolean",false,false]"#,
                "{prelude}"
            );
        }
    }
}
