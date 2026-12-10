//! Compiles every window in one entry file with Slint's live-preview
//! generator: thin typed wrappers over the interpreter, not the UI as Rust.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The `export { .. } from "file.slint";` statements of a group file, with
/// the file made absolute (the entry file lives in the build directory).
fn exports(ui: &Path, group: &Path) -> String {
    let source = std::fs::read_to_string(group).expect("a group file is readable");
    let mut out = String::new();
    let mut rest = source.as_str();
    while let Some(at) = rest.find("export {") {
        let statement = &rest[at..];
        let end = statement.find(';').expect("an export statement ends");
        let statement = &statement[..=end];
        if let Some((names, file)) = statement.split_once(" from \"") {
            let file = file.trim_end_matches("\";");
            writeln!(out, "{names} from \"{}\";", ui.join(file).display()).unwrap();
        }
        rest = &rest[at + end..];
    }
    out
}

fn main() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets the manifest directory"),
    );
    let ui = manifest
        .join("../../crates/hydrus-gui/ui")
        .canonicalize()
        .expect("the ui directory exists");
    let mut entry = format!("export * from \"{}\";\n", ui.join("main.slint").display());
    let mut groups: Vec<PathBuf> = std::fs::read_dir(&ui)
        .expect("the ui directory is readable")
        .filter_map(|file| file.ok().map(|file| file.path()))
        .filter(|path| path.to_string_lossy().ends_with("_group.slint"))
        .collect();
    groups.sort();
    for group in &groups {
        println!("cargo:rerun-if-changed={}", group.display());
        entry.push_str(&exports(&ui, group));
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets the output directory"));
    let entry_file = out.join("live_all.slint");
    std::fs::write(&entry_file, entry).expect("the entry file is written");

    // SAFETY: nothing else in this build script reads the environment
    // concurrently.
    unsafe { std::env::set_var("SLINT_LIVE_PREVIEW", "1") };
    // The dialog files import the shared components as `@hydrus_ui_core`
    // (the compiled build's library crate); here that is just main.slint.
    let config = slint_build::CompilerConfiguration::new().with_library_paths(
        std::collections::HashMap::from([("hydrus_ui_core".to_string(), ui.join("main.slint"))]),
    );
    // The generator writes each window as a wrapper over
    // `slint::private_unstable_api::..::live_preview::LiveReloadingComponent`,
    // which compiles the whole UI again for every window made and watches its
    // files. `crate::live` has the same interface, compiling once per thread.
    let generated = out.join("ui_stock.rs");
    let inputs = slint_build::compile_with_output_path(&entry_file, &generated, config)
        .expect("the UI compiles");
    for input in inputs {
        println!("cargo:rerun-if-changed={}", input.display());
    }
    let code = std::fs::read_to_string(&generated).expect("the generated wrappers are readable");
    assert!(code.contains("sp :: live_preview ::"), "the live-preview generator ran");
    std::fs::write(out.join("ui.rs"), code.replace("sp :: live_preview ::", "crate :: live ::"))
        .expect("the wrappers are written");
}
