//! The components defined on a page and the screens where their instances appear.

use super::{Args, create::internal, read::type_name, round};
use crate::{
    doc::{Document, Result},
    id::Id,
    node::{Kind, Node, PaintKind},
    render::shown,
};
use serde_json::{Value, json};
use std::{cmp::Reverse, collections::BTreeMap};

#[derive(Default)]
struct Usage {
    instances: usize,
    screens: Vec<Id>,
}

fn page_id(doc: &Document, current: Id, page: Option<&str>) -> Result<Id> {
    let Some(page) = page else { return Ok(current) };
    if let Ok(id) = page.parse::<Id>()
        && doc.pages().any(|p| p.id == id && !internal(p))
    {
        return Ok(id);
    }
    let mut named = doc.pages().filter(|p| !internal(p) && &*p.name == page);
    let found = named.next().ok_or("no page has this name or id")?;
    if named.next().is_some() {
        return Err("several pages have this name; use the page id".into());
    }
    Ok(found.id)
}

fn component(doc: &Document, node: &Node, usage: &Usage) -> Value {
    let mut variants = Vec::new();
    let mut candidates = Vec::new();
    let set = node.component().is_some_and(|c| c.is_set);
    for child in doc.children(node.id).iter().filter_map(|id| doc.get(*id)) {
        if set && child.component().is_some() {
            variants.push(&*child.name);
        }
        if child.text().is_some_and(|text| !text.characters.is_empty()) {
            candidates.push(format!("text:{}", child.name));
        }
        if shown(&child.fills).any(|p| p.kind == PaintKind::Solid && p.var.is_some()) {
            candidates.push(format!("color:{}", child.name));
        }
        if matches!(child.kind, Kind::Frame | Kind::Group) && child.component().is_none() {
            candidates.push(format!("slot:{}", child.name));
        }
    }
    let screens: Vec<_> = usage.screens.iter().filter_map(|id| doc.get(*id)).map(|n| &*n.name).collect();
    json!({
        "id":node.id.to_string(), "name":&*node.name, "type":type_name(node),
        "width":round(node.size[0]), "height":round(node.size[1]), "variants":variants,
        "instanceCount":usage.instances, "propCandidates":candidates, "usedOnScreens":screens
    })
}

fn screen(doc: &Document, node: &Node, uses: &mut BTreeMap<Id, Usage>, include: bool) -> Result<Option<Value>> {
    let mut refs = BTreeMap::new();
    let mut sections = 0;
    for id in doc.subtree(node.id).into_iter().skip(1) {
        let child = doc.need(id)?;
        if child.kind == Kind::Section {
            sections += 1;
        }
        if let Some(instance) = child.instance()
            && let Some(usage) = uses.get_mut(&instance.main)
        {
            let count = refs.entry(instance.main).or_insert(0);
            if *count == 0 {
                usage.screens.push(node.id);
            }
            *count += 1;
        }
    }
    if !include {
        return Ok(None);
    }
    let components = refs.into_iter().map(|(id, count)| {
        Ok(json!({"id":id.to_string(), "name":&*doc.need(id)?.name, "count":count}))
    }).collect::<Result<Vec<_>>>()?;
    Ok(Some(json!({
        "id":node.id.to_string(), "name":&*node.name, "width":round(node.size[0]), "height":round(node.size[1]),
        "componentRefs":components, "topLevelSections":sections
    })))
}

pub fn export(doc: &Document, current: Id, args: Args) -> Result<Value> {
    let page = page_id(doc, current, args.maybe_text("page")?)?;
    let offset = args.count("offset")?.unwrap_or(0);
    let limit = args.count("limit")?.unwrap_or(100);
    if limit == 0 {
        return Err("limit must be positive".into());
    }
    let range = offset..offset.saturating_add(limit);
    let layers = doc.subtree(page);
    let components: Vec<_> = layers.iter().filter_map(|id| doc.get(*id)).filter(|n| n.component().is_some()).collect();
    let mut uses: BTreeMap<_, _> = components.iter().map(|n| (n.id, Usage::default())).collect();
    for id in layers {
        if let Some(instance) = doc.need(id)?.instance()
            && let Some(usage) = uses.get_mut(&instance.main)
        {
            usage.instances += 1;
        }
    }
    let (mut screens, mut sections) = (Vec::new(), Vec::new());
    let (mut screen_count, mut section_count) = (0, 0);
    for &id in doc.children(page) {
        let node = doc.need(id)?;
        if node.kind == Kind::Section {
            if range.contains(&section_count) {
                sections.push(json!({"id":id.to_string(), "name":&*node.name, "childCount":doc.children(id).len()}));
            }
            section_count += 1;
        } else if node.component().is_none() && node.size[0] >= 200.0 && node.size[1] >= 200.0 {
            // Even screens outside this slice contribute to the components' usage.
            screens.extend(screen(doc, node, &mut uses, range.contains(&screen_count))?);
            screen_count += 1;
        }
    }
    let mut ranked: Vec<_> = components.into_iter().map(|n| (n, &uses[&n.id])).collect();
    ranked.sort_by_key(|(_, usage)| Reverse(usage.instances));
    let parts: Vec<_> = ranked.iter().skip(offset).take(limit).map(|(n, usage)| component(doc, n, usage)).collect();
    let mut out = json!({"componentCount":ranked.len(), "screenCount":screen_count, "sectionCount":section_count});
    out["components"] = parts.into();
    out["screens"] = screens.into();
    out["sections"] = sections.into();
    if range.end < ranked.len().max(screen_count).max(section_count) {
        out["nextOffset"] = range.end.into();
    }
    Ok(out)
}
