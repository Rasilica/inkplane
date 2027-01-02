//! Documents of the first Inkplane, which were flat lists of layers in JSON.

use super::legacy_layer::{Assets, Shared, layer};
use crate::{
    api::{Args, Object, create_collection, create_page, create_style, create_variable, hex, object},
    doc::Result,
    edit::{Branch, Tx, instance_of},
    id::Id,
    node::{Text, *},
};
use kurbo::Point;
use rustc_hash::FxHashMap;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Layers of one file, as before.
const MAX_LAYERS: usize = 100_000;
const MAX_FRAMES: usize = 64;
/// Distance between frames that used to be separate screens.
const GAP: f64 = 80.0;

/// One screen, a book of them, or loose layers.
#[derive(Deserialize)]
pub struct File {
    #[serde(default)]
    frames: Vec<Screen>,
    #[serde(flatten)]
    only: Screen,
    /// Pictures as data URLs, by the number image layers use.
    #[serde(default)]
    assets: BTreeMap<String, String>,
}

#[derive(Deserialize, Default)]
struct Screen {
    layout: Option<Layout>,
    width: Option<f32>,
    height: Option<f32>,
    background: Option<String>,
    #[serde(default)]
    layers: Vec<Layer>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Layout {
    axis: String,
    gap: f32,
    padding: f32,
    hug: bool,
    inner: String,
    align: String,
    spread: bool,
    wrap: bool,
    inner_gap: Option<f32>,
    inner_align: String,
    line_gap: Option<f32>,
    justify: String,
}

#[derive(Deserialize, Clone)]
pub struct Layer {
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: String,
    #[serde(default)]
    pub style: Look,
    #[serde(default)]
    pub points: Vec<[f32; 4]>,
    pub boolean: Option<(String, Vec<[f32; 4]>)>,
    #[serde(default)]
    pub open: bool,
    pub image: Option<Crop>,
    #[serde(default)]
    pub hidden: bool,
    group: Option<u32>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub stroke: f32,
    pub name: Option<String>,
    #[serde(default)]
    jump: String,
    pub link: Option<(String, String)>,
}

#[derive(Deserialize, Clone, Copy)]
pub struct Crop {
    pub id: u32,
    pub zoom: f64,
    pub fx: f64,
    pub fy: f64,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Look {
    pub pin_x: String,
    pub pin_y: String,
    pub rotation: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    pub opacity: Option<f32>,
    pub mask: String,
    pub gradient: Option<Gradient>,
    pub blend: Option<String>,
    pub shadow: f32,
    pub blur: f32,
    pub font: String,
    pub tracking: f32,
    pub leading: Option<f32>,
    pub font_size: Option<f32>,
    pub align_text: String,
    pub radius: f32,
    pub glass: Option<Pane>,
    pub border: Option<Border>,
    pub inner_shadow: Option<Inner>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
pub enum Gradient {
    /// The end color of a diagonal one.
    End(String),
    Fill(Fill),
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Fill {
    pub kind: String,
    pub end: String,
    #[serde(default)]
    pub angle: f64,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub size: Option<f64>,
    #[serde(default)]
    pub stops: Vec<Mark>,
    pub start_opacity: Option<f32>,
    pub end_opacity: Option<f32>,
}

#[derive(Deserialize, Clone)]
pub struct Mark {
    pub at: f32,
    pub color: String,
    pub opacity: Option<f32>,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Pane {
    pub blur: f32,
    pub refraction: f32,
    pub highlight: f32,
    pub tint: f32,
    pub light_angle: Option<f32>,
    pub dispersion: Option<f32>,
    pub magnification: Option<f32>,
    pub saturation: Option<f32>,
}

#[derive(Deserialize, Clone)]
pub struct Border {
    pub color: String,
    pub width: f32,
    pub opacity: f32,
    pub align: String,
}

#[derive(Deserialize, Clone)]
pub struct Inner {
    pub color: String,
    pub opacity: f32,
    pub blur: f32,
    pub spread: f32,
    pub x: f32,
    pub y: f32,
}

impl Layer {
    pub fn middle(&self) -> Point {
        Point::new((self.x + self.w / 2.0).into(), (self.y + self.h / 2.0).into())
    }
}

/// What reading a file made.
pub struct Placed {
    pub ids: Vec<Id>,
    pub layers: usize,
}

/// Read a file of the first Inkplane.
pub fn parse(source: &Value) -> Result<File> {
    let file: File = match source {
        Value::String(text) => serde_json::from_str(text),
        other => File::deserialize(other),
    }
    .map_err(|e| format!("this is not a document of Inkplane: {e}"))?;
    if file.frames.is_empty() && file.only.layers.is_empty() && file.only.width.is_none() {
        return Err("this is not a document of Inkplane: it has no layers".into());
    }
    let count: usize = file.screens().map(|s| s.layers.len()).sum();
    if count > MAX_LAYERS || file.frames.len() > MAX_FRAMES {
        return Err(format!("a document of the first Inkplane can have at most {MAX_LAYERS} layers and {MAX_FRAMES} frames"));
    }
    let sane = |v: f32| v.is_finite() && v.abs() <= 1e6;
    if file.screens().flat_map(|s| &s.layers).any(|l| ![l.x, l.y, l.w, l.h, l.stroke].into_iter().all(sane) || l.w <= 0.0 || l.h <= 0.0) {
        return Err("a layer has a size or place that is not possible".into());
    }
    Ok(file)
}

impl File {
    fn screens(&self) -> impl Iterator<Item = &Screen> {
        self.frames.iter().chain(self.frames.is_empty().then_some(&self.only))
    }
}

/// Add what `file` holds under `parent`: its screens side by side from `at`, or its loose
/// layers as one layer or group.
pub fn place(tx: &mut Tx, file: &File, parent: Id, at: Point, name: Option<&str>) -> Result<Placed> {
    let shared = share(tx, file)?;
    let mut assets = Assets::new(tx, &file.assets);
    let ids: Vec<Id> = file.screens().map(|_| tx.doc.new_id()).collect();
    let mut x = at.x;
    let mut out = Placed { ids: Vec::new(), layers: 0 };
    for (index, screen) in file.screens().enumerate() {
        let to = |jump: &str| target(jump, index, ids.len()).map(|i| ids[i]);
        let mut branch = Reader { assets: &mut assets, shared: &shared, to: &to }.screen(tx, screen);
        out.layers += branch.count();
        let title = name.map(str::to_owned).unwrap_or_else(|| format!("Frame {}", index + 1));
        if branch.node.kind == Kind::Frame {
            branch.node.id = ids[index];
            branch.node.transform = Matrix::at(x, at.y);
            branch.node.extra_mut().is_start = index == 0 && ids.len() > 1;
            x += f64::from(branch.node.size[0]) + GAP;
        } else {
            let shift = kurbo::Affine::translate(at.to_vec2());
            branch.node.transform = Matrix::from_affine(shift * branch.node.transform.affine());
        }
        if branch.node.kind == Kind::Frame || name.is_some() {
            branch.node.name = title.as_str().into();
        }
        out.ids.extend(tx.graft(parent, None, vec![branch])?);
    }
    Ok(out)
}

/// The screen a click leads to.
fn target(jump: &str, from: usize, count: usize) -> Option<usize> {
    let to = match jump {
        "next" => from + 1,
        "previous" => from.checked_sub(1)?,
        "first" => 0,
        "last" => count.checked_sub(1)?,
        other => other.strip_prefix("frame")?.parse::<usize>().ok()?.checked_sub(1)?,
    };
    (to < count && to != from).then_some(to)
}

struct Reader<'a> {
    assets: &'a mut Assets,
    shared: &'a Shared,
    to: &'a dyn Fn(&str) -> Option<Id>,
}

impl Reader<'_> {
    fn screen(&mut self, tx: &mut Tx, screen: &Screen) -> Branch {
        let (Some(width), Some(height)) = (screen.width, screen.height) else {
            let mut inside = self.layers(tx, &screen.layers, None);
            return if inside.len() == 1 { inside.remove(0) } else { Branch { node: Node::new(Kind::Group, "Group"), inside } };
        };
        let mut node = Node::new(Kind::Frame, "");
        node.size = [width.max(1.0), height.max(1.0)];
        node.clips = true;
        node.fills = [Paint::solid(rgb(screen.background.as_deref().unwrap_or("#ffffff")))].into();
        node.stack = screen.layout.as_ref().map(|l| Arc::new(outer(l)));
        Branch { inside: self.layers(tx, &screen.layers, screen.layout.as_ref()), node }
    }

    fn layers(&mut self, tx: &mut Tx, list: &[Layer], layout: Option<&Layout>) -> Vec<Branch> {
        let mut out: Vec<Branch> = Vec::with_capacity(list.len());
        let mut boxes: FxHashMap<u32, usize> = FxHashMap::default();
        let mut last = None;
        for given in list {
            let one = self.layer(tx, given, layout.is_some());
            match (given.group, layout) {
                (None, _) => out.push(one),
                // With a layout every group is one box, wherever its layers are in the list.
                (Some(group), Some(layout)) => match boxes.get(&group) {
                    Some(at) => out[*at].inside.push(one),
                    None => {
                        boxes.insert(group, out.len());
                        let node = Node { stack: Some(Arc::new(inner(layout))), ..Node::new(Kind::Frame, "Group") };
                        out.push(Branch { node, inside: vec![one] });
                    }
                },
                // A group may have been spread over the list. Its runs keep their depth.
                (Some(group), None) => match out.last_mut().filter(|_| last == Some(group)) {
                    Some(open) => open.inside.push(one),
                    None => out.push(Branch { node: Node::new(Kind::Group, "Group"), inside: vec![one] }),
                },
            }
            last = given.group;
        }
        let single = |b: Branch| if b.node.kind == Kind::Group && &*b.node.name == "Group" && b.inside.len() == 1 { b.inside } else { vec![b] };
        out.into_iter().flat_map(single).collect()
    }

    fn layer(&mut self, tx: &mut Tx, given: &Layer, flows: bool) -> Branch {
        let main = given.link.as_ref().filter(|(mode, _)| mode == "component").and_then(|(_, name)| self.shared.components.get(name.as_str()));
        let mut out = match main.and_then(|id| tx.doc.get(*id)) {
            Some(main) => {
                let mut node = instance_of(main);
                node.transform = Matrix::at(given.x.into(), given.y.into());
                node.visible = !given.hidden;
                node.into()
            }
            None => layer(tx, given, self.assets, self.shared, flows),
        };
        let pins = [(&given.style.pin_x, Constraint::Min), (&given.style.pin_y, Constraint::Min)];
        out.node.constraints = pins.map(|(pin, other)| match pin.as_str() {
            "center" => Constraint::Center,
            "end" => Constraint::Max,
            "stretch" => Constraint::Stretch,
            _ => other,
        });
        if let Some(name) = &given.name {
            out.node.name = name.as_str().into();
        }
        if let Some(target) = (self.to)(&given.jump) {
            let reaction = Reaction {
                target: Some(target),
                connection: Connection::Node,
                transition: Transition::Dissolve,
                duration: 0.22,
                origin: Slot::NONE,
                ..Reaction::default()
            };
            out.node.extra_mut().reactions = [reaction].into();
        }
        out
    }
}

fn align(name: &str) -> (Justify, Align) {
    match name {
        "center" => (Justify::Center, Align::Center),
        "end" => (Justify::Max, Align::Max),
        _ => (Justify::Min, Align::Min),
    }
}

fn axis(name: &str) -> Axis {
    if name == "column" { Axis::Vertical } else { Axis::Horizontal }
}

fn outer(l: &Layout) -> Stack {
    Stack {
        axis: axis(&l.axis),
        gap: l.gap,
        counter_gap: l.wrap.then(|| l.line_gap.unwrap_or(l.gap)),
        padding: [l.padding; 4],
        justify: if l.spread { Justify::Between } else { align(&l.justify).0 },
        align: align(&l.align).1,
        wrap: l.wrap,
        hug_primary: l.hug,
        hug_counter: l.hug,
        ..Stack::default()
    }
}

fn inner(l: &Layout) -> Stack {
    let gap = l.inner_gap.unwrap_or(l.gap);
    Stack { axis: axis(&l.inner), gap, align: align(&l.inner_align).1, hug_primary: true, hug_counter: true, ..Stack::default() }
}

/// `#rrggbb`, or gray for anything else.
pub fn rgb(text: &str) -> Rgba {
    hex(text).unwrap_or(Rgba([0.5, 0.5, 0.5, 1.0]))
}

// ── Linked layers ─────────────────────────────────────────────────────────

/// Layers that shared a color, a style or everything take it from a variable, a style or a
/// component.
fn share(tx: &mut Tx, file: &File) -> Result<Shared> {
    let mut out = Shared::default();
    let mut found: BTreeMap<(&str, &str), &Layer> = BTreeMap::new();
    for layer in file.screens().flat_map(|s| &s.layers) {
        if let Some((mode, name)) = &layer.link {
            found.entry((mode, name)).or_insert(layer);
        }
    }
    let mut set = None;
    let mut stand = 0.0;
    let mut page = None;
    for ((mode, name), source) in found {
        match mode {
            "color" => {
                let set = match set {
                    Some(id) => id,
                    None => *set.insert(create_collection(tx, "Colors", &[])?),
                };
                let args = json!({"collection": set.to_string(), "name": name, "type": "COLOR", "value": source.color});
                let id = create_variable(tx, Args(named(&args)?))?;
                out.colors.insert(name.into(), id);
            }
            "style" => {
                let mut assets = Assets::default();
                let look = layer(tx, source, &mut assets, &Shared::default(), false).node;
                let make = |tx: &mut Tx, kind: &str| create_style(tx, Args(named(&json!({"type": kind, "name": name}))?));
                let fill = make(tx, "FILL")?;
                let paints = if look.fills.is_empty() { look.strokes.clone() } else { look.fills.clone() };
                tx.update(fill, |n| n.fills = paints)?;
                let effect = if look.effects.is_empty() { None } else { Some(make(tx, "EFFECT")?) };
                if let Some(id) = effect {
                    tx.update(id, |n| n.effects = look.effects.clone())?;
                }
                out.styles.insert(name.into(), (fill, effect));
            }
            _ => {
                let page = match page {
                    Some(id) => id,
                    None => *page.insert(create_page(tx, Some("Components"), None)?),
                };
                let id = component(tx, name, source, page, stand)?;
                stand += f64::from(source.h) + GAP;
                out.components.insert(name.into(), id);
            }
        }
    }
    Ok(out)
}

/// A component of the size of a layer that holds nothing but the layer.
fn component(tx: &mut Tx, name: &str, source: &Layer, page: Id, y: f64) -> Result<Id> {
    let plain = Layer { x: 0.0, y: 0.0, hidden: false, link: None, ..source.clone() };
    let mut inside = layer(tx, &plain, &mut Assets::default(), &Shared::default(), false);
    inside.node.constraints = [Constraint::Stretch; 2];
    let mut node = Node { size: [source.w, source.h], transform: Matrix::at(0.0, y), ..Node::new(Kind::Frame, name) };
    node.name = Text::from(name);
    let id = tx.graft(page, None, vec![Branch { node, inside: vec![inside] }])?[0];
    tx.componentize(id)
}

fn named(value: &Value) -> Result<&Object> {
    object(value, "the arguments")
}
