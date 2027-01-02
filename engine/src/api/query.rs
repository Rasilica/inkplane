//! Questions about the document that change nothing.

use super::{
    args::Args,
    create::internal,
    ids,
    read::{self, Detail},
    value::*,
};
use crate::{
    doc::{Document, Result},
    edit::Editor,
    id::Id,
    node::*,
};
use kurbo::Rect;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// Layers one answer describes at most.
const MOST: usize = 2000;

fn show(ed: &mut Editor, id: Id, detail: Detail) -> Option<Value> {
    read::node(&ed.doc, &mut ed.scene, id, detail)
}

pub fn find(ed: &mut Editor, args: Args, key: &str) -> Result<Id> {
    ids::find(&ed.doc, &mut ed.scene, args.text(key)?)
}

/// The layers in `ids` or the one in `id`, or none when neither is given.
pub fn layers(ed: &mut Editor, args: Args) -> Result<Option<Vec<Id>>> {
    let Some(given) = args.get("ids") else { return args.get("id").map(|_| Ok(vec![find(ed, args, "id")?])).transpose() };
    let given = list(given, "ids")?;
    if given.is_empty() {
        return Err("ids is empty".into());
    }
    given.iter().map(|v| ids::find(&ed.doc, &mut ed.scene, text(v, "an id")?)).collect::<Result<_>>().map(Some)
}

pub fn document(ed: &mut Editor, page: Id) -> Value {
    let pages: Vec<_> = ed.doc.pages().filter(|p| !internal(p)).cloned().collect();
    let count = |id: Id| ed.doc.subtree(id).len().saturating_sub(1);
    let pages: Vec<_> = pages
        .iter()
        .map(|p| json!({"id": p.id.to_string(), "name": &*p.name, "childCount": ed.doc.children(p.id).len(), "layerCount": count(p.id)}))
        .collect();
    let kinds = |kind: Kind| ed.doc.nodes().filter(|n| n.kind == kind).count();
    json!({
        "version": ed.doc.version(),
        "currentPage": page.to_string(),
        "pages": pages,
        "components": kinds(Kind::Component),
        "instances": kinds(Kind::Instance),
        "styles": ed.doc.nodes().filter(|n| n.extra.style_kind != StyleKind::None).count(),
        "variables": kinds(Kind::Variable),
        "colorProfile": ed.doc.profile().public(),
    })
}

/// A layer and `depth` levels inside it.
pub fn tree(ed: &mut Editor, id: Id, depth: usize, detail: Detail) -> Result<Value> {
    let mut left = MOST;
    let out = branch(ed, id, depth, detail, &mut left).ok_or_else(|| format!("layer {id} does not exist"))?;
    Ok(out)
}

fn branch(ed: &mut Editor, id: Id, depth: usize, detail: Detail, left: &mut usize) -> Option<Value> {
    *left = left.checked_sub(1)?;
    let mut out = show(ed, id, detail)?;
    let children = ed.scene.children(&ed.doc, id);
    if children.is_empty() {
        return Some(out);
    }
    if depth == 0 || children.len() > *left {
        out["childCount"] = children.len().into();
        return Some(out);
    }
    let inner: Vec<Value> = children.iter().filter_map(|c| branch(ed, *c, depth - 1, detail, left)).collect();
    if inner.len() < children.len() {
        out["childCount"] = children.len().into();
    }
    out["children"] = inner.into();
    Some(out)
}

fn matches(node: &Node, args: Args) -> Result<bool> {
    if let Some(kind) = args.get("type") {
        let one = |v: &Value| Ok::<_, String>(text(v, "type")? == read::type_name(node));
        let any = match kind {
            Value::Array(list) => list.iter().map(one).collect::<Result<Vec<_>>>()?.contains(&true),
            single => one(single)?,
        };
        if !any {
            return Ok(false);
        }
    }
    let has = |hay: &str, needle: &str| hay.to_lowercase().contains(&needle.to_lowercase());
    if let Some(name) = args.maybe_text("name")?
        && !has(&node.name, name)
    {
        return Ok(false);
    }
    if let Some(words) = args.maybe_text("text")?
        && !node.text().is_some_and(|t| has(&t.characters, words))
    {
        return Ok(false);
    }
    if let Some(family) = args.maybe_text("fontFamily")?
        && !node.text().is_some_and(|t| *t.style.font.family == *family || t.runs.iter().any(|r| *r.style.font.family == *family))
    {
        return Ok(false);
    }
    if let Some(main) = args.maybe_text("component")?
        && !node.instance().is_some_and(|i| i.main.to_string() == main)
    {
        return Ok(false);
    }
    if let Some(wanted) = args.get("color") {
        let wanted = show_color(color(wanted, "color")?);
        let solid = |p: &Paint| p.kind == PaintKind::Solid && show_color(p.color) == wanted;
        let in_text = |t: &Arc<TextBlock>| t.runs.iter().map(|r| &r.style).chain([&t.style]).any(|s| s.fills.iter().any(|f| f.iter().any(solid)));
        if !(node.fills.iter().any(solid) || node.strokes.iter().any(solid) || node.text().is_some_and(in_text)) {
            return Ok(false);
        }
    }
    Ok(args.get("visible").is_none_or(|v| v.as_bool() == Some(node.visible)))
}

/// Layers that fit a description, in the order they are stacked.
pub fn query(ed: &mut Editor, args: Args, page: Id) -> Result<Value> {
    let within = match args.maybe_text("in")? {
        Some("document") => Id::ROOT,
        Some(id) => ids::find(&ed.doc, &mut ed.scene, id)?,
        None => page,
    };
    let limit = args.count("limit")?.unwrap_or(100).min(MOST);
    let skip = args.count("offset")?.unwrap_or(0);
    let detail = if args.flag("full")? { Detail::Full } else { Detail::Outline };
    let inside = args.flag("insideInstances")?;
    let mut found = Vec::new();
    let mut stack: Vec<Id> = Vec::new();
    match args.maybe_text("xpath")? {
        Some(path) => {
            for id in super::xpath::select(ed, within, path)? {
                if let Some(node) = ed.scene.node(&ed.doc, id)
                    && matches(&node, args)?
                {
                    found.push(id);
                }
            }
        }
        None => stack = first_level(ed, within),
    }
    while let Some(id) = stack.pop() {
        let Some(node) = ed.scene.node(&ed.doc, id) else { continue };
        if node.kind != Kind::Page && matches(&node, args)? {
            found.push(id);
        }
        if node.kind != Kind::Instance || inside {
            stack.extend(ed.scene.children(&ed.doc, id).into_iter().rev());
        }
    }
    let total = found.len();
    let nodes: Vec<Value> = found.into_iter().skip(skip).take(limit).filter_map(|id| show(ed, id, detail)).collect();
    let mut out = json!({"total": total, "nodes": nodes});
    if skip + limit < total {
        out["nextOffset"] = (skip + limit).into();
    }
    Ok(out)
}

fn first_level(ed: &mut Editor, id: Id) -> Vec<Id> {
    let mut children = ed.scene.children(&ed.doc, id);
    if id == Id::ROOT {
        children.retain(|c| ed.doc.get(*c).is_some_and(|p| !internal(p)));
    }
    children.reverse();
    children
}

/// Boxes of a layer and what is inside, on the page.
pub fn layout(ed: &mut Editor, id: Id, depth: usize) -> Value {
    fn walk(ed: &mut Editor, id: Id, depth: usize, out: &mut Vec<Value>) {
        let Some(node) = ed.scene.node(&ed.doc, id) else { return };
        if out.len() >= MOST || !node.visible {
            return;
        }
        let area = ed.scene.world(&ed.doc, id).transform_rect_bbox(node.rect());
        out.push(json!({"id": ids::show(&ed.scene, id), "name": &*node.name, "box": show_box(area)}));
        if depth > 0 {
            for child in ed.scene.children(&ed.doc, id) {
                walk(ed, child, depth - 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(ed, id, depth, &mut out);
    json!({"boxes": out})
}

pub fn show_box(area: Rect) -> Value {
    json!([round(area.x0 as f32), round(area.y0 as f32), round(area.width() as f32), round(area.height() as f32)])
}

pub fn styles(ed: &mut Editor) -> Value {
    let mut found: Vec<Id> = ed.doc.nodes().filter(|n| n.extra.style_kind != StyleKind::None).map(|n| n.id).collect();
    found.sort_unstable();
    let one = |id: Id| {
        let mut out = show(ed, id, Detail::Full)?;
        let map = out.as_object_mut()?;
        // Where a style is stored says nothing about it.
        for key in ["x", "y", "width", "height", "parent", "characters", "type", "layoutSizingHorizontal", "layoutSizingVertical", "textAutoResize"] {
            map.remove(key);
        }
        if let Some(source) = ed.doc.get(id).and_then(|n| n.extra.source.as_ref()) {
            map.insert("library".into(), source.library.to_string().into());
        }
        Some(out)
    };
    json!({"styles": found.into_iter().filter_map(one).collect::<Vec<_>>()})
}

pub fn components(ed: &mut Editor) -> Value {
    let mut uses: BTreeMap<Id, usize> = BTreeMap::new();
    for instance in ed.doc.nodes().filter_map(|n| n.instance()) {
        *uses.entry(instance.main).or_default() += 1;
    }
    let mut out = Vec::new();
    let mut found: Vec<_> = ed.doc.nodes().filter(|n| n.component().is_some()).cloned().collect();
    found.sort_by_key(|n| n.id);
    for node in found {
        let Some(info) = node.component() else { continue };
        let in_set = crate::edit::set_of(&ed.doc, node.id).is_some();
        if in_set {
            continue;
        }
        let page = ed.doc.page_of(node.id);
        let used = |id: Id| uses.get(&id).copied().unwrap_or(0);
        let mut one = json!({
            "id": node.id.to_string(),
            "type": read::type_name(&node),
            "name": &*node.name,
            "page": page.map(|p| p.to_string()),
            "width": round(node.size[0]),
            "height": round(node.size[1]),
        });
        if let Some(source) = &node.extra.source {
            one["library"] = source.library.to_string().into();
        }
        if !info.description.is_empty() {
            one["description"] = info.description.to_string().into();
        }
        if info.is_set {
            let variants = ed.doc.children(node.id).iter().filter_map(|id| {
                let node = ed.doc.get(*id)?;
                Some(json!({"id": id.to_string(), "name": &*node.name, "instances": used(*id)}))
            });
            one["variants"] = variants.collect();
        } else {
            one["instances"] = used(node.id).into();
        }
        let props = |p: &PropDef| json!({"id": p.id.to_string(), "name": &*p.name, "type": p.kind.public(), "defaultValue": p.value.as_ref().map(read::prop_value)});
        if !info.props.is_empty() {
            one["properties"] = info.props.iter().map(props).collect();
        }
        out.push(one);
    }
    json!({"components": out})
}

/// Fonts the document uses and whether they are here.
pub fn fonts(ed: &mut Editor) -> Value {
    let mut used: BTreeMap<(String, String), usize> = BTreeMap::new();
    for text in ed.doc.nodes().filter_map(|n| n.text()) {
        let mut seen: Vec<&Font> = Vec::new();
        for style in text.runs.iter().map(|r| &r.style).chain([&text.style]) {
            if !seen.contains(&&style.font) {
                seen.push(&style.font);
                *used.entry((style.font.family.to_string(), style.font.style.to_string())).or_default() += 1;
            }
        }
    }
    let fonts = &mut ed.scene.texts.fonts;
    let used: Vec<_> = used
        .into_iter()
        .map(|((family, style), count)| json!({"family": family, "style": style, "texts": count, "missing": !fonts.has(&family)}))
        .collect();
    json!({"used": used, "available": fonts.families()})
}

/// Whether a page or the document holds a layer.
pub fn page_of(doc: &Document, scene: &mut crate::scene::Scene, id: Id) -> Option<Id> {
    let top = if id.is_virtual() { scene.provenance(id)?.instance } else { id };
    doc.page_of(top)
}
