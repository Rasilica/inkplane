//! Drawings from other programs as editable layers.

mod diagram;
pub mod drawing;
pub mod drawio;
mod filter;
pub mod html;
mod labels;
pub mod legacy;
mod legacy_layer;
pub mod lottie;
pub mod mermaid;
mod outline;
pub mod pen;
pub(crate) mod pixso;
pub mod sketch;
pub mod svg;
mod svg_text;

pub(crate) use html::css_color;

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod tests_drawio;
#[cfg(test)]
mod tests_html;
#[cfg(test)]
mod tests_legacy;
#[cfg(test)]
mod tests_lottie;
#[cfg(test)]
mod tests_mermaid;
#[cfg(test)]
mod tests_pen;
#[cfg(test)]
mod tests_sketch;
#[cfg(test)]
mod tests_tailwind;
