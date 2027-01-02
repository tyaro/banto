fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows_msvc && std::env::var_os("CARGO_FEATURE_TAURI").is_some() {
        // The unit tests do not go through tauri-build. Building the real
        // `tauri-plugin-dialog` in a test imports TaskDialogIndirect, which
        // needs Common Controls v6 (without it the test binary fails to start
        // with STATUS_ENTRYPOINT_NOT_FOUND). Link arguments apply to this
        // package only, not to the apps that depend on it.
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
}
