//! What the generated wrappers hold: a window made by Slint's interpreter.
//!
//! Slint's live-preview generator writes its wrappers against a
//! `LiveReloadingComponent` of its own, which compiles the entry file again
//! for every window made (~2 s for this UI) and watches the files. The build
//! script points the wrappers here instead: a window's file is compiled once
//! per thread, and each window is made from the compiled definition in
//! milliseconds. A [`Handle`] is the interpreter's own strong handle, so a
//! window lives as a compiled one does: while something holds it, or while
//! it is shown.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use slint::{ComponentHandle as _, PlatformError};
use slint_interpreter::CompilationResult;
pub use slint_interpreter::{Compiler, ComponentInstance, DefaultTranslationContext, Value};

include!(concat!(env!("OUT_DIR"), "/files.rs"));

thread_local! {
    /// The files compiled so far (definitions are not `Send`).
    static COMPILED: RefCell<HashMap<PathBuf, CompilationResult>> = RefCell::new(HashMap::new());
}

fn compiled(compiler: &Compiler, file: &PathBuf) -> Result<CompilationResult, PlatformError> {
    if let Some(result) = COMPILED.with(|compiled| compiled.borrow().get(file).cloned()) {
        return Ok(result);
    }
    let started = std::time::Instant::now();
    let mut build = std::pin::pin!(compiler.build_from_path(file));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let std::task::Poll::Ready(result) = std::future::Future::poll(build.as_mut(), &mut context)
    else {
        unreachable!("the compiler reads files without waiting")
    };
    if result.has_errors() {
        for diagnostic in result.diagnostics() {
            eprintln!("{diagnostic}");
        }
        return Err(format!("Could not compile {}", file.display()).into());
    }
    if std::env::var_os("HYDRUS_UI_TIMING").is_some() {
        eprintln!(
            "interpreted ui: compiled {} in {:.2?}",
            file.file_name().unwrap_or_default().display(),
            started.elapsed(),
        );
    }
    COMPILED.with(|compiled| compiled.borrow_mut().insert(file.clone(), result.clone()));
    Ok(result)
}

/// The generator's name for what makes a window; see [`Handle`].
pub struct LiveReloadingComponent;

impl LiveReloadingComponent {
    /// The component of that name, from its own file if the build script
    /// found it, else from the entry file of the whole UI.
    pub fn new(
        compiler: Compiler,
        entry_file: PathBuf,
        component_name: Option<String>,
    ) -> Result<Handle, PlatformError> {
        let name = component_name.as_deref().unwrap_or_default();
        let own = PathBuf::from(file_of(name).unwrap_or(MAIN));
        let definition = match compiled(&compiler, &own)?.component(name) {
            Some(definition) => definition,
            None => compiled(&compiler, &entry_file)?.component(name).ok_or_else(
                || -> PlatformError {
                    format!("No component {name} in {}", entry_file.display()).into()
                },
            )?,
        };
        Ok(Handle(definition.create()?))
    }
}

/// A window, held strongly.
pub struct Handle(ComponentInstance);

/// A window, not held.
#[derive(Clone, Default)]
pub struct WeakHandle(slint::Weak<ComponentInstance>);

impl WeakHandle {
    pub fn upgrade(&self) -> Option<Handle> {
        self.0.upgrade().map(Handle)
    }
}

impl Clone for Handle {
    fn clone(&self) -> Self {
        Self(self.0.clone_strong())
    }
}

impl Handle {
    pub fn downgrade(&self) -> WeakHandle {
        WeakHandle(self.0.as_weak())
    }

    /// (the generator's wrappers hold a `RefCell`)
    pub fn borrow(&self) -> &Self {
        self
    }

    pub fn instance(&self) -> &ComponentInstance {
        &self.0
    }

    pub fn set_property(&self, name: &str, value: Value) {
        self.0
            .set_property(name, value)
            .unwrap_or_else(|e| panic!("Cannot set property {name}: {e}"));
    }

    pub fn get_property(&self, name: &str) -> Value {
        self.0.get_property(name).unwrap_or_else(|e| panic!("Cannot get property {name}: {e}"))
    }

    pub fn invoke(&self, name: &str, args: &[Value]) -> Value {
        self.0.invoke(name, args).unwrap_or_else(|e| panic!("Cannot invoke callback {name}: {e}"))
    }

    pub fn set_callback(&self, name: &str, callback: Rc<dyn Fn(&[Value]) -> Value + 'static>) {
        self.0
            .set_callback(name, move |args| callback(args))
            .unwrap_or_else(|e| panic!("Cannot set callback {name}: {e}"));
    }

    pub fn set_global_property(&self, global_name: &str, name: &str, value: Value) {
        self.0
            .set_global_property(global_name, name, value)
            .unwrap_or_else(|e| panic!("Cannot set property {global_name}::{name}: {e}"));
    }

    pub fn get_global_property(&self, global_name: &str, name: &str) -> Value {
        self.0
            .get_global_property(global_name, name)
            .unwrap_or_else(|e| panic!("Cannot get property {global_name}::{name}: {e}"))
    }

    pub fn invoke_global(&self, global_name: &str, name: &str, args: &[Value]) -> Value {
        self.0
            .invoke_global(global_name, name, args)
            .unwrap_or_else(|e| panic!("Cannot invoke callback {global_name}::{name}: {e}"))
    }

    pub fn set_global_callback(
        &self,
        global_name: &str,
        name: &str,
        callback: Rc<dyn Fn(&[Value]) -> Value + 'static>,
    ) {
        self.0
            .set_global_callback(global_name, name, move |args| callback(args))
            .unwrap_or_else(|e| panic!("Cannot set callback {global_name}::{name}: {e}"));
    }
}
