//! Tree-based design document engine for Inkplane.

pub mod api;
pub mod blobs;
pub mod board;
pub mod clipboard;
pub mod color;
pub mod control;
pub mod fields;
pub mod formula;
pub mod icons;
pub mod id;
pub mod import;
pub mod inspect;
pub mod jsx;
pub mod kiwi;
pub mod layout;
pub mod library;
pub mod motion;
pub mod network;
pub mod node;
pub mod order;
pub mod own;
pub mod pick;
pub mod recipe;
pub mod recolor;
pub mod render;
pub mod scene;
pub mod slides;
pub mod spec;
pub mod status;
pub mod sync;
pub mod desk;
pub mod doc;
pub mod ease;
pub mod edit;
pub mod export;
pub mod fig;
pub mod geometry;
mod guides;
pub mod text;
pub mod vectorize;
#[cfg(target_arch = "wasm32")]
mod browser_file;
#[cfg(target_arch = "wasm32")]
#[cfg_attr(feature = "viewer", path = "viewer.rs")]
pub mod wasm;
