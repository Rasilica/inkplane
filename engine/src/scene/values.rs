//! Shared styles and variables: what a layer's bound properties are worth where it stands.

use crate::{
    doc::Document,
    fields::rebase,
    formula::Calc,
    id::Id,
    node::*,
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Longest chain of aliases followed before a cycle is assumed.
const MAX_ALIASES: usize = 32;
/// Most variables looked at for one value, as calculations can branch.
const MAX_STEPS: usize = 4_096;

/// Modes in effect, innermost first: collection and mode.
pub type Modes = Vec<(Id, Id)>;

#[derive(Default)]
pub struct Library {
    /// Published key of components, styles, variables and collections.
    keys: FxHashMap<Text, Id>,
}

impl Library {
    pub fn new(doc: &Document) -> Self {
        let mut keys = FxHashMap::default();
        for node in doc.nodes() {
            if let Some(key) = key_of(node) {
                keys.insert(key.clone(), node.id);
            }
        }
        Self { keys }
    }

    pub fn by_key(&self, key: &str) -> Option<Id> {
        self.keys.get(key).copied()
    }

    pub fn find<'a>(&self, doc: &'a Document, target: &VarRef) -> Option<&'a Arc<Node>> {
        match target {
            VarRef::Id(id) => doc.get(*id),
            VarRef::Key(key) => doc.get(*self.keys.get(key)?),
        }
    }

    /// Modes a layer sets for itself and everything inside it.
    pub fn own_modes(&self, doc: &Document, node: &Node, out: &mut Modes) {
        for (set, mode) in node.extra.modes.iter() {
            if let Some(set) = self.find(doc, set) {
                out.push((set.id, *mode));
            }
        }
    }

    /// The value of a variable, following aliases and working out calculations.
    pub fn value(&self, doc: &Document, target: &VarRef, modes: &Modes) -> Option<VarValue> {
        self.value_in(doc, target, modes, MAX_ALIASES, &mut { MAX_STEPS })
    }

    fn value_in(&self, doc: &Document, target: &VarRef, modes: &Modes, depth: usize, steps: &mut usize) -> Option<VarValue> {
        let mut target = target.clone();
        for depth in (0..depth).rev() {
            *steps = steps.checked_sub(1)?;
            let variable = self.find(doc, &target)?.extra.variable.clone()?;
            let set = self.find(doc, &variable.set);
            let chosen = set.and_then(|set| modes.iter().find(|(id, _)| *id == set.id)).map(|(_, mode)| *mode);
            let first = || set?.extra.variable_set.as_ref()?.modes.first().map(|m| m.0);
            let pick = |mode: Id| variable.values.iter().find(|(id, _)| *id == mode);
            let value = chosen
                .and_then(pick)
                .or_else(|| first().and_then(pick))
                .or_else(|| variable.values.first());
            match &value?.1 {
                VarValue::Alias(next) => target = next.clone(),
                VarValue::Made(data) => {
                    let calc = Calc::read(data)?;
                    return calc.work_out(&mut |var| self.value_in(doc, var, modes, depth, steps)).ok();
                }
                value => return Some(value.clone()),
            }
        }
        None
    }

    /// The layer with its styles and variables applied. The same `Arc` when nothing is bound.
    pub fn resolve(&self, doc: &Document, node: &Arc<Node>, modes: impl FnOnce() -> Modes) -> Arc<Node> {
        if !is_bound(node) {
            return node.clone();
        }
        let mut out = Node::clone(node);
        if let Some(styles) = node.extra.styles.clone() {
            self.styles(doc, &mut out, &styles);
        }
        let modes = modes();
        for (field, target) in node.extra.bindings.iter() {
            if let Some(value) = self.value(doc, target, &modes) {
                set_field(&mut out, field, &value);
            }
        }
        out.fills = self.paints(doc, &out.fills, &modes);
        out.strokes = self.paints(doc, &out.strokes, &modes);
        if out.effects.iter().any(|e| e.var.is_some()) {
            let paint = |e: &Effect| Effect { color: self.color(doc, e.var.as_ref(), e.color, &modes), ..e.clone() };
            out.effects = out.effects.iter().map(paint).collect();
        }
        if out.text().is_some_and(|t| text_bound(t))
            && let Some(text) = out.text_mut()
        {
            let style = |s: &Arc<Style>| match &s.fills {
                Some(fills) => Arc::new(Style { fills: Some(self.paints(doc, fills, &modes)), ..Style::clone(s) }),
                None => s.clone(),
            };
            text.style = style(&text.style);
            text.runs = text.runs.iter().map(|r| Run { start: r.start, style: style(&r.style) }).collect();
        }
        if out == **node { node.clone() } else { Arc::new(out) }
    }

    fn color(&self, doc: &Document, var: Option<&VarRef>, color: Rgba, modes: &Modes) -> Rgba {
        match var.and_then(|v| self.value(doc, v, modes)) {
            Some(VarValue::Color(found)) => found,
            _ => color,
        }
    }

    fn paints(&self, doc: &Document, paints: &Paints, modes: &Modes) -> Paints {
        if !paints.iter().any(paint_bound) {
            return paints.clone();
        }
        let stop = |s: &Stop| Stop { color: self.color(doc, s.var.as_ref(), s.color, modes), ..s.clone() };
        let one = |p: &Paint| Paint {
            color: self.color(doc, p.var.as_ref(), p.color, modes),
            stops: p.stops.iter().map(stop).collect(),
            ..p.clone()
        };
        paints.iter().map(one).collect()
    }

    fn styles(&self, doc: &Document, out: &mut Node, styles: &StyleRefs) {
        let find = |target: &Option<VarRef>, kind| {
            self.find(doc, target.as_ref()?).filter(|n| n.extra.style_kind == kind)
        };
        if let Some(style) = find(&styles.fill, StyleKind::Fill) {
            out.fills = style.fills.clone();
        }
        if let Some(style) = find(&styles.stroke, StyleKind::Fill) {
            out.strokes = style.fills.clone();
        }
        if let Some(style) = find(&styles.effect, StyleKind::Effect) {
            out.effects = style.effects.clone();
        }
        if let Some(style) = find(&styles.grid, StyleKind::Grid) {
            out.extra_mut().grids = style.extra.grids.clone();
        }
        if let Some(source) = find(&styles.text, StyleKind::Text).and_then(|n| n.text().cloned())
            && let Some(text) = out.text_mut()
        {
            let old = text.style.clone();
            let style = Style { fills: old.fills.clone(), link: old.link.clone(), ..Style::clone(&source.style) };
            text.runs = rebase(&text.runs, &old, &style);
            text.style = Arc::new(style);
            text.paragraph_spacing = source.paragraph_spacing;
            text.paragraph_indent = source.paragraph_indent;
        }
    }
}

fn key_of(node: &Node) -> Option<&Text> {
    let extra = &node.extra;
    let key = extra
        .component
        .as_ref()
        .map(|c| &c.key)
        .or_else(|| extra.variable.as_ref().map(|v| &v.key))
        .or_else(|| extra.variable_set.as_ref().map(|s| &s.key));
    key.filter(|k| !k.is_empty())
}

fn paint_bound(paint: &Paint) -> bool {
    paint.var.is_some() || paint.stops.iter().any(|s| s.var.is_some())
}

fn text_bound(text: &TextBlock) -> bool {
    let bound = |style: &Style| style.fills.as_ref().is_some_and(|f| f.iter().any(paint_bound));
    bound(&text.style) || text.runs.iter().any(|run| bound(&run.style))
}

fn is_bound(node: &Node) -> bool {
    node.extra.styles.is_some()
        || !node.extra.bindings.is_empty()
        || node.fills.iter().chain(node.strokes.iter()).any(paint_bound)
        || node.effects.iter().any(|e| e.var.is_some())
        || node.text().is_some_and(|t| text_bound(t))
}

/// Whether other layers may take values from this one, so a change to it reaches far.
pub fn is_shared(node: &Node) -> bool {
    matches!(node.kind, Kind::Variable | Kind::VariableSet) || node.extra.style_kind != StyleKind::None
}

fn set_field(node: &mut Node, field: &str, value: &VarValue) {
    match (field, value) {
        ("VISIBLE", value) => node.visible = is_true(value).unwrap_or(node.visible),
        ("TEXT_DATA", VarValue::Float(n)) => set_string(node, field, &number_text(*n).into()),
        ("TEXT_DATA", VarValue::Boolean(on)) => set_string(node, field, &on.to_string().into()),
        (_, VarValue::Float(n)) if n.is_finite() => set_number(node, field, *n),
        (_, VarValue::String(text)) => set_string(node, field, text),
        _ => {}
    }
}

/// Whether a variable of any kind shows the layer that is bound to it.
pub(crate) fn is_true(value: &VarValue) -> Option<bool> {
    match value {
        VarValue::Boolean(on) => Some(*on),
        VarValue::Float(n) => Some(*n != 0.0),
        VarValue::String(text) => Some(!["", "false", "no", "off"].contains(&text.trim().to_lowercase().as_str())),
        VarValue::Color(_) | VarValue::Alias(_) | VarValue::Made(_) => None,
    }
}

/// A number as Figma shows it in a text: whole, or with two decimals.
pub(crate) fn number_text(n: f32) -> String {
    if n.abs() < 1e-6 {
        "0".into()
    } else if n.fract() == 0.0 {
        format!("{n:.0}")
    } else {
        format!("{n:.2}")
    }
}

/// Whether two versions of a layer differ in a property a variable can set.
pub fn differs(a: &Node, b: &Node, field: &str) -> bool {
    let words = |n: &Node| {
        let text = n.text()?;
        match field {
            "TEXT_DATA" => Some(text.characters.clone()),
            "FONT_FAMILY" => Some(text.style.font.family.clone()),
            "FONT_STYLE" => Some(text.style.font.style.clone()),
            _ => None,
        }
    };
    let weights = |n: &Node| n.text().filter(|_| field == "FONT_STYLE").map(|t| t.style.variations.clone());
    a.visible != b.visible && field == "VISIBLE"
        || words(a) != words(b)
        || weights(a) != weights(b)
        // A property the layer lost with its layout may come back with it.
        || number(a, field).zip(number(b, field)).is_some_and(|(a, b)| a != b)
}

/// What [`set_number`] sets. A limit that is not set is below every other.
fn number(node: &Node, field: &str) -> Option<Length> {
    let limit = |of: [Option<f32>; 2], at: usize| of[at].unwrap_or(-1.0);
    let side = |at: usize| node.stroke.sides.map_or(node.stroke.weight, |s| s[at]);
    let stack = |of: fn(&Stack) -> f32| node.stack.as_deref().map(of);
    let grid = |of: fn(&Grid) -> f32| node.stack.as_ref()?.grid.as_deref().map(of);
    let text = node.text();
    let n = match field {
        "CORNER_RADIUS" | "RECTANGLE_TOP_LEFT_CORNER_RADIUS" => node.corners[0],
        "RECTANGLE_TOP_RIGHT_CORNER_RADIUS" => node.corners[1],
        "RECTANGLE_BOTTOM_RIGHT_CORNER_RADIUS" => node.corners[2],
        "RECTANGLE_BOTTOM_LEFT_CORNER_RADIUS" => node.corners[3],
        "OPACITY" => node.opacity,
        "WIDTH" => node.size[0],
        "HEIGHT" => node.size[1],
        "MIN_WIDTH" => limit(node.item.min, 0),
        "MIN_HEIGHT" => limit(node.item.min, 1),
        "MAX_WIDTH" => limit(node.item.max, 0),
        "MAX_HEIGHT" => limit(node.item.max, 1),
        "STROKE_WEIGHT" => node.stroke.weight,
        "BORDER_TOP_WEIGHT" => side(0),
        "BORDER_RIGHT_WEIGHT" => side(1),
        "BORDER_BOTTOM_WEIGHT" => side(2),
        "BORDER_LEFT_WEIGHT" => side(3),
        "STACK_SPACING" => stack(|s| s.gap)?,
        "STACK_COUNTER_SPACING" => stack(|s| s.counter_gap.unwrap_or(-1.0))?,
        "STACK_PADDING_TOP" => stack(|s| s.padding[0])?,
        "STACK_PADDING_RIGHT" => stack(|s| s.padding[1])?,
        "STACK_PADDING_BOTTOM" => stack(|s| s.padding[2])?,
        "STACK_PADDING_LEFT" => stack(|s| s.padding[3])?,
        "GRID_ROW_GAP" => grid(|g| g.row_gap)?,
        "GRID_COLUMN_GAP" => grid(|g| g.column_gap)?,
        "PARAGRAPH_SPACING" => text?.paragraph_spacing,
        "PARAGRAPH_INDENT" => text?.paragraph_indent,
        "FONT_SIZE" => text?.style.size,
        "LINE_HEIGHT" => return Some(text?.style.line_height),
        "LETTER_SPACING" => return Some(text?.style.letter_spacing),
        _ => return None,
    };
    Some(Length::px(n))
}

fn set_string(node: &mut Node, field: &str, value: &Text) {
    let Some(text) = node.text_mut() else { return };
    match field {
        "TEXT_DATA" => set_characters(text, value),
        "FONT_FAMILY" => Arc::make_mut(&mut text.style).font.family = value.clone(),
        "FONT_STYLE" => Arc::make_mut(&mut text.style).font.style = value.clone(),
        _ => {}
    }
}

/// Replace the whole content, keeping the style of its beginning.
pub fn set_characters(text: &mut TextBlock, value: &Text) {
    if text.characters == *value {
        return;
    }
    text.characters = value.clone();
    text.runs = text.runs.iter().take_while(|r| r.start == 0).cloned().collect();
    let line = text.lines.first().copied().unwrap_or_default();
    text.lines = if line == Line::default() {
        Arc::from([])
    } else {
        value.split('\n').map(|_| line).collect()
    };
}

fn set_number(node: &mut Node, field: &str, n: f32) {
    let positive = n.max(0.0);
    let corner = |node: &mut Node, at: usize| node.corners[at] = positive;
    match field {
        "CORNER_RADIUS" => node.corners = [positive; 4],
        "RECTANGLE_TOP_LEFT_CORNER_RADIUS" => corner(node, 0),
        "RECTANGLE_TOP_RIGHT_CORNER_RADIUS" => corner(node, 1),
        "RECTANGLE_BOTTOM_RIGHT_CORNER_RADIUS" => corner(node, 2),
        "RECTANGLE_BOTTOM_LEFT_CORNER_RADIUS" => corner(node, 3),
        "OPACITY" => node.opacity = (n / 100.0).clamp(0.0, 1.0),
        "WIDTH" => node.size[0] = positive,
        "HEIGHT" => node.size[1] = positive,
        "MIN_WIDTH" => node.item_mut().min[0] = Some(positive),
        "MIN_HEIGHT" => node.item_mut().min[1] = Some(positive),
        "MAX_WIDTH" => node.item_mut().max[0] = Some(positive),
        "MAX_HEIGHT" => node.item_mut().max[1] = Some(positive),
        "STROKE_WEIGHT" => {
            node.stroke_mut().weight = positive;
            node.stroke_mut().sides = None;
        }
        "BORDER_TOP_WEIGHT" => side(node, 0, positive),
        "BORDER_RIGHT_WEIGHT" => side(node, 1, positive),
        "BORDER_BOTTOM_WEIGHT" => side(node, 2, positive),
        "BORDER_LEFT_WEIGHT" => side(node, 3, positive),
        _ if field.starts_with("STACK_") || field.starts_with("GRID_") => set_stack(node, field, n),
        _ => set_text_number(node, field, n),
    }
}

fn side(node: &mut Node, at: usize, value: f32) {
    let weight = node.stroke.weight;
    node.stroke_mut().sides.get_or_insert([weight; 4])[at] = value;
}

fn set_stack(node: &mut Node, field: &str, n: f32) {
    let Some(stack) = node.stack.as_mut().map(Arc::make_mut) else { return };
    match field {
        "STACK_SPACING" => stack.gap = n,
        "STACK_COUNTER_SPACING" => stack.counter_gap = Some(n),
        "STACK_PADDING_TOP" => stack.padding[0] = n,
        "STACK_PADDING_RIGHT" => stack.padding[1] = n,
        "STACK_PADDING_BOTTOM" => stack.padding[2] = n,
        "STACK_PADDING_LEFT" => stack.padding[3] = n,
        "GRID_ROW_GAP" | "GRID_COLUMN_GAP" => {
            if let Some(grid) = stack.grid.as_mut().map(Arc::make_mut) {
                *(if field == "GRID_ROW_GAP" { &mut grid.row_gap } else { &mut grid.column_gap }) = n;
            }
        }
        _ => {}
    }
}

fn set_text_number(node: &mut Node, field: &str, n: f32) {
    let Some(text) = node.text_mut() else { return };
    match field {
        "PARAGRAPH_SPACING" => text.paragraph_spacing = n,
        "PARAGRAPH_INDENT" => text.paragraph_indent = n,
        "FONT_SIZE" if n > 0.0 => Arc::make_mut(&mut text.style).size = n,
        "LINE_HEIGHT" => Arc::make_mut(&mut text.style).line_height = Length::px(n),
        "LETTER_SPACING" => {
            let spacing = &mut Arc::make_mut(&mut text.style).letter_spacing;
            // A bound spacing keeps the unit the layer uses.
            let unit = if spacing.unit == Unit::Percent && spacing.value != 0.0 { Unit::Percent } else { Unit::Pixels };
            *spacing = Length { value: n, unit };
        }
        "FONT_STYLE" => {
            let weight = [*b"wght"].map(|tag| (tag, n));
            Arc::make_mut(&mut text.style).variations = weight.into();
        }
        _ => {}
    }
}
