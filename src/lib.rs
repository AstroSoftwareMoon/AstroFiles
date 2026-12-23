//! AstroFiles: a fast, good-looking file explorer.
//!
//! Everything except `ui` is independent of the user interface and unit tested.

pub mod analyze;
pub mod archive;
pub mod compare;
pub mod i18n;
pub mod images;
pub mod index;
pub mod model;
pub mod ops;
pub mod platform;
pub mod preview;
pub mod search;
pub mod settings;
pub mod setup;
#[cfg(windows)]
pub mod shell;
pub mod ui;
