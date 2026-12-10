//! The generated Slint UI, shared by the desktop client and its test targets.
//!
//! It is ~100 MB of Rust, too much for one rustc invocation on a 16 GB machine,
//! so it is built as several crates (one per group of windows) that this one
//! re-exports, so that users name everything as `hydrus_gui_ui::Name`.
//!
//! With the `interpreted` feature the same names come from
//! `hydrus-gui-interpreted` instead: the .slint files read by Slint's
//! interpreter at run time, behind wrappers with the same methods.

#[cfg(feature = "interpreted")]
pub use hydrus_gui_interpreted::*;

#[cfg(all(feature = "compiled", not(feature = "interpreted")))]
mod compiled {
    pub use hydrus_gui_ui_core::*;
    pub use hydrus_gui_ui_dialogs_1::*;
    pub use hydrus_gui_ui_dialogs_2::*;
    pub use hydrus_gui_ui_dialogs_3::*;
    pub use hydrus_gui_ui_dialogs_4::*;
    pub use hydrus_gui_ui_options::*;
}
#[cfg(all(feature = "compiled", not(feature = "interpreted")))]
pub use compiled::*;
