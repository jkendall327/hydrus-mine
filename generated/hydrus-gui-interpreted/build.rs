//! Compiles every window in one entry file with Slint's live-preview
//! generator: thin typed wrappers over the interpreter, not the UI as Rust.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The `export { .. } from "file.slint";` statements of a file: each as
/// written but with the file made absolute (the entry file lives in the
/// build directory), and the names it exports with the file they are in.
fn exports(ui: &Path, file: &Path) -> (String, Vec<(String, PathBuf)>) {
    let source = std::fs::read_to_string(file).expect("a .slint file is readable");
    let mut statements = String::new();
    let mut names = Vec::new();
    let mut rest = source.as_str();
    while let Some(at) = rest.find("export {") {
        rest = &rest[at + "export {".len()..];
        let Some(close) = rest.find('}') else { break };
        let list = &rest[..close];
        rest = &rest[close + 1..];
        // (an `export { A, B }` of the file's own components has no `from`)
        let Some(from) = rest.trim_start().strip_prefix("from \"") else {
            continue;
        };
        let Some(end) = from.find('"') else { continue };
        let from = ui.join(&from[..end]);
        writeln!(statements, "export {{{list}}} from \"{}\";", from.display()).unwrap();
        for name in list
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            // (a renamed export is left to the whole entry file)
            if name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            {
                names.push((name.to_owned(), from.clone()));
            }
        }
    }
    (statements, names)
}

/// `main.slint`'s exports as one statement, without the components that are
/// not windows: those are exported for the compiled UI's library
/// (`@hydrus_ui_core`), and Slint warns about each one an entry file exports.
fn main_exports(ui: &Path) -> String {
    let main = ui.join("main.slint");
    let source = std::fs::read_to_string(&main).expect("main.slint is readable");
    let mut names: Vec<String> = Vec::new();
    let mut rest = source.as_str();
    while let Some(at) = rest.find("export {") {
        rest = &rest[at + "export {".len()..];
        let Some(close) = rest.find('}') else { break };
        names.extend(rest[..close].split(',').map(|name| name.trim().to_owned()));
        rest = &rest[close + 1..];
    }
    // what each component in the UI inherits ("" for nothing)
    let mut bases: HashMap<String, Vec<String>> = HashMap::new();
    for file in std::fs::read_dir(ui).expect("the ui directory is readable") {
        let path = file.expect("a ui directory entry is readable").path();
        if path
            .extension()
            .is_none_or(|extension| extension != "slint")
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a .slint file is readable");
        for line in text.lines() {
            let exported = line.strip_prefix("export ");
            let mut words = exported.unwrap_or(line).split_whitespace();
            let kind = words.next();
            let Some(name) = words.next().map(|name| name.trim_end_matches('{')) else {
                continue;
            };
            if kind == Some("component") {
                let base = match words.next() {
                    Some("inherits") => words.next().unwrap_or("").trim_end_matches('{'),
                    _ => "",
                };
                bases
                    .entry(name.to_owned())
                    .or_default()
                    .push(base.to_owned());
            } else if path == main
                && exported.is_some()
                && matches!(kind, Some("struct" | "enum" | "global"))
            {
                names.push(name.to_owned());
            }
            if path == main && exported.is_some() && kind == Some("component") {
                names.push(name.to_owned());
            }
        }
    }
    fn is_window(name: &str, bases: &HashMap<String, Vec<String>>, depth: usize) -> bool {
        match bases.get(name) {
            None => matches!(name, "Window" | "Dialog"),
            Some(of) => depth < 16 && of.iter().any(|base| is_window(base, bases, depth + 1)),
        }
    }
    names.retain(|name| !name.is_empty());
    assert!(
        names.iter().all(|name| !name.contains(char::is_whitespace)),
        "main.slint renames an export, which this script does not follow: {names:?}"
    );
    names.retain(|name| !bases.contains_key(name) || is_window(name, &bases, 0));
    names.sort();
    names.dedup();
    format!(
        "export {{ {} }} from \"{}\";\n",
        names.join(", "),
        main.display()
    )
}

fn main() {
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo sets the manifest directory"),
    );
    let ui = manifest
        .join("../../crates/hydrus-gui/ui")
        .canonicalize()
        .expect("the ui directory exists");
    let mut entry = main_exports(&ui);
    let mut groups: Vec<PathBuf> = std::fs::read_dir(&ui)
        .expect("the ui directory is readable")
        .filter_map(|file| file.ok().map(|file| file.path()))
        .filter(|path| path.to_string_lossy().ends_with("_group.slint"))
        .collect();
    groups.sort();
    // Where each window is: the interpreter compiles a window's own file
    // (0.1-0.5 s) rather than the whole UI (~2 s) when one is made.
    let (_, mut files) = exports(&ui, &ui.join("main.slint"));
    for group in &groups {
        println!("cargo:rerun-if-changed={}", group.display());
        let (statements, names) = exports(&ui, group);
        entry.push_str(&statements);
        files.extend(names);
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets the output directory"));
    let entry_file = out.join("live_all.slint");
    std::fs::write(&entry_file, entry).expect("the entry file is written");
    // The globals the Rust side reaches through a window: the interpreter
    // gives only those its entry file exports.
    let mut globals = String::from("export { Palette } from \"std-widgets.slint\";\n");
    let mut sources: Vec<PathBuf> = std::fs::read_dir(&ui)
        .expect("the ui directory is readable")
        .filter_map(|file| file.ok().map(|file| file.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "slint")
        })
        .collect();
    sources.sort();
    for source in &sources {
        let text = std::fs::read_to_string(source).expect("a .slint file is readable");
        for line in text.lines() {
            if let Some(global) = line.strip_prefix("export global ") {
                let name = global
                    .split_whitespace()
                    .next()
                    .expect("a global has a name");
                writeln!(
                    globals,
                    "export {{ {name} }} from \"{}\";",
                    source.display()
                )
                .unwrap();
            }
        }
    }
    // An entry file for each window: the window from its own file, and the globals.
    let windows = out.join("windows");
    std::fs::create_dir_all(&windows).expect("the windows directory is made");
    let mut table = String::from(
        "/// The entry file of a window that is not in main.slint itself.\n\
         pub(crate) fn file_of(component: &str) -> Option<&'static str> {\n    Some(match component {\n",
    );
    for (name, file) in &files {
        let window = windows.join(format!("{name}.slint"));
        let text = format!(
            "export {{ {name} }} from \"{}\";\n{globals}",
            file.display()
        );
        std::fs::write(&window, text).expect("a window's entry file is written");
        writeln!(
            table,
            "        {name:?} => {:?},",
            window.display().to_string()
        )
        .unwrap();
    }
    table.push_str("        _ => return None,\n    })\n}\n");
    writeln!(
        table,
        "pub(crate) const MAIN: &str = {:?};",
        ui.join("main.slint").display().to_string()
    )
    .unwrap();
    std::fs::write(out.join("files.rs"), table).expect("the table of files is written");

    // SAFETY: nothing else in this build script reads the environment
    // concurrently.
    unsafe { std::env::set_var("SLINT_LIVE_PREVIEW", "1") };
    // The dialog files import the shared components as `@hydrus_ui_core`
    // (the compiled build's library crate); here that is just main.slint.
    let config = slint_build::CompilerConfiguration::new().with_library_paths(
        std::collections::HashMap::from([("hydrus_ui_core".to_string(), ui.join("main.slint"))]),
    );
    // The generator writes each window as a wrapper over an
    // `Rc<RefCell<LiveReloadingComponent>>` of Slint's own, which compiles the
    // whole UI again for every window made, watches its files, and is not
    // kept by its window while that is shown (a compiled window is).
    // `crate::live` has what the wrappers call, on the interpreter's own
    // handle: compiled once per thread, and kept as a compiled window is.
    let generated = out.join("ui_stock.rs");
    let inputs = slint_build::compile_with_output_path(&entry_file, &generated, config)
        .expect("the UI compiles");
    // (not the entry files written above: they are new on every run, which
    // would make every build rerun this script)
    for input in inputs.iter().filter(|input| !input.starts_with(&out)) {
        println!("cargo:rerun-if-changed={}", input.display());
    }
    let mut code = std::fs::read_to_string(&generated).expect("the wrappers are readable");
    for (from, to) in [
        ("sp :: live_preview ::", "crate :: live ::"),
        (
            "sp :: Rc < :: core :: cell :: RefCell < crate :: live :: LiveReloadingComponent >>",
            "crate :: live :: Handle",
        ),
        (
            "sp :: Weak < :: core :: cell :: RefCell < crate :: live :: LiveReloadingComponent >>",
            "crate :: live :: WeakHandle",
        ),
        (
            "sp :: Rc :: clone (& component . 0)",
            "component . 0 . clone ()",
        ),
        (
            "sp :: Rc :: downgrade (& self . 0)",
            "self . 0 . downgrade ()",
        ),
        // (a property read through `live::read`, which gives the same model
        // for the same model, as a compiled window does)
        (
            ":: core :: convert :: TryFrom :: try_from (self . 0 . borrow () . get_property (",
            "crate :: live :: read (& self . 0 , (",
        ),
    ] {
        assert!(code.contains(from), "the generated wrappers have `{from}`");
        code = code.replace(from, to);
    }
    assert!(
        !code.contains("RefCell < crate :: live"),
        "every handle was replaced"
    );
    std::fs::write(out.join("ui.rs"), code).expect("the wrappers are written");
}
