//! Several people in one document.
//!
//! A change travels as the fields that differ, layer by layer. A [`Room`] puts the batches of all
//! [`Peer`]s into one order, and for each field the last write wins. Everyone applies the same
//! batches in the same order with the same rules, so all copies end up equal.
//!
//! A peer shows its own changes at once. It keeps the state of the room beside its document, and
//! when a batch of somebody else arrives, it puts its unconfirmed changes on top of that again.
//!
//! The text of a layer is one field: when two people type in the same layer at the same moment,
//! one version of the whole text stays.

mod apart;
mod edit;
mod peer;
mod room;
pub mod wire;

pub use apart::{Apart, bring_in};
pub(crate) use edit::merge_checked;
pub use edit::{Edit, Patch, between, edits_for, merge};
pub use peer::{Event, Peer, Person, Stored};
pub use room::{Member, Out, Reply, Room, State};

#[cfg(test)]
mod tests;
