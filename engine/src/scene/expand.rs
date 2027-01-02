//! Turning an instance into layers: the main component's tree with component properties,
//! overrides, scaling and layout applied.

use super::{Scene, Virtual, values::{Modes, set_characters}};
use crate::{
    doc::Document,
    fields,
    id::Id,
    layout::{Item, Tree},
    node::*,
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Most layers one instance may expand to. Nested components can multiply without bound.
const MAX_LAYERS: usize = 60_000;
/// Deepest nesting of instances and layers inside an instance.
const MAX_DEPTH: usize = 200;

/// Changes one instance makes to the layers below it.
struct Level {
    entries: Vec<Override>,
    derived: Vec<Override>,
    /// The instance both come from.
    source: Arc<Instance>,
    depth: usize,
}

impl Level {
    fn new(instance: &Arc<Instance>) -> Self {
        Self { entries: instance.overrides.to_vec(), derived: instance.derived.to_vec(), source: instance.clone(), depth: 0 }
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.derived.is_empty()
    }

    /// What applies inside the nested instance `node`.
    fn below(&self, node: &Node) -> Self {
        let inside = |list: &[Override]| {
            let deeper = |o: &&Override| o.path.len() > self.depth + 1 && node.step() == o.path[self.depth];
            list.iter().filter(deeper).cloned().collect()
        };
        Self { entries: inside(&self.entries), derived: inside(&self.derived), source: self.source.clone(), depth: self.depth + 1 }
    }

    fn at<'a>(&'a self, list: &'a [Override], node: &'a Node) -> impl Iterator<Item = &'a Override> {
        let depth = self.depth;
        list.iter().filter(move |o| o.path.len() == depth + 1 && node.step() == o.path[depth])
    }
}

struct Made {
    id: Id,
    node: Arc<Node>,
    children: Vec<usize>,
    /// The text differs from the main component's, so its stored size is not valid.
    measure: bool,
    /// Width of its only line in the file.
    advance: Option<f32>,
    /// Size the children were placed for.
    was: [f32; 2],
}

struct Builder<'a> {
    scene: &'a mut Scene,
    doc: &'a Document,
    made: Vec<Made>,
    mains: Vec<Id>,
    /// Frames whose layers fill a slot around here.
    fillings: Vec<Id>,
    /// Every component and such frame the result depends on.
    uses: Vec<Id>,
    use_derived: bool,
    /// Set when a component changed after the cached sizes were written.
    outdated: bool,
    /// Set when an instance inside has changes or a size of its own.
    varied: bool,
}

/// Where the builder stands: the instance whose content it makes and what applies there.
struct Place<'a> {
    owner: Id,
    parent: Id,
    levels: &'a [Level],
    given: &'a FxHashMap<Id, PropValue>,
    scale: f32,
    modes: &'a Modes,
    depth: usize,
}

impl Scene {
    /// Make the layers inside an instance of the document.
    pub(super) fn expand(&mut self, doc: &Document, id: Id) {
        let Some(node) = doc.get(id).cloned() else { return };
        let Some(instance) = node.instance().cloned() else { return };
        let node = self.node(doc, id).unwrap_or(node);
        let modes = self.modes_at(doc, id);
        let mut use_derived = !self.all_stale && !instance.derived.is_empty();
        let (made, top, uses, varied) = loop {
            let mut builder = Builder {
                scene: self,
                doc,
                made: Vec::new(),
                mains: Vec::new(),
                fillings: Vec::new(),
                uses: Vec::new(),
                use_derived,
                outdated: false,
                varied: false,
            };
            let levels = [Level::new(&instance)];
            let top = builder.content(&node, id, &levels, instance.scale, &modes, 0);
            if !(builder.outdated && use_derived) {
                break (builder.made, top, builder.uses, builder.varied);
            }
            use_derived = false;
        };
        let is_plain = !varied && instance.overrides.is_empty() && instance.assignments.is_empty();
        let made = if use_derived { made } else { self.lay_out(doc, &node, is_plain, made, &top) };
        self.store(id, made, &top, uses);
    }

    /// Arrange the content for the size the instance has.
    fn lay_out(&mut self, doc: &Document, node: &Arc<Node>, is_plain: bool, made: Vec<Made>, top: &[usize]) -> Vec<Made> {
        let Some(instance) = node.instance() else { return made };
        let Some(main) = doc.get(instance.main) else { return made };
        let was = main.size.map(|v| v * instance.scale);
        if is_plain && !self.all_stale && was == node.size && !self.stale.contains(&instance.main) {
            return made;
        }
        let mut tree = Tree { items: Vec::with_capacity(made.len() + 1), host: &mut self.texts };
        for one in &made {
            tree.push(Item {
                children: one.children.clone(),
                dirty: true,
                measure: one.measure,
                advance: one.advance,
                was: one.was,
                ..Item::new(one.node.clone())
            });
        }
        let root = tree.push(Item { was, dirty: true, children: top.to_vec(), ..Item::new(node.clone()) });
        tree.arrange(root, node.size.map(Some));
        let items = tree.items;
        made.into_iter()
            .zip(items)
            .map(|(one, item)| {
                if item.size == one.node.size && item.transform == one.node.transform {
                    return one;
                }
                let mut node = Node::clone(&one.node);
                resize(&mut node, item.size);
                node.transform = item.transform;
                Made { node: Arc::new(node), ..one }
            })
            .collect()
    }

    fn store(&mut self, id: Id, made: Vec<Made>, top: &[usize], uses: Vec<Id>) {
        let ids: Vec<Id> = made.iter().map(|m| m.id).collect();
        for one in made {
            let children = one.children.iter().map(|i| ids[*i]).collect();
            self.layers.insert(one.id, Virtual { node: one.node, children });
        }
        for main in &uses {
            self.users.entry(*main).or_default().insert(id);
        }
        let top = top.iter().map(|i| ids[*i]).collect();
        self.expanded.insert(id, super::Expansion { children: top, all: ids });
    }

    /// Permanent id of a layer inside an instance.
    pub(super) fn virtual_id(&mut self, owner: Id, source: Id) -> Id {
        let owners = &mut self.owners;
        *self.ids.entry((owner, source)).or_insert_with(|| {
            owners.push((owner, source));
            Id::new(Id::VIRTUAL, owners.len() as u32 - 1)
        })
    }
}

/// Values of the instance's component properties, by the definition the layers refer to.
pub(crate) fn assigned(doc: &Document, main: &Node, instance: &Instance) -> FxHashMap<Id, PropValue> {
    let set = doc.get(main.parent).filter(|p| p.component().is_some_and(|c| c.is_set));
    let mut out = FxHashMap::default();
    for given in instance.assignments.iter() {
        out.insert(given.def, given.value.clone());
    }
    // A variant repeats the definitions of its set under other ids.
    for owner in [Some(main), set.map(|s| &**s)].into_iter().flatten() {
        for def in owner.component().map_or(&[][..], |c| &c.props) {
            let Some(parent) = def.parent else { continue };
            if let Some(value) = out.get(&parent).cloned() {
                out.entry(def.id).or_insert(value);
            } else if let Some(value) = out.get(&def.id).cloned() {
                out.insert(parent, value);
            }
        }
    }
    out
}

impl Builder<'_> {
    /// The layers inside an instance. Returns the indexes of its direct children.
    fn content(&mut self, node: &Node, owner: Id, levels: &[Level], scale: f32, modes: &Modes, depth: usize) -> Vec<usize> {
        let Some(instance) = node.instance() else { return Vec::new() };
        let Some(main) = self.doc.get(instance.main).cloned() else { return Vec::new() };
        self.uses.push(main.id);
        self.outdated |= self.scene.stale.contains(&main.id);
        if self.mains.contains(&main.id) {
            return Vec::new();
        }
        self.mains.push(main.id);
        let given = assigned(self.doc, &main, instance);
        let place = Place { owner, parent: owner, levels, given: &given, scale, modes, depth };
        let top = self.children(main.id, &place);
        self.mains.pop();
        top
    }

    fn children(&mut self, source: Id, place: &Place) -> Vec<usize> {
        if place.depth > MAX_DEPTH {
            return Vec::new();
        }
        let doc = self.doc;
        doc.children(source).iter().filter_map(|child| self.layer(*child, place)).collect()
    }

    fn layer(&mut self, source: Id, place: &Place) -> Option<usize> {
        if self.made.len() >= MAX_LAYERS {
            return None;
        }
        let base = self.doc.get(source)?.clone();
        let id = self.scene.virtual_id(place.owner, source);
        let mut node = Node::clone(&base);
        self.assign(&mut node, place.given);
        let overrides: Vec<Override> =
            place.levels.iter().flat_map(|l| l.at(&l.entries, &base).cloned()).collect();
        for change in &overrides {
            self.override_with(&mut node, &change.fields);
        }
        if place.scale != 1.0 {
            scale(&mut node, place.scale);
        }
        let mut modes = Modes::new();
        self.scene.library.own_modes(self.doc, &node, &mut modes);
        modes.extend(place.modes.iter().copied());
        let changed_text = node.text() != base.text();
        if self.use_derived {
            for cached in place.levels.iter().flat_map(|l| l.at(&l.derived, &base)) {
                fields::apply(&mut node, &cached.fields, &self.doc.blobs);
            }
        }
        (node.id, node.parent) = (id, place.parent);
        let stored = Arc::new(node);
        let node = self.scene.library.resolve(self.doc, &stored, || modes.clone());
        let index = self.made.len();
        let main = node.instance().and_then(|i| self.doc.get(i.main).map(|m| m.size.map(|v| v * i.scale)));
        let was = main.unwrap_or(base.size).map(|v| v * place.scale);
        // The width the file gives a line counts as long as the text looks as it did there.
        let is_line = |t: &Arc<TextBlock>| t.resize == TextResize::WidthAndHeight && !t.characters.contains('\n');
        let is_same = !self.scene.restyled || node.text() == stored.text();
        let may_reuse = is_same && !self.use_derived && !self.outdated && place.scale == 1.0;
        let advance = place.levels.last().filter(|_| may_reuse && node.text().is_some_and(is_line)).and_then(|l| {
            let cached = l.at(&l.derived, &base).last()?;
            l.source.advances.get(&cached.path).copied()
        });
        let one = Made { id, advance, node: node.clone(), children: Vec::new(), measure: changed_text || advance.is_some(), was };
        self.made.push(one);
        let children = if node.kind == Kind::Instance {
            self.varied |= node.size != was || node.instance().is_some_and(|i| !i.overrides.is_empty() || !i.assignments.is_empty());
            let own = node.instance().map(Level::new).into_iter();
            let levels: Vec<Level> =
                own.chain(place.levels.iter().map(|l| l.below(&base))).filter(|l| !l.is_empty()).collect();
            let factor = place.scale * node.instance().map_or(1.0, |i| i.scale);
            self.content(&node, id, &levels, factor, &modes, place.depth + 1)
        } else {
            let inside = Place { parent: id, modes: &modes, depth: place.depth + 1, ..*place };
            match filling(&node, place.given).and_then(|id| self.doc.get(id)) {
                Some(frame) => {
                    self.made[index].was = frame.size.map(|v| v * place.scale);
                    self.fill(frame.id, &inside)
                }
                None => self.children(source, &inside),
            }
        };
        self.made[index].children = children;
        Some(index)
    }

    /// The layers an instance shows in a slot. They may use the components around them again.
    fn fill(&mut self, frame: Id, place: &Place) -> Vec<usize> {
        self.uses.push(frame);
        self.outdated |= self.scene.stale.contains(&frame);
        if self.fillings.contains(&frame) {
            return Vec::new();
        }
        self.fillings.push(frame);
        let around = std::mem::take(&mut self.mains);
        let made = self.children(frame, place);
        self.mains = around;
        self.fillings.pop();
        made
    }

    fn assign(&self, node: &mut Node, given: &FxHashMap<Id, PropValue>) {
        if given.is_empty() {
            return;
        }
        for link in node.extra.prop_refs.clone().iter() {
            match (link.field, given.get(&link.def)) {
                (PropField::Visible, Some(PropValue::Bool(on))) => node.visible = *on,
                (PropField::Text, Some(PropValue::Text(value))) => {
                    if let Some(text) = node.text_mut() {
                        set_characters(text, value);
                    }
                }
                (PropField::Swap, Some(PropValue::Swap(main))) => {
                    let before = node.instance().map(|i| i.main);
                    if let Some(instance) = node.extra_mut().instance.as_mut() {
                        Arc::make_mut(instance).main = *main;
                    }
                    self.swapped(node, before);
                }
                _ => {}
            }
        }
    }

    fn override_with(&self, node: &mut Node, change: &crate::kiwi::Fields) {
        let before = node.instance().cloned();
        fields::apply(node, change, &self.doc.blobs);
        let Some(before) = before else { return };
        if change.contains_key("componentPropAssignments")
            && let Some(instance) = node.extra_mut().instance.as_mut()
        {
            // An override names only the properties it changes.
            let instance = Arc::make_mut(instance);
            instance.assignments = merged(&before.assignments, &instance.assignments);
        }
        if self.swapped(node, Some(before.main)) {
            let mut rest = change.clone();
            for key in ["overriddenSymbolID", "componentPropAssignments", "symbolData"] {
                rest.shift_remove(key);
            }
            fields::apply(node, &rest, &self.doc.blobs);
        }
    }

    /// After an instance points to another component, take over that component's own look.
    fn swapped(&self, node: &mut Node, before: Option<Id>) -> bool {
        let Some(now) = node.instance().map(|i| i.main) else { return false };
        if before == Some(now) {
            return false;
        }
        if let Some(main) = self.doc.get(now) {
            let old = before.and_then(|id| self.doc.get(id));
            adopt(node, old.map(|n| &**n), main);
        }
        true
    }
}

/// The frame an instance puts in the place of a slot's own layers.
fn filling(node: &Node, given: &FxHashMap<Id, PropValue>) -> Option<Id> {
    let link = node.extra.prop_refs.iter().find(|link| link.field == PropField::Slot)?;
    given.get(&link.def)?.slot_content()
}

/// Later assignments replace earlier ones for the same property.
pub fn merged(old: &[Assignment], new: &[Assignment]) -> Arc<[Assignment]> {
    let kept = old.iter().filter(|a| new.iter().all(|b| a.def != b.def));
    kept.chain(new).cloned().collect()
}

/// Give an instance the root properties of `main`. Its size follows unless it was resized.
pub fn adopt(node: &mut Node, old: Option<&Node>, main: &Node) {
    if old.is_none_or(|old| old.size == node.size) {
        node.size = main.size;
    }
    node.fills = main.fills.clone();
    node.strokes = main.strokes.clone();
    node.stroke = main.stroke.clone();
    node.effects = main.effects.clone();
    node.corners = main.corners;
    node.smoothing = main.smoothing;
    node.clips = main.clips;
    node.opacity = main.opacity;
    node.blend = main.blend;
    node.stack = main.stack.clone();
    let extra = node.extra_mut();
    extra.styles = main.extra.styles.clone();
    extra.bindings = main.extra.bindings.clone();
    extra.grids = main.extra.grids.clone();
    if let Some(instance) = extra.instance.as_mut() {
        let instance = Arc::make_mut(instance);
        instance.derived = Arc::from([]);
    }
}

/// Give a layer another size. Stored outlines are only valid for the size they were made at.
pub fn resize(node: &mut Node, size: [f32; 2]) {
    if node.size != size {
        node.size = size;
        if node.extra.fill_outline.is_some() || node.extra.stroke_outline.is_some() {
            let extra = node.extra_mut();
            (extra.fill_outline, extra.stroke_outline) = (None, None);
        }
    }
}

/// Multiply every length of a layer, as the scale tool does.
pub fn scale(node: &mut Node, by: f32) {
    node.size = node.size.map(|v| v * by);
    node.transform.0[2] *= by;
    node.transform.0[5] *= by;
    node.corners = node.corners.map(|v| v * by);
    let stroke = node.stroke_mut();
    stroke.weight *= by;
    stroke.sides = stroke.sides.map(|s| s.map(|v| v * by));
    stroke.dash = stroke.dash.iter().map(|v| v * by).collect();
    let effect = |e: &Effect| Effect {
        offset: e.offset.map(|v| v * by),
        radius: e.radius * by,
        spread: e.spread * by,
        ..e.clone()
    };
    if !node.extra.grids.is_empty() {
        let guide = |g: &LayoutGrid| LayoutGrid { offset: g.offset * by, size: g.size * by, gutter: g.gutter * by, ..g.clone() };
        node.extra_mut().grids = node.extra.grids.iter().map(guide).collect();
    }
    if !node.effects.is_empty() {
        node.effects = node.effects.iter().map(effect).collect();
    }
    if let Some(stack) = node.stack.as_mut().map(Arc::make_mut) {
        stack.gap *= by;
        stack.counter_gap = stack.counter_gap.map(|v| v * by);
        stack.padding = stack.padding.map(|v| v * by);
    }
    let item = node.item_mut();
    item.min = item.min.map(|v| v.map(|v| v * by));
    item.max = item.max.map(|v| v.map(|v| v * by));
    if let Some(text) = node.text_mut() {
        scale_text(text, by);
    }
    if let Shape::Vector(net) = &mut node.shape {
        let net = Arc::make_mut(net);
        for style in &mut net.styles {
            style.radius = style.radius.map(|v| v * by);
        }
    }
    if node.extra.fill_outline.is_some() || node.extra.stroke_outline.is_some() {
        let extra = node.extra_mut();
        (extra.fill_outline, extra.stroke_outline) = (None, None);
    }
}

fn scale_text(text: &mut TextBlock, by: f32) {
    let length = |l: Length| if l.unit == Unit::Pixels { Length { value: l.value * by, ..l } } else { l };
    let style = |s: &Arc<Style>| {
        Arc::new(Style {
            size: s.size * by,
            line_height: length(s.line_height),
            letter_spacing: length(s.letter_spacing),
            ..Style::clone(s)
        })
    };
    text.style = style(&text.style);
    text.runs = text.runs.iter().map(|r| Run { start: r.start, style: style(&r.style) }).collect();
    text.paragraph_spacing *= by;
    text.paragraph_indent *= by;
    text.list_spacing *= by;
}
