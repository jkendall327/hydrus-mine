//! What the generated wrappers hold: a window made by Slint's interpreter.
//!
//! This has the interface of Slint's own `LiveReloadingComponent` (which the
//! live-preview generator writes its wrappers against) without the reloading:
//! that one compiles the entry file again for every window made, ~1.6 s for
//! this UI, where this compiles it once per thread and makes each window from
//! the compiled definition in milliseconds.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use slint::PlatformError;
use slint_interpreter::CompilationResult;
pub use slint_interpreter::{Compiler, ComponentInstance, DefaultTranslationContext, Value};

thread_local! {
    /// The UI compiled, by entry file (definitions are not `Send`).
    static COMPILED: RefCell<HashMap<PathBuf, CompilationResult>> = RefCell::new(HashMap::new());
}

fn compiled(compiler: &Compiler, file: &PathBuf) -> Result<CompilationResult, PlatformError> {
    if let Some(result) = COMPILED.with(|compiled| compiled.borrow().get(file).cloned()) {
        return Ok(result);
    }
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
    COMPILED.with(|compiled| compiled.borrow_mut().insert(file.clone(), result.clone()));
    Ok(result)
}

/// One window (the name is the generator's).
pub struct LiveReloadingComponent {
    instance: ComponentInstance,
}

impl LiveReloadingComponent {
    pub fn new(
        compiler: Compiler,
        file_name: PathBuf,
        component_name: Option<String>,
    ) -> Result<Rc<RefCell<Self>>, PlatformError> {
        let result = compiled(&compiler, &file_name)?;
        let definition = match &component_name {
            Some(name) => result.component(name),
            None => result.components().next(),
        }
        .ok_or_else(|| -> PlatformError {
            format!("No component {component_name:?} in {}", file_name.display()).into()
        })?;
        let instance = definition.create()?;
        Ok(Rc::new(RefCell::new(Self { instance })))
    }

    pub fn instance(&self) -> &ComponentInstance {
        &self.instance
    }

    pub fn set_property(&self, name: &str, value: Value) {
        self.instance
            .set_property(name, value)
            .unwrap_or_else(|e| panic!("Cannot set property {name}: {e}"));
    }

    pub fn get_property(&self, name: &str) -> Value {
        self.instance
            .get_property(name)
            .unwrap_or_else(|e| panic!("Cannot get property {name}: {e}"))
    }

    pub fn invoke(&self, name: &str, args: &[Value]) -> Value {
        self.instance
            .invoke(name, args)
            .unwrap_or_else(|e| panic!("Cannot invoke callback {name}: {e}"))
    }

    pub fn set_callback(&self, name: &str, callback: Rc<dyn Fn(&[Value]) -> Value + 'static>) {
        self.instance
            .set_callback(name, move |args| callback(args))
            .unwrap_or_else(|e| panic!("Cannot set callback {name}: {e}"));
    }

    pub fn set_global_property(&self, global_name: &str, name: &str, value: Value) {
        self.instance
            .set_global_property(global_name, name, value)
            .unwrap_or_else(|e| panic!("Cannot set property {global_name}::{name}: {e}"));
    }

    pub fn get_global_property(&self, global_name: &str, name: &str) -> Value {
        self.instance
            .get_global_property(global_name, name)
            .unwrap_or_else(|e| panic!("Cannot get property {global_name}::{name}: {e}"))
    }

    pub fn invoke_global(&self, global_name: &str, name: &str, args: &[Value]) -> Value {
        self.instance
            .invoke_global(global_name, name, args)
            .unwrap_or_else(|e| panic!("Cannot invoke callback {global_name}::{name}: {e}"))
    }

    pub fn set_global_callback(
        &self,
        global_name: &str,
        name: &str,
        callback: Rc<dyn Fn(&[Value]) -> Value + 'static>,
    ) {
        self.instance
            .set_global_callback(global_name, name, move |args| callback(args))
            .unwrap_or_else(|e| panic!("Cannot set callback {global_name}::{name}: {e}"));
    }
}
