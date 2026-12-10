//! The Slint UI interpreted at run time: see this crate's Cargo.toml.
mod ui {
    slint::include_modules!();
}
pub use ui::*;
