//! Active-frame hints for agents. Roles describe geometry, not author intent.
use super::{Document, Kind, Layer, Project};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const FIELDS: [&str; 18] = [
    "name",
    "text",
    "color",
    "stroke",
    "rotation",
    "opacity",
    "radius",
    "shadow",
    "blur",
    "glass",
    "gradient",
    "blend",
    "border",
    "innerShadow",
    "x",
    "y",
    "w",
    "h",
];
pub const EFFECTS: [&str; 8] = [
    "glass",
    "gradient",
    "blend",
    "radius",
    "shadow",
    "blur",
    "border",
    "innerShadow",
];

fn uses_effect(l: &Layer, effect: &str) -> bool {
    l.style.as_ref().is_some_and(|s| match effect {
        "glass" => s.glass.is_some(),
        "gradient" => s.gradient.is_some(),
        "blend" => s.blend.is_some(),
        "radius" => s.radius > 0,
        "shadow" => s.shadow > 0,
        "blur" => s.blur > 0,
        "border" => s.border.is_some(),
        "innerShadow" => s.inner_shadow.is_some(),
        _ => false,
    })
}

struct Group {
    bounds: [i32; 4],
    count: usize,
}
fn groups(doc: &Document) -> BTreeMap<u16, Group> {
    let mut groups = BTreeMap::new();
    for l in &doc.layers {
        let Some(g) = l.group else { continue };
        let entry = groups.entry(g).or_insert(Group {
            bounds: [l.x, l.y, l.w, l.h],
            count: 0,
        });
        let [x, y, w, h] = entry.bounds;
        let (left, top) = (x.min(l.x), y.min(l.y));
        entry.bounds = [
            left,
            top,
            (x + w).max(l.x + l.w) - left,
            (y + h).max(l.y + l.h) - top,
        ];
        entry.count += 1;
    }
    groups
}
fn contains(a: &Layer, b: &Layer) -> bool {
    a.x <= b.x && a.y <= b.y && a.x + a.w >= b.x + b.w && a.y + a.h >= b.y + b.h
}
fn size(l: &Layer) -> i32 {
    l.style
        .as_ref()
        .and_then(|s| s.font_size)
        .map(i32::from)
        .unwrap_or(l.h)
}
fn visible(l: &Layer) -> bool {
    !l.hidden && l.style.as_ref().is_none_or(|s| s.opacity != Some(0))
}
fn button_pair(rect: &Layer, text: &Layer) -> bool {
    matches!(rect.kind, Kind::Rect | Kind::Path)
        && !rect.open
        && rect.stroke == 0
        && text.kind == Kind::Text
        && rect.group == text.group
        && contains(rect, text)
        && rect.h <= 128
        && (rect.group.is_some()
            || (text.bold
                && text.text.chars().count() >= 2
                && (36..=96).contains(&rect.h)
                && rect.w >= rect.h * 2
                && rect.w >= text.w + 16
                && (2 * (text.y - rect.y) + text.h - rect.h).abs() <= 4))
}
fn role(doc: &Document, i: usize) -> (&'static str, &'static str) {
    let l = &doc.layers[i];
    match l.kind {
        Kind::Text if i > 0 && button_pair(&doc.layers[i - 1], l) => (
            "button",
            if l.group.is_some() {
                "label inside preceding grouped shape"
            } else {
                "inferred from centered bold label inside preceding shape"
            },
        ),
        Kind::Text if size(l) >= 24 || l.bold && size(l) >= 20 => ("heading", "large type"),
        Kind::Text if l.bold && size(l) <= 14 => ("eyebrow", "small bold type"),
        Kind::Text => ("body", "other text"),
        Kind::Image => ("image", "image layer"),
        Kind::Rect | Kind::Path if doc.layers.get(i + 1).is_some_and(|t| button_pair(l, t)) => {
            ("buttonBackground", "preceding shape contains label")
        }
        _ => ("shape", "other geometry"),
    }
}
impl Project {
    pub fn analyze_frame(&self, index: usize) -> Option<Value> {
        self.frame(index).map(Document::analyze)
    }
    pub fn audit(&self) -> Value {
        self.current().document().audit(|_, _| {})
    }

    pub fn query(
        &self,
        text: &str,
        start: usize,
        limit: usize,
        filter: &str,
    ) -> Result<Value, &'static str> {
        self.query_fields(text, start, limit, filter, &[], "")
    }

    /// Like `query`; empty `fields` or `effect` means it was omitted.
    pub fn query_fields(
        &self,
        text: &str,
        start: usize,
        limit: usize,
        filter: &str,
        fields: &[String],
        effect: &str,
    ) -> Result<Value, &'static str> {
        self.query_layers(text, "", (start, limit), filter, fields, effect)
    }

    /// Like `query_fields`, also matching a case-sensitive part of the layer name.
    /// Empty `name` means it was omitted. `page` is (start, limit).
    pub fn query_layers(
        &self,
        text: &str,
        name: &str,
        page: (usize, usize),
        filter: &str,
        fields: &[String],
        effect: &str,
    ) -> Result<Value, &'static str> {
        let (start, limit) = page;
        if !super::valid_name_fragment(name) {
            return Err("invalid outline name");
        }
        if fields
            .iter()
            .enumerate()
            .any(|(i, f)| !FIELDS.contains(&f.as_str()) || fields[..i].contains(f))
            || !(effect.is_empty() || EFFECTS.contains(&effect))
        {
            return Err("invalid outline fields or effect");
        }
        let doc = self.current().document();
        if text.len() > 128
            || !(1..=32).contains(&limit)
            || start > doc.layers.len()
            || !matches!(
                filter,
                "" | "button"
                    | "buttonBackground"
                    | "heading"
                    | "body"
                    | "eyebrow"
                    | "image"
                    | "shape"
            )
        {
            return Err("invalid outline range, role or query");
        }
        let groups = fields.is_empty().then(|| groups(doc));
        let mut matching = doc.layers.iter().enumerate().skip(start).filter(|(i, l)| {
            l.text.contains(text)
                && (name.is_empty() || l.name.as_deref().is_some_and(|n| n.contains(name)))
                && (effect.is_empty() || uses_effect(l, effect))
                && (filter.is_empty() || role(doc, *i).0 == filter)
        });
        let layers: Vec<_> = matching.by_ref().take(limit).map(|(index, l)| {
            let Some(groups) = &groups else {
                let values: serde_json::Map<_, _> =
                    fields.iter().map(|f| (f.clone(), l.edit_value(f))).collect();
                return json!({"index":index,"kind":l.kind,"hidden":l.hidden,
                    "linked":l.link.is_some(),"values":values});
            };
            let (role, evidence) = role(doc, index);
            let group = l.group.and_then(|g| groups.get(&g));
            let mut layer = json!({"index":index,"kind":l.kind,"group":l.group,"hidden":l.hidden,"role":role,"evidence":evidence,
            "members":group.map_or(1,|g|g.count),"bounds":group.map_or([l.x,l.y,l.w,l.h],|g|g.bounds),
            "linked":l.link.is_some(),"bold":l.bold,"style":l.style,
            "x":l.x,"y":l.y,"w":l.w,"h":l.h,"color":l.color,"text":l.text});
            if let Some(name) = &l.name {
                layer["name"] = json!(name);
            }
            layer
        }).collect();
        Ok(
            json!({"frame":self.active,"frames":self.len_frames(),"width":doc.width,
            "height":doc.height,"background":doc.background,"count":doc.layers.len(),
            "layers":layers,"next":matching.next().map(|(index,_)|index)}),
        )
    }
}
#[derive(Default)]
struct Histogram<T>(BTreeMap<T, usize>);
impl<T: Ord + Copy> Histogram<T> {
    fn add(&mut self, key: T) {
        *self.0.entry(key).or_default() += 1
    }
    fn mode(&self) -> Option<T> {
        self.0.iter().max_by_key(|(_, n)| *n).map(|(&key, _)| key)
    }
    fn top(&self) -> Vec<(T, usize)> {
        let mut all: Vec<_> = self.0.iter().map(|(&k, &n)| (k, n)).collect();
        all.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        all.truncate(8);
        all
    }
}
impl Document {
    fn spacing(&self, mut rows: Vec<(i32, i32, i32)>) -> (i32, i32) {
        if let Some(layout) = &self.layout {
            return (
                i32::from(layout.padding.min(128)),
                i32::from(layout.gap.min(128)),
            );
        }
        rows.sort_unstable();
        let mut gaps = Histogram::default();
        let mut sections = Histogram::default();
        let mut previous = None;
        for &(x, y, h) in &rows {
            let mut bottom = y + h;
            if let Some((column, b)) = previous
                && column == x
            {
                bottom = bottom.max(b);
                // Prefer local spacing over distances between sections.
                match y - b {
                    0..=48 => gaps.add(y - b),
                    49..=128 => sections.add(y - b),
                    _ => {}
                }
            }
            previous = Some((x, bottom));
        }
        let padding = rows.iter().find(|r| r.0 >= 0).map_or(24, |r| r.0.min(128));
        (
            padding,
            gaps.mode().or_else(|| sections.mode()).unwrap_or(16),
        )
    }

    fn analyze(&self) -> Value {
        let mut roles = Histogram::default();
        let mut colors = Histogram::default();
        let mut fonts = Histogram::default();
        let mut sizes = Histogram::default();
        let mut bodies = Histogram::default();
        let mut accents = Histogram::default();
        let mut heights = Histogram::default();
        let mut ink = Histogram::default();
        let mut rows = Vec::new();
        let mut heading = 0;
        let mut groups = std::collections::BTreeSet::new();
        for (i, l) in self.layers.iter().enumerate().filter(|(_, l)| visible(l)) {
            let r = role(self, i).0;
            roles.add(r);
            groups.extend(l.group);
            if l.kind != Kind::Image {
                colors.add(l.color.as_str());
            }
            if r == "buttonBackground" && !l.color.eq_ignore_ascii_case(&self.background) {
                accents.add(l.color.as_str());
                heights.add(l.h);
            }
            if l.kind == Kind::Text {
                sizes.add(size(l));
                if let Some(s) = &l.style
                    && !s.font.is_empty()
                {
                    fonts.add(s.font.as_str());
                }
                if r == "button" {
                    continue;
                }
                ink.add(l.color.as_str());
                if r == "heading" {
                    heading = heading.max(size(l))
                }
                if r == "body" {
                    bodies.add(size(l))
                }
            }
            if r != "shape" {
                rows.push((l.x, l.y, l.h));
            }
        }
        let (padding, gap) = self.spacing(rows);
        let body = bodies.mode().unwrap_or(16).clamp(14, 24);
        let fallback = self
            .layers
            .iter()
            .find(|l| {
                visible(l)
                    && l.kind == Kind::Rect
                    && solid(l)
                    && !l.color.eq_ignore_ascii_case(&self.background)
            })
            .map_or("#164ec8", |l| l.color.as_str());
        let bg = lum(&self.background).expect("validated color");
        let accent = accents
            .0
            .iter()
            .max_by_key(|(color, n)| {
                let value = lum(color).expect("validated color");
                (**n, (contrast(value, bg) * 100.) as u32)
            })
            .map_or(fallback, |(&color, _)| color);
        let tokens = json!({"background":self.background,"ink":ink.mode().unwrap_or("#151515"),
            "accent":accent,"gap":gap,"padding":padding});
        json!({"roles":roles.0,"groups":groups.len(),"layout":self.layout,"colors":colors.top(),"typeSizes":sizes.top(),
            "variants":[tokens],"system":{"font":fonts.mode(),"body":body,
            "heading":if heading==0{32}else{heading.clamp(body.max(16),80)},
            "buttonHeight":heights.mode().unwrap_or(48).clamp(40,96)}})
    }
}
pub fn lum(s: &str) -> Result<f64, &'static str> {
    if s.len() != 7 || !s.starts_with('#') || !s[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected #RRGGBB");
    }
    let channel = |i| {
        let n = f64::from(u8::from_str_radix(&s[i..i + 2], 16).unwrap()) / 255.;
        if n <= 0.04045 {
            n / 12.92
        } else {
            ((n + 0.055) / 1.055).powf(2.4)
        }
    };
    Ok(0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5))
}
pub fn readable(bg: f64) -> String {
    if bg > 0.179 { "#000000" } else { "#ffffff" }.into()
}
pub fn contrast(a: f64, b: f64) -> f64 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// shortcut: any inner shadow counts as unsolid; measure its reach if audits report too many unknowns.
fn solid(l: &Layer) -> bool {
    l.stroke == 0
        && l.style.as_ref().is_none_or(|s| {
            s.opacity.unwrap_or(100) == 100
                && s.gradient.is_none()
                && s.blend.is_none()
                && s.rotation == 0
                && s.mask.is_empty()
                && s.shadow == 0
                && s.blur == 0
                && s.radius == 0
                && s.glass.is_none()
                && s.inner_shadow.is_none()
        })
}
impl Document {
    // shortcut: skip unresolved backgrounds after 128 layers, until a spatial index is needed.
    fn background_for(&self, i: usize) -> Option<&str> {
        let t = &self.layers[i];
        if !solid(t) || t.text.contains('\n') || size(t) > t.h {
            return None;
        }
        let [tx, ty, tw, th] = [t.x, t.y, t.w, t.h].map(f64::from);
        for l in self.layers[..i]
            .iter()
            .rev()
            .take(128)
            .filter(|l| visible(l))
        {
            if l.style
                .as_ref()
                .is_some_and(|s| s.rotation != 0 || s.blur > 0 || s.shadow > 0)
            {
                return None;
            }
            let border = l.style.as_ref().and_then(|s| s.border.as_deref());
            let out = border.map_or(0., |b| b.outer());
            let [x, y, w, h] = [l.x, l.y, l.w, l.h].map(f64::from);
            if x - out >= tx + tw || y - out >= ty + th || x + w + out <= tx || y + h + out <= ty {
                continue;
            }
            if let Some(b) = border {
                let inset = b.inner();
                if tx < x + inset
                    || ty < y + inset
                    || tx + tw > x + w - inset
                    || ty + th > y + h - inset
                {
                    return None;
                }
            }
            return (l.kind == Kind::Rect && solid(l) && contains(l, t)).then_some(&l.color);
        }
        (i <= 128).then_some(&self.background)
    }
    // Moves only, and only where the stored box is the whole painted geometry.
    fn bounds_fix(&self, index: usize) -> Vec<Value> {
        let l = &self.layers[index];
        let (width, height) = (self.width as i32, self.height as i32);
        if self.layout.is_some()
            || l.link.is_some()
            || l.group.is_some()
            || !matches!(l.kind, Kind::Rect | Kind::Ellipse | Kind::Image)
            || !solid(l)
            || l.style.as_ref().is_some_and(|s| s.border.is_some())
            || l.w > width
            || l.h > height
        {
            return Vec::new();
        }
        [("x", l.x, width - l.w), ("y", l.y, height - l.h)]
            .into_iter()
            .filter(|&(_, from, max)| from != from.clamp(0, max))
            .map(|(field, from, max)| {
                json!({"index":index,"field":field,"from":from,"to":from.clamp(0, max)})
            })
            .collect()
    }
    pub(super) fn audit(&self, mut flag: impl FnMut(usize, u8)) -> Value {
        let mut bounds_changes = Vec::new();
        let mut examples = Vec::new();
        let mut changes = Vec::new();
        let mut counts = BTreeMap::from([("bounds", 0), ("small", 0), ("contrast", 0)]);
        let mut unknown = 0;
        for (index, l) in self.layers.iter().enumerate().filter(|(_, l)| visible(l)) {
            let mut warn = |rule: &'static str| {
                *counts.entry(rule).or_default() += 1;
                if examples.len() < 32 {
                    examples.push(json!({"index":index,"rule":rule}));
                }
            };
            let out = l
                .style
                .as_ref()
                .and_then(|s| s.border.as_deref())
                .map_or(0., |b| b.outer());
            if f64::from(l.x) < out
                || f64::from(l.y) < out
                || f64::from(l.x + l.w) + out > f64::from(self.width)
                || f64::from(l.y + l.h) + out > f64::from(self.height)
            {
                warn("bounds");
                if bounds_changes.len() < 32 {
                    let fix = self.bounds_fix(index);
                    if bounds_changes.len() + fix.len() <= 32 {
                        bounds_changes.extend(fix);
                    }
                }
            }
            if l.kind != Kind::Text {
                continue;
            }
            if size(l) < 14 {
                warn("small");
            }
            let Some(bg) = self.background_for(index) else {
                flag(index, 1);
                unknown += 1;
                continue;
            };
            let bg = lum(bg).expect("validated color");
            if contrast(bg, lum(&l.color).expect("validated color")) < 4.5 {
                flag(index, 2);
                warn("contrast");
                if changes.len() < 32 && l.link.is_none() {
                    changes.push(
                        json!({"index":index,"field":"color","from":l.color,"to":readable(bg)}),
                    );
                }
            }
        }
        json!({"counts":counts,"examples":examples,"changes":changes,
            "boundsChanges":bounds_changes,"unknownContrast":unknown})
    }
}
