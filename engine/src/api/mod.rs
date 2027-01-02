//! The document as JSON: one vocabulary for the editor, the command line and language models.

mod args;
pub mod catalog;
mod commands;
mod component_map;
mod control;
mod create;
mod find;
mod grids;
mod ids;
mod import;
mod inset;
mod motion;
mod paint;
mod pictures;
mod query;
mod read;
mod session;
mod shared;
mod slides;
pub(crate) mod boards;
mod text;
mod tokens;
mod trace;
pub(crate) mod value;
mod write;
mod xpath;

pub(crate) use args::Args;
pub(crate) use commands::edit_text;
pub(crate) use create::{Made, create as create_tree, default_name, internal, page as create_page, single as create_layer, shared_page};
pub(crate) use import::{move_to as move_layers, place as place_drawing};
pub(crate) use paint::show_network;
pub(crate) use pictures::keep_image;
pub(crate) use shared::{create_collection, find_variable, create_style, create_variable, modes as list_modes, set_variable, show_value, variables as variables_of};
pub use ids::{find, show};
pub use import::ENDINGS as FOREIGN;
pub use crate::import::lottie::is_animation;
pub use query::show_box;
pub(crate) use read::{component_values, prop_value, sizing, type_name};
pub use read::{Detail, node, vector};
pub(crate) use read::plain_style as style;
pub(crate) use text::title;
pub use session::Session;
pub(crate) use value::{Named, Object, list, number, object};
pub use value::{color, hex, show_color};
pub(crate) use value::round;
pub(crate) use write::set as set_properties;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_board;
#[cfg(test)]
mod tests_commands;
#[cfg(test)]
mod tests_component_map;
#[cfg(test)]
mod tests_import;
#[cfg(test)]
mod tests_pictures;
#[cfg(test)]
pub(crate) mod tests_round;
#[cfg(test)]
pub use tests::session as session_for_tests;
