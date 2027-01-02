//! Kiwi, the binary format inside `.fig` files: <https://github.com/evanw/kiwi>.
//!
//! A schema that comes with the data names every field. Values keep those names, so what this
//! engine does not know passes through it. [`Value`] and [`Fields`] have the methods of the
//! `grafta-kiwi` crate, which this module replaced: looking up definitions by name took most of
//! the time of opening a file.

mod bytes;
mod decode;
mod encode;
mod fit;
mod schema;
#[cfg(test)]
mod tests;
mod value;

pub use bytes::{ByteReader, ByteWriter};
pub use decode::{Decoder, decode_message};
pub use encode::encode_message;
pub use schema::{Field, Schema};
pub use value::{Fields, Value, intern};

pub type Result<T, E = String> = std::result::Result<T, E>;
