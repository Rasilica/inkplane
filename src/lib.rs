use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[cfg(any(test, target_arch = "wasm32"))]
mod blur;
mod layout;
mod project;
use layout::Layout;
#[cfg(target_arch = "wasm32")]
mod wasm;
pub use project::Project;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Rect,
    Ellipse,
    Text,
    Image,
    Path,
}

type Node = [i32; 4];
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Style {
    rotation: i16,
    flip_x: bool,
    flip_y: bool,
    opacity: Option<u8>,
    mask: String,
    gradient: Option<String>,
    shadow: u8,
    blur: u8,
    font: String,
    tracking: i16,
    leading: Option<u16>,
    font_size: Option<u16>,
    align_text: String,
}
impl Style {
    fn valid(&self) -> bool {
        self.rotation.unsigned_abs() <= 360
            && self.opacity.unwrap_or(100) <= 100
            && matches!(self.mask.as_str(), "" | "ellipse" | "diamond")
            && self.gradient.as_deref().is_none_or(color_ok)
            && self.shadow <= 64
            && self.blur <= 64
            && matches!(
                self.font.as_str(),
                "" | "serif" | "sans-serif" | "monospace" | "system-ui"
            )
            && self.tracking.unsigned_abs() <= 100
            && (50..=300).contains(&self.leading.unwrap_or(120))
            && (1..=1024).contains(&self.font_size.unwrap_or(16))
            && matches!(self.align_text.as_str(), "" | "left" | "center" | "right")
    }
}

fn valid_nodes(nodes: &[Node]) -> bool {
    (2..=32).contains(&nodes.len()) && nodes.iter().flatten().all(|v| v.unsigned_abs() <= 40000)
}

// Sample cubics only for picking. Rendering keeps the original control points.
fn path_hit(nodes: &[Node], x: f64, y: f64, w: f64, h: f64, stroke: i32, closed: bool) -> bool {
    let mut inside = false;
    for i in 0..nodes.len() - usize::from(!closed) {
        let [ax, ay, dx, dy] = nodes[i].map(f64::from);
        let [bx, by, ex, ey] = nodes[(i + 1) % nodes.len()].map(f64::from);
        let (mut px, mut py) = (ax * w, ay * h);
        for k in 1..=32 {
            let t = k as f64 / 32.;
            let u = 1. - t;
            let cubic = |a: f64, b: f64, d: f64, e: f64| {
                u * u * u * a + 3. * u * u * t * (a + d) + 3. * u * t * t * (b - e) + t * t * t * b
            };
            let (qx, qy) = (cubic(ax, bx, dx, ex) * w, cubic(ay, by, dy, ey) * h);
            if stroke > 0 {
                let (vx, vy) = (qx - px, qy - py);
                let f = (((x - px) * vx + (y - py) * vy) / (vx * vx + vy * vy).max(1e-10))
                    .clamp(0., 1.);
                if (x - px - f * vx).hypot(y - py - f * vy) <= stroke as f64 / 2. {
                    return true;
                }
            } else if (py > y) != (qy > y) && x < (qx - px) * (y - py) / (qy - py) + px {
                inside = !inside
            }
            (px, py) = (qx, qy);
        }
    }
    inside
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageCrop {
    id: std::num::NonZeroU32,
    zoom: u16,
    fx: u8,
    fy: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    jump: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<(String, String)>,
    kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<Box<Style>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    points: Vec<Node>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    boolean: Option<(String, Vec<Node>)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    image: Option<ImageCrop>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    color: String,
    #[serde(default)]
    hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group: Option<u16>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    stroke: i32,
}

fn color_ok(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

const MAX_COORD: u32 = 32768;

impl Layer {
    fn can_move(&self, dx: i32, dy: i32) -> bool {
        [(self.x, dx), (self.y, dy)].into_iter().all(|(v, delta)| {
            v.checked_add(delta)
                .is_some_and(|n| n.unsigned_abs() <= MAX_COORD)
        })
    }

    fn valid(&self) -> bool {
        matches!(
            self.jump.as_str(),
            "" | "next" | "previous" | "first" | "last"
        ) && self.can_move(0, 0)
            && (1..=16384).contains(&self.w)
            && (1..=16384).contains(&self.h)
            && color_ok(&self.color)
            && (self.kind == Kind::Image) == self.image.is_some()
            && self.image.as_ref().is_none_or(|c| {
                self.stroke == 0 && (100..=500).contains(&c.zoom) && c.fx <= 100 && c.fy <= 100
            })
            && self.text.len() <= 1024
            && !self.text.chars().any(|c| c.is_control() && c != '\n')
            && self.style.as_deref().is_none_or(Style::valid)
            && (if self.kind == Kind::Path {
                valid_nodes(&self.points)
                    && (!self.open || self.stroke > 0)
                    && self.boolean.as_ref().is_none_or(|(op, b)| {
                        self.stroke == 0
                            && matches!(op.as_str(), "union" | "subtract" | "intersect")
                            && valid_nodes(b)
                    })
            } else {
                self.points.is_empty() && self.boolean.is_none() && !self.open
            })
            && (0..=128).contains(&self.stroke)
            && (self.kind != Kind::Text
                || (self.h <= 1024 && self.stroke == 0 && !self.text.trim().is_empty()))
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        let half_w = self.w as f64 / 2.;
        let half_h = self.h as f64 / 2.;
        if self.hidden {
            return false;
        }
        let (mut x, mut y) = (x - self.x as f64 - half_w, y - self.y as f64 - half_h);
        if let Some(s) = &self.style {
            let (sin, cos) = f64::from(s.rotation).to_radians().sin_cos();
            (x, y) = (x * cos + y * sin, y * cos - x * sin);
            if s.flip_x {
                x = -x
            }
            if s.flip_y {
                y = -y
            }
            let (a, b) = (x.abs() / half_w, y.abs() / half_h);
            if (s.mask == "ellipse" && a * a + b * b > 1.) || (s.mask == "diamond" && a + b > 1.) {
                return false;
            }
        }
        if self.kind == Kind::Path {
            let hit = |p: &[Node]| {
                path_hit(
                    p,
                    x + half_w,
                    y + half_h,
                    half_w / 5000.,
                    half_h / 5000.,
                    self.stroke,
                    !self.open,
                )
            };
            let a = hit(&self.points);
            return match &self.boolean {
                None => a,
                Some((op, p)) => match op.as_str() {
                    "union" => a || hit(p),
                    "subtract" => a && !hit(p),
                    _ => a && hit(p),
                },
            };
        }
        let (dx, dy) = (x.abs(), y.abs());
        let inside = |inset: f64| {
            let (a, b) = (half_w - inset, half_h - inset);
            if a <= 0. || b <= 0. {
                return false;
            }
            match self.kind {
                Kind::Ellipse => (dx / a).powi(2) + (dy / b).powi(2) <= 1.,
                _ => dx <= a && dy <= b,
            }
        };
        inside(0.) && (self.stroke == 0 || !inside(self.stroke as f64))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout: Option<Layout>,
    version: u8,
    width: u32,
    height: u32,
    background: String,
    layers: Vec<Layer>,
}

// Include the JSON open/load envelope around a 50 MB file.
const MAX_COMMAND_BYTES: usize = 50_000_009;
const MAX_LAYERS: usize = 100_000;
fn selection(mut ids: Vec<usize>, layers: &[Layer]) -> Result<Vec<usize>, &'static str> {
    let len = layers.len();
    if ids.is_empty() || ids.len() > len {
        return Err("invalid selection");
    }
    ids.sort_unstable();
    if ids[ids.len() - 1] >= len || ids.windows(2).any(|p| p[0] == p[1]) {
        return Err("invalid selection");
    }
    let mut groups = std::collections::BTreeSet::new();
    for &i in &ids {
        if let Some(g) = layers[i].group {
            groups.insert(g);
        }
    }
    if !groups.is_empty()
        && layers.iter().enumerate().any(|(i, l)| {
            l.group.is_some_and(|g| groups.contains(&g)) && ids.binary_search(&i).is_err()
        })
    {
        return Err("partial group");
    }
    Ok(ids)
}

fn free_groups(layers: &[Layer]) -> impl Iterator<Item = u16> + use<> {
    let used: std::collections::BTreeSet<_> = layers.iter().filter_map(|l| l.group).collect();
    (1..=u16::MAX).filter(move |g| !used.contains(g))
}

fn valid_groups(layers: &[Layer]) -> bool {
    let mut counts = std::collections::BTreeMap::new();
    for l in layers {
        if let Some(g) = l.group {
            let (hidden, count) = counts.entry(g).or_insert((l.hidden, 0));
            if g == 0 || *hidden != l.hidden {
                return false;
            }
            *count += 1;
        }
    }
    counts.values().all(|(_, n)| *n >= 2)
}

impl Document {
    fn regroup(&mut self, ids: Vec<usize>, next: Option<u16>) -> Result<Command, &'static str> {
        let ids = selection(ids, &self.layers)?;
        let first = &self.layers[ids[0]];
        let old = first.group;
        if ids.len() < 2
            || old.is_some() == next.is_some()
            || ids.iter().any(|&i| {
                let l = &self.layers[i];
                l.group != old || l.hidden != first.hidden
            })
        {
            return Err("invalid group");
        }
        for &i in &ids {
            self.layers[i].group = next;
        }
        Ok(Command::Regroup(ids, old))
    }

    fn translate(
        &mut self,
        ids: Vec<usize>,
        dx: i32,
        dy: i32,
        copy: bool,
    ) -> Result<Command, &'static str> {
        let n = self.layers.len();
        let ids = selection(ids, &self.layers)?;
        if (copy && n + ids.len() > MAX_LAYERS)
            || ids.iter().any(|&i| !self.layers[i].can_move(dx, dy))
        {
            return Err("invalid edit");
        }
        let mut remap = std::collections::BTreeMap::new();
        let mut free = copy.then(|| free_groups(&self.layers));
        for &i in &ids {
            let layer = if copy {
                let mut duplicate = self.layers[i].clone();
                duplicate.group = duplicate.group.map(|g| {
                    *remap
                        .entry(g)
                        .or_insert_with(|| free.as_mut().unwrap().next().unwrap())
                });
                self.layers.push(duplicate);
                self.layers.last_mut().unwrap()
            } else {
                &mut self.layers[i]
            };
            layer.x += dx;
            layer.y += dy;
        }
        if copy {
            Ok(Command::Delete((n..self.layers.len()).collect()))
        } else {
            Ok(Command::Move(ids, -dx, -dy))
        }
    }

    fn valid(&self) -> bool {
        self.version == 1
            && (1..=4096).contains(&self.width)
            && (1..=4096).contains(&self.height)
            && color_ok(&self.background)
            && self.layers.len() <= MAX_LAYERS
            && self.layers.iter().all(Layer::valid)
            && valid_groups(&self.layers)
            && self.consistent()
    }

    // Only retain the inverse edit, even for a document with many layers.
    fn raw_edit(&mut self, op: Command) -> Result<Command, &'static str> {
        use Command::*;
        let n = self.layers.len();
        let layers = &mut self.layers;
        match op {
            Layout(next) => Ok(self.place(next, vec![], (self.width, self.height))),
            Place(next, positions, size) => Ok(self.place(next, positions, size)),
            Exchange(changes) => Ok(self.exchange(changes)),
            Insert(i, l) if i <= n && n < MAX_LAYERS && l.group.is_none() && l.valid() => {
                layers.insert(i, l);
                Ok(Remove(i))
            }
            Remove(i) if i < n && layers[i].group.is_none() => Ok(Insert(i, layers.remove(i))),
            Set(i, l) if i < n && layers[i].group.is_none() && l.group.is_none() && l.valid() => {
                self.linked_set(i, l)
            }
            Merge(i, j, l)
                if i < j
                    && j < n
                    && layers[i].group.is_none()
                    && layers[j].group.is_none()
                    && l.kind == Kind::Path
                    && l.group.is_none()
                    && l.valid() =>
            {
                let b = layers.remove(j);
                let a = std::mem::replace(&mut layers[i], l);
                Ok(Split(i, j, Box::new((a, b))))
            }
            Split(i, j, pair) => {
                let (a, b) = *pair;
                let l = std::mem::replace(&mut layers[i], a);
                layers.insert(j, b);
                Ok(Merge(i, j, l))
            }
            Visibility(i) if i < n => {
                let group = layers[i].group;
                for (j, l) in layers.iter_mut().enumerate() {
                    if i == j || group.is_some() && group == l.group {
                        l.hidden = !l.hidden;
                    }
                }
                Ok(Visibility(i))
            }
            Group(ids) => {
                let g = free_groups(layers).next().unwrap();
                self.regroup(ids, Some(g))
            }
            Ungroup(ids) => self.regroup(ids, None),
            Regroup(ids, g) => self.regroup(ids, g),
            Move(ids, dx, dy) => self.translate(ids, dx, dy, false),
            Duplicate(ids) => self.translate(ids, 24, 24, true),
            Delete(ids) => {
                let ids = selection(ids, layers)?;
                let removed = ids
                    .into_iter()
                    .rev()
                    .map(|i| (i, layers.remove(i)))
                    .collect();
                Ok(Restore(removed))
            }
            Restore(removed) => {
                let ids = removed
                    .into_iter()
                    .rev()
                    .map(|(i, l)| {
                        layers.insert(i, l);
                        i
                    })
                    .collect();
                Ok(Delete(ids))
            }
            Swap(i, j) if i < n && j < n => {
                layers.swap(i, j);
                Ok(Swap(i, j))
            }
            Paper(w, h, c)
                if (1..=4096).contains(&w) && (1..=4096).contains(&h) && color_ok(&c) =>
            {
                let inverse = Paper(
                    self.width,
                    self.height,
                    std::mem::replace(&mut self.background, c),
                );
                self.width = w;
                self.height = h;
                Ok(inverse)
            }
            _ => Err("invalid edit"),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Command {
    Open(Document),
    Layout(Option<Layout>),
    #[serde(skip)]
    Place(Option<Layout>, Vec<(i32, i32)>, (u32, u32)),
    #[serde(skip)]
    Exchange(Vec<(usize, Layer)>),
    Load(project::Book<Document>),
    Frame(usize),
    AddFrame,
    CopyFrame,
    DropFrame,
    Insert(usize, Layer),
    Remove(usize),
    Set(usize, Layer),
    Merge(usize, usize, Layer),
    #[serde(skip)]
    Split(usize, usize, Box<(Layer, Layer)>),
    Group(Vec<usize>),
    Ungroup(Vec<usize>),
    Visibility(usize),
    #[serde(skip)]
    Regroup(Vec<usize>, Option<u16>),
    Move(Vec<usize>, i32, i32),
    Duplicate(Vec<usize>),
    Delete(Vec<usize>),
    // Only undo/redo can supply these already-validated layers and indices.
    #[serde(skip)]
    Restore(Vec<(usize, Layer)>),
    Swap(usize, usize),
    Paper(u32, u32, String),
    Undo,
    Redo,
}

pub struct Editor {
    doc: Document,
    past: VecDeque<Command>,
    future: Vec<Command>,
}
impl Default for Editor {
    fn default() -> Self {
        Self {
            doc: Document {
                layout: None,
                version: 1,
                width: 1200,
                height: 800,
                background: "#ffffff".into(),
                layers: vec![],
            },
            past: VecDeque::new(),
            future: vec![],
        }
    }
}

// Doubled coordinates preserve half-pixel centers without rounding the document.
#[derive(Default)]
pub struct SnapAxis {
    targets: Vec<i32>,
    source: Option<(i32, i32)>,
}
fn anchors(a: i32, b: i32) -> [i32; 3] {
    [a * 2, b * 2, a + b]
}
impl SnapAxis {
    fn add(&mut self, a: i32, b: i32, selected: bool) {
        if selected {
            let (lo, hi) = self.source.unwrap_or((a, b));
            self.source = Some((lo.min(a), hi.max(b)));
        } else {
            self.targets.extend(anchors(a, b));
        }
    }

    /// Returns the adjusted integer translation and the guide's document coordinate.
    pub fn snap(&self, delta: i32, zoom: f64) -> Option<(i32, f64)> {
        let (lo, hi) = self.source?;
        if delta == 0 || !zoom.is_finite() || zoom <= 0. {
            return None;
        }
        let mut best = None;
        let mut distance = u32::MAX;
        for source in anchors(lo, hi) {
            for &target in &self.targets {
                let diff = target - source;
                if diff % 2 != 0 {
                    continue;
                }
                let candidate = diff / 2;
                let d = candidate.abs_diff(delta);
                if d < distance && f64::from(d) * zoom <= 5. {
                    distance = d;
                    best = Some((candidate, f64::from(target) / 2.));
                    if d == 0 {
                        return best;
                    }
                }
            }
        }
        best
    }
}

impl Editor {
    pub fn snap_targets(&self, selected: &[u8]) -> [SnapAxis; 2] {
        let mut axes = [SnapAxis::default(), SnapAxis::default()];
        if selected.len() != self.doc.layers.len() {
            return axes;
        }
        axes[0].add(0, self.doc.width as i32, false);
        axes[1].add(0, self.doc.height as i32, false);
        for (l, &flag) in self.doc.layers.iter().zip(selected) {
            if l.hidden && flag == 0 {
                continue;
            }
            axes[0].add(l.x, l.x + l.w, flag != 0);
            axes[1].add(l.y, l.y + l.h, flag != 0);
        }
        axes
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }
    pub fn hit(&self, x: f64, y: f64) -> Option<usize> {
        self.doc.layers.iter().rposition(|l| l.contains(x, y))
    }
    pub fn apply(&mut self, input: &str) -> Result<(), &'static str> {
        if input.len() > MAX_COMMAND_BYTES {
            return Err("file too large");
        }
        self.execute(serde_json::from_str(input).map_err(|_| "invalid format")?)
    }
    fn execute(&mut self, command: Command) -> Result<(), &'static str> {
        match command {
            Command::Open(doc) => {
                if !doc.valid() {
                    return Err("invalid document");
                }
                *self = Self {
                    doc,
                    ..Self::default()
                };
            }
            Command::Undo => {
                let op = self.past.pop_back().ok_or("no undo")?;
                self.future.push(self.doc.edit(op)?);
            }
            Command::Redo => {
                let op = self.future.pop().ok_or("no redo")?;
                self.past.push_back(self.doc.edit(op)?);
            }
            Command::Insert(_, ref l) | Command::Merge(_, _, ref l) if l.link.is_some() => {
                return Err("invalid link");
            }
            op => {
                let inverse = self.doc.edit(op)?;
                if self.past.len() == 100 {
                    self.past.pop_front();
                }
                self.past.push_back(inverse);
                self.future.clear();
            }
        }
        Ok(())
    }
}
