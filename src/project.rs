use super::{Command, Document, Editor};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 8;
// Unknown names stay parseable so validation reports them like any other bad layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "String", rename_all = "lowercase")]
pub(super) enum Jump {
    #[default]
    #[serde(rename = "")]
    None,
    Next,
    Previous,
    First,
    Last,
    Frame1,
    Frame2,
    Frame3,
    Frame4,
    Frame5,
    Frame6,
    Frame7,
    Frame8,
    Invalid,
}

impl Jump {
    pub(super) fn is_none(&self) -> bool {
        *self == Self::None
    }
}

impl From<String> for Jump {
    fn from(name: String) -> Self {
        match name.as_str() {
            "" => Self::None,
            "next" => Self::Next,
            "previous" => Self::Previous,
            "first" => Self::First,
            "last" => Self::Last,
            "frame1" => Self::Frame1,
            "frame2" => Self::Frame2,
            "frame3" => Self::Frame3,
            "frame4" => Self::Frame4,
            "frame5" => Self::Frame5,
            "frame6" => Self::Frame6,
            "frame7" => Self::Frame7,
            "frame8" => Self::Frame8,
            _ => Self::Invalid,
        }
    }
}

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
    pub fn active_frame(&self) -> usize {
        self.active
    }
    pub fn len_frames(&self) -> usize {
        self.frames.len()
    }

    /// Page through the active frame without copying artwork or image data.
    pub fn outline(
        &self,
        text: &str,
        start: usize,
        limit: usize,
    ) -> Result<serde_json::Value, &'static str> {
        self.query(text, start, limit, "")
    }

    /// Copy paint to 1–32 other layers. Preview returns the same changed indices without editing.
    pub fn copy_style(
        &mut self,
        from: usize,
        to: Vec<usize>,
        preview: bool,
    ) -> Result<Vec<usize>, &'static str> {
        let changes = self.current().document().style_copy(from, to)?;
        let changed = changes.iter().map(|c| c.0).collect();
        if !preview {
            self.frames[self.active].execute(Command::Exchange(changes))?;
        }
        Ok(changed)
    }

    /// Resolve group membership at edit time, including non-adjacent layers.
    pub fn move_selection(&mut self, index: usize, dx: i32, dy: i32) -> Result<(), &'static str> {
        let layers = &self.current().document().layers;
        let ids = match layers.get(index).ok_or("invalid selection")?.group {
            None => vec![index],
            Some(group) => layers
                .iter()
                .enumerate()
                .filter_map(|(i, l)| (l.group == Some(group)).then_some(i))
                .collect(),
        };
        self.frames[self.active].execute(Command::Move(ids, dx, dy))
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
        self.jump_target(index, frame.doc.layers[frame.hit(x, y)?].jump)
    }

    pub(super) fn jump_target(&self, index: usize, jump: Jump) -> Option<usize> {
        let target = match jump {
            Jump::Frame1 => 0,
            Jump::Frame2 => 1,
            Jump::Frame3 => 2,
            Jump::Frame4 => 3,
            Jump::Frame5 => 4,
            Jump::Frame6 => 5,
            Jump::Frame7 => 6,
            Jump::Frame8 => 7,
            Jump::Next => index + 1,
            Jump::Previous => index.checked_sub(1)?,
            Jump::First => 0,
            Jump::Last => self.frames.len() - 1,
            _ => return None,
        };
        (target < self.frames.len() && target != index).then_some(target)
    }

    // Four f32 bounds and normalized RGB + packed shape/opacity per instance.
    pub fn batch(&self, index: usize, out: &mut Vec<u8>) -> bool {
        let Some(doc) = self.frame(index) else {
            out.clear();
            return false;
        };
        let visible = || doc.layers.iter().filter(|l| !l.hidden);
        let mut count = 0;
        for l in visible() {
            if !matches!(l.kind, super::Kind::Rect | super::Kind::Ellipse)
                || l.stroke != 0
                || l.style.as_deref().is_some_and(|s| {
                    *s != super::Style {
                        opacity: s.opacity,
                        ..Default::default()
                    }
                })
            {
                out.clear();
                return false;
            }
            count += 1;
        }
        // Size once after preflight. Reuse existing records without zeroing them.
        out.resize(count * 20, 0);
        for (l, row) in visible().zip(out.as_chunks_mut::<20>().0) {
            row[..4].copy_from_slice(&(l.x as f32).to_le_bytes());
            row[4..8].copy_from_slice(&(l.y as f32).to_le_bytes());
            row[8..12].copy_from_slice(&(l.w as f32).to_le_bytes());
            row[12..16].copy_from_slice(&(l.h as f32).to_le_bytes());
            // Validated ASCII hex: only letters have bit 6 set. Their low nibble starts at 1.
            let c = l.color.as_bytes();
            let hex = |b: u8| (b & 15) + 9 * (b >> 6);
            let byte = |i: usize| hex(c[i]) << 4 | hex(c[i + 1]);
            // Keep 20-byte instances: rects use 0..100 and ellipses 155..255.
            let opacity = l.style.as_ref().and_then(|s| s.opacity).unwrap_or(100);
            let shape_alpha = if l.kind == super::Kind::Ellipse {
                155 + opacity
            } else {
                100 - opacity
            };
            row[16..].copy_from_slice(&[byte(1), byte(3), byte(5), shape_alpha]);
        }
        true
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    index: usize,
    field: String,
    from: serde_json::Value,
    to: serde_json::Value,
}

impl super::Layer {
    /// Canonical value of an editable property, null when the layer has none.
    pub(crate) fn edit_value(&self, field: &str) -> serde_json::Value {
        use serde_json::json;
        let image = self.kind == super::Kind::Image;
        let style = self.style.as_deref();
        match field {
            "name" => json!(self.name),
            "text" if self.kind == super::Kind::Text => json!(self.text),
            "color" if !image => json!(self.color),
            "stroke" => json!(self.stroke),
            "rotation" => json!(style.map_or(0, |s| s.rotation)),
            "opacity" => json!(style.and_then(|s| s.opacity).unwrap_or(100)),
            "radius" => json!(style.map_or(0, |s| s.radius)),
            "shadow" => json!(style.map_or(0, |s| s.shadow)),
            "blur" => json!(style.map_or(0, |s| s.blur)),
            "glass" => json!(style.and_then(|s| s.glass.as_ref())),
            "gradient" if !image => json!(style.and_then(|s| s.gradient.as_ref())),
            "blend" => json!(style.and_then(|s| s.blend.as_deref())),
            "border" => json!(style.and_then(|s| s.border.as_ref())),
            "innerShadow" => json!(style.and_then(|s| s.inner_shadow.as_ref())),
            "x" => json!(self.x),
            "y" => json!(self.y),
            "w" => json!(self.w),
            "h" => json!(self.h),
            _ => serde_json::Value::Null,
        }
    }

    // Type-checked assignment only; the caller validates the finished layer.
    fn set_value(&mut self, field: &str, to: &serde_json::Value) -> Result<(), &'static str> {
        fn set<'a, T: Deserialize<'a>>(
            slot: &mut T,
            to: &'a serde_json::Value,
        ) -> Result<(), &'static str> {
            *slot = T::deserialize(to).map_err(|_| "invalid layer value")?;
            Ok(())
        }
        let image = self.kind == super::Kind::Image;
        match field {
            "name" => set(&mut self.name, to),
            "text" if self.kind == super::Kind::Text => set(&mut self.text, to),
            "color" if !image => set(&mut self.color, to),
            "stroke" => set(&mut self.stroke, to),
            "rotation" => set(&mut self.style.get_or_insert_default().rotation, to),
            "opacity" => {
                let mut opacity = 0u8;
                set(&mut opacity, to)?;
                self.style.get_or_insert_default().opacity = Some(opacity);
                Ok(())
            }
            "radius" => set(&mut self.style.get_or_insert_default().radius, to),
            "shadow" => set(&mut self.style.get_or_insert_default().shadow, to),
            "blur" => set(&mut self.style.get_or_insert_default().blur, to),
            "glass" => set(&mut self.style.get_or_insert_default().glass, to),
            "gradient" if !image => set(&mut self.style.get_or_insert_default().gradient, to),
            "blend" => set(&mut self.style.get_or_insert_default().blend, to),
            "border" => set(&mut self.style.get_or_insert_default().border, to),
            "innerShadow" => set(&mut self.style.get_or_insert_default().inner_shadow, to),
            "x" => set(&mut self.x, to),
            "y" => set(&mut self.y, to),
            "w" => set(&mut self.w, to),
            "h" => set(&mut self.h, to),
            _ => Err("unsupported layer field"),
        }
    }
}

impl Project {
    pub fn patch(&mut self, changes: &[Change], preview: bool) -> Result<(), &'static str> {
        if !(1..=32).contains(&changes.len()) {
            return Err("expected 1-32 changes");
        }
        let document = self.current().document();
        let layers = &document.layers;
        let mut next = std::collections::BTreeMap::new();
        let mut fields = std::collections::BTreeSet::new();
        for c in changes {
            let source = layers.get(c.index).ok_or("invalid layer index")?;
            if source.link.is_some() || !fields.insert((c.index, &c.field)) {
                return Err("linked layer or duplicate field");
            }
            if document.layout.is_some() && matches!(c.field.as_str(), "x" | "y" | "w" | "h") {
                return Err("auto layout controls position and size");
            }
            let layer = next.entry(c.index).or_insert_with(|| source.clone());
            if c.field == "text"
                && let (Some(from), Some(to)) = (c.from.as_str(), c.to.as_str())
                && from.matches('\n').count() != to.matches('\n').count()
            {
                return Err("preserve line count");
            }
            if source.edit_value(&c.field) != c.from || c.to == c.from {
                return Err("value mismatch or unchanged");
            }
            layer.set_value(&c.field, &c.to)?;
            // Rejects non-canonical input such as a glass array.
            if layer.edit_value(&c.field) != c.to {
                return Err("invalid layer value");
            }
        }
        // A batch can clear blur and add glass in either order.
        if !next.values().all(super::Layer::valid) {
            return Err("invalid layer value");
        }
        if preview {
            return Ok(());
        }
        self.frames[self.active].execute(Command::Exchange(next.into_iter().collect()))
    }
}

/// Issue counts from an audit; the last one, unknown contrast, is not part of the total.
fn issues(report: &serde_json::Value) -> [u64; 4] {
    let count = |rule| report["counts"][rule].as_u64().unwrap_or(0);
    let unknown = report["unknownContrast"].as_u64().unwrap_or(0);
    [count("bounds"), count("small"), count("contrast"), unknown]
}

impl Project {
    fn scratch(doc: Document) -> Self {
        Self {
            frames: vec![Editor {
                doc,
                ..Editor::default()
            }],
            active: 0,
        }
    }

    /// Feed audit suggestions back for up to 4 rounds on a copy of the active frame, keeping
    /// only those that lower the issue total without raising any count. Unless `preview`,
    /// commits the net result as one patch. Returns before, after, changes and rounds.
    pub fn repair_safe(&mut self, preview: bool) -> Result<serde_json::Value, &'static str> {
        let doc = self.current().document();
        let mut flags = vec![0u8; doc.layers.len()];
        let before = doc.audit(|i, kind| flags[i] = kind);
        if before["changes"] == serde_json::json!([])
            && before["boundsChanges"] == serde_json::json!([])
        {
            return Ok(serde_json::json!({"before":before,"after":before,"changes":[],"rounds":0}));
        }
        let mut after = before.clone();
        let mut scratch = Self::scratch(doc.clone());
        let mut next_flags = vec![0; flags.len()];
        let mut net = std::collections::BTreeMap::new();
        let mut rounds = 0;
        for _ in 0..4 {
            let suggested = |key: &str| {
                Vec::<Change>::deserialize(&after[key]).map_err(|_| "invalid repair changes")
            };
            let moves = suggested("boundsChanges")?;
            let colors = suggested("changes")?;
            let mut accepted = false;
            // x and y of one layer stay together.
            for proposal in moves
                .chunk_by(|a, b| a.index == b.index)
                .chain(colors.chunks(1))
            {
                let added = proposal
                    .iter()
                    .filter(|c| !net.contains_key(&(c.index, c.field.clone())))
                    .count();
                if net.len() + added > 32 {
                    continue;
                }
                scratch.patch(proposal, false)?;
                // Counts alone can hide a newly unreadable label behind a different fix.
                next_flags.fill(0);
                let mut regression = false;
                let report = scratch.current().document().audit(|i, kind| {
                    regression |= flags[i] != kind;
                    next_flags[i] = kind;
                });
                let (old, new) = (issues(&after), issues(&report));
                if regression
                    || new.iter().zip(old).any(|(&n, o)| n > o)
                    || new[..3].iter().sum::<u64>() >= old[..3].iter().sum::<u64>()
                {
                    scratch.frames[0].execute(Command::Undo)?;
                    continue;
                }
                for c in proposal {
                    net.entry((c.index, c.field.clone()))
                        .or_insert_with(|| (c.from.clone(), c.to.clone()))
                        .1 = c.to.clone();
                }
                std::mem::swap(&mut flags, &mut next_flags);
                after = report;
                accepted = true;
            }
            if !accepted {
                break;
            }
            rounds += 1;
        }
        let changes: Vec<Change> = net
            .into_iter()
            .filter(|(_, (from, to))| from != to)
            .map(|((index, field), (from, to))| Change {
                index,
                field,
                from,
                to,
            })
            .collect();
        if !preview && !changes.is_empty() {
            self.patch(&changes, false)?;
        }
        Ok(serde_json::json!({"before":before,"after":after,"changes":changes,"rounds":rounds}))
    }
}
