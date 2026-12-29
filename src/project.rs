use super::{Command, Document, Editor};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 8;
pub struct Project {
    frames: Vec<Editor>,
    pub(crate) active: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book<T> {
    version: u8,
    active: usize,
    frames: Vec<T>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            frames: vec![Editor::default()],
            active: 0,
        }
    }
}

impl Project {
    pub fn current(&self) -> &Editor {
        &self.frames[self.active]
    }
    pub fn len_frames(&self) -> usize {
        self.frames.len()
    }

    pub fn snapshot(&self) -> impl Serialize + '_ {
        Book {
            version: 2,
            active: self.active,
            frames: self.frames.iter().map(Editor::document).collect(),
        }
    }

    pub fn apply(&mut self, input: &str) -> Result<(), &'static str> {
        if input.len() > super::MAX_COMMAND_BYTES {
            return Err("file too large");
        }
        let n = self.frames.len();
        match serde_json::from_str(input).map_err(|_| "invalid format")? {
            Command::Open(doc) => {
                if !doc.valid() {
                    return Err("invalid document");
                }
                *self = Self {
                    frames: vec![Editor {
                        doc,
                        ..Editor::default()
                    }],
                    active: 0,
                };
            }
            Command::Load(Book {
                version: 2,
                active,
                frames,
            }) if frames.len() <= LIMIT
                && active < frames.len()
                && frames.iter().all(Document::valid) =>
            {
                self.frames = frames
                    .into_iter()
                    .map(|doc| Editor {
                        doc,
                        ..Editor::default()
                    })
                    .collect();
                self.active = active;
            }
            Command::Frame(i) if i < n => self.active = i,
            Command::AddFrame if n < LIMIT => {
                self.frames.push(Editor::default());
                self.active = n;
            }
            Command::CopyFrame if n < LIMIT => {
                let doc = self.current().doc.clone();
                self.frames.push(Editor {
                    doc,
                    ..Editor::default()
                });
                self.active = n;
            }
            Command::DropFrame if n > 1 => {
                self.frames.remove(self.active);
                self.active = self.active.min(n - 2);
            }
            op => self.frames[self.active].execute(op)?,
        }
        Ok(())
    }
}

impl Project {
    pub fn frame(&self, index: usize) -> Option<&Document> {
        self.frames.get(index).map(Editor::document)
    }

    pub fn destination(&self, index: usize, x: f64, y: f64) -> Option<usize> {
        let frame = self.frames.get(index)?;
        let target = match frame.doc.layers[frame.hit(x, y)?].jump.as_str() {
            "next" => index + 1,
            "previous" => index.checked_sub(1)?,
            "first" => 0,
            "last" => self.frames.len() - 1,
            _ => return None,
        };
        (target < self.frames.len() && target != index).then_some(target)
    }

    // Four f32 bounds and normalized RGB + ellipse flag per instance.
    pub fn batch(&self, index: usize, out: &mut Vec<u8>) -> bool {
        out.clear();
        let Some(doc) = self.frame(index) else {
            return false;
        };
        for l in doc.layers.iter().filter(|l| !l.hidden) {
            if !matches!(l.kind, super::Kind::Rect | super::Kind::Ellipse)
                || l.stroke != 0
                || l.style.is_some()
            {
                out.clear();
                return false;
            }
            for n in [l.x, l.y, l.w, l.h] {
                out.extend_from_slice(&(n as f32).to_le_bytes());
            }
            for k in [1, 3, 5] {
                out.push(u8::from_str_radix(&l.color[k..k + 2], 16).expect("validated RGB"));
            }
            out.push(if l.kind == super::Kind::Ellipse {
                255
            } else {
                0
            });
        }
        true
    }
}
