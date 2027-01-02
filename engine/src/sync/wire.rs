//! Messages between a room and its peers, as bytes any transport can carry.

use super::edit::{Edit, Patch};
use crate::{blobs::Blobs, doc::Result, fig::{Origin, Translate, translate}, id::Id};
use crate::kiwi::{ByteReader, ByteWriter, Decoder, Fields, Value};
use std::sync::Arc;

/// Copies stay equal only while everyone merges by the same rules, so this number changes with
/// them, and a room turns away peers that have another one.
pub const VERSION: u32 = 2;
/// Layers one batch may touch.
const MOST_EDITS: u32 = 1 << 20;
/// Bytes of one batch.
pub const MOST_BYTES: usize = 128 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    // From a peer.
    Hello { version: u32, client: u64, epoch: u64, since: u64, session: u32 },
    Batch { n: u32, body: Vec<u8> },
    /// Where somebody is and what they have selected, as JSON. Nobody stores it.
    Here { state: String },
    /// Ask for the whole document.
    Fetch,
    // From a room.
    Welcome { epoch: u64, seq: u64, session: u32, last: u32, must_reload: bool, can_edit: bool, connection: u32 },
    Applied { seq: u64, client: u64, n: u32, body: Vec<u8> },
    /// The room took the batch as it was sent.
    Taken { seq: u64, n: u32 },
    Person { connection: u32, name: String, color: String, can_edit: bool, state: String },
    Gone { connection: u32 },
    File { seq: u64, bytes: Vec<u8> },
    Refused { reason: String },
}

fn broken(error: String) -> String {
    format!("a message is damaged: {error}")
}

struct Writer(ByteWriter);

impl Writer {
    fn number(&mut self, value: u64) -> &mut Self {
        self.0.write_var_uint64(value);
        self
    }

    fn text(&mut self, value: &str) -> &mut Self {
        self.0.write_byte_array(value.as_bytes());
        self
    }

    fn bytes(&mut self, value: &[u8]) -> &mut Self {
        self.0.write_byte_array(value);
        self
    }
}

struct Reader<'a>(ByteReader<'a>);

impl Reader<'_> {
    fn long(&mut self) -> Result<u64> {
        self.0.read_var_uint64().map_err(broken)
    }

    fn number(&mut self) -> Result<u32> {
        u32::try_from(self.long()?).map_err(|_| "a message is damaged: a number is too large".into())
    }

    fn flag(&mut self) -> Result<bool> {
        Ok(self.long()? != 0)
    }

    fn bytes(&mut self) -> Result<Vec<u8>> {
        self.0.read_byte_array().map_err(broken)
    }

    fn text(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| "a message is damaged: a text is not UTF-8".into())
    }

    fn id(&mut self) -> Result<Id> {
        Ok(Id::new(self.number()?, self.number()?))
    }
}

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Writer(ByteWriter::new());
        let mut start = |kind: u64| {
            out.number(kind);
        };
        match self {
            Self::Hello { .. } => start(0),
            Self::Batch { .. } => start(1),
            Self::Here { .. } => start(2),
            Self::Fetch => start(3),
            Self::Welcome { .. } => start(16),
            Self::Applied { .. } => start(17),
            Self::Taken { .. } => start(18),
            Self::Person { .. } => start(19),
            Self::Gone { .. } => start(20),
            Self::File { .. } => start(21),
            Self::Refused { .. } => start(22),
        }
        match self {
            Self::Hello { version, client, epoch, since, session } => {
                out.number((*version).into()).number(*client).number(*epoch).number(*since).number((*session).into())
            }
            Self::Batch { n, body } => out.number((*n).into()).bytes(body),
            Self::Here { state } => out.text(state),
            Self::Fetch => &mut out,
            Self::Welcome { epoch, seq, session, last, must_reload, can_edit, connection } => out
                .number(*epoch)
                .number(*seq)
                .number((*session).into())
                .number((*last).into())
                .number((*must_reload).into())
                .number((*can_edit).into())
                .number((*connection).into()),
            Self::Applied { seq, client, n, body } => out.number(*seq).number(*client).number((*n).into()).bytes(body),
            Self::Taken { seq, n } => out.number(*seq).number((*n).into()),
            Self::Person { connection, name, color, can_edit, state } => {
                out.number((*connection).into()).text(name).text(color).number((*can_edit).into()).text(state)
            }
            Self::Gone { connection } => out.number((*connection).into()),
            Self::File { seq, bytes } => out.number(*seq).bytes(bytes),
            Self::Refused { reason } => out.text(reason),
        };
        out.0.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut read = Reader(ByteReader::new(bytes));
        Ok(match read.long()? {
            0 => Self::Hello { version: read.number()?, client: read.long()?, epoch: read.long()?, since: read.long()?, session: read.number()? },
            1 => Self::Batch { n: read.number()?, body: read.bytes()? },
            2 => Self::Here { state: read.text()? },
            3 => Self::Fetch,
            16 => Self::Welcome {
                epoch: read.long()?,
                seq: read.long()?,
                session: read.number()?,
                last: read.number()?,
                must_reload: read.flag()?,
                can_edit: read.flag()?,
                connection: read.number()?,
            },
            17 => Self::Applied { seq: read.long()?, client: read.long()?, n: read.number()?, body: read.bytes()? },
            18 => Self::Taken { seq: read.long()?, n: read.number()? },
            19 => Self::Person { connection: read.number()?, name: read.text()?, color: read.text()?, can_edit: read.flag()?, state: read.text()? },
            20 => Self::Gone { connection: read.number()? },
            21 => Self::File { seq: read.long()?, bytes: read.bytes()? },
            22 => Self::Refused { reason: read.text()? },
            kind => return Err(format!("a message is of the unknown kind {kind}")),
        })
    }
}

/// Changes the numbers of blobs only.
struct Numbers<F>(F);

impl<F: FnMut(u32) -> u32> Translate for Numbers<F> {
    fn blob(&mut self, at: u32) -> u32 {
        (self.0)(at)
    }
}

/// Edits with the blobs and pictures they need. Numbers of blobs count within the body.
pub fn pack(edits: &[Edit], pictures: &[Arc<[u8]>], blobs: &Blobs, origin: &Origin) -> Result<Vec<u8>> {
    let mut own = Blobs::default();
    let mut records = Writer(ByteWriter::new());
    records.number(edits.len() as u64);
    let mut record = |fields: &Fields| {
        let mut value = Value::Object(fields.clone());
        translate(&mut value, &mut Numbers(|at| blobs.get(at).map_or(u32::MAX, |bytes| own.put(bytes))));
        crate::kiwi::encode_message("NodeChange", &value, &origin.schema).map_err(|e| format!("a change cannot be written: {e}"))
    };
    for edit in edits {
        let id = edit.id();
        let kind = match edit {
            Edit::Create(..) => 0,
            Edit::Set(..) => 1,
            Edit::Remove(_) => 2,
        };
        records.number(kind).number(id.session.into()).number(id.local.into());
        match edit {
            Edit::Create(_, fields) => {
                records.bytes(&record(fields)?);
            }
            Edit::Set(_, patch) => {
                records.bytes(&record(&patch.fields)?).number(patch.inner.len() as u64);
                for (path, fields) in &patch.inner {
                    records.number(path.len() as u64);
                    for id in path.iter() {
                        records.number(id.session.into()).number(id.local.into());
                    }
                    records.bytes(&record(fields)?);
                }
            }
            Edit::Remove(_) => {}
        }
    }
    let mut out = Writer(ByteWriter::new());
    out.number(own.len() as u64);
    own.iter().for_each(|blob| {
        out.bytes(blob);
    });
    out.number(pictures.len() as u64);
    pictures.iter().for_each(|picture| {
        out.bytes(picture);
    });
    let mut out = out.0.into_bytes();
    out.extend(records.0.into_bytes());
    Ok(out)
}

/// Read edits. Their blobs are added to `blobs` and their pictures to `origin`.
pub fn unpack(body: &[u8], blobs: &mut Blobs, origin: &Origin) -> Result<Vec<Edit>> {
    let mut pictures = Vec::new();
    let edits = decode_batch(body, blobs, origin, &mut pictures)?;
    for picture in pictures {
        origin.add_image(&picture);
    }
    Ok(edits)
}

/// Recovery may have several batches. Keep pictures aside until they all decode.
pub(super) fn decode_batch(body: &[u8], blobs: &mut Blobs, origin: &Origin, pictures: &mut Vec<Vec<u8>>) -> Result<Vec<Edit>> {
    if body.len() > MOST_BYTES {
        return Err("a change is too large".into());
    }
    let mut read = Reader(ByteReader::new(body));
    let mut own = Vec::new();
    for _ in 0..read.number()? {
        own.push(read.bytes()?);
    }
    for _ in 0..read.number()? {
        pictures.push(read.bytes()?);
    }
    let count = read.number()?;
    if count > MOST_EDITS {
        return Err("a change touches too many layers".into());
    }
    let mut record = |bytes: Vec<u8>| {
        let most = (bytes.len() as u64).saturating_mul(8) + 4096;
        let mut value = Decoder::within(&bytes, &origin.schema, most).message("NodeChange").map_err(broken)?;
        translate(&mut value, &mut Numbers(|at| own.get(at as usize).map_or(u32::MAX, |bytes| blobs.put(bytes))));
        match value {
            Value::Object(fields) => Ok(fields),
            _ => Err("a message is damaged: a layer has no fields".to_owned()),
        }
    };
    let mut edits = Vec::new();
    for _ in 0..count {
        let kind = read.number()?;
        let id = read.id()?;
        edits.push(match kind {
            0 => Edit::Create(id, record(read.bytes()?)?),
            1 => {
                let fields = record(read.bytes()?)?;
                let mut inner = Vec::new();
                for _ in 0..read.number()? {
                    let steps = read.number()?;
                    let path = (0..steps).map(|_| read.id()).collect::<Result<Vec<_>>>()?;
                    inner.push((path.into(), record(read.bytes()?)?));
                }
                Edit::Set(id, Patch { fields, inner })
            }
            2 => Edit::Remove(id),
            _ => return Err("a message is damaged: an edit is of an unknown kind".into()),
        });
    }
    Ok(edits)
}
