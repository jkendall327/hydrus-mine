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
    static COMPILED: Compiled = Compiled(RefCell::new(HashMap::new()));
    /// Every window this thread made, to say which outlive it.
    static MADE: Made = const { Made(RefCell::new(Vec::new())) };
}

/// The files a thread compiled. When the thread ends they are dropped and the
/// allocator is asked to give the freed memory back: a compiled file is tens
/// to hundreds of megabytes, and glibc keeps what a thread frees in that
/// thread's arena (up to eight arenas a core), so a test binary, with a thread
/// a test, otherwise ends up holding gigabytes it is not using.
struct Compiled(RefCell<HashMap<PathBuf, CompilationResult>>);

impl Drop for Compiled {
    fn drop(&mut self) {
        let compiled = self.0.get_mut();
        if !compiled.is_empty() {
            compiled.clear();
            release_freed_memory();
        }
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn release_freed_memory() {
    unsafe extern "C" {
        fn malloc_trim(pad: usize) -> i32;
    }
    // SAFETY: glibc's `malloc_trim` takes no pointers and locks each arena it
    // walks; it may be called from any thread at any time.
    unsafe {
        malloc_trim(0);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn release_freed_memory() {}

/// The windows a thread made. With `HYDRUS_UI_LEAKS` set, the ones still
/// alive as the thread ends are named on stderr: nothing holds a window then
/// but a cycle (a callback that keeps its own window, say), and a window
/// kept that way keeps its file's compiled definition too.
struct Made(RefCell<Vec<(String, slint::Weak<ComponentInstance>)>>);

impl Drop for Made {
    fn drop(&mut self) {
        if std::env::var_os("HYDRUS_UI_LEAKS").is_none() {
            return;
        }
        let made = self.0.get_mut();
        let mut alive: Vec<&str> = made
            .iter()
            .filter(|(_, window)| window.upgrade().is_some())
            .map(|(name, _)| name.as_str())
            .collect();
        if !alive.is_empty() {
            alive.sort_unstable();
            let thread = std::thread::current();
            eprintln!(
                "interpreted ui: {} of {} windows outlive {}: {}",
                alive.len(),
                made.len(),
                thread.name().unwrap_or("their thread"),
                alive.join(", ")
            );
        }
    }
}

fn compiled(compiler: &Compiler, file: &PathBuf) -> Result<CompilationResult, PlatformError> {
    if let Some(result) = COMPILED.with(|compiled| compiled.0.borrow().get(file).cloned()) {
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
    COMPILED.with(|compiled| compiled.0.borrow_mut().insert(file.clone(), result.clone()));
    Ok(result)
}

/// What reading a model property last gave, by window and property.
type ReadModels = HashMap<(usize, String), ReadModel>;

struct ReadModel {
    window: slint::Weak<ComponentInstance>,
    /// The interpreter's model the typed one was made from.
    source: slint::ModelRc<Value>,
    /// The `ModelRc<T>` given for it.
    typed: Box<dyn std::any::Any>,
}

thread_local! {
    static READ_MODELS: RefCell<ReadModels> = RefCell::new(HashMap::new());
}

/// A property's value as the Rust type the wrapper gives.
///
/// A model the .slint side made (a default, a literal) has no Rust model
/// behind it, and the interpreter's conversion wraps it anew on every read,
/// so two reads of an unchanged property would differ where a compiled
/// window's are the same model. The model given is kept until the property
/// holds another.
pub fn read<T: TryFrom<Value> + Clone + 'static>(
    handle: &Handle,
    name: &str,
) -> Result<T, T::Error> {
    let value = handle.get_property(name);
    let Value::Model(source) = &value else {
        return T::try_from(value);
    };
    let source = source.clone();
    let key = (
        std::ptr::from_ref(handle.0.window()) as usize,
        name.to_owned(),
    );
    let kept = READ_MODELS.with(|read| {
        read.borrow()
            .get(&key)
            .filter(|kept| kept.source == source && kept.window.upgrade().is_some())
            .and_then(|kept| kept.typed.downcast_ref::<T>().cloned())
    });
    if let Some(typed) = kept {
        return Ok(typed);
    }
    let typed = T::try_from(value)?;
    READ_MODELS.with(|read| {
        let mut read = read.borrow_mut();
        // (windows come and go: forget the closed ones' as the table grows)
        if read.len() >= 512 {
            read.retain(|_, kept| kept.window.upgrade().is_some());
        }
        let kept = ReadModel {
            window: handle.0.as_weak(),
            source,
            typed: Box::new(typed.clone()),
        };
        read.insert(key, kept);
    });
    Ok(typed)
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
            None => compiled(&compiler, &entry_file)?
                .component(name)
                .ok_or_else(|| -> PlatformError {
                    format!("No component {name} in {}", entry_file.display()).into()
                })?,
        };
        let instance = definition.create()?;
        if std::env::var_os("HYDRUS_UI_LEAKS").is_some() {
            MADE.with(|made| {
                made.0
                    .borrow_mut()
                    .push((name.to_owned(), instance.as_weak()))
            });
        }
        Ok(Handle(instance))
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
        self.0
            .get_property(name)
            .unwrap_or_else(|e| panic!("Cannot get property {name}: {e}"))
    }

    pub fn invoke(&self, name: &str, args: &[Value]) -> Value {
        self.0
            .invoke(name, args)
            .unwrap_or_else(|e| panic!("Cannot invoke callback {name}: {e}"))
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
