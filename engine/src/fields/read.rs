//! Fields to node.

use super::{paint::*, parts::*, text::*, *};
use crate::{blobs::Blobs, id::Id, network, node::*};
use kurbo::{Point, Size};
use std::sync::Arc;

/// Set every field present in `fields`. Fields the model does not know are ignored here and
/// kept by the raw record.
pub fn apply(node: &mut Node, fields: &Fields, blobs: &Blobs) {
    // A frame that left auto layout keeps the old settings in its record; only the mode counts.
    let arranged = match fields.get("stackMode") {
        Some(mode) => name(mode).and_then(Axis::from_wire).is_some(),
        None => node.stack.is_some(),
    };
    // These two set several values at once, so the specific fields must come after them.
    // Corners of their own count alone: one that is left out is square.
    let own_corners = fields.get("rectangleCornerRadiiIndependent").and_then(Value::as_bool) == Some(true);
    if let Some(radius) = fields.get("cornerRadius").and_then(num).filter(|_| !own_corners) {
        node.corners = [radius.max(0.0); 4];
    }
    if let Some(all) = fields.get("stackPadding").and_then(num) {
        stack(node).padding = [all; 4];
    }
    apply_text(node, fields);
    for (key, value) in fields.iter() {
        if !(apply_basic(node, key, value)
            || apply_look(node, key, value)
            || apply_layout(node, key, value)
            || apply_shape(node, key, value, blobs))
        {
            apply_extra(node, key, value);
        }
    }
    if !arranged {
        node.stack = None;
    }
    if node.extra.source.as_ref().is_some_and(|s| s.library.is_empty()) {
        // Layers of the document itself have versions too.
        node.extra_mut().source = None;
    }
    if node.stack.as_ref().is_some_and(|s| s.counter_gap == Some(s.gap)) {
        stack(node).counter_gap = None;
    }
    apply_sides(node, fields);
    settle_network(node);
    if node.kind == Kind::Frame && fields.get("resizeToFit").and_then(Value::as_bool) == Some(true) {
        node.kind = Kind::Group;
        node.clips = false;
    }
}

fn settle_network(node: &mut Node) {
    let Shape::Vector(network) = &mut node.shape else { return };
    if node.kind == Kind::Rectangle && is_plain_box(network) {
        // Its corners may differ, which a network knows only with styles of its own.
        node.shape = Shape::Box;
    } else if network.regions.is_empty() && is_one_loop(network) {
        // Figma leaves out the region of such a shape but fills it.
        crate::geometry::network::rebuild_regions(Arc::make_mut(network));
    }
}

fn is_one_loop(network: &Network) -> bool {
    network.segments.len() == network.vertices.len()
        && matches!(&crate::geometry::network::chains(network, network.size, 0.0)[..], [one] if one.closed)
}

fn is_plain_box(network: &Network) -> bool {
    let Size { width, height } = network.size;
    let corners = [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)].map(Point::from);
    let side = |(i, s): (usize, &Segment)| {
        [s.start, s.end] == [i as u32, (i as u32 + 1) % 4] && [s.start_handle, s.end_handle] == [Point::ZERO; 2]
    };
    network.styles.is_empty()
        && network.vertices.iter().map(|v| v.at).eq(corners)
        && network.segments.len() == 4
        && network.segments.iter().enumerate().all(side)
}

fn apply_basic(node: &mut Node, key: &str, value: &Value) -> bool {
    match key {
        "guid" => node.id = read_id(value).unwrap_or(node.id),
        "parentIndex" => {
            node.parent = value.get("guid").and_then(read_id).unwrap_or(node.parent);
            node.order = name_at(value, "position").unwrap_or_default().into();
        }
        "type" => {
            node.kind = match name(value) {
                Some("RECTANGLE") => Kind::Rectangle,
                Some(text) => Kind::from_wire(text).unwrap_or(Kind::Other),
                None => Kind::Other,
            };
            node.clips = matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance);
            if node.kind == Kind::Component {
                // A component without a description or properties has no other sign of being one.
                component(node);
            }
        }
        "name" => node.name = name(value).unwrap_or_default().into(),
        "visible" => node.visible = value.as_bool().unwrap_or(true),
        "locked" => node.locked = value.as_bool().unwrap_or(false),
        "opacity" => node.opacity = num(value).unwrap_or(1.0).clamp(0.0, 1.0),
        "blendMode" => node.blend = name(value).and_then(Blend::from_wire).unwrap_or_default(),
        "size" => node.size = read_vector(value).unwrap_or(node.size),
        "transform" => node.transform = read_matrix(value).unwrap_or(node.transform),
        "frameMaskDisabled" => {
            node.clips = !value.as_bool().unwrap_or(false) && node.kind != Kind::Group;
        }
        "mask" => match value.as_bool() {
            Some(true) => node.mask = node.mask.or(Some(MaskKind::Alpha)),
            _ => node.mask = None,
        },
        "maskType" => {
            if let Some(kind) = name(value).and_then(MaskKind::from_wire) {
                node.mask = node.mask.map(|_| kind);
            }
        }
        _ => return false,
    }
    true
}

fn apply_look(node: &mut Node, key: &str, value: &Value) -> bool {
    match key {
        "fillPaints" => node.fills = read_paints(value),
        "strokePaints" => node.strokes = read_paints(value),
        "effects" => node.effects = read_effects(value),
        "strokeWeight" => node.stroke_mut().weight = num(value).unwrap_or(0.0).max(0.0),
        "strokeAlign" => {
            node.stroke_mut().align = name(value).and_then(StrokeAlign::from_wire).unwrap_or_default();
        }
        "strokeCap" => node.stroke_mut().cap = name(value).and_then(Cap::from_wire).unwrap_or_default(),
        "strokeJoin" => node.stroke_mut().join = name(value).and_then(Join::from_wire).unwrap_or_default(),
        "miterLimit" => node.stroke_mut().miter = num(value).unwrap_or(4.0).max(1.0),
        "dashPattern" => {
            node.stroke_mut().dash = items(value).iter().filter_map(num).filter(|d| *d >= 0.0).collect();
        }
        "bordersTakeSpace" => node.stroke_mut().takes_space = value.as_bool().unwrap_or(false),
        "rectangleTopLeftCornerRadius" => node.corners[0] = num(value).unwrap_or(0.0).max(0.0),
        "rectangleTopRightCornerRadius" => node.corners[1] = num(value).unwrap_or(0.0).max(0.0),
        "rectangleBottomRightCornerRadius" => node.corners[2] = num(value).unwrap_or(0.0).max(0.0),
        "rectangleBottomLeftCornerRadius" => node.corners[3] = num(value).unwrap_or(0.0).max(0.0),
        "cornerSmoothing" => node.smoothing = num(value).unwrap_or(0.0).clamp(0.0, 1.0),
        _ => return false,
    }
    true
}

const SIDES: [&str; 4] =
    ["borderTopWeight", "borderRightWeight", "borderBottomWeight", "borderLeftWeight"];

fn apply_sides(node: &mut Node, fields: &Fields) {
    let independent = fields.get("borderStrokeWeightsIndependent").and_then(Value::as_bool);
    if independent == Some(false) {
        node.stroke_mut().sides = None;
        return;
    }
    if independent.is_none() && node.stroke.sides.is_none() {
        return;
    }
    // The format leaves zero out.
    let mut sides = node.stroke.sides.unwrap_or_default();
    for (side, key) in sides.iter_mut().zip(SIDES) {
        *side = fields.get(key).and_then(num).unwrap_or(*side).max(0.0);
    }
    node.stroke_mut().sides = Some(sides);
}

fn stack(node: &mut Node) -> &mut Stack {
    Arc::make_mut(node.stack.get_or_insert_with(|| {
        // The format leaves the primary sizing out when the container hugs its content.
        Arc::new(Stack { hug_primary: true, ..Stack::default() })
    }))
}

fn hugs(value: &Value) -> bool {
    name(value).is_some_and(|n| n.starts_with("RESIZE_TO_FIT"))
}

fn limits(value: &Value) -> [Option<f32>; 2] {
    let axis = |key| value.get("value").and_then(|v| num_at(v, key)).filter(|v| *v > 0.0 && *v < 1e9);
    [axis("x"), axis("y")]
}

fn apply_layout(node: &mut Node, key: &str, value: &Value) -> bool {
    let number = num(value).unwrap_or(0.0);
    match key {
        "stackMode" => {
            if let Some(axis) = name(value).and_then(Axis::from_wire) {
                stack(node).axis = axis;
            }
        }
        "stackSpacing" => stack(node).gap = number,
        "stackCounterSpacing" => stack(node).counter_gap = Some(number),
        "stackVerticalPadding" => stack(node).padding[0] = number,
        "stackPaddingRight" => stack(node).padding[1] = number,
        "stackPaddingBottom" => stack(node).padding[2] = number,
        "stackHorizontalPadding" => stack(node).padding[3] = number,
        "stackPrimarySizing" => stack(node).hug_primary = hugs(value),
        "stackCounterSizing" => stack(node).hug_counter = hugs(value),
        "stackPrimaryAlignItems" => {
            stack(node).justify = name(value).and_then(Justify::from_wire).unwrap_or_default();
        }
        "stackCounterAlignItems" => {
            stack(node).align = name(value).and_then(Align::from_wire).unwrap_or_default();
        }
        "stackCounterAlignContent" => stack(node).lines_between = name(value) == Some("SPACE_BETWEEN"),
        "stackWrap" => stack(node).wrap = name(value) == Some("WRAP"),
        "stackReverseZIndex" => stack(node).reverse_z = value.as_bool().unwrap_or(false),
        "gridColumns" | "gridRows" | "gridColumnsSizing" | "gridRowsSizing" => {
            grid::tracks(stack(node), key, value);
        }
        "gridColumnGap" => grid::edit(stack(node)).column_gap = number,
        "gridRowGap" => grid::edit(stack(node)).row_gap = number,
        "gridColumnAnchor" => grid::cell(node).column = read_id(value).unwrap_or(Id::NONE),
        "gridRowAnchor" => grid::cell(node).row = read_id(value).unwrap_or(Id::NONE),
        "gridColumnSpan" => grid::cell(node).column_span = (number as u32).max(1),
        "gridRowSpan" => grid::cell(node).row_span = (number as u32).max(1),
        "gridChildHorizontalAlign" => {
            grid::cell(node).align[0] = name(value).and_then(GridAlign::from_wire).unwrap_or_default();
        }
        "gridChildVerticalAlign" => {
            grid::cell(node).align[1] = name(value).and_then(GridAlign::from_wire).unwrap_or_default();
        }
        "stackChildPrimaryGrow" => node.item_mut().grow = number.max(0.0),
        "stackChildAlignSelf" => {
            node.item_mut().align = name(value).and_then(SelfAlign::from_wire).unwrap_or_default();
        }
        "stackPositioning" => node.item_mut().absolute = name(value) == Some("ABSOLUTE"),
        "minSize" => node.item_mut().min = limits(value),
        "maxSize" => node.item_mut().max = limits(value),
        "targetAspectRatio" => {
            node.item_mut().aspect =
                value.get("value").and_then(read_vector).filter(|[w, h]| *w > 0.0 && *h > 0.0);
        }
        "horizontalConstraint" => {
            node.constraints[0] = name(value).and_then(Constraint::from_wire).unwrap_or_default();
        }
        "verticalConstraint" => {
            node.constraints[1] = name(value).and_then(Constraint::from_wire).unwrap_or_default();
        }
        _ => return false,
    }
    true
}

mod grid {
    use super::*;

    pub fn edit(stack: &mut Stack) -> &mut Grid {
        Arc::make_mut(stack.grid.get_or_insert_default())
    }

    pub fn cell(node: &mut Node) -> &mut Cell {
        node.item_mut().cell.get_or_insert(Cell {
            column: Id::NONE,
            row: Id::NONE,
            column_span: 1,
            row_span: 1,
            align: [GridAlign::Auto; 2],
        })
    }

    fn sizing(value: &Value, key: &str) -> Option<(TrackKind, f32)> {
        let part = value.get(key)?;
        Some((TrackKind::from_wire(name_at(part, "type")?)?, num_at(part, "value").unwrap_or(1.0)))
    }

    /// Track order and track sizes arrive as two maps with the same ids.
    pub fn tracks(stack: &mut Stack, key: &str, value: &Value) {
        let grid = edit(stack);
        let list = if key.starts_with("gridColumns") { &mut grid.columns } else { &mut grid.rows };
        for entry in value.get("entries").map_or(&[][..], items) {
            let Some(id) = entry.get("id").and_then(read_id) else { continue };
            let at = list.iter().position(|t| t.id == id).unwrap_or_else(|| {
                let flex = (TrackKind::Flex, 1.0);
                list.push(Track { id, order: "".into(), min: flex, max: flex });
                list.len() - 1
            });
            if let Some(position) = name_at(entry, "position") {
                list[at].order = position.into();
            }
            if let Some(size) = entry.get("trackSize") {
                list[at].min = sizing(size, "minSizing").unwrap_or(list[at].min);
                list[at].max = sizing(size, "maxSizing").unwrap_or(list[at].max);
            }
        }
        list.sort_by(|a, b| a.order.cmp(&b.order));
    }
}

fn apply_text(node: &mut Node, fields: &Fields) {
    let is_text = node.kind == Kind::Text
        || fields.get("type").and_then(name) == Some("TEXT")
        || fields.contains_key("fontName");
    if !is_text {
        return;
    }
    let mut text = node.text().map_or_else(TextBlock::default, |t| TextBlock::clone(t));
    let old = text.style.clone();
    let mut style = Style::clone(&old);
    let mut touched = false;
    for (key, value) in fields.iter() {
        touched |= apply_style(&mut style, key, value) || apply_block(&mut text, key, value);
    }
    if style != *old {
        text.runs = rebase(&text.runs, &old, &style);
        text.style = Arc::new(style);
    }
    if let Some(data) = fields.get("textData") {
        apply_data(&mut text, data);
        touched = true;
    }
    if touched || node.text().is_none() {
        node.extra_mut().text = Some(Arc::new(text));
    }
}

fn outline(value: &Value, blobs: &Blobs, size: [f32; 2]) -> Option<Arc<Outline>> {
    let path = |p: &Value| {
        let blob = blobs.get(p.get("commandsBlob")?.as_u32()?)?.clone();
        let style = p.get("styleID").and_then(Value::as_u32).unwrap_or(0);
        Some((name_at(p, "windingRule") == Some("ODD"), style, blob))
    };
    let paths: Vec<_> = items(value).iter().filter_map(path).collect();
    let size = Size::new(size[0].into(), size[1].into());
    (!paths.is_empty()).then(|| Arc::new(Outline { paths, size }))
}

fn apply_shape(node: &mut Node, key: &str, value: &Value, blobs: &Blobs) -> bool {
    match key {
        "arcData" => {
            let part = |key| num_at(value, key).unwrap_or(0.0);
            node.shape = Shape::Arc([part("startingAngle"), part("endingAngle"), part("innerRadius")]);
        }
        "count" => {
            let count = value.as_u32().unwrap_or(3).clamp(3, 60);
            node.shape = match node.shape {
                Shape::Star(_, ratio) => Shape::Star(count, ratio),
                _ if node.kind == Kind::Star => Shape::Star(count, 0.382),
                _ => Shape::Polygon(count),
            };
        }
        "starInnerScale" => {
            let count = if let Shape::Star(n, _) | Shape::Polygon(n) = node.shape { n } else { 5 };
            node.shape = Shape::Star(count, num(value).unwrap_or(0.382).clamp(0.0, 1.0));
        }
        "booleanOperation" => {
            node.shape = Shape::Boolean(name(value).and_then(BooleanOp::from_wire).unwrap_or_default());
        }
        "vectorData" => {
            let blob = value.get("vectorNetworkBlob").and_then(Value::as_u32).and_then(|i| blobs.get(i));
            if let Some(mut found) = blob.and_then(|b| network::decode(b)) {
                let [w, h] = value.get("normalizedSize").and_then(read_vector).unwrap_or(node.size);
                found.size = Size::new(w.into(), h.into());
                found.styles =
                    value.get("styleOverrideTable").map_or(&[][..], items).iter().filter_map(vector_style).collect();
                node.shape = Shape::Vector(Arc::new(found));
            }
        }
        "fillGeometry" => node.extra_mut().fill_outline = outline(value, blobs, node.size),
        "strokeGeometry" => node.extra_mut().stroke_outline = outline(value, blobs, node.size),
        _ => return false,
    }
    true
}

fn vector_style(value: &Value) -> Option<VectorStyle> {
    Some(VectorStyle {
        id: value.get("styleID")?.as_u32()?,
        cap: name_at(value, "strokeCap").and_then(Cap::from_wire),
        join: name_at(value, "strokeJoin").and_then(Join::from_wire),
        radius: num_at(value, "cornerRadius"),
        fills: value.get("fillPaints").map(read_paints),
    })
}

/// A layer that has let go of a style refers to nothing.
fn read_style(value: &Value) -> Option<VarRef> {
    read_ref(value).filter(|style| *style != VarRef::Id(Id::NONE))
}

fn style_refs(node: &mut Node) -> &mut StyleRefs {
    Arc::make_mut(node.extra_mut().styles.get_or_insert_default())
}

fn source(node: &mut Node) -> &mut Source {
    Arc::make_mut(node.extra_mut().source.get_or_insert_default())
}

fn component(node: &mut Node) -> &mut Component {
    Arc::make_mut(node.extra_mut().component.get_or_insert_default())
}

fn instance(node: &mut Node) -> &mut Instance {
    Arc::make_mut(node.extra_mut().instance.get_or_insert_with(|| {
        Arc::new(Instance { main: Id::NONE, scale: 1.0, ..Instance::default() })
    }))
}

fn apply_extra(node: &mut Node, key: &str, value: &Value) {
    let text = || crate::node::Text::from(name(value).unwrap_or_default());
    let flag = || value.as_bool() == Some(true);
    match key {
        "styleIdForFill" => style_refs(node).fill = read_style(value),
        "styleIdForStrokeFill" => style_refs(node).stroke = read_style(value),
        "styleIdForText" => style_refs(node).text = read_style(value),
        "styleIdForEffect" => style_refs(node).effect = read_style(value),
        "styleIdForGrid" => style_refs(node).grid = read_style(value),
        "isSlotContent" => node.extra_mut().fills_slot = value.as_bool() == Some(true),
        "styleType" => {
            node.extra_mut().style_kind = name(value).and_then(StyleKind::from_wire).unwrap_or_default();
        }
        "styleDescription" => node.extra_mut().style_description = text(),
        "variableConsumptionMap" | "parameterConsumptionMap" => bindings::read(node, value),
        "variableModeBySetMap" => node.extra_mut().modes = bindings::modes(value),
        "componentPropRefs" => {
            // This list never names slots.
            let slots = node.extra.prop_refs.iter().filter(|r| r.field == PropField::Slot).copied();
            let refs = slots.chain(items(value).iter().filter_map(components::prop_ref)).collect();
            node.extra_mut().prop_refs = refs;
        }
        "componentPropDefs" => {
            component(node).props = items(value).iter().filter_map(components::prop_def).collect();
        }
        "variantPropSpecs" => {
            component(node).variant = items(value)
                .iter()
                .filter_map(|v| Some((read_id(v.get("propDefId")?)?, name_at(v, "value")?.into())))
                .collect();
        }
        "isStateGroup" if flag() => component(node).is_set = true,
        "componentKey" => component(node).key = text(),
        "symbolDescription" if node.kind == Kind::Component => component(node).description = text(),
        "symbolData" => components::symbol(instance(node), value),
        "overriddenSymbolID" => instance(node).main = read_id(value).unwrap_or(Id::NONE),
        "componentPropAssignments" => {
            instance(node).assignments = items(value).iter().filter_map(components::assignment).collect();
        }
        "derivedSymbolData" => components::derived(instance(node), value),
        "overrideKey" => node.extra_mut().override_key = read_id(value),
        "sourceLibraryKey" => source(node).library = text(),
        "publishID" => source(node).id = read_id(value).unwrap_or_default(),
        "sharedSymbolVersion" if node.kind == Kind::Component => source(node).version = text(),
        "version" if node.kind != Kind::Component => source(node).version = text(),
        "variableSetID" | "variableResolvedType" | "variableDataValues" => {
            bindings::variable(node, key, value);
        }
        "variableSetModes" => {
            let mode = |v: &Value| {
                let order = name_at(v, "sortPosition").unwrap_or_default();
                Some((read_id(v.get("id")?)?, name_at(v, "name")?.into(), order.into()))
            };
            let mut modes: Vec<_> = items(value).iter().filter_map(mode).collect();
            modes.sort_by(|a: &(Id, crate::node::Text, crate::node::Text), b| a.2.cmp(&b.2));
            Arc::make_mut(node.extra_mut().variable_set.get_or_insert_default()).modes = modes;
        }
        "key" => match node.kind {
            Kind::VariableSet => {
                Arc::make_mut(node.extra_mut().variable_set.get_or_insert_default()).key = text();
            }
            Kind::Variable => {
                Arc::make_mut(node.extra_mut().variable.get_or_insert_default()).key = text();
            }
            _ => component(node).key = text(),
        },
        "sortPosition" if node.kind == Kind::Variable => {
            Arc::make_mut(node.extra_mut().variable.get_or_insert_default()).order = text();
        }
        "backgroundColor" => page(node).background = read_color(value).unwrap_or_default(),
        "isPageDivider" if flag() => page(node).is_divider = true,
        "internalOnly" if flag() => page(node).internal = true,
        "guides" => {
            page(node).guides = items(value)
                .iter()
                .filter_map(|g| Some((name_at(g, "axis") == Some("X"), num_at(g, "offset")?)))
                .collect();
        }
        "prototypeInteractions" => node.extra_mut().reactions = prototype::read(value),
        "prototypeStartingPoint" => node.extra_mut().is_start = value.get("name").is_some(),
        "sectionStatusInfo" => node.extra_mut().dev_status = name_at(value, "status").and_then(DevStatus::from_wire).unwrap_or_default(),
        "overlayPositionType" => node.extra_mut().overlay.place = name(value).and_then(OverlayPlace::from_wire).unwrap_or_default(),
        "overlayBackgroundInteraction" => node.extra_mut().overlay.closes_outside = name(value) == Some("CLOSE_ON_CLICK_OUTSIDE"),
        "overlayBackgroundAppearance" => {
            let is_solid = name_at(value, "backgroundType") == Some("SOLID_COLOR");
            node.extra_mut().overlay.dim = value.get("backgroundColor").filter(|_| is_solid).and_then(read_color);
        }
        "scrollDirection" => {
            node.extra_mut().scroll = match name(value) {
                Some("HORIZONTAL") => [true, false],
                Some("VERTICAL") => [false, true],
                Some("BOTH") => [true, true],
                _ => [false, false],
            };
        }
        "scrollBehavior" => {
            node.extra_mut().fixed = name(value) == Some("FIXED_WHEN_CHILD_OF_SCROLLING_FRAME");
        }
        "pluginData" => own::read(value, node.extra_mut()),
        "documentColorProfile" => node.extra_mut().profile = name(value).and_then(Profile::from_wire).unwrap_or_default(),
        "layoutGrids" => node.extra_mut().grids = super::grids::read(value),
        "exportSettings" => {
            node.extra_mut().exports =
                items(value).iter().enumerate().filter_map(|(i, v)| prototype::export(v, i)).collect();
        }
        _ => {}
    }
}

fn page(node: &mut Node) -> &mut PageInfo {
    Arc::make_mut(node.extra_mut().page.get_or_insert_default())
}

pub(super) mod bindings {
    use super::*;

    /// The variable an entry takes its value from: plainly, animated, or turned into text or a yes or no.
    /// Other calculations are left to the value the file stores.
    fn variable_of(data: &Value) -> Option<VarRef> {
        if let Some(var) = var_ref(data) {
            return Some(var);
        }
        let made = data.get("value")?.get("expressionValue")?;
        match (name_at(made, "expressionFunction")?, items(made.get("expressionArguments")?)) {
            ("KEYFRAME", [still, ..]) => variable_of(still),
            ("STRINGIFY" | "IS_TRUTHY", [only]) => var_ref(only),
            _ => None,
        }
    }

    /// Entries with a variable bind it, `PROP_REF` entries bind a component property, and empty
    /// ones take a binding away.
    pub fn read(node: &mut Node, value: &Value) {
        let mut bound = node.extra.bindings.to_vec();
        let mut props = node.extra.prop_refs.to_vec();
        for entry in value.get("entries").map_or(&[][..], items) {
            let Some(field) = name_at(entry, "variableField") else { continue };
            bound.retain(|(f, _)| **f != *field);
            props.retain(|p| p.field.wire() != field);
            let Some(data) = entry.get("variableData") else { continue };
            if let Some(var) = variable_of(data) {
                bound.push((field.into(), var));
            }
            let def = data.get("value").and_then(|v| v.get("propRefValue")).and_then(|v| v.get("defId"));
            if let (Some(def), Some(field)) = (def.and_then(read_id), PropField::from_wire(field)) {
                props.push(PropRef { def, field });
            }
        }
        let extra = node.extra_mut();
        extra.bindings = bound.into();
        extra.prop_refs = props.into();
    }

    pub fn modes(value: &Value) -> Arc<[(VarRef, Id)]> {
        let entry = |v: &Value| Some((read_ref(v.get("variableSetID")?)?, read_id(v.get("variableModeID")?)?));
        value.get("entries").map_or(&[][..], items).iter().filter_map(entry).collect()
    }

    pub fn variable(node: &mut Node, key: &str, value: &Value) {
        let variable = Arc::make_mut(node.extra_mut().variable.get_or_insert_default());
        match key {
            "variableSetID" => {
                variable.set = read_ref(value).unwrap_or_default();
            }
            "variableResolvedType" => {
                variable.kind = name(value).and_then(VarKind::from_wire).unwrap_or_default();
            }
            _ => {
                variable.values = value
                    .get("entries")
                    .map_or(&[][..], items)
                    .iter()
                    .filter_map(|e| Some((read_id(e.get("modeID")?)?, read_value(e.get("variableData")?)?)))
                    .collect();
            }
        }
    }

    /// The value in the data of a variable. A calculation stays as the file has it.
    pub fn read_value(data: &Value) -> Option<VarValue> {
        let value = data.get("value")?;
        if let Some(alias) = value.get("alias").and_then(read_ref) {
            return Some(VarValue::Alias(alias));
        }
        if let Some(color) = value.get("colorValue").and_then(read_color) {
            return Some(VarValue::Color(color));
        }
        if let Some(number) = num_at(value, "floatValue") {
            return Some(VarValue::Float(number));
        }
        if let Some(flag) = value.get("boolValue").and_then(Value::as_bool) {
            return Some(VarValue::Boolean(flag));
        }
        if value.get("expressionValue").is_some() {
            return Some(VarValue::Made(Arc::new(data.clone())));
        }
        name_at(value, "textValue").map(|t| VarValue::String(t.into()))
    }
}

pub(super) mod components {
    use super::*;

    pub fn prop_ref(value: &Value) -> Option<PropRef> {
        if value.get("isDeleted").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        Some(PropRef {
            def: read_id(value.get("defID")?)?,
            field: PropField::from_wire(name_at(value, "componentPropNodeField")?)?,
        })
    }

    pub fn prop_def(value: &Value) -> Option<PropDef> {
        // Figma also leaves the bare id of properties that are gone.
        let is_bare = value.get("name").is_none() && value.get("parentPropDefId").is_none();
        if is_bare || value.get("isDeleted").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let kind = PropKind::from_wire(name_at(value, "type").unwrap_or("BOOL"))?;
        let has_default = !matches!(kind, PropKind::Variant | PropKind::Slot);
        Some(PropDef {
            id: read_id(value.get("id")?)?,
            name: name_at(value, "name").unwrap_or_default().into(),
            kind,
            value: has_default.then(|| known_value(value, "initialValue")).flatten(),
            order: name_at(value, "sortPosition").unwrap_or_default().into(),
            parent: value.get("parentPropDefId").and_then(read_id),
        })
    }

    pub fn prop_value(value: &Value) -> Option<PropValue> {
        if let Some(flag) = value.get("boolValue").and_then(Value::as_bool) {
            return Some(PropValue::Bool(flag));
        }
        if let Some(text) = value.get("textValue").and_then(|t| name_at(t, "characters")) {
            return Some(PropValue::Text(text.into()));
        }
        value.get("guidValue").and_then(read_id).map(PropValue::Swap)
    }

    /// The value under `key`, or in `varValue`, where newer records keep the same three kinds.
    fn known_value(entry: &Value, key: &str) -> Option<PropValue> {
        let direct = entry.get(key).and_then(prop_value);
        let through = || {
            let value = entry.get("varValue")?.get("value")?;
            if let Some(flag) = value.get("boolValue").and_then(Value::as_bool) {
                return Some(PropValue::Bool(flag));
            }
            if let Some(text) = value.get("textDataValue").and_then(|t| name_at(t, "characters")) {
                return Some(PropValue::Text(text.into()));
            }
            if let Some(text) = name_at(value, "textValue") {
                return Some(PropValue::Text(text.into()));
            }
            value.get("symbolIdValue").and_then(read_id).map(PropValue::Swap)
        };
        direct.or_else(through)
    }

    pub fn assignment(value: &Value) -> Option<Assignment> {
        let other = || {
            let parts = ["value", "varValue"].into_iter().filter_map(|key| Some((key, value.get(key)?.clone())));
            let entry: Fields = parts.collect();
            (!entry.is_empty()).then(|| PropValue::Other(Arc::new(Value::Object(entry))))
        };
        Some(Assignment { def: read_id(value.get("defID")?)?, value: known_value(value, "value").or_else(other)? })
    }

    pub fn slot(entry: &Value) -> Option<Id> {
        entry.get("varValue")?.get("value")?.get("slotContentIdValue").and_then(read_id)
    }

    /// Where a layer is inside an instance.
    pub fn path(value: &Value) -> Option<Arc<[Id]>> {
        Some(items(value.get("guidPath")?.get("guids")?).iter().filter_map(read_id).collect())
    }

    pub fn symbol(instance: &mut Instance, value: &Value) {
        instance.main = value.get("symbolID").and_then(read_id).unwrap_or(instance.main);
        instance.scale = num_at(value, "uniformScaleFactor").filter(|s| *s > 0.0).unwrap_or(1.0);
        if let Some(list) = value.get("symbolOverrides") {
            instance.overrides = items(list).iter().filter_map(|v| entry(v, |_| true)).collect();
        }
    }

    /// Retain line advances without copying glyphs into the node model.
    pub fn derived(instance: &mut Instance, value: &Value) {
        let useful = |key: &str| {
            matches!(key, "size" | "transform" | "fillGeometry" | "strokeGeometry" | "guidPath")
        };
        let mut advances = rustc_hash::FxHashMap::default();
        instance.derived = items(value).iter().filter_map(|v| {
            let cached = entry(v, useful)?;
            if let Some([line]) = v.get("derivedTextData").and_then(|t| t.get("baselines")).map(items)
                && let Some(width) = num_at(line, "width").filter(|w| *w > 0.0)
            {
                advances.insert(cached.path.clone(), width);
            }
            Some(cached)
        }).collect();
        instance.advances = Arc::new(advances);
    }

    fn entry(value: &Value, keep: impl Fn(&str) -> bool) -> Option<Override> {
        let path = path(value)?;
        let Value::Object(all) = value else { return None };
        let mut fields = Fields::with_capacity(all.len());
        for (key, value) in all.iter().filter(|(key, _)| *key != "guidPath" && keep(key)) {
            fields.insert(key, value.clone());
        }
        Some(Override { path, fields: Arc::new(fields) })
    }
}

mod prototype {
    use super::*;

    pub fn read(value: &Value) -> Arc<[Reaction]> {
        items(value)
            .iter()
            .enumerate()
            .filter(|(_, v)| v.get("isDeleted").and_then(Value::as_bool) != Some(true))
            .filter_map(|(i, v)| reaction(v, i))
            .collect()
    }

    fn reaction(value: &Value, at: usize) -> Option<Reaction> {
        let event = value.get("event")?;
        let action = items(value.get("actions")?).first()?;
        Some(Reaction {
            trigger: Trigger::from_wire(name_at(event, "interactionType")?)?,
            delay: num_at(event, "transitionTimeout").unwrap_or(0.0),
            connection: name_at(action, "connectionType").and_then(Connection::from_wire).unwrap_or_default(),
            target: action.get("transitionNodeID").and_then(read_id),
            url: name_at(action, "connectionURL").unwrap_or_default().into(),
            navigation: name_at(action, "navigationType").and_then(Navigation::from_wire).unwrap_or_default(),
            transition: name_at(action, "transitionType").and_then(Transition::from_wire).unwrap_or_default(),
            duration: num_at(action, "transitionDuration").unwrap_or(0.3),
            easing: name_at(action, "easingType").and_then(Easing::from_wire).unwrap_or_default(),
            origin: Slot::new(at, false),
        })
    }

    pub fn export(value: &Value, at: usize) -> Option<Export> {
        let constraint = value.get("constraint");
        let by_scale = constraint.and_then(|c| name_at(c, "type")) == Some("CONTENT_SCALE");
        Some(Export {
            format: ExportFormat::from_wire(name_at(value, "imageType")?)?,
            suffix: name_at(value, "suffix").unwrap_or_default().into(),
            scale: constraint.filter(|_| by_scale).and_then(|c| num_at(c, "value")).unwrap_or(1.0),
            origin: Slot::new(at, !by_scale && constraint.is_some()),
        })
    }
}
