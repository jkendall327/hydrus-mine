fn main() {
    let manifest = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets the manifest directory"),
    );
    let ui = manifest.join("../../crates/hydrus-gui/ui");
    let ui = ui.canonicalize().expect("the ui directory exists");
    // Slint's compiler writes thin typed wrappers over its interpreter when
    // this is set, instead of the whole UI as Rust.
    // SAFETY: a build script is single-threaded here.
    unsafe { std::env::set_var("SLINT_LIVE_PREVIEW", "1") };
    // The dialog files import the shared components as `@hydrus_ui_core`
    // (the compiled build's library crate); here that is just main.slint.
    let config = slint_build::CompilerConfiguration::new().with_library_paths(
        std::collections::HashMap::from([("hydrus_ui_core".to_string(), ui.join("main.slint"))]),
    );
    slint_build::compile_with_config(ui.join("live_all.slint"), config).expect("the UI compiles");
}
