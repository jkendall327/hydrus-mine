//! The Slint UI interpreted at run time: see this crate's Cargo.toml.

pub mod live;

#[allow(missing_debug_implementations)]
mod ui {
    include!(concat!(env!("OUT_DIR"), "/ui.rs"));
}

pub use ui::*;
